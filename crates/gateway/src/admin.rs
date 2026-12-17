//! The admin socket (ARCHITECTURE.md, "The routing synopsis for the web UI"): one
//! request frame `{"read":"routes"}`, one answer frame, over the manager pipe's
//! framing. Only the bff's uid is served (`SO_PEERCRED`, never root), at most
//! four connections at once.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};

use crate::Shared;

/// Where the running service listens: the unit's `RuntimeDirectory`.
pub(crate) const SOCKET_PATH: &str = "/run/private-ai-gateway/admin.sock";

/// The lookup of the bff's uid, asked at each accepted connection.
pub(crate) type BffUid = Arc<dyn Fn() -> Option<u32> + Send + Sync>;

/// The account whose uid is served.
const BFF_ACCOUNT: &str = "private-ai-bff";

/// The longest request frame, and how long it may take to arrive.
const MAX_REQUEST: usize = 1024;
const READ_BOUND: Duration = Duration::from_secs(2);

/// The pause after an accept that failed.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

/// Ends the accept task when dropped, whatever way the service's run ends.
pub(crate) struct AbortOnDrop(pub(crate) tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The connections served at once.
const MAX_CONNECTIONS: usize = 4;

/// The uid of the bff's account, `None` when there is none (nobody is served).
pub(crate) fn bff_uid() -> Option<u32> {
    nix::unistd::User::from_name(BFF_ACCOUNT)
        .ok()
        .flatten()
        .map(|user| user.uid.as_raw())
}

/// Whether a peer with `peer_uid` is served: it is the bff's uid and not root;
/// an unknown bff refuses everyone.
pub(crate) fn admits(peer_uid: u32, bff_uid: Option<u32>) -> bool {
    peer_uid != 0 && bff_uid == Some(peer_uid)
}

/// Binds `path` (replacing a stale file, mode 0666) and serves it on a task;
/// the socket exists when this returns.
pub(crate) async fn serve(
    path: PathBuf,
    shared: Arc<Shared>,
    lookup: BffUid,
) -> std::io::Result<tokio::task::JoinHandle<()>> {
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666))?;
    let places = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    Ok(tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                // An accept that fails (descriptors used up) must not spin.
                tokio::time::sleep(ACCEPT_RETRY).await;
                continue;
            };
            // Root and a failed credential read are refused before any account lookup.
            let admitted = stream
                .peer_cred()
                .is_ok_and(|cred| cred.uid() != 0 && admits(cred.uid(), lookup()));
            let Ok(place) = places.clone().try_acquire_owned() else {
                continue;
            };
            if !admitted {
                continue;
            }
            let shared = shared.clone();
            tokio::spawn(async move {
                let _ = tokio::time::timeout(READ_BOUND, answer(stream, &shared)).await;
                drop(place);
            });
        }
    }))
}

/// Reads the one request and writes the one answer frame.
async fn answer(mut stream: UnixStream, shared: &Shared) -> std::io::Result<()> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).await?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_REQUEST {
        return Ok(());
    }
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body).await?;
    let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let mut reply = if request == json!({"read": "routes"}) {
        match shared.synopsis() {
            Ok(value) => value,
            Err(word) => json!({"error": word}),
        }
    } else {
        json!({"error": "unknown-read"})
    };
    reply["done"] = json!(true);
    let mut frame = Vec::new();
    pai_core::client::pipe::write_frame(&mut frame, reply.to_string().as_bytes())?;
    stream.write_all(&frame).await?;
    stream.shutdown().await
}
