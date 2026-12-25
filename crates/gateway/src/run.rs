//! The gateway's running parts (ARCHITECTURE.md, "The gateway (R11", GW3b): the
//! cadences of the pull and the probes, the driver that runs them, the bootstrap
//! file's load and the serve until a stop. A pull runs on a blocking thread, one at
//! a time, under a bound; a pull that is late is noted, and its answer applies when
//! it lands. `EngineSync` runs beside them, one call at a time. Nothing the driver
//! waits for can hold up a request or a probe.

use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::Semaphore;
use tokio::time::MissedTickBehavior;

use pai_core::client::{ClientError, GatewayConfig};
use pai_core::gateway_cfg::{self, Config};

use crate::{listener, log, speed, Gateway, Keepalive, Limits, LogSink, Source};

/// How often the driver pulls the source, probes the backends and waits for a
/// stop, with the bound one pull may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cadence {
    pub pull: Duration,
    pub pull_bound: Duration,
    pub probe: Duration,
    pub stop_grace: Duration,
}

impl Cadence {
    /// The design's figures: a pull each 5 s, a probe round each 10 s, open
    /// requests given 5 s at a stop. The bound of one pull is not in the design.
    pub const DESIGN: Cadence = Cadence {
        pull: Duration::from_secs(5),
        pull_bound: Duration::from_secs(5),
        probe: Duration::from_secs(10),
        stop_grace: Duration::from_secs(5),
    };
}

/// Runs the pulls, the syncs and the probes until `stop` resolves. At most one pull
/// is in flight: a tick while one is runs nothing.
pub async fn drive(
    gateway: Arc<Gateway>,
    source: Arc<dyn Source>,
    cadence: Cadence,
    stop: impl Future<Output = ()>,
) {
    tokio::pin!(stop);
    let in_flight = Arc::new(AtomicBool::new(false));
    let mut pulls = tokio::time::interval(cadence.pull);
    pulls.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut probes = tokio::time::interval(cadence.probe);
    probes.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let start_pull = || {
        if !in_flight.swap(true, Ordering::SeqCst) {
            tokio::spawn(pull_once(
                gateway.clone(),
                source.clone(),
                cadence.pull_bound,
                Flight(in_flight.clone()),
            ));
        }
    };
    let syncs = sync_loop(&gateway, &source, cadence);
    tokio::pin!(syncs);
    loop {
        tokio::select! {
            _ = &mut stop => return,
            _ = &mut syncs => {}
            _ = pulls.tick() => start_pull(),
            _ = gateway.shared.pull_asked.notified() => start_pull(),
            _ = probes.tick() => {
                let gateway = gateway.clone();
                tokio::spawn(async move { gateway.probe_round().await });
            }
        }
    }
}

/// The least time from one sync's start to a next one asked for, so that clients
/// that come and go in a loop cause no loop of syncs.
const ASKED_GAP: Duration = Duration::from_millis(100);

/// `EngineSync`, one call at a time: again at once when an answer raised the epoch,
/// else at the pull's pace, or faster while something is closed. A call that hangs
/// counts as unanswered at each wait, so that nothing stays closed for a manager
/// that is gone.
async fn sync_loop(gateway: &Gateway, source: &Arc<dyn Source>, cadence: Cadence) {
    let unanswered = || Err(ClientError::Other("the sync did not finish".into()));
    loop {
        let report = gateway.sync_report();
        let epoch = gateway.shared.epoch();
        let from = source.clone();
        let started = tokio::time::Instant::now();
        let mut call = tokio::task::spawn_blocking(move || from.engine_sync(&report));
        let result = loop {
            let bound = gateway.shared.sync_wait(cadence.pull_bound);
            match tokio::time::timeout(bound, &mut call).await {
                Ok(joined) => break joined,
                Err(_) => gateway.apply_sync(unanswered(), Instant::now()),
            }
        };
        gateway.apply_sync(result.unwrap_or_else(|_| unanswered()), Instant::now());
        if gateway.shared.epoch() <= epoch {
            let pace = gateway.shared.sync_pace(cadence.pull);
            tokio::select! {
                () = tokio::time::sleep(pace) => {}
                () = gateway.shared.sync_asked.notified() => {
                    tokio::time::sleep_until(started + ASKED_GAP).await;
                }
            }
        }
    }
}

