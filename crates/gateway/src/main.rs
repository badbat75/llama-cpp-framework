//! pai-gateway: the OpenAI-compatible gateway of the Private AI Framework
//! (ARCHITECTURE.md, "The gateway (R11"). It reads `gateway.ini`, pulls the
//! manager's configuration, serves the routes until a stop, and writes its lines to
//! stderr, one JSON object each; as a Windows service, to its log file.

use std::future::Future;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use pai_core::client::ClientError;
use pai_gateway::manager::{Client, ManagerSource};
use pai_gateway::run::{serve_at, Cadence};
use pai_gateway::{LogSink, Source};

#[cfg(windows)]
mod windows_main;

/// The process's log: each line on stderr, written in one write.
struct Stderr;

impl LogSink for Stderr {
    fn line(&self, line: &str) {
        let mut out = std::io::stderr().lock();
        let _ = out.write_all(format!("{line}\n").as_bytes());
    }
}

fn main() {
    // What the MSI's service runs; without it the gateway runs in the console.
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("service") {
        std::process::exit(windows_main::run());
    }
    std::process::exit(serve(Arc::new(Stderr), shutdown()));
}

/// Serves until `stop` resolves, its lines to `log`; the exit code.
fn serve(log: Arc<dyn LogSink>, stop: impl Future<Output = ()> + Send + 'static) -> i32 {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => {
            log.line("{\"event\":\"runtime\"}");
            return 1;
        }
    };
    let source: Arc<dyn Source> = Arc::new(ManagerSource::with_connector(connect));
    let served = runtime.block_on(serve_at(config_path(), source, log, Cadence::DESIGN, stop));
    // A pull the manager has not answered may hold a blocking thread: the process
    // does not wait for it.
    runtime.shutdown_background();
    served.map_or_else(|(code, _)| code, |()| 0)
}

fn config_path() -> PathBuf {
    pai_core::paths::system_config_dir().join("gateway.ini")
}

/// The manager's connection of this machine, as the other programs make it.
fn connect() -> Result<Client, ClientError> {
    #[cfg(target_os = "linux")]
    {
        pai_core::client::dbus::DbusClient::connect_system().map(|c| Box::new(c) as Client)
    }
    #[cfg(windows)]
    {
        pai_core::client::pipe::connect().map(|c| Box::new(c) as Client)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        Err(ClientError::Unavailable)
    }
}

/// Resolves on an interrupt, or on a terminate signal where there is one.
async fn shutdown() {
    let interrupt = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let terminate = async {
            match signal(SignalKind::terminate()) {
                Ok(mut terminate) => {
                    terminate.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        };
        tokio::select! {
            _ = interrupt => {}
            _ = terminate => {}
        }
    }
    #[cfg(not(unix))]
    interrupt.await;
}
