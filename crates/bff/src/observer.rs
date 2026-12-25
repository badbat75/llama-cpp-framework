//! The observer client the bff's log and metrics routes share (LV8a): one
//! request over one connection to the observer's Unix socket, on Windows its
//! named pipe (OW3), the manager pipe's framing, the frames read until the `done` frame and the gather's
//! caps (ARCHITECTURE.md, LV "The bff: routes, follow, download", M5 "The
//! bff"). The routes keep their own answers and failure mappings; [`converse`]
//! answers [`ObserverError`] and each route turns it into its statuses.

use pai_core::client::pipe::{read_frame, write_frame, FrameError};
use serde_json::Value;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::time::{Duration, Instant};

#[cfg(all(test, windows))]
#[path = "observer_windows_tests.rs"]
pub(crate) mod tests;

/// The most frames a gathered answer holds: 16, the 16th carrying its `done`
/// whole; a frame past them is the 502 of a frame the answer should not hold.
pub(crate) const MAX_FRAMES: usize = 16;

/// The most frame bytes a gathered answer holds in total: 8 MiB; a frame past
/// it is the 502 of a frame the answer should not hold, its `done` included.
const MAX_GATHER_BYTES: usize = 8 * 1024 * 1024;

/// The observer's refusal word for a principal that left `pai`; the bff
/// answers it as every manager refusal, 403 ending the session.
const NOT_AUTHORIZED: &str = "not-authorized";

/// The `not-ready` refusal word of a service that has no answer yet (the
/// gateway's admin socket before its first answer from the source).
const NOT_READY: &str = "not-ready";

/// The refusal words of a log that has no file, and of one that cannot be read
/// (Windows, OW6).
pub(crate) const LOG_UNKNOWN: &str = "log-unknown";
pub(crate) const LOG_UNAVAILABLE: &str = "log-unavailable";

/// Why the observer's answer could not be used.
pub(crate) enum ObserverError {
    /// The connect failed, or no `done` frame arrived within the bound.
    Unavailable,
    /// The `not-authorized` frame: the principal left `pai`.
    NotAuthorized,
    /// The `not-ready` frame: the service has nothing to answer yet.
    NotReady,
    /// The `log-unknown` frame: the log has no file (Windows).
    LogUnknown,
    /// Any other error frame, an unreadable frame, or a close before `done`.
    BadFrame,
}

/// One request over one connection, the manager pipe's framing: connect, the
/// request, then the frames read until the `done` frame, the done frame
/// included, each frame handed to `keep` as it passes the caps, so what the
/// answer holds is the caller's. The whole answer is bounded by `bound`, the
/// connect to `done` alike: a read that runs past it ends the answer as
/// [`ObserverError::Unavailable`], frames that keep coming with no `done` not
/// extending it. The gather is capped at `max_frames` frames and
/// [`MAX_GATHER_BYTES`] of frame bytes in total: a frame past either cap ends
/// the answer as [`ObserverError::BadFrame`], its `done` included, before
/// `keep` sees it.
pub(crate) fn converse(
    path: &Path,
    bound: Duration,
    max_frames: usize,
    request: &Value,
    keep: impl FnMut(Value) -> Result<(), ObserverError>,
) -> Result<(), ObserverError> {
    let deadline = Instant::now() + bound;
    let stream = open(path, bound).map_err(|_| ObserverError::Unavailable)?;
    gather(stream, deadline, max_frames, request, keep)
}

#[cfg(unix)]
pub(crate) type Stream = std::os::unix::net::UnixStream;
/// The pipe, where a read has its bound too.
#[cfg(windows)]
pub(crate) type Stream = pai_core::client::timed_pipe::TimedPipe;

#[cfg(unix)]
pub(crate) fn open(path: &Path, _bound: Duration) -> io::Result<Stream> {
    Stream::connect(path)
}

/// A pipe another account made in the service's name is asked nothing.
#[cfg(windows)]
pub(crate) fn open(path: &Path, bound: Duration) -> io::Result<Stream> {
    let name = path.to_str().ok_or(ErrorKind::InvalidInput)?;
    Stream::connect(name, owner_of(name), bound)
}

/// The account that must own the pipe `name`: the gateway's for its admin
/// pipe, else the observer's.
#[cfg(windows)]
fn owner_of(name: &str) -> &'static str {
    if name == pai_core::gateway_cfg::ADMIN_SOCKET {
        pai_core::gateway_cfg::SERVICE_SID
    } else {
        pai_core::client::timed_pipe::OBSERVER_SID
    }
}

/// The bound of the next read.
#[cfg(unix)]
pub(crate) fn set_left(stream: &mut Stream, left: Duration) -> io::Result<()> {
    stream.set_read_timeout(Some(left))
}

#[cfg(windows)]
pub(crate) fn set_left(stream: &mut Stream, left: Duration) -> io::Result<()> {
    stream.set_bound(left);
    Ok(())
}

/// [`converse`] over the open stream.
fn gather(
    mut stream: Stream,
    deadline: Instant,
    max_frames: usize,
    request: &Value,
    mut keep: impl FnMut(Value) -> Result<(), ObserverError>,
) -> Result<(), ObserverError> {
    write_frame(&mut stream, request.to_string().as_bytes())
        .map_err(|_| ObserverError::Unavailable)?;
    let mut gathered = 0usize;
    let mut total = 0usize;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ObserverError::Unavailable);
        }
        set_left(&mut stream, left).map_err(|_| ObserverError::Unavailable)?;
        match read_frame(&mut stream) {
            Ok(Some(body)) => {
                let frame: Value =
                    serde_json::from_slice(&body).map_err(|_| ObserverError::BadFrame)?;
                if let Some(key) = frame.get("error").and_then(Value::as_str) {
                    return Err(if key == NOT_AUTHORIZED {
                        ObserverError::NotAuthorized
                    } else if key == NOT_READY {
                        ObserverError::NotReady
                    } else if key == LOG_UNKNOWN {
                        ObserverError::LogUnknown
                    } else if key == LOG_UNAVAILABLE {
                        ObserverError::Unavailable
                    } else {
                        ObserverError::BadFrame
                    });
                }
                // The gather's caps: a frame past either cap is the 502
                // of a frame the answer should not hold.
                if gathered >= max_frames || total + body.len() > MAX_GATHER_BYTES {
                    return Err(ObserverError::BadFrame);
                }
                let done = frame.get("done").and_then(Value::as_bool) == Some(true);
                keep(frame)?;
                total += body.len();
                gathered += 1;
                if done {
                    return Ok(());
                }
            }
            // A close before the `done` frame, or a frame the framing
            // cannot read: the answer is not whole.
            Ok(None) => return Err(ObserverError::BadFrame),
            Err(FrameError::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                return Err(ObserverError::Unavailable)
            }
            Err(_) => return Err(ObserverError::BadFrame),
        }
    }
}
