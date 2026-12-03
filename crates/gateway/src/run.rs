//! The gateway's running parts (ARCHITECTURE.md, "The gateway (R11", GW3b): the
//! cadences of the pull and the probes, the driver that runs them, the bootstrap
//! file's load and the serve until a stop. A pull runs on a blocking thread, one at
//! a time, under a bound; a pull that is late is noted, and its answer applies when
//! it lands. Nothing the driver waits for can hold up a request or a probe.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::time::MissedTickBehavior;

use pai_core::client::{ClientError, GatewayConfig};
use pai_core::gateway_cfg::{self, Config};

use crate::{listener, log, Gateway, Limits, LogSink, Source};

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

/// Runs the pulls and the probes until `stop` resolves. At most one pull is in
/// flight: a tick while one is runs nothing.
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
    loop {
        tokio::select! {
            _ = &mut stop => return,
            _ = pulls.tick() => {
                if !in_flight.swap(true, Ordering::SeqCst) {
                    tokio::spawn(pull_once(
                        gateway.clone(),
                        source.clone(),
                        cadence.pull_bound,
                        Flight(in_flight.clone()),
                    ));
                }
            }
            _ = probes.tick() => {
                let gateway = gateway.clone();
                tokio::spawn(async move { gateway.probe_round().await });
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
    gateway.apply(answer);
    if !gateway.due_rows().is_empty() {
        tokio::spawn(async move { gateway.probe_due().await });
    }
    drop(flight);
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
    gateway_cfg::parse(&text).map_err(|error| {
        // A pasted key in a name is redacted before it reaches the text or the log.
        let section = log::redact(&error.section);
        let key = log::redact(&error.key);
        let text = if error.key.is_empty() {
            pai_core::strings::fill("gateway-config-section", &[&section])
        } else {
            pai_core::strings::fill("gateway-config-key", &[&section, &key])
        };
        log.line(&log::config_error(&text));
        (1, text)
    })
}

/// Serves `/v1/models` and the rest on the `Listen` of the file at `path`, and
/// runs the driver, until `stop` resolves; then it stops accepting and gives open
/// requests the grace. A file or a bind that fails is an exit code and its text.
pub async fn serve_at(
    path: PathBuf,
    source: Arc<dyn Source>,
    log: Arc<dyn LogSink>,
    cadence: Cadence,
    stop: impl Future<Output = ()> + Send + 'static,
) -> Result<(), (i32, String)> {
    let config = load_config(&path, log.as_ref())?;
    let listener = match tokio::net::TcpListener::bind(config.listen).await {
        Ok(listener) => listener,
        Err(_) => {
            let text = pai_core::strings::fill("gateway-listen-bind", &[&config.listen]);
            log.line(&log::config_error(&text));
            return Err((1, text));
        }
    };
    let limits = Limits {
        stop_grace: cadence.stop_grace,
        ..Limits::DESIGN
    };
    let gateway = Arc::new(Gateway::new(log.clone()).with_limits(limits));
    let serving = gateway.clone();
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let mut driver = tokio::spawn(drive(
        gateway.clone(),
        source,
        cadence,
        wait_for(stop_rx.clone()),
    ));
    let mut server = tokio::spawn(listener::serve(
        listener,
        serving,
        limits,
        log.clone(),
        wait_for(stop_rx),
    ));
    // The end of the server or the driver before a stop is a failure: the service
    // exits non-zero, with its line.
    let ended = tokio::select! {
        () = stop => None,
        _ = &mut server => Some(Ended::Server),
        _ = &mut driver => Some(Ended::Driver),
    };
    let _ = stop_tx.send(true);
    match ended {
        None => {
            // The listener gives the open requests the grace and cuts the rest.
            let _ = (&mut server).await;
            driver.abort();
            Ok(())
        }
        Some(ended) => {
            // The requests the abort cuts are logged as a shutdown.
            gateway.begin_shutdown();
            server.abort();
            driver.abort();
            let text = match ended {
                Ended::Server => pai_core::strings::t("gateway-server-stopped"),
                Ended::Driver => pai_core::strings::t("gateway-driver-stopped"),
            };
            log.line(&log::exit(&text));
            Err((1, text))
        }
    }
}

/// The task that ended before a stop was asked.
enum Ended {
    Server,
    Driver,
}

/// Resolves once `stop` is sent (or its sender is gone).
async fn wait_for(mut stop: tokio::sync::watch::Receiver<bool>) {
    let _ = stop.wait_for(|stopped| *stopped).await;
}
