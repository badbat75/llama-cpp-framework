//! LV2c: the observer role's runtime around the pure core (`mod.rs`): the
//! socket systemd passes, the peer's uid, the real journal child, the real
//! membership and the read and write timeouts. Linux only.

use super::{serve_connection, Clock, Deps, Journal, Members, ObserverError};
// The follow's source, schedule and loop live in the core (the production
// dispatch runs them); re-exported as the runtime's API and for its tests.
pub use super::{follow_loop, FollowSchedule, FollowSource, Polled, Tick};
use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read};
use std::os::fd::RawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod runtime_tests;

/// A served connection's write timeout: a peer that stops reading ends its
/// connection past it, the 5 s the production read timeout carries
/// (ARCHITECTURE.md, LV "The bff": the socket that does not answer within
/// 5 s is 503).
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// The grace a tail's reader gets after the child is gone before the read
/// answers nothing (as BLs3's journal read).
const PICKUP: Duration = Duration::from_secs(1);

/// The fd systemd passed (`sd_listen_fds`: LISTEN_PID must be `pid`,
/// LISTEN_FDS must be exactly 1; the fd is 3). As `sd_listen_fds` does, the
/// fd is marked close-on-exec once taken, so it never reaches a journalctl
/// child, and the two variables leave the environment, so no code reads them
/// as a passing one after the call.
pub fn listen_fds(
    pid: u32,
    listen_pid: Option<&str>,
    listen_fds: Option<&str>,
) -> Result<RawFd, ObserverError> {
    let passed = listen_pid.and_then(|v| v.parse::<u32>().ok()) == Some(pid)
        && listen_fds.and_then(|v| v.parse::<u32>().ok()) == Some(1);
    if !passed {
        return Err(ObserverError::Io(io::ErrorKind::Unsupported.into()));
    }
    // A systemd hand always has fd 3 open when LISTEN_FDS is 1; a closed
    // one has nothing to mark, and the listener's own accept fails on it.
    // SAFETY: fd 3 is the socket systemd passed to this process, when open.
    let fd = unsafe { std::os::fd::BorrowedFd::borrow_raw(3) };
    match nix::fcntl::fcntl(fd, nix::fcntl::FcntlArg::F_GETFD) {
        Ok(flags) => {
            let flags = nix::fcntl::FdFlag::from_bits_truncate(flags);
            nix::fcntl::fcntl(
                fd,
                nix::fcntl::FcntlArg::F_SETFD(flags | nix::fcntl::FdFlag::FD_CLOEXEC),
            )
            .map_err(|e| ObserverError::Io(e.into()))?;
        }
        // No fd 3 to mark: the check above is the gate.
        Err(nix::errno::Errno::EBADF) => {}
        Err(e) => return Err(ObserverError::Io(e.into())),
    }
    std::env::remove_var("LISTEN_PID");
    std::env::remove_var("LISTEN_FDS");
    Ok(3)
}

/// The peer's uid by `SO_PEERCRED`.
pub fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    use nix::sys::socket::{getsockopt, sockopt::PeerCredentials};
    let cred = getsockopt(stream, PeerCredentials)?;
    Ok(cred.uid())
}

/// The uid of an account by name, None when there is none.
pub fn uid_of_account(name: &str) -> Option<u32> {
    nix::unistd::User::from_name(name)
        .ok()
        .flatten()
        .map(|user| user.uid.as_raw())
}

/// A `BufRead` over `R` whose `read_line` never holds more than `max` bytes of
/// a line: a longer line is read to its end in pieces and dropped, and
/// `read_line` answers an empty line (`"\n"`) for it, so the caller's parse
/// skips it and the stream goes on.
pub struct BoundedLines<R> {
    inner: R,
    max: usize,
}

impl<R: BufRead> BoundedLines<R> {
    pub fn new(inner: R, max: usize) -> Self {
        BoundedLines { inner, max }
    }
}

impl<R: BufRead> Read for BoundedLines<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}
impl<R: BufRead> BufRead for BoundedLines<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.inner.fill_buf()
    }
    fn consume(&mut self, n: usize) {
        self.inner.consume(n)
    }
    fn read_line(&mut self, buf: &mut String) -> io::Result<usize> {
        let start = buf.len();
        // The line's bytes, held only while the line stays within the bound.
        let mut held: Vec<u8> = Vec::new();
        let mut over = false;
        let mut ended = false;
        while !ended {
            let avail = self.inner.fill_buf()?;
            if avail.is_empty() {
                break;
            }
            let cut = avail.iter().position(|&b| b == b'\n');
            let take = match cut {
                Some(pos) => pos + 1,
                None => avail.len(),
            };
            let content = take - usize::from(cut.is_some());
            if !over && held.len() + content > self.max {
                over = true;
            }
            if !over {
                held.extend_from_slice(&avail[..take]);
            }
            self.inner.consume(take);
            ended = cut.is_some();
        }
        if over {
            // The dropped line: an empty line, which the caller's parse skips.
            buf.push('\n');
            return Ok(1);
        }
        if held.is_empty() {
            return Ok(0);
        }
        buf.push_str(&String::from_utf8_lossy(&held));
        Ok(buf.len() - start)
    }
}

