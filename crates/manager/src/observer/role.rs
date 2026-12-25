//! What the observer's role does the same on Linux and Windows, around the
//! pure core (`mod.rs`): the sampling thread with the store's commits, the
//! accept's slots and the connections' clock.

use super::sampler::{next_deadline, Sampler};
use super::speeds::Feed;
use super::{store, Clock, ConnLimit};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};

/// The most connections served at once (ARCHITECTURE.md, LV "Bounds"): the
/// next one is closed at accept.
pub const CONNECTIONS: usize = 16;

/// How long a connected peer may stay silent, and how long one may leave an
/// answer unread: past either its slot is freed. The bff's own bound for the
/// answer is `OBSERVER_TIMEOUT` (`crates/bff/src/lib.rs`).
pub const PEER_TIMEOUT: Duration = Duration::from_secs(5);

fn wall_s() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The node's live samples (ARCHITECTURE.md, "Always running, and the node's
/// metrics"): one thread steps the sampler over `root` once a second, the
/// period kept by the deadline on the monotonic clock and each sample stamped
/// with the wall clock. The history survives restarts in the store of `dir`
/// (M4, "Across a restart"): the stored tiers come back before the first step,
/// the time the observer was down reads as gaps, and the thread commits them
/// once a minute, with the batches of `speeds` when it has one. A store that
/// cannot be written leaves the live sample answering, with one line per
/// failure streak. The sampler outlives every connection thread.
pub fn start_sampling(root: PathBuf, dir: &Path, speeds: Option<Arc<Feed>>) -> &'static Sampler {
    let sampler: &'static Sampler = Box::leak(Box::new(Sampler::new(root)));
    let started_s = wall_s();
    sampler.restore(store::load(dir, started_s));
    let mut committer = store::Committer::new(dir, started_s);
    if let Some(feed) = speeds {
        committer = committer.with_speeds(feed);
    }
    let mut streak = store::StreakLog::new();
    std::thread::spawn(move || {
        let mut next = Instant::now();
        loop {
            sampler.step_guarded(SystemTime::now());
            // The commit of the minute, after the step: a commit that
            // panics answers Failed like a failed write, and the streak's
            // line carries the store's own error text, once per streak.
            let outcome = committer.tick_guarded(sampler, wall_s());
            if let Some(line) = streak.note(&outcome, committer.last_error().unwrap_or("")) {
                eprintln!("{line}");
            }
            // The deadline, not a sleep after the work: a step that ran past
            // its deadline skips the sleep and steps again at once, and one
            // that ran a whole period past it moves the deadline to one
            // period past now instead of catching up in a burst.
            next = next_deadline(next, Instant::now());
            if let Some(wait) = next.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
        }
    });
    sampler
}

/// The clock of a served connection: seconds since the observer started, on
/// the monotonic clock (the membership re-check needs a bound, not an epoch).
pub struct Uptime;

impl Clock for Uptime {
    fn now_secs(&self) -> u64 {
        static BASE: OnceLock<Instant> = OnceLock::new();
        BASE.get_or_init(Instant::now).elapsed().as_secs()
    }
}

/// The per-accept step of the role's loop: the slot is taken first, so a
/// connection refused for lack of one is closed unread (ARCHITECTURE.md, LV
/// "Bounds"). The connection is served on its own thread, the slot closing on
/// every exit of that thread, a panic included. A failed spawn drops the job
/// with it: the connection closes unread and the slot frees, and no panic
/// leaves.
pub fn handle_accept<T: Send + 'static>(
    stream: T,
    limit: &'static ConnLimit,
    serve: impl FnOnce(T) + Send + 'static,
    spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<()>,
) {
    let Some(permit) = limit.try_acquire() else {
        // No free slot: the connection is closed unread.
        return;
    };
    let job = Box::new(move || {
        // The slot closes on every exit of the thread, a panic included.
        let _permit = permit;
        serve(stream);
    });
    let _ = spawn(job);
}
