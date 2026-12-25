//! OW3: the observer role's runtime on Windows (ARCHITECTURE.md, "The observer
//! on Windows"): the pipe, whose rights let the bff alone in, the membership
//! and the store's folder. The service around it: `manager/windows/entry.rs`.

use super::role::{handle_accept, start_sampling, Uptime, CONNECTIONS, PEER_TIMEOUT};
use super::sampler::Sampler;
use super::{serve_request, ConnLimit, Deps, Journal, Members, ObserverError};
use crate::manager::service::PAI_GROUP;
use crate::manager::windows::{logon, OBSERVER_PIPE_SDDL};
use pai_core::client::timed_pipe::{Listener, TimedPipe, OBSERVER_PIPE};
use std::io::{self, BufRead};
use std::path::Path;

#[cfg(test)]
#[path = "runtime_windows_tests.rs"]
mod tests;

/// No journal: the bff reads the logs' files itself (LV6).
struct NoLogs;

impl Journal for NoLogs {
    fn has_logs(&self) -> bool {
        false
    }
    fn tail(&self, _argv: &[String]) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    fn follow(&self, _argv: &[String]) -> io::Result<Box<dyn BufRead + Send>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// The membership of the local group `pai`, asked of the system at each request.
struct LocalGroup;

impl Members for LocalGroup {
    fn is_member(&self, principal: &str) -> bool {
        logon::in_local_group(principal, PAI_GROUP)
    }
}

/// One connection: its request answered, then the client's close waited for.
pub fn serve_pipe(mut pipe: TimedPipe, sampler: &Sampler, members: &dyn Members, store: &Path) {
    let deps = Deps {
        journal: &NoLogs,
        members,
        clock: &Uptime,
        sampler,
        store,
    };
    let served = serve_request(&mut pipe, &deps);
    // A peer that went silent, or stopped reading, is not waited for again.
    if !matches!(served, Err(ObserverError::Io(_))) {
        pipe.finish();
    }
}

/// The role's run: until the pipe fails. The pipe comes first: a second
/// observer, or one run by another account, stops before it samples.
pub fn run() -> io::Result<()> {
    let mut listener = Listener::bind(OBSERVER_PIPE, OBSERVER_PIPE_SDDL)?;
    // The limit outlives every connection thread, which holds its slot for
    // the connection's life.
    let limit: &'static ConnLimit = Box::leak(Box::new(ConnLimit::new(CONNECTIONS)));
    let store = pai_core::paths::observer_dir();
    // The readings come from the system, not from files under a root.
    let sampler = start_sampling("".into(), &store, None);
    loop {
        let pipe = listener.accept(PEER_TIMEOUT)?;
        let store = store.clone();
        handle_accept(
            pipe,
            limit,
            move |pipe| serve_pipe(pipe, sampler, &LocalGroup, &store),
            |job| std::thread::Builder::new().spawn(job).map(|_| ()),
        );
    }
}