/// The real journal: a child process. The program is `journalctl` in the
/// role; a test names another. `prefix` is put before the argv. A tail child
/// is killed at `tail_kill`; its stdout is bounded to `out_max` bytes and each
/// follow line to `line_max` bytes.
pub struct ChildJournal {
    pub program: PathBuf,
    pub prefix: Vec<String>,
    pub tail_kill: Duration,
    pub out_max: usize,
    pub line_max: usize,
}

impl ChildJournal {
    /// The child: the program with `prefix` before the argv, its stdout
    /// piped.
    fn spawn(&self, argv: &[String]) -> io::Result<(Child, ChildStdout)> {
        let mut child = Command::new(&self.program)
            .args(&self.prefix)
            .args(argv)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child.stdout.take().expect("the child's stdout is piped");
        Ok((child, stdout))
    }
}

impl Journal for ChildJournal {
    fn tail(&self, argv: &[String]) -> io::Result<Vec<u8>> {
        let out_max = self.out_max;
        let (mut child, stdout) = self.spawn(argv)?;
        // The text is read to its end on its own thread, kept to the cap, so
        // a child writing more than a pipe buffer is never stopped by the
        // full pipe (as BLs3's journal read does).
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut ring = Ring::new(out_max);
            let mut buf = [0u8; 8192];
            let mut stdout = stdout;
            loop {
                match stdout.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => ring.push(&buf[..n]),
                }
            }
            let _ = tx.send(ring.finish());
        });
        // The child is waited with a bound and killed past it, then reaped;
        // its partial output comes back as the tail (the coordinator's
        // decision).
        let at = Instant::now();
        let done = loop {
            match child.try_wait() {
                Ok(Some(_)) => break true,
                Ok(None) if at.elapsed() < self.tail_kill => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => break false,
            }
        };
        if !done {
            let _ = child.kill();
            let _ = child.wait();
        }
        // The child is gone, so its end of the pipe is closed and the reader
        // ends; past the pickup grace the reader is left detached and the
        // tail answers nothing.
        Ok(rx.recv_timeout(PICKUP).unwrap_or_default())
    }

    fn follow(&self, argv: &[String]) -> io::Result<Box<dyn BufRead + Send>> {
        let (child, stdout) = self.spawn(argv)?;
        Ok(Box::new(ChildFollow {
            child,
            reader: BoundedLines::new(BufReader::new(stdout), self.line_max),
        }))
    }

    /// A follow's source over a new child, for [`follow_loop`]. The child's
    /// stdout is read on its own thread into the queue, so `next_line`
    /// answers within its wait and a quiet log can heartbeat. The queue holds
    /// at most [`QUEUE_MAX_BYTES`] bytes of lines: an unread follow stops the
    /// reader at the child's pipe instead of growing the queue without bound
    /// (no line is dropped). The child is killed when the source is dropped.
    fn follow_source(&self, argv: &[String]) -> io::Result<Box<dyn FollowSource>> {
        let (child, stdout) = self.spawn(argv)?;
        let queue = Arc::new(Queue::default());
        // The child's stdout is read on its own thread into the queue, so
        // `next_line` answers within its wait.
        let reader = {
            let queue = Arc::clone(&queue);
            let line_max = self.line_max;
            std::thread::spawn(move || {
                let mut reader = BoundedLines::new(BufReader::new(stdout), line_max);
                let mut line = String::new();
                loop {
                    // The backpressure: the reader stops reading the child's
                    // stdout while the queue is full, so the child blocks on
                    // its pipe and goes on as lines are taken.
                    if queue.wait_room() {
                        break;
                    }
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) => {
                            queue.push(Polled::End);
                            break;
                        }
                        Ok(_) => {
                            // The line goes out without its newline; the
                            // core's entry parse takes either.
                            if line.ends_with('\n') {
                                line.pop();
                            }
                            queue.push(Polled::Line(line.clone()));
                        }
                        Err(_) => {
                            queue.push(Polled::End);
                            break;
                        }
                    }
                }
            })
        };
        Ok(Box::new(ChildSource {
            child,
            queue,
            reader: Some(reader),
            ended: false,
        }))
    }
}

/// The newest `max` bytes of a stream: a fixed circular buffer, the oldest
/// bytes overwritten as the stream goes on (a tail's answer keeps the newest
/// entries, journalctl printing oldest first).
struct Ring {
    buf: Vec<u8>,
    pos: usize,
    filled: usize,
}

