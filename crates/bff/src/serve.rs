//! Serving the router until a stop: SIGTERM or Ctrl-C in the foreground,
//! the service manager's stop control under Windows' SCM (`windows`).

use std::future::Future;
use std::net::{IpAddr, SocketAddr};

/// Why serving ended other than by a stop.
#[derive(Debug)]
pub enum ServeError {
    /// The tokio runtime could not be built.
    Runtime(std::io::Error),
    /// The address could not be bound.
    Bind(std::io::Error),
    /// Serving failed.
    Serve(std::io::Error),
    /// The OS gave no bytes for the revision secret, so there is no router
    /// to serve: the service does not start on a secret it cannot keep
    /// secret.
    Key(std::io::Error),
}

/// Serve [`crate::try_service_at`] on `addr` until `stop` resolves, then let the
/// open requests finish and return. Each request carries the client's
/// address (`ConnectInfo`), which the sign-in lockout reads.
pub fn serve(
    addr: SocketAddr,
    stop: impl Future<Output = ()> + Send + 'static,
) -> Result<(), ServeError> {
    // The IO driver also drives tokio's signals; the timer, the deadline on
    // the manager.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(ServeError::Runtime)?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .map_err(ServeError::Bind)?;
        let (app, account) = crate::try_service_at(addr).map_err(ServeError::Key)?;
        crate::hf_account::spawn_refresh(account);
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(stop)
        .await
        .map_err(ServeError::Serve)
    })
}

/// The interface reader and the re-read ticks of [`serve_set`] (BL4): `interfaces`
/// answers the machine's list now, each message on `ticks` asks for a re-read.
pub struct Net {
    pub interfaces: Box<dyn FnMut() -> Vec<pai_core::bind::Interface> + Send>,
    pub ticks: tokio::sync::mpsc::UnboundedReceiver<()>,
}

/// The machine's interfaces and a re-read tick each 10 s (BL4), the design's
/// bound for picking an interface's address up after the start: what the
/// running service's [`Net`] is.
pub fn machine_net() -> Net {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    // A thread of its own, not a task: the Windows service main builds the
    // `Net` before any runtime exists. The thread ends when the receiver is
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
    }
}

/// One listening socket on `ip:port` (BL4): the opener a bind choice is
/// opened with, one address at a time, and the opener a re-read opens a new
/// address with.
fn open_one(ip: IpAddr, port: u16) -> std::io::Result<std::net::TcpListener> {
    pai_core::bind::open_listeners(&[ip], port).map(|mut one| one.remove(0))
}