/// The claim on the one pull in flight: released when it is dropped, which is
/// after the pull's answer has been applied.
struct Flight(Arc<AtomicBool>);

impl Drop for Flight {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// One pull: its answer applies, and the rows it made new are probed at once.
async fn pull_once(
    gateway: Arc<Gateway>,
    source: Arc<dyn Source>,
    bound: Duration,
    flight: Flight,
) {
    let seq = gateway.start_pull();
    let mut pull = tokio::task::spawn_blocking(move || source.gateway_config());
    let result = match tokio::time::timeout(bound, &mut pull).await {
        Ok(joined) => joined,
        Err(_) => {
            gateway.no_reply();
            pull.await
        }
    };
    let answer: Result<GatewayConfig, ClientError> =
        result.unwrap_or_else(|_| Err(ClientError::Other("the pull did not finish".into())));
    gateway.apply_pulled(seq, answer);
    drop(flight);
    // A backend reopened while this pull ran waits for the next one.
    if gateway.shared.awaits_pull_after(seq) {
        gateway.shared.pull_asked.notify_one();
    }
    if !gateway.due_rows().is_empty() {
        tokio::spawn(async move { gateway.probe_due().await });
    }
}

/// The gateway's `gateway.ini` read from `path`: the file's `[Gateway]`, or the
/// defaults when there is no file. A file the gateway refuses is an exit code and
/// its text (from `cli.toml`), which names the section or key and never a value of
/// the file; the same text is logged.
pub fn load_config(path: &Path, log: &dyn LogSink) -> Result<Config, (i32, String)> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => {
            let text = pai_core::strings::t("gateway-config-unreadable");
            log.line(&log::config_error(&text));
            return Err((1, text));
        }
    };
    gateway_cfg::parse(&text).map_err(|error| config_failure(&error, log))
}

/// The limits a parsed file sets: its five figures (GQ2a, GW5c) and its
/// keepalive (GQ7a), the rest the design's (`Limits::DESIGN`). The connections
/// cap is the places, the queue, the most that may be held (GW7a2) and the 32
/// routes that take no place (GQ1, GQ2a).
pub fn limits_from(config: &Config) -> Limits {
    Limits {
        // The file's figures (GQ2a, GW5c): the places, the queue over them,
        // the wait for a place, the body's limit in bytes and the sticky
        // table's idle time.
        in_flight: config.in_flight as usize,
        queue_length: config.queue_length as usize,
        queue_wait: Duration::from_secs(u64::from(config.queue_wait)),
        body_bytes: config.body_size as usize * 1024 * 1024,
        affinity_ttl: Duration::from_secs(u64::from(config.affinity_ttl)),
        // The keepalive (GQ7a): the three figures in seconds and probes, or
        // `None` with the switch off, whatever the figures say.
        keepalive: config.keepalive.then(|| Keepalive {
            idle: Duration::from_secs(u64::from(config.keepalive_idle)),
            interval: Duration::from_secs(u64::from(config.keepalive_interval)),
            count: config.keepalive_count,
        }),
        // in_flight + queue_length + the most held + 32: the routes that take no place,
        // like GET /v1/models and /health, get the 32 (GQ1, GQ2a).
        connections: config.in_flight as usize
            + config.queue_length as usize
            + crate::MOST_HELD
            + 32,
        ..Limits::DESIGN
    }
}

