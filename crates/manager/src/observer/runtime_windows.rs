//! OW3: the observer role's runtime on Windows (ARCHITECTURE.md, "The observer
//! on Windows"): the pipe, whose rights let the bff alone in, the membership
//! and the store's folder. The service around it: `manager/windows/entry.rs`.

use super::engine_files::{self, EngineLog};
use super::log_files::{self, LogFileError, View};
use super::role::{handle_accept, start_sampling, Uptime, CONNECTIONS, PEER_TIMEOUT};
use super::sampler::Sampler;
use super::speeds::{self, Feed, Live};
use super::{
    is_engine, serve_request, valid_cursor, ConnLimit, Deps, FollowSource, Journal, Log, Members,
    ObserverError, Polled, Shown, TailAnswer, TAIL_BYTES, TAIL_LINES,
};
use crate::manager::action_log::manager_log_path;
use crate::manager::service::PAI_GROUP;
use crate::manager::windows::{logon, previous_log, OBSERVER_PIPE_SDDL};
use pai_core::client::timed_pipe::{Listener, TimedPipe, OBSERVER_PIPE};
use pai_core::engine::Engine;
use pai_core::paths::valid_instance_id;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(test)]
#[path = "runtime_windows_tests.rs"]
mod tests;

/// How long a follow waits for a file that is gone: a restart moves it for a
/// moment.
const MISSING_MAX: Duration = Duration::from_secs(5 * 60);

/// The logs as files (OW6), each where the function says: the current run's;
/// the previous one is beside it. With them the maker of the live speeds.
struct FileLogs<F>(F, Option<&'static Live>);

impl<F: Fn(&Log) -> Result<PathBuf, ObserverError>> Journal for FileLogs<F> {
    fn live(&self) -> Option<&Live> {
        self.1
    }

    fn read_tail(&self, log: &Log, lines: usize) -> Result<TailAnswer, ObserverError> {
        if !(1..=TAIL_LINES).contains(&lines) {
            return Err(ObserverError::BadRequest);
        }
        let file = (self.0)(log)?;
        let view = view_of(log, &file);
        let tail = log_files::tail(&previous_log(&file), &file, lines, TAIL_BYTES, view)?;
        Ok(TailAnswer {
            lines: tail.lines.into_iter().zip(tail.times).collect(),
            cursor: Some(tail.cursor),
            truncated: tail.truncated,
        })
    }

    /// With no cursor, from the log's end. The first read is made here, so its
    /// failure is a refusal.
    fn open_follow(
        &self,
        log: &Log,
        after: Option<&str>,
    ) -> Result<Box<dyn FollowSource>, ObserverError> {
        let file = (self.0)(log)?;
        let view = view_of(log, &file);
        let after = match after {
            Some(cursor) if valid_cursor(cursor) => cursor.to_string(),
            Some(_) => return Err(ObserverError::BadCursor),
            None => log_files::tail(&previous_log(&file), &file, 1, TAIL_BYTES, view)?.cursor,
        };
        let mut follow = FileFollow {
            file,
            view,
            cursor: after,
            first: None,
            missing_since: None,
        };
        follow.first = Some(follow.read()?);
        Ok(Box::new(follow))
    }
}

/// How a log's file is read: a Strata instance's, named `strata@<id>.log`
/// ([`log_path`]), has the launcher's stamps.
fn view_of(log: &Log, file: &Path) -> View {
    let stamped = file
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with("strata@"));
    if stamped {
        View::Stamped
    } else {
        is_engine(log).into()
    }
}

/// A log file's follow: a read at each wait's end.
struct FileFollow {
    file: PathBuf,
    view: View,
    cursor: String,
    first: Option<Polled>,
    missing_since: Option<Instant>,
}