/// One socket being served and how to end it: its own stop flag, sent at a
/// close (the address is gone) and at the service's stop (every socket).
struct Serving {
    addr: IpAddr,
    stop: tokio::sync::watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

/// Serve [`crate::try_service_at_set`] on every address of a bind choice
/// (BL4), one socket per resolved address, and follow the interfaces on each
/// re-read: a choice that names an interface gains the sockets of the
/// addresses it resolves to now and closes the ones it no longer does; a bind
/// that fails on a new address is retried at each tick and told once until it
/// opens. One line on
/// stderr when the set goes empty and one when it comes back. Each request
/// carries the client's address (`ConnectInfo`), as [`serve`] gives them.
pub fn serve_set(
    bind: &pai_core::bind::Bind,
    port: u16,
    mut net: Net,
    stop: impl Future<Output = ()> + Send + 'static,
) -> Result<(), ServeError> {
    // The IO driver also drives tokio's signals; the timer, the deadline on
    // the manager.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(ServeError::Runtime)?;
    runtime.block_on(async {
        let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
        tokio::spawn(async move {
            stop.await;
            let _ = stop_tx.send(true);
        });
        let interfaces = (net.interfaces)();
        let listeners = pai_core::bind::open_choice_with(bind, &interfaces, port, open_one)
            .map_err(ServeError::Bind)?;
        let addrs: Vec<IpAddr> = listeners
            .iter()
            .map(|listener| listener.local_addr().map(|addr| addr.ip()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(ServeError::Bind)?;
        let set: Vec<SocketAddr> = addrs.iter().map(|ip| SocketAddr::new(*ip, port)).collect();
        let (app, account) = crate::try_service_at_set(set).map_err(ServeError::Key)?;
        crate::hf_account::spawn_refresh(account);
        // One socket served: the listener handed to axum, and the flag that
        // ends this socket at a close. The task ends when axum's serve does.
        let to_serving = |listener: std::net::TcpListener, addr: IpAddr| -> std::io::Result<Serving> {
            let listener = tokio::net::TcpListener::from_std(listener)?;
            let (stop, mut ended) = tokio::sync::watch::channel(false);
            // The clone is taken here, not inside the `move` block, so this
            // closure only reads `app` and stays `Fn` (called per socket).
            let app = app.clone();
            let task = tokio::spawn(async move {
                let _ = axum::serve(
                    listener,
                    app.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .with_graceful_shutdown(async move {
                    let _ = ended.wait_for(|ending| *ending).await;
                })
                .await;
            });
            Ok(Serving { addr, stop, task })
        };
        let mut served: Vec<Serving> = Vec::new();
        for (listener, addr) in listeners.into_iter().zip(addrs) {
            served.push(to_serving(listener, addr).map_err(ServeError::Bind)?);
        }
        // The set's state, for the one line of each transition (BL4).
        let mut empty = served.is_empty();
        if empty {
            eprintln!("{}", pai_core::strings::t("bind-set-empty"));
        }
        let mut ticks = Some(net.ticks);
        let mut retries = pai_core::bind::Retries::default();
        loop {
            tokio::select! {
                () = async {
                    let _ = stop_rx.clone().wait_for(|stopped| *stopped).await;
                } => break,
                got = async {
                    // A tick asks for a re-read. A closed channel (the sender
                    // gone) ends the re-reads: the receiver is not put back, so
                    // the next round pends and the loop waits for the stop
                    // alone. Taking the receiver out ends the borrow of
                    // `ticks` across the await.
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
                    if !pai_core::bind::names_interface(bind) {
                        // `all` and a `localhost`-only choice never change.
                        continue;
                    }
                    let bound: Vec<IpAddr> = served.iter().map(|s| s.addr).collect();
                    let fresh = pai_core::bind::resolve(bind, &(net.interfaces)());
                    let pai_core::bind::Follow {
                        open: to_open,
                        close: to_close,
                    } = pai_core::bind::follow(&bound, &fresh);
                    for addr in &to_close {
                        if let Some(at) = served.iter().position(|s| &s.addr == addr) {
                            let _ = served.remove(at).stop.send(true);
                        }
                    }
                    retries.keep(&fresh);
                    for addr in &to_open {
                        match open_one(*addr, port).and_then(|listener| to_serving(listener, *addr)) {
                            Ok(serving) => {
                                retries.opened(*addr);
                                served.push(serving);
                            }
                            // A bind that fails on a new address is retried at
                            // the next tick, and is a line the first time.
                            Err(e) if retries.failed(*addr) => eprintln!(
                                "{}",
                                pai_core::strings::fill(
                                    "bff-bind-failed",
                                    &[&SocketAddr::new(*addr, port), &e]
                                )
                            ),
                            Err(_) => {}
                        }
                    }
                    let now = served.is_empty();
                    if now != empty {
                        eprintln!(
                            "{}",
                            pai_core::strings::t(if now {
                                "bind-set-empty"
                            } else {
                                "bind-set-back"
                            })
                        );
                        empty = now;
                    }
                }
            }
        }
        // A stop: end every socket and let the open requests finish. The
        // global stop is already up (the loop broke on it); each socket's own
        // flag ends it, and its task is awaited so the grace is spent.
        for serving in &mut served {
            let _ = serving.stop.send(true);
        }
        for serving in served {
            let _ = serving.task.await;
        }
        Ok(())
    })
}

/// Resolves on Ctrl-C, and on Unix on SIGTERM too (how systemd stops a
/// unit). A signal that cannot be watched is left unwatched.
pub async fn stop_signal() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let term = async {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {}
        () = term => {}
    }
}

/// `pai-bff service` under the Windows service dispatcher.
#[cfg(windows)]
pub mod windows {
    use super::{machine_net, serve, serve_set, ServeError};
    use std::ffi::OsString;
    use std::sync::Mutex;
    use std::time::Duration;
    use windows_service::service::{
        ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
        ServiceType,
    };
    use windows_service::service_control_handler::{
        self, ServiceControlHandlerResult, ServiceStatusHandle,
    };
    use windows_service::{define_windows_service, service_dispatcher};

    /// The service's name, as the MSI installs it.
    const SERVICE: &str = "private-ai-bff";

    /// The dispatcher's error when the process was not started by the SCM.
    const NOT_A_SERVICE: i32 = 1063;

    /// Why `pai-bff service` did not run as a service.
    #[derive(Debug)]
    pub enum ServiceError {
        /// Not started by the SCM (a console).
        NotAService,
        /// The dispatcher failed.
        Dispatcher(std::io::Error),
    }

    /// The listen setting the service main serves on.
    static ADDR: Mutex<Option<pai_core::bff_cfg::Setting>> = Mutex::new(None);

    define_windows_service!(ffi_service_main, service_main);

    /// Hand the process to the SCM's dispatcher, the service serving on
    /// `setting` until its stop control; returns when the service stopped.
    pub fn run(setting: pai_core::bff_cfg::Setting) -> Result<(), ServiceError> {
        *lock(&ADDR) = Some(setting);
        service_dispatcher::start(SERVICE, ffi_service_main).map_err(|e| match e {
            windows_service::Error::Winapi(io) if io.raw_os_error() == Some(NOT_A_SERVICE) => {
                ServiceError::NotAService
            }
            windows_service::Error::Winapi(io) => ServiceError::Dispatcher(io),
            other => ServiceError::Dispatcher(std::io::Error::other(other)),
        })
    }

    fn service_main(_arguments: Vec<OsString>) {
        let Some(setting) = lock(&ADDR).take() else {
            return;
        };
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let mut tx = Some(tx);
        let registered = service_control_handler::register(SERVICE, move |control| match control {
            ServiceControl::Stop => {
                if let Some(tx) = tx.take() {
                    let _ = tx.send(());
                }
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        });
        let Ok(status) = registered else {
            return;
        };
        set(&status, ServiceState::Running, ServiceExitCode::NO_ERROR);
        let stop = async {
            let _ = rx.await;
        };
        let exit = match setting {
            pai_core::bff_cfg::Setting::Listen(addr) => serve(addr, stop),
            pai_core::bff_cfg::Setting::Bind { bind, port } => {
                serve_set(&bind, port, machine_net(), stop)
            }
        };
        let exit = match exit {
            Ok(()) => ServiceExitCode::NO_ERROR,
            Err(
                ServeError::Runtime(e)
                | ServeError::Bind(e)
                | ServeError::Serve(e)
                | ServeError::Key(e),
            ) => ServiceExitCode::Win32(e.raw_os_error().unwrap_or(1) as u32),
        };
        set(&status, ServiceState::Stopped, exit);
    }

    /// Report `state` to the SCM; only a running service takes a stop.
    fn set(status: &ServiceStatusHandle, state: ServiceState, exit_code: ServiceExitCode) {
        let _ = status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: if state == ServiceState::Running {
                ServiceControlAccept::STOP
            } else {
                ServiceControlAccept::empty()
            },
            exit_code,
            checkpoint: 0,
            wait_hint: Duration::ZERO,
            process_id: None,
        });
    }

    /// A poisoned lock is taken over: what it guards is a hand-over slot.
    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }
}