impl Ring {
    fn new(max: usize) -> Self {
        Ring {
            buf: vec![0; max],
            pos: 0,
            filled: 0,
        }
    }

    fn push(&mut self, bytes: &[u8]) {
        let max = self.buf.len();
        if bytes.len() >= max {
            // The whole buffer at once: only the last `max` bytes stay.
            self.buf.copy_from_slice(&bytes[bytes.len() - max..]);
            self.pos = 0;
            self.filled = max;
            return;
        }
        let head = max - self.pos;
        let first = head.min(bytes.len());
        self.buf[self.pos..self.pos + first].copy_from_slice(&bytes[..first]);
        if bytes.len() > first {
            self.buf[..bytes.len() - first].copy_from_slice(&bytes[first..]);
            self.pos = bytes.len() - first;
        } else {
            self.pos = (self.pos + first) % max;
        }
        self.filled = (self.filled + bytes.len()).min(max);
    }

    /// The bytes held, oldest first.
    fn finish(self) -> Vec<u8> {
        if self.filled < self.buf.len() {
            return self.buf[..self.filled].to_vec();
        }
        let mut out = Vec::with_capacity(self.buf.len());
        out.extend_from_slice(&self.buf[self.pos..]);
        out.extend_from_slice(&self.buf[..self.pos]);
        out
    }
}

/// A follow child with its bounded reader: the child is killed when the
/// reader is dropped, so a follow that ends kills its `journalctl -f`.
struct ChildFollow {
    child: Child,
    reader: BoundedLines<BufReader<ChildStdout>>,
}

impl Read for ChildFollow {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.reader.read(buf)
    }
}

impl BufRead for ChildFollow {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.reader.fill_buf()
    }
    fn consume(&mut self, n: usize) {
        self.reader.consume(n)
    }
    fn read_line(&mut self, buf: &mut String) -> io::Result<usize> {
        self.reader.read_line(buf)
    }
}