/// The refusal of a bad `[Gateway]` section or key: the exit code and its text
/// (the same text is logged), a pasted key in a name redacted before it
/// reaches either.
fn config_failure(error: &gateway_cfg::ConfigError, log: &dyn LogSink) -> (i32, String) {
    let section = log::redact(&error.section);
    let key = log::redact(&error.key);
    let text = if error.key.is_empty() {
        pai_core::strings::fill("gateway-config-section", &[&section])
    } else {
        pai_core::strings::fill("gateway-config-key", &[&section, &key])
    };
    log.line(&log::config_error(&text));
    (1, text)
}

/// Serves `/v1/models` and the rest on the addresses of the file at `path`, and
/// runs the driver, until `stop` resolves; then it stops accepting and gives open
/// requests the grace. A file or a bind that fails is an exit code and its text.
/// A file with a `Bind` choice is served on every address it resolves to and
/// followed on each re-read ([`serve_set`]); this is the running service's entry.
pub async fn serve_at(
    path: PathBuf,
    source: Arc<dyn Source>,
    log: Arc<dyn LogSink>,
    cadence: Cadence,
    stop: impl Future<Output = ()> + Send + 'static,
) -> Result<(), (i32, String)> {
    serve_set(path, source, log, cadence, machine_net(), stop).await
}

/// The interface reader and the re-read ticks of [`serve_set`] (BL4): `interfaces`
/// answers the machine's list now, each message on `ticks` asks for a re-read.
pub struct Net {
    pub interfaces: Box<dyn FnMut() -> Vec<pai_core::bind::Interface> + Send>,
    pub ticks: tokio::sync::mpsc::UnboundedReceiver<()>,
    /// Where the admin socket is bound; `None` serves none (GS111g2 review).
    pub admin_path: Option<PathBuf>,
    /// The bff's uid, asked at each connection to the admin socket; on Windows the
    /// pipe's descriptor says who may connect, and this is not asked.
    pub bff_uid: Arc<dyn Fn() -> Option<u32> + Send + Sync>,
}

/// The machine's interfaces and a re-read tick each 10 s (BL4), the design's
/// bound for picking an interface's address up after the start: what the
/// running service's [`Net`] is.
pub fn machine_net() -> Net {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    // A thread of its own, not a task: the service's main builds the `Net`
    // before any runtime exists. The thread ends when the receiver is
    // dropped, at the service's stop.
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(10));
        if tx.send(()).is_err() {
            return;
        }
    });
    Net {
        interfaces: Box::new(pai_core::bind::machine_interfaces),
        ticks: rx,
        admin_path: Some(PathBuf::from(crate::admin::SOCKET_PATH)),
        #[cfg(unix)]
        bff_uid: Arc::new(crate::admin::bff_uid),
        #[cfg(not(unix))]
        bff_uid: Arc::new(|| None),
    }
}

/// One listening socket on `ip:port`, opened by the service's own opener:
/// the opener a bind choice is opened with and the one a re-read opens a new
/// address with.
fn open_one(ip: IpAddr, port: u16) -> std::io::Result<std::net::TcpListener> {
    pai_core::bind::open_listeners(&[ip], port).map(|mut one| one.remove(0))
}

