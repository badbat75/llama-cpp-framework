//! The admin socket's Windows half (ARCHITECTURE.md, "The gateway on Windows (GW8)", 9):
//! a named pipe whose descriptor is the gate, in the place of the peer's uid.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pai_core::client::pipe::CLIENT_ACCESS;
use pai_core::client::timed_pipe::Descriptor;
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

use super::{Connections, ACCEPT_RETRY};
use crate::Shared;

#[cfg(test)]
#[path = "admin_windows_tests.rs"]
mod tests;

/// The pipe's descriptor: the gateway's account its owner, which the bff checks, and
/// alone with full access; the bff's account given the client's rights; nobody else.
pub(crate) fn pipe_sddl() -> String {
    let gateway = pai_core::gateway_cfg::SERVICE_SID;
    let bff = pai_core::bff_cfg::SERVICE_SID;
    format!("O:{gateway}D:P(D;;GA;;;NU)(A;;GA;;;{gateway})(A;;{CLIENT_ACCESS:#x};;;{bff})")
}

/// Serves the pipe `name` under `sddl` on a task; the pipe exists when this returns. It
/// fails when another process serves the name already.
pub(crate) async fn serve(
    name: PathBuf,
    shared: Arc<Shared>,
    sddl: &str,
) -> std::io::Result<tokio::task::JoinHandle<()>> {
    let descriptor = Descriptor::from_sddl(sddl)?;
    let mut next = instance(&name, &descriptor, true)?;
    Ok(tokio::spawn(async move {
        let mut connections = Connections::new(shared);
        loop {
            let connected = next.connect().await;
            // The next client's instance first, so that the name is always there.
            let fresh = loop {
                match instance(&name, &descriptor, false) {
                    Ok(fresh) => break fresh,
                    Err(_) => tokio::time::sleep(ACCEPT_RETRY).await,
                }
            };
            let stream = std::mem::replace(&mut next, fresh);
            match connected {
                Ok(()) => connections.take(stream, true),
                Err(_) => tokio::time::sleep(ACCEPT_RETRY).await,
            }
        }
    }))
}

/// A new instance of the pipe, this machine's clients only.
fn instance(name: &Path, descriptor: &Descriptor, first: bool) -> std::io::Result<NamedPipeServer> {
    let mut attributes = descriptor.attributes();
    // SAFETY: attributes alive for the call, over a descriptor that outlives it.
    unsafe {
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(name, (&raw mut attributes).cast())
    }
}
