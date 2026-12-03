//! pai-gateway: the OpenAI-compatible gateway of the Private AI Framework
//! (ARCHITECTURE.md, "The gateway (R11"). It reads `gateway.ini`, pulls the
//! manager's configuration, serves the routes until a stop, and writes its lines to
//! stderr, one JSON object each.

use std::io::Write;
use std::sync::Arc;

use pai_core::client::ClientError;
use pai_gateway::manager::{Client, ManagerSource};
use pai_gateway::run::{serve_at, Cadence};
use pai_gateway::{LogSink, Source};

/// The process's log: each line on stderr, written in one write.
struct Stderr;

impl LogSink for Stderr {
    fn line(&self, line: &str) {
        let mut out = std::io::stderr().lock();
        let _ = out.write_all(format!("{line}\n").as_bytes());
    }
}

fn main() {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => {
            Stderr.line("{\"event\":\"runtime\"}");
            std::process::exit(1);
        }
    };
    let code = runtime.block_on(run());
    // A pull the manager has not answered may hold a blocking thread: the process
    // does not wait for it.
    runtime.shutdown_background();
    std::process::exit(code);
}

async fn run() -> i32 {
    let log: Arc<dyn LogSink> = Arc::new(Stderr);
    let path = pai_core::paths::system_config_dir().join("gateway.ini");
    let source: Arc<dyn Source> = Arc::new(ManagerSource::with_connector(connect));
    match serve_at(path, source, log, Cadence::DESIGN, shutdown()).await {
        Ok(()) => 0,
        Err((code, _)) => code,
    }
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