/// One socket being served and how to end it: its own stop flag, sent at a
/// close (the address is gone) and at the service's stop (every socket), the
/// flag that marks a close (set before the close's stop signal, so the serve's
/// end is never noted on the set's channel), and the join of the task that
/// serves it (BL4c).
struct Serving {
    addr: SocketAddr,
    stop: tokio::sync::watch::Sender<bool>,
    closed: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

/// The task that serves `gateway` on one socket until this socket's `stop`
/// resolves; the grace at the stop is the listener's (ARCHITECTURE.md "At a
/// stop"). Every end of the serve, a panic included, is noted on the set's
/// `ended` channel (BL4c) except one the close flag rules out: a socket closed
/// by a follow has its flag set before the stop signal, so its end is never
/// noted. `places` is the connections cap of the whole set (BL4d).
fn to_serving(
    gateway: &Arc<Gateway>,
    limits: Limits,
    places: &Arc<Semaphore>,
    log: &Arc<dyn LogSink>,
    listener: std::net::TcpListener,
    addr: SocketAddr,
    ended: tokio::sync::mpsc::UnboundedSender<()>,
) -> std::io::Result<Serving> {
    let listener = tokio::net::TcpListener::from_std(listener)?;
    let (stop, mut ending) = tokio::sync::watch::channel(false);
    let closed = Arc::new(AtomicBool::new(false));
    let gateway = gateway.clone();
    let places = places.clone();
    let log = log.clone();
    let note = EndNote {
        closed: closed.clone(),
        ended,
    };
    let task = tokio::spawn(async move {
        let _note = note;
        let stop = async move {
            let _ = ending.wait_for(|ending| *ending).await;
        };
        let _ = listener::serve_sharing(listener, gateway, limits, places, log, stop).await;
    });
    Ok(Serving {
        addr,
        stop,
        closed,
        task,
    })
}

/// The note of a serve task's end, sent when it is dropped: at a return and at
/// a panic alike.
struct EndNote {
    closed: Arc<AtomicBool>,
    ended: tokio::sync::mpsc::UnboundedSender<()>,
}

impl Drop for EndNote {
    fn drop(&mut self) {
        if !self.closed.load(Ordering::SeqCst) {
            let _ = self.ended.send(());
        }
    }
}

/// As [`serve_set`], reading the engines' counters for the watchers each
/// `speeds_every` (LT1b): the tests' way to a short period.
pub async fn serve_set_paced(
    path: PathBuf,
    source: Arc<dyn Source>,
    log: Arc<dyn LogSink>,
    cadence: Cadence,
    net: Net,
    speeds_every: Duration,
    stop: impl Future<Output = ()> + Send + 'static,
) -> Result<(), (i32, String)> {
    serve_reading(path, source, log, cadence, net, speeds_every, stop).await
}

/// Serves one socket per address of the file's bind choice (BL4), and runs the
/// driver, until `stop` resolves. A choice that names an interface is followed
/// on each re-read: it gains the sockets of the addresses it resolves to now
/// and closes the ones it no longer does; a bind that fails on a new address
/// is retried at each tick and told once until it opens. One line when the set goes empty and
/// one when it comes back. A file with no `Bind` is the one socket it always
/// was. The driver or a socket that ends before a stop fails the service with
/// its line (GW3b). At the stop every socket gives its open requests the grace.
pub async fn serve_set(
    path: PathBuf,
    source: Arc<dyn Source>,
    log: Arc<dyn LogSink>,
    cadence: Cadence,
    net: Net,
    stop: impl Future<Output = ()> + Send + 'static,
) -> Result<(), (i32, String)> {
    serve_reading(path, source, log, cadence, net, speed::EVERY, stop).await
}

async fn serve_reading(
    path: PathBuf,
    source: Arc<dyn Source>,
    log: Arc<dyn LogSink>,
    cadence: Cadence,
    mut net: Net,
    speeds_every: Duration,
    stop: impl Future<Output = ()> + Send + 'static,
) -> Result<(), (i32, String)> {
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => {
            let text = pai_core::strings::t("gateway-config-unreadable");
            log.line(&log::config_error(&text));
            return Err((1, text));
        }
    };
    let interfaces = (net.interfaces)();
    let config = gateway_cfg::parse_over(&text, &interfaces)
        .map_err(|error| config_failure(&error, log.as_ref()))?;
    let set = gateway_cfg::listen_set_over(&text, &interfaces)
        .map_err(|error| config_failure(&error, log.as_ref()))?;
    let mut limits = limits_from(&config);
    // The grace at a stop is the cadence's, not the file's.
    limits.stop_grace = cadence.stop_grace;
    let gateway = Arc::new(Gateway::new(log.clone()).with_limits(limits));
    let places = Arc::new(Semaphore::new(limits.connections));
    // The note of a socket's end (BL4c): every serve task notes its end here
    // when it ends. The sender is kept for the whole service, so the channel
    // never closes while it runs: a `recv` that resolves is always an end of
    // its own, and an empty channel pends.
    let (ended_tx, mut ended_rx) = tokio::sync::mpsc::unbounded_channel();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let mut driver = tokio::spawn(drive(gateway.clone(), source, cadence, wait_for(stop_rx)));
    // The engines' speeds, for the watchers: ends with this run, its reads too.
    let mut speeds = tokio::task::JoinSet::new();
    speeds.spawn(speed::watch_engines(gateway.shared.clone(), speeds_every));
    // The admin socket of the web UI's synopsis: a socket that cannot be
    // opened is a line, and the listeners go on.
    #[cfg(unix)]
    let admits = net.bff_uid.clone();
    #[cfg(windows)]
    let admits = &crate::admin::pipe_sddl();
    let _admin = match net.admin_path.clone() {
        Some(path) => match crate::admin::serve(path, gateway.shared.clone(), admits).await {
            Ok(task) => Some(crate::admin::AbortOnDrop(task)),
            Err(_) => {
                log.line(&log::config_error(&pai_core::strings::t(
                    "gateway-admin-socket",
                )));
                None
            }
        },
        None => None,
    };
    // The refusal of an address the gateway could not open: the exit code and
    // its text, the same text logged.
    let bind_failure = |addr: SocketAddr| -> (i32, String) {
        let text = pai_core::strings::fill("gateway-listen-bind", &[&addr]);
        log.line(&log::config_error(&text));
        (1, text)
    };
    // The first sockets: every address of the choice, each by the service's
    // own opener (with the design's one fallback), or the file's `Listen`
    // address when it names no choice.
    let mut served: Vec<Serving> = Vec::new();
    match &config.bind {
        Some(bind) => {
            let port = config.listen.port();
            let listeners = pai_core::bind::open_choice_with(bind, &interfaces, port, open_one)
                .map_err(|_| bind_failure(config.listen))?;
            for listener in listeners {
                let addr = match listener.local_addr() {
                    Ok(local) => SocketAddr::new(local.ip(), port),
                    Err(_) => return Err(bind_failure(config.listen)),
                };
                served.push(
                    to_serving(
                        &gateway,
                        limits,
                        &places,
                        &log,
                        listener,
                        addr,
                        ended_tx.clone(),
                    )
                    .map_err(|_| bind_failure(addr))?,
                );
            }
        }
        None => {
            for addr in &set {
                let listener = open_one(addr.ip(), addr.port()).map_err(|_| bind_failure(*addr))?;
                served.push(
                    to_serving(
                        &gateway,
                        limits,
                        &places,
                        &log,
                        listener,
                        *addr,
                        ended_tx.clone(),
                    )
                    .map_err(|_| bind_failure(*addr))?,
                );
            }
        }
    }
    // The set's state, for the one line of each transition (BL4).
    let mut empty = served.is_empty();
    if empty {
        log.line(&log::bind(&pai_core::strings::t("bind-set-empty")));
    }
    let mut ticks = Some(net.ticks);
    // The tasks of the sockets a follow closed, still giving their requests the
    // grace: a stop waits for them too (BL4d).
    let mut closing: Vec<tokio::task::JoinHandle<()>> = Vec::new();
    let mut retries = pai_core::bind::Retries::default();
    // The end of the driver or of a socket before a stop is a failure (GW3b,
    // as `serve_at` did before BL4): the loop breaks with it, and the service
    // exits non-zero with its line. The stop is the one end that is not: it
    // is read here, before the driver and the sockets can see it.
    tokio::pin!(stop);
    let ended = loop {
        tokio::select! {
            () = &mut stop => break None,
            got = async {
                // A tick asks for a re-read. A closed channel (the sender
                // gone) ends the re-reads: the receiver is not put back, so
                // the next round pends and the loop waits for the stop alone.
                match ticks.take() {
                    Some(mut rx) => {
                        let got = rx.recv().await;
                        if got.is_some() {
                            ticks = Some(rx);
                        }
                        got.is_some()
                    }
                    None => std::future::pending::<bool>().await,
                }
            } => {
                if !got {
                    continue;
                }
                let Some(bind) = config.bind.as_ref() else {
                    // No choice: the file's one address never changes.
                    continue;
                };
                if !pai_core::bind::names_interface(bind) {
                    // `all` and a `localhost`-only choice never change.
                    continue;
                }
                let bound: Vec<IpAddr> = served.iter().map(|s| s.addr.ip()).collect();
                let fresh = pai_core::bind::resolve(bind, &((net.interfaces)()));
                let pai_core::bind::Follow {
                    open: to_open,
                    close: to_close,
                } = pai_core::bind::follow(&bound, &fresh);
                for addr in &to_close {
                    if let Some(at) = served.iter().position(|s| s.addr.ip() == *addr) {
                        let closed = served.remove(at);
                        // The flag is set before the stop signal, so the serve's
                        // end is never noted as one (BL4c); the task is not
                        // aborted, its connections drain under the grace.
                        closed.closed.store(true, Ordering::SeqCst);
                        let _ = closed.stop.send(true);
                        closing.retain(|task| !task.is_finished());
                        closing.push(closed.task);
                    }
                }
                retries.keep(&fresh);
                let port = config.listen.port();
                for addr in &to_open {
                    let at = SocketAddr::new(*addr, port);
                    match open_one(*addr, port).and_then(|listener| {
                        to_serving(
                            &gateway,
                            limits,
                            &places,
                            &log,
                            listener,
                            at,
                            ended_tx.clone(),
                        )
                    }) {
                        Ok(serving) => {
                            retries.opened(*addr);
                            served.push(serving);
                        }
                        // A bind that fails on a new address is retried at
                        // the next tick, and is a line the first time.
                        Err(_) => {
                            if retries.failed(*addr) {
                                log.line(&log::bind(&pai_core::strings::fill(
                                    "gateway-listen-bind",
                                    &[&at],
                                )));
                            }
                        }
                    }
                }
                let now = served.is_empty();
                if now != empty {
                    log.line(&log::bind(&pai_core::strings::t(if now {
                        "bind-set-empty"
                    } else {
                        "bind-set-back"
                    })));
                    empty = now;
                }
            }
            // The driver ended before a stop: its pulls and probes are gone.
            _ = &mut driver => break Some(Ended::Driver),
            // A socket's serve task ended on its own (a follow's close cut
            // its note, a stop comes after the loop): the set lost a socket.
            _ = ended_rx.recv() => break Some(Ended::Server),
        }
    };
    let Some(ended) = ended else {
        // A stop: the driver ends with the sockets, each of which gives its
        // open requests the grace and cuts the rest.
        let _ = stop_tx.send(true);
        for serving in &mut served {
            let _ = serving.stop.send(true);
        }
        for task in closing
            .into_iter()
            .chain(served.into_iter().map(|s| s.task))
        {
            let _ = task.await;
        }
        driver.abort();
        return Ok(());
    };
    // The end before a stop: the text is logged as the exit line, the sockets
    // and the driver are cut, and nothing is joined (GW3b).
    let text = match ended {
        Ended::Server => pai_core::strings::t("gateway-server-stopped"),
        Ended::Driver => pai_core::strings::t("gateway-driver-stopped"),
    };
    let _ = stop_tx.send(true);
    driver.abort();
    for serving in &mut served {
        let _ = serving.stop.send(true);
    }
    log.line(&log::exit(&text));
    Err((1, text))
}

/// The task that ended before a stop was asked (GW3b).
enum Ended {
    Server,
    Driver,
}

/// Resolves once `stop` is sent (or its sender is gone).
async fn wait_for(mut stop: tokio::sync::watch::Receiver<bool>) {
    let _ = stop.wait_for(|stopped| *stopped).await;
}
