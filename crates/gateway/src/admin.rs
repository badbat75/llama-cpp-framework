//! The admin socket (ARCHITECTURE.md, "The routing synopsis for the web UI"): one
//! request frame `{"read":"routes"}`, one answer frame, over the manager pipe's
//! framing. Only the bff's uid is served (`SO_PEERCRED`, never root; on Windows a
//! named pipe's descriptor admits it, `admin_windows.rs`), at most
//! four connections at once. `{"read":"traffic"}` is answered by a stream of
//! frames instead ("The live traffic of each path"), which has places of its own.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::Shared;

#[cfg(unix)]
pub(crate) use unix::*;
#[cfg(windows)]
#[path = "admin_windows.rs"]
mod windows;
#[cfg(windows)]
pub(crate) use windows::{pipe_sddl, serve};

/// Where the running service listens: the unit's `RuntimeDirectory`, or the pipe.
pub(crate) const SOCKET_PATH: &str = pai_core::gateway_cfg::ADMIN_SOCKET;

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

/// The traffic streams at once.
const MAX_WATCHERS: usize = 8;

/// The least time between two traffic frames, the quiet after which a heartbeat
/// goes, and the longest one write of a stream may take.
const FRAME_GAP: Duration = Duration::from_millis(250);
const HEARTBEAT: Duration = Duration::from_secs(15);
const WRITE_BOUND: Duration = Duration::from_secs(10);

#[cfg(unix)]
mod unix {
    use super::{Connections, ACCEPT_RETRY};
    use crate::Shared;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::Arc;
    use tokio::net::UnixListener;

    /// The lookup of the bff's uid, asked at each accepted connection.
    pub(crate) type BffUid = Arc<dyn Fn() -> Option<u32> + Send + Sync>;

    /// The account whose uid is served.
    const BFF_ACCOUNT: &str = "private-ai-bff";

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
        Ok(tokio::spawn(async move {
            let mut connections = Connections::new(shared);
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
                connections.take(stream, admitted);
            }
        }))
    }
}

/// The connections being served: they belong to the accept task and end with it.
struct Connections {
    shared: Arc<Shared>,
    places: Arc<Semaphore>,
    watchers: Arc<Semaphore>,
    tasks: JoinSet<()>,
}

impl Connections {
    fn new(shared: Arc<Shared>) -> Connections {
        Connections {
            shared,
            places: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
            watchers: Arc::new(Semaphore::new(MAX_WATCHERS)),
            tasks: JoinSet::new(),
        }
    }

    /// Serves `stream` when its peer is `admitted` and there is a place; else
    /// drops it, which closes it.
    fn take<S>(&mut self, stream: S, admitted: bool)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        while self.tasks.try_join_next().is_some() {}
        let Ok(place) = self.places.clone().try_acquire_owned() else {
            return;
        };
        if admitted {
            let (shared, watchers) = (self.shared.clone(), self.watchers.clone());
            self.tasks.spawn(serve_one(stream, shared, place, watchers));
        }
    }
}

/// Reads the one request of a connection and answers it. A traffic stream gives
/// its connection's place back and takes a watcher's.
async fn serve_one<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    shared: Arc<Shared>,
    place: OwnedSemaphorePermit,
    watchers: Arc<Semaphore>,
) {
    let deadline = Instant::now() + READ_BOUND;
    let Ok(Ok(Some(request))) = tokio::time::timeout_at(deadline, read(&mut stream)).await else {
        return;
    };
    let reply = if request == json!({"read": "routes"}) {
        match shared.synopsis() {
            Ok(value) => value,
            Err(word) => json!({"error": word}),
        }
    } else if request == json!({"read": "traffic"}) {
        match watchers.try_acquire_owned() {
            Ok(_watcher) => {
                drop(place);
                watch(stream, &shared).await;
                return;
            }
            Err(_) => json!({"error": "traffic-full"}),
        }
    } else {
        json!({"error": "unknown-read"})
    };
    let _ = tokio::time::timeout_at(deadline, answer(stream, reply)).await;
    drop(place);
}

/// The request's frame; `None` when it is longer than the bound.
async fn read(stream: &mut (impl AsyncRead + Unpin)) -> std::io::Result<Option<Value>> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).await?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_REQUEST {
        return Ok(None);
    }
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body).await?;
    Ok(Some(serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

/// Writes the one answer frame.
async fn answer(
    mut stream: impl AsyncRead + AsyncWrite + Unpin,
    mut reply: Value,
) -> std::io::Result<()> {
    reply["done"] = json!(true);
    stream.write_all(&framed(&reply)?).await?;
    stream.shutdown().await?;
    // A pipe closed first would take with it what the peer has not read yet.
    #[cfg(windows)]
    let _ = stream.read(&mut [0u8]).await;
    Ok(())
}

fn framed(value: &Value) -> std::io::Result<Vec<u8>> {
    let mut frame = Vec::new();
    pai_core::client::pipe::write_frame(&mut frame, value.to_string().as_bytes())?;
    Ok(frame)
}

/// The traffic stream: a whole snapshot at once, then one at each change, never
/// sooner than the gap after the last, and a heartbeat when quiet. It ends when
/// the peer closes or a write fails or takes too long.
async fn watch(stream: impl AsyncRead + AsyncWrite, shared: &Shared) {
    let (mut from, mut to) = tokio::io::split(stream);
    let mut changes = shared.traffic.subscribe();
    let mut next = shared.traffic.frame();
    let mut byte = [0u8];
    loop {
        let Ok(frame) = framed(&next) else { return };
        let written = tokio::time::timeout(WRITE_BOUND, to.write_all(&frame)).await;
        if !matches!(written, Ok(Ok(()))) {
            return;
        }
        let sent = Instant::now();
        let changed = async {
            let changed = tokio::time::timeout(HEARTBEAT, changes.changed())
                .await
                .is_ok();
            if changed {
                tokio::time::sleep_until(sent + FRAME_GAP).await;
            }
            changed
        };
        let changed = tokio::select! {
            // The peer sends nothing more: a read that ends is its close.
            _ = from.read(&mut byte) => return,
            changed = changed => changed,
        };
        next = if changed {
            // Seen before the snapshot, so that no later change is missed.
            changes.borrow_and_update();
            shared.traffic.frame()
        } else {
            json!({"heartbeat": true})
        };
    }
}