impl FileFollow {
    fn read(&mut self) -> Result<Polled, LogFileError> {
        let read = log_files::follow(&self.file, &self.cursor, self.view)?;
        self.cursor.clone_from(&read.cursor);
        if read.lines.is_empty() && !read.restarted && !read.gap {
            return Ok(Polled::Quiet);
        }
        Ok(Polled::Shown(Shown {
            lines: read.lines.into_iter().zip(read.times).collect(),
            cursor: read.cursor,
            restarted: read.restarted,
            gap: read.gap,
        }))
    }
}

impl FollowSource for FileFollow {
    fn next_line(&mut self, wait: Duration) -> io::Result<Polled> {
        if let Some(first) = self.first.take() {
            return Ok(first);
        }
        std::thread::sleep(wait);
        match self.read() {
            Ok(polled) => {
                self.missing_since = None;
                Ok(polled)
            }
            Err(LogFileError::NotFound) => {
                let since = self.missing_since.get_or_insert_with(Instant::now);
                Ok(if since.elapsed() > MISSING_MAX {
                    Polled::End
                } else {
                    Polled::Quiet
                })
            }
            Err(_) => Err(io::ErrorKind::Other.into()),
        }
    }
}

/// Where a log's file is: named here, never by the client.
pub(super) fn log_path(log: &Log) -> Result<PathBuf, ObserverError> {
    match log {
        Log::Instance(id) => {
            if !valid_instance_id(id) {
                return Err(ObserverError::BadRequest);
            }
            let engine = pai_core::engine::instance_engine(id).map_err(ObserverError::Io)?;
            pai_core::paths::instance_log_of(engine, id).ok_or(ObserverError::LogUnknown)
        }
        Log::Manager => Ok(manager_log_path()),
        Log::Web => Ok(pai_core::paths::web_log()),
        Log::Gateway => Ok(pai_core::paths::gateway_log()),
    }
}

/// The logs the speeds are read from: the instances of both engines' records.
/// With no Strata record there is no Strata instance.
fn engine_logs() -> io::Result<Vec<EngineLog>> {
    let llama = pai_core::paths::try_instance_ids_of(Engine::LlamaCpp)?;
    let strata = match pai_core::paths::try_instance_ids_of(Engine::Strata) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        ids => ids?,
    };
    let llama = llama.into_iter().map(|id| (Engine::LlamaCpp, id));
    let strata = strata.into_iter().map(|id| (Engine::Strata, id));
    let log = |(engine, instance): (Engine, String)| {
        let file = pai_core::paths::instance_log_of(engine, &instance)?;
        Some(EngineLog {
            engine,
            instance,
            file,
        })
    };
    Ok(llama.chain(strata).filter_map(log).collect())
}

/// The membership of the local group `pai`, asked of the system at each request.
struct LocalGroup;

impl Members for LocalGroup {
    fn is_member(&self, principal: &str) -> bool {
        logon::in_local_group(principal, PAI_GROUP)
    }
}

/// One connection: its request answered, then the client's close waited for.
pub fn serve_pipe(
    mut pipe: TimedPipe,
    journal: &dyn Journal,
    sampler: &Sampler,
    members: &dyn Members,
    store: &Path,
) {
    let deps = Deps {
        journal,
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
    let feed = Arc::new(Feed::new(&store));
    let sampler = start_sampling("".into(), &store, Some(Arc::clone(&feed)));
    speeds::every_minute(move |now_s| {
        let read = engine_logs().and_then(|logs| engine_files::read(&logs, &feed, now_s));
        feed.note(read.map_err(|e| e.to_string()));
    });
    let live: &'static Live = Box::leak(Box::new(Live::of_files(Box::new(|| engine_logs().ok()))));
    loop {
        let pipe = listener.accept(PEER_TIMEOUT)?;
        let store = store.clone();
        handle_accept(
            pipe,
            limit,
            move |pipe| {
                let logs = FileLogs(log_path, Some(live));
                serve_pipe(pipe, &logs, sampler, &LocalGroup, &store);
            },
            |job| std::thread::Builder::new().spawn(job).map(|_| ()),
        );
    }
}