impl Drop for ChildFollow {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A follow's source over a child: the child's stdout is read on its own
/// thread into a queue, so [`FollowSource::next_line`] answers within its
/// wait. The child is killed when the source is dropped.
struct ChildSource {
    child: Child,
    queue: Arc<Queue>,
    reader: Option<JoinHandle<()>>,
    ended: bool,
}

impl FollowSource for ChildSource {
    fn next_line(&mut self, wait: Duration) -> io::Result<Polled> {
        if self.ended {
            return Ok(Polled::End);
        }
        match self.queue.pop_wait(wait) {
            Some(Polled::End) => {
                self.ended = true;
                Ok(Polled::End)
            }
            other => Ok(other.unwrap_or(Polled::Quiet)),
        }
    }
}

impl Drop for ChildSource {
    fn drop(&mut self) {
        // The child is killed, so the reader thread sees the end of the pipe
        // and ends; the queue is closed, so a reader waiting for room ends
        // too; then it is joined and the child reaped.
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.queue.close();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// The most bytes of lines a follow's queue holds: the reader thread stops
/// reading the child's stdout while the queue is full, so the child blocks on
/// its pipe (the backpressure) and goes on as lines are taken; no line is
/// dropped. A follow frame is at most 1 MiB (ARCHITECTURE.md, LV "Protocol"),
/// so the queue holds about a frame's worth of lines.
const QUEUE_MAX_BYTES: usize = 1 << 20;

/// The queue between a follow's reader thread and `next_line`: the lines and
/// the end, waited on with a bound. It holds at most [`QUEUE_MAX_BYTES`] bytes
/// of lines: past that the reader thread waits in [`Queue::wait_room`].
/// `closed` (set when the source is dropped) ends the reader's wait.
#[derive(Default)]
struct Queue {
    items: Mutex<QueueState>,
    /// Signalled when an item arrives, when room frees and when the queue
    /// closes; the popper and the reader never wait at the same time (a full
    /// queue is never empty), so one waiter always wakes.
    cv: Condvar,
}

#[derive(Default)]
struct QueueState {
    items: VecDeque<Polled>,
    /// The bytes of the lines held (the end counts nothing).
    bytes: usize,
    /// The source is gone: the reader's wait ends and the reader thread ends.
    closed: bool,
}

impl Queue {
    fn push(&self, item: Polled) {
        let mut state = self.items.lock().unwrap_or_else(|e| e.into_inner());
        if let Polled::Line(line) = &item {
            state.bytes += line.len();
        }
        state.items.push_back(item);
        self.cv.notify_one();
    }

    /// The next answer, None when none arrives within `wait`.
    fn pop_wait(&self, wait: Duration) -> Option<Polled> {
        let deadline = Instant::now() + wait;
        let mut state = self.items.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(item) = state.items.pop_front() {
                if let Polled::Line(line) = &item {
                    state.bytes -= line.len();
                }
                // Room freed: the reader thread may go on.
                self.cv.notify_one();
                return Some(item);
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            state = self
                .cv
                .wait_timeout(state, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Waits while the queue holds [`QUEUE_MAX_BYTES`] or more bytes of
    /// lines: the reader thread's backpressure, so the child blocks on its
    /// full pipe instead of the queue growing without bound. True when the
    /// queue is closed (the source is gone and the reader ends).
    fn wait_room(&self) -> bool {
        let mut state = self.items.lock().unwrap_or_else(|e| e.into_inner());
        while state.bytes >= QUEUE_MAX_BYTES && !state.closed {
            state = self
                .cv
                .wait_timeout(state, Duration::from_millis(100))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        state.closed
    }

    /// Ends the reader's wait and the reader thread: the source is gone.
    fn close(&self) {
        let mut state = self.items.lock().unwrap_or_else(|e| e.into_inner());
        state.closed = true;
        self.cv.notify_one();
    }
}

/// The real membership: `group` as the system's group database holds it, the
/// principal's supplementary groups and its primary group both counting.
pub struct SystemMembers {
    pub group: String,
}
impl Members for SystemMembers {
    fn is_member(&self, principal: &str) -> bool {
        // The manager's check (manager/accounts.rs `group_names`): the
        // account's groups from the system database.
        use nix::unistd::{getgrouplist, Group, User};
        let Ok(Some(account)) = User::from_name(principal) else {
            return false;
        };
        let Ok(name) = std::ffi::CString::new(principal) else {
            return false;
        };
        getgrouplist(&name, account.gid)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|gid| Group::from_gid(gid).ok().flatten())
            .any(|group| group.name == self.group)
    }
}

/// The clock of a served connection: seconds since the observer started, on
/// the monotonic clock (the membership re-check needs a bound, not an epoch).
struct Uptime;

fn uptime_base() -> &'static Instant {
    static BASE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    BASE.get_or_init(Instant::now)
}

impl Clock for Uptime {
    fn now_secs(&self) -> u64 {
        uptime_base().elapsed().as_secs()
    }
}

/// The one entry point for one connection on a unix socket: the peer's uid
/// by `SO_PEERCRED` against `bff_uid` (a foreign peer closed unread), a read
/// timeout of `read_timeout` so a silent peer frees its slot (`Err(Io)` of
/// kind TimedOut or WouldBlock), a write timeout of [`WRITE_TIMEOUT`] so a
/// peer that stops reading ends its connection, then the core's request, tail
/// or follow. The sampler is what the `Live` request answers from, which the
/// role steps once a second over the node's root (ARCHITECTURE.md, "Always
/// running, and the node's metrics").
pub fn serve_unix_with_sampler(
    stream: &mut UnixStream,
    bff_uid: u32,
    read_timeout: Duration,
    journal: &ChildJournal,
    members: &dyn Members,
    sampler: &super::sampler::Sampler,
) -> Result<(), ObserverError> {
    // A silent peer frees its slot: the request read carries the timeout.
    stream
        .set_read_timeout(Some(read_timeout))
        .map_err(ObserverError::Io)?;
    // A peer that stops reading ends its connection: the writes carry their
    // own timeout, so a stalled follow does not hold its slot forever.
    stream
        .set_write_timeout(Some(WRITE_TIMEOUT))
        .map_err(ObserverError::Io)?;
    let peer = peer_uid(stream).map_err(ObserverError::Io)?;
    let deps = Deps {
        journal,
        members,
        clock: &Uptime,
        sampler,
    };
    // A peer of another uid is closed unread inside the core.
    serve_connection(stream, peer, bff_uid, &deps)
}

/// The per-accept step of the role's loop: the slot is taken first, so a
/// connection refused for lack of one is closed unread (ARCHITECTURE.md, LV
/// "Bounds"). The connection is served on its own thread, the slot closing on
/// every exit of that thread, a panic included. A failed spawn drops the job
/// with it: the connection closes unread and the slot frees, and no panic
/// leaves.
pub fn handle_accept<T: Send + 'static>(
    stream: T,
    limit: &'static super::ConnLimit,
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
    // A failed spawn drops the job with it: the connection closes unread and
    // the slot frees (the permit goes with the job).
    let _ = spawn(job);
}

/// Whether an accept error ends the role: a would-block (nothing to take), an
/// interrupted syscall and an aborted connection are the loop's own business,
/// it looks again; any other error ends it.
pub fn accept_error_ends_the_role(e: &io::Error) -> bool {
    !matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted | io::ErrorKind::ConnectionAborted
    )
}
