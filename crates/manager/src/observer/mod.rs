//! LV2: `pai-manager observer`, the journal reader of the log screen
//! (ARCHITECTURE.md, "LV: the log screen, read by a small observer service").
//! The pure core: the request parse, journalctl's exact argv, the bounds and
//! one connection served over any `Read + Write` stream, behind the `Journal`,
//! `Members` and `Clock` seams. The role itself (its account, units, socket,
//! `SO_PEERCRED` and the real child) is a later slice, Linux only.

use pai_core::{
    client::pipe::{read_frame, write_frame, FrameError, MAX_FRAME},
    log_view::display_lines,
    node_sample::{valid_series, TIERS},
    paths::valid_instance_id,
};
use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub mod sampler;
pub mod sensors; // GM2: the sensors' seams

#[cfg(any(target_os = "linux", windows))]
mod history; // SH4: the reads of the store's speeds

#[cfg(any(target_os = "linux", windows))]
mod engine_lines; // SH11b: what the engines' own journal lines say

#[cfg(any(target_os = "linux", windows))]
mod bounded_lines; // the journal children's lines, read within a bound

#[cfg(any(target_os = "linux", windows))]
mod live; // SH11e: the last 5 minutes, made from the journals when asked

// SH3: the engines' and the gateway's journal lines, folded into the store.
#[cfg(any(target_os = "linux", windows))]
pub mod speeds;

#[cfg(any(windows, all(test, target_os = "linux")))]
mod engine_files; // OW5: the engines' lines where the logs are files (Windows)

#[cfg(any(target_os = "linux", windows))]
pub mod role; // OW3: what the role does the same on both

#[cfg(all(test, target_os = "linux"))]
#[path = "sh10_tests.rs"]
mod sh10_tests;
#[cfg(all(test, target_os = "linux"))]
#[path = "sh11b_tests.rs"]
mod sh11b_tests;
#[cfg(all(test, target_os = "linux"))]
#[path = "sh11c_tests.rs"]
mod sh11c_tests;
#[cfg(all(test, target_os = "linux"))]
#[path = "sh11d_tests.rs"]
mod sh11d_tests;
#[cfg(all(test, target_os = "linux"))]
#[path = "sh11e_tests.rs"]
mod sh11e_tests;
#[cfg(all(test, target_os = "linux"))]
#[path = "sh3_tests.rs"]
mod sh3_tests;
#[cfg(all(test, target_os = "linux"))]
#[path = "sh4_tests.rs"]
mod sh4_tests;
#[cfg(all(test, target_os = "linux"))]
#[path = "sh7_tests.rs"]
mod sh7_tests;

#[cfg(any(target_os = "linux", windows))]
pub mod store; // M4: the observer's SQLite store

#[cfg(test)]
mod tests;

#[cfg(all(test, target_os = "linux"))]
#[path = "gm2_tests.rs"]
mod gm2_tests;

#[cfg(target_os = "linux")]
pub mod runtime; // LV2c: the runtime around the pure core (socket, peer uid, journal children)

#[cfg(any(windows, all(test, unix)))]
mod log_files; // OW6: the logs that are files (Windows), tested on every OS

#[cfg(windows)]
pub mod runtime_windows; // OW3: the same on Windows (the pipe, the membership)

/// The logs the observer reads; nothing else comes from a client.
#[derive(Debug, Clone, PartialEq)]
pub enum Log {
    Instance(String),
    Gateway,
    Manager,
    Web,
}

/// Why the observer refused.
#[derive(Debug)]
pub enum ObserverError {
    /// The role ran as root.
    Euid0,
    /// The request carries no log the observer serves, or an invalid id.
    BadRequest,
    /// The cursor is not one journalctl gave back.
    BadCursor,
    /// The principal is not a member of `pai`.
    NotAuthorized,
    /// A metrics request whose arguments do not parse: a `principal` that is
    /// no string (ARCHITECTURE.md, "The wire").
    MetricsBadRequest,
    /// The log has no file (Windows).
    LogUnknown,
    /// The log's file cannot be read (Windows).
    LogUnavailable,
    /// The journal child or the stream failed.
    Io(io::Error),
}

/// Two refusals are equal when they are the same refusal; two `Io`
/// refusals compare by their error's kind.
impl PartialEq for ObserverError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Euid0, Self::Euid0)
            | (Self::BadRequest, Self::BadRequest)
            | (Self::BadCursor, Self::BadCursor)
            | (Self::NotAuthorized, Self::NotAuthorized)
            | (Self::MetricsBadRequest, Self::MetricsBadRequest)
            | (Self::LogUnknown, Self::LogUnknown)
            | (Self::LogUnavailable, Self::LogUnavailable) => true,
            (Self::Io(a), Self::Io(b)) => a.kind() == b.kind(),
            _ => false,
        }
    }
}

/// The child process seam: `argv` is journalctl's arguments, never the program.
pub trait Journal {
    /// The maker of the `5m` speeds; None for a journal that has none.
    #[cfg(any(target_os = "linux", windows))]
    fn live(&self) -> Option<&speeds::Live> {
        None
    }
    /// The tail of `log`: `journalctl`'s by default; Windows reads files (OW6).
    fn read_tail(&self, log: &Log, lines: usize) -> Result<TailAnswer, ObserverError> {
        let argv = tail_argv(log, lines)?;
        self.tail_answer(&argv, lines, is_engine(log))
            .map_err(ObserverError::Io)
    }
    /// The follow of `log`, after `after` when given.
    fn open_follow(
        &self,
        log: &Log,
        after: Option<&str>,
    ) -> Result<Box<dyn FollowSource>, ObserverError> {
        let argv = follow_argv(log, after)?;
        self.follow_source(&argv).map_err(ObserverError::Io)
    }
    /// Run a tail to its end (the real one kills the child at 5 s) and give its stdout.
    fn tail(&self, _argv: &[String]) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// The tail as the core serves it: the shown lines, the cursor of the last
    /// entry read and whether the answer was cut (a cap or the 5 s kill, so a
    /// killed child answers what it wrote with `truncated`; ARCHITECTURE.md,
    /// LV2f). `lines` is the asked line count and `engine` the engine flag of
    /// [`display_lines`], which the read needs to cap the shown text. The real
    /// journal reads the child line by line and keeps only what the caps hold
    /// (ARCHITECTURE.md "Amended after the built observer met LV4's tests");
    /// the default parses and caps a journal that gives its output whole, with
    /// no kill, as such a journal never kills.
    fn tail_answer(&self, argv: &[String], lines: usize, engine: bool) -> io::Result<TailAnswer> {
        Ok(answer_from_stdout(&self.tail(argv)?, lines, engine, false))
    }
    /// Start a follow child and give its stdout, one JSON entry per line.
    fn follow(&self, _argv: &[String]) -> io::Result<Box<dyn BufRead + Send>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// A follow's source for [`follow_loop`]. The default reads `follow`'s
    /// reader synchronously ([`BlockingSource`]); a journal that can poll
    /// overrides it, so a quiet log still heartbeats and re-checks.
    fn follow_source(&self, argv: &[String]) -> io::Result<Box<dyn FollowSource>> {
        Ok(Box::new(BlockingSource {
            reader: self.follow(argv)?,
        }))
    }
}

/// The membership of `pai` for a principal (the manager's getgrouplist check).
pub trait Members {
    fn is_member(&self, principal: &str) -> bool;
}

/// Seconds on a monotonic clock.
pub trait Clock {
    fn now_secs(&self) -> u64;
}

/// The seams `serve_connection` serves through.
pub struct Deps<'a> {
    pub journal: &'a dyn Journal,
    pub members: &'a dyn Members,
    pub clock: &'a dyn Clock,
    // The sampler the `Live` request answers from, which the role's 1 s
    // thread steps (ARCHITECTURE.md, "Always running, and the node's
    // metrics").
    pub sampler: &'a sampler::Sampler,
    /// The folder of the store the speeds are read from.
    pub store: &'a std::path::Path,
}

/// The most lines a tail answer holds (ARCHITECTURE.md, LV "Bounds").
const TAIL_LINES: usize = 10_000;
/// The most text bytes a tail answer holds (ARCHITECTURE.md, LV "Bounds").
const TAIL_BYTES: usize = 5 * 1024 * 1024;
/// The most lines one follow frame holds (ARCHITECTURE.md, LV "Protocol").
const FOLLOW_LINES: usize = 200;
/// How often a follow sends its heartbeat frame on a quiet log, in seconds of
/// the clock (ARCHITECTURE.md, LV "Protocol").
const HEARTBEAT_SECS: u64 = 15;
/// How often a follow re-checks the membership, in seconds of the clock
/// (ARCHITECTURE.md, LV "Who may read").
const RECHECK_SECS: u64 = 60;
/// How long one [`FollowSource::next_line`] may block: at this wait every
/// second of the clock is read at least once by the follow's schedule, so no
/// heartbeat or re-check runs more than a second past its mark.
const POLL_WAIT: Duration = Duration::from_secs(1);
/// The most bytes a cursor may hold (ARCHITECTURE.md, LV "The read").
const CURSOR_MAX: usize = 512;

/// The error frame's wire words, which the bff maps (LV4).
const BAD_REQUEST_KEY: &str = "log-bad-request";
const BAD_CURSOR_KEY: &str = "log-bad-cursor";
const NOT_AUTHORIZED_KEY: &str = "not-authorized";
const METRICS_BAD_REQUEST_KEY: &str = "metrics-bad-request";

/// The role refuses to run as root: euid 0 stops it before it serves anyone.
pub fn check_euid(euid: u32) -> Result<(), ObserverError> {
    if euid == 0 {
        Err(ObserverError::Euid0)
    } else {
        Ok(())
    }
}

/// journalctl's arguments before the tail or the follow: the unit of `log`
/// and the fixed output shape. No path, unit name or option ever comes from
/// the client: the instance's unit is built from its id, checked first
/// (`paths::valid_instance_id`, so the unit is never a `journalctl -u`
/// pattern).
fn base_argv(log: &Log) -> Result<Vec<String>, ObserverError> {
    let unit = match log {
        Log::Instance(id) => {
            if !valid_instance_id(id) {
                return Err(ObserverError::BadRequest);
            }
            let engine = pai_core::engine::instance_engine(id).map_err(ObserverError::Io)?;
            engine.unit(id)
        }
        Log::Gateway => "private-ai-gateway.service".to_string(),
        Log::Manager => "private-ai-manager.service".to_string(),
        Log::Web => "private-ai-bff.service".to_string(),
    };
    Ok(vec![
        "-u".to_string(),
        unit,
        "-o".to_string(),
        "json".to_string(),
        "--output-fields=MESSAGE,PRIORITY".to_string(),
        "--no-pager".to_string(),
        "-q".to_string(),
    ])
}

/// journalctl's arguments for a tail of `lines`: 1 to [`TAIL_LINES`], the
/// journal never asked for more; outside it the request is refused before
/// any child runs.
pub fn tail_argv(log: &Log, lines: usize) -> Result<Vec<String>, ObserverError> {
    if !(1..=TAIL_LINES).contains(&lines) {
        return Err(ObserverError::BadRequest);
    }
    let mut argv = base_argv(log)?;
    argv.push("-n".to_string());
    argv.push(lines.to_string());
    Ok(argv)
}

/// journalctl's arguments for a follow, after `after` when given, from the
/// journal's start otherwise.
pub fn follow_argv(log: &Log, after: Option<&str>) -> Result<Vec<String>, ObserverError> {
    let mut argv = base_argv(log)?;
    match after {
        Some(cursor) => {
            if !valid_cursor(cursor) {
                return Err(ObserverError::BadCursor);
            }
            argv.push(format!("--after-cursor={cursor}"));
            argv.push("-f".to_string());
        }
        None => {
            argv.push("-n".to_string());
            argv.push("0".to_string());
            argv.push("-f".to_string());
        }
    }
    Ok(argv)
}

/// A cursor journalctl can take back: 1 to 512 bytes of its own charset,
/// `[A-Za-z0-9=;_-]` (ARCHITECTURE.md, LV "The read").
fn valid_cursor(cursor: &str) -> bool {
    (1..=CURSOR_MAX).contains(&cursor.len())
        && cursor
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'=' | b';' | b'_' | b'-'))
}

/// The observer's requests, externally tagged in the frame's body.
enum Request {
    Tail {
        log: Log,
        lines: usize,
    },
    Follow {
        log: Log,
        after: Option<String>,
    },
    // The node's live sample: the newest one, or null before the first step.
    Live,
    // The history of one tier (index into `TIERS`), its newest `last`
    // buckets, of every series or of `series` alone.
    History {
        tier: usize,
        last: usize,
        series: Option<String>,
    },
    // The speeds of one configuration over one tier of `speeds::TIERS`.
    Speeds {
        range: &'static str,
        tier: usize,
        config: String,
        instance: Option<String>,
    },
    // The last 5 minutes of the speeds, of every configuration or one.
    SpeedsLive {
        config: Option<String>,
        instance: Option<String>,
    },
    // The configurations the speeds' store holds.
    SpeedsList,
}

/// The error frame of a `5m` read whose journal, or store, was not read.
#[cfg(any(target_os = "linux", windows))]
const JOURNAL_UNAVAILABLE_KEY: &str = "journal-unavailable";

/// The ranges of `Speeds` past `5m`, in the order of `speeds::TIERS`.
const SPEED_RANGES: [&str; 6] = ["1h", "4h", "24h", "7d", "30d", "1y"];

/// A `Speeds` or `SpeedsList` body's arguments, or the metrics refusal.
fn parse_speeds(args: &Value, list: bool) -> Result<(Request, String), ObserverError> {
    let bad = ObserverError::MetricsBadRequest;
    let Some(principal) = args.get("principal").and_then(Value::as_str) else {
        return Err(bad);
    };
    if list {
        return Ok((Request::SpeedsList, principal.to_string()));
    }
    let range = args.get("range").and_then(Value::as_str);
    let tier = SPEED_RANGES.iter().position(|r| Some(*r) == range);
    let config = match args.get("config") {
        None | Some(Value::Null) => None,
        Some(id) => match id.as_str().filter(|id| pai_core::ids::is_generated_id(id)) {
            Some(id) => Some(id.to_string()),
            None => return Err(bad),
        },
    };
    let instance = match args.get("instance") {
        None | Some(Value::Null) => None,
        Some(id) => match id.as_str().filter(|id| valid_instance_id(id)) {
            Some(id) => Some(id.to_string()),
            None => return Err(bad),
        },
    };
    if range == Some("5m") {
        let request = Request::SpeedsLive { config, instance };
        return Ok((request, principal.to_string()));
    }
    let (Some(tier), Some(config)) = (tier, config) else {
        return Err(bad);
    };
    let request = Request::Speeds {
        range: SPEED_RANGES[tier],
        tier,
        config,
        instance,
    };
    Ok((request, principal.to_string()))
}

/// The request a frame's body holds, with the principal the bff vouches for.
/// A `Live` or `History` body whose arguments do not parse (a `principal`
/// that is no string, a `History` whose `range` is neither `5m` nor one of the
/// tiers' five retentions or whose `series` is outside the series' names, or a
/// body that is no object naming them) is the metrics
/// refusal ([`ObserverError::MetricsBadRequest`]), answered before any
/// membership check (ARCHITECTURE.md, "The wire"); a body that is no JSON
/// object of the known tags, a `log` the observer does not serve, a
/// `principal` that is no string on a log request, or a `lines` that is no
/// count of 1 to [`TAIL_LINES`] is [`ObserverError::BadRequest`]. The
/// instance id is checked where the argv is built, not here.
fn parse_request(body: &[u8]) -> Result<(Request, String), ObserverError> {
    let v: Value = serde_json::from_slice(body).map_err(|_| ObserverError::BadRequest)?;
    if v.get("Live").is_some() {
        let principal = v["Live"]
            .get("principal")
            .and_then(Value::as_str)
            .ok_or(ObserverError::MetricsBadRequest)?;
        return Ok((Request::Live, principal.to_string()));
    }
    if let Some(args) = v.get("Speeds") {
        return parse_speeds(args, false);
    }
    if let Some(args) = v.get("SpeedsList") {
        return parse_speeds(args, true);
    }
    // A `History` body: the principal a string, the range `5m` or one of the
    // tiers' retentions in `TIERS` order, matched exactly, and the series
    // absent, null or a series' name; anything else the metrics refusal,
    // before any membership check (ARCHITECTURE.md, "The wire").
    if let Some(h) = v.get("History") {
        let principal = h
            .get("principal")
            .and_then(Value::as_str)
            .ok_or(ObserverError::MetricsBadRequest)?;
        let (tier, last) = match h.get("range").and_then(Value::as_str) {
            // The last 5 minutes of the finest tier.
            Some("5m") => (0, (300 / TIERS[0].step_s) as usize),
            Some("1h") => (0, TIERS[0].buckets),
            Some("4h") => (1, TIERS[1].buckets),
            Some("24h") => (2, TIERS[2].buckets),
            Some("7d") => (3, TIERS[3].buckets),
            Some("30d") => (4, TIERS[4].buckets),
            _ => return Err(ObserverError::MetricsBadRequest),
        };
        let series = match h.get("series") {
            None | Some(Value::Null) => None,
            Some(name) => Some(
                name.as_str()
                    .filter(|name| valid_series(name))
                    .ok_or(ObserverError::MetricsBadRequest)?
                    .to_string(),
            ),
        };
        let request = Request::History { tier, last, series };
        return Ok((request, principal.to_string()));
    }
    let tail = v.get("Tail").is_some();
    let args = v
        .get("Tail")
        .or_else(|| v.get("Follow"))
        .ok_or(ObserverError::BadRequest)?;
    let log = parse_log(args.get("log").ok_or(ObserverError::BadRequest)?)
        .ok_or(ObserverError::BadRequest)?;
    let principal = args
        .get("principal")
        .and_then(Value::as_str)
        .ok_or(ObserverError::BadRequest)?
        .to_string();
    let request = if tail {
        let lines = args
            .get("lines")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(ObserverError::BadRequest)?;
        if !(1..=TAIL_LINES).contains(&lines) {
            return Err(ObserverError::BadRequest);
        }
        Request::Tail { log, lines }
    } else {
        Request::Follow {
            log,
            after: match args.get("after") {
                None | Some(Value::Null) => None,
                Some(value) => Some(value.as_str().ok_or(ObserverError::BadRequest)?.to_string()),
            },
        }
    };
    Ok((request, principal))
}

/// The `log` enum of a request: the wire words of the three services, or an
/// object naming an instance.
fn parse_log(value: &Value) -> Option<Log> {
    if let Some(name) = value.as_str() {
        return match name {
            "gateway" => Some(Log::Gateway),
            "manager" => Some(Log::Manager),
            "web" => Some(Log::Web),
            _ => None,
        };
    }
    Some(Log::Instance(value.get("instance")?.as_str()?.to_string()))
}

/// One journal entry of a `journalctl -o json` line: its cursor, its MESSAGE
/// and its moment. journalctl gives MESSAGE as a string, or as an array of
/// byte values when the text is not printable UTF-8; the array is decoded
/// lossily (ARCHITECTURE.md, LV "The read"). `time` is the entry's
/// `__REALTIME_TIMESTAMP`, a decimal string of microseconds (journalctl(1)
/// `--output-fields`: it is always printed), in whole seconds; `None` when it
/// is absent, not a number or negative.
struct Entry {
    cursor: String,
    message: String,
    time: Option<u64>,
}

fn parse_entry(line: &str) -> Option<Entry> {
    let v: Value = serde_json::from_str(line).ok()?;
    let cursor = v.get("__CURSOR")?.as_str()?.to_string();
    let message = match v.get("MESSAGE")? {
        Value::String(text) => text.clone(),
        Value::Array(values) => {
            let bytes: Vec<u8> = values
                .iter()
                .filter_map(|v| v.as_u64().and_then(|n| u8::try_from(n).ok()))
                .collect();
            String::from_utf8_lossy(&bytes).into_owned()
        }
        _ => return None,
    };
    let time = v
        .get("__REALTIME_TIMESTAMP")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<u64>().ok())
        .map(|micros| micros / 1_000_000);
    Some(Entry {
        cursor,
        message,
        time,
    })
}

/// One shown line as its wire element: the text and the entry's moment in
/// whole seconds, `null` when the entry carries none (ARCHITECTURE.md, LV
/// "Protocol").
fn line_element(text: &str, time: Option<u64>) -> Value {
    json!({ "text": text, "time": time.map_or(Value::Null, Value::from) })
}

/// The error frame's wire word of a refusal the peer is told about. The
/// `Euid0` and `Io` refusals close the connection with no frame instead, so
/// that arm only keeps the match whole.
fn error_key(error: &ObserverError) -> &'static str {
    match error {
        ObserverError::BadRequest => BAD_REQUEST_KEY,
        ObserverError::BadCursor => BAD_CURSOR_KEY,
        ObserverError::NotAuthorized => NOT_AUTHORIZED_KEY,
        ObserverError::MetricsBadRequest => METRICS_BAD_REQUEST_KEY,
        ObserverError::LogUnknown => "log-unknown",
        ObserverError::LogUnavailable => "log-unavailable",
        ObserverError::Euid0 | ObserverError::Io(_) => BAD_REQUEST_KEY,
    }
}

/// Write `error`'s error frame and give `error` back, for the caller to
/// return it to its dispatcher.
fn refuse<S: Write>(stream: &mut S, error: ObserverError) -> Result<(), ObserverError> {
    write_frame(
        stream,
        json!({ "error": error_key(&error) }).to_string().as_bytes(),
    )
    .map_err(ObserverError::Io)?;
    Err(error)
}

/// Serve one connection: the peer of another uid is closed before a byte is
/// read; then one framed request (the manager pipe's framing) and its framed
/// answers, the connection ending with the last one. Ok when the peer was
/// foreign or the request was served; a refusal comes back as its
/// `ObserverError`, after its error frame where the peer is told.
pub fn serve_connection<S: Read + Write>(
    stream: &mut S,
    peer_uid: u32,
    bff_uid: u32,
    deps: &Deps,
) -> Result<(), ObserverError> {
    // A peer that is not the bff is closed unread: no read, no write, no
    // child, no membership check (ARCHITECTURE.md, LV "Who may connect").
    if peer_uid != bff_uid {
        return Ok(());
    }
    serve_request(stream, deps)
}

/// The rest of [`serve_connection`], once the peer is known to be the bff: on
/// Windows the pipe lets nobody else in.
pub fn serve_request<S: Read + Write>(stream: &mut S, deps: &Deps) -> Result<(), ObserverError> {
    let body = match read_frame(stream) {
        Ok(Some(body)) => body,
        // The stream ended before the request: nothing to answer.
        Ok(None) => return Ok(()),
        Err(FrameError::Io(e)) => return Err(ObserverError::Io(e)),
        // A frame over the cap: the stream cannot be trusted.
        Err(FrameError::TooLong(_)) => return Err(ObserverError::BadRequest),
    };
    let (request, principal) = match parse_request(&body) {
        Ok(request) => request,
        Err(error) => return refuse(stream, error),
    };
    // Only members of `pai` read, the principal the bff vouches for
    // (ARCHITECTURE.md, LV "Who may read").
    if !deps.members.is_member(&principal) {
        return refuse(stream, ObserverError::NotAuthorized);
    }
    match request {
        Request::Tail { log, lines } => serve_tail(stream, &log, lines, deps),
        Request::Follow { log, after } => {
            serve_follow(stream, &log, after.as_deref(), &principal, deps)
        }
        Request::Live => serve_live(stream, deps),
        Request::History { tier, last, series } => {
            serve_history(stream, tier, last, series.as_deref(), deps)
        }
        Request::Speeds {
            range,
            tier,
            config,
            instance,
        } => serve_speeds(stream, range, tier, &config, instance.as_deref(), deps),
        Request::SpeedsLive { config, instance } => {
            serve_speeds_live(stream, config.as_deref(), instance.as_deref(), deps)
        }
        Request::SpeedsList => serve_speeds_list(stream, deps),
    }
}

/// What a tail read answers: the shown lines oldest first, each with its
/// entry's moment, the cursor of the last entry read (wherever the cut falls)
/// and whether a cap or the kill cut the answer (ARCHITECTURE.md, LV2f).
#[derive(Default)]
pub struct TailAnswer {
    /// The shown lines, oldest first, each with its entry's time.
    pub lines: Vec<(String, Option<u64>)>,
    /// The last entry read's cursor, `None` when no entry was read.
    pub cursor: Option<String>,
    /// True when a cap or the 5 s kill cut the answer.
    pub truncated: bool,
}

/// The tail answer of a journal's whole stdout: every entry's lines through
/// `display_lines` (the engine flag only for an instance's log), the caps
/// cutting the oldest lines first.
fn answer_from_stdout(out: &[u8], lines: usize, engine: bool, killed: bool) -> TailAnswer {
    let stdout = String::from_utf8_lossy(out);
    // Every shown line with its entry's time, oldest first: the caps cut from
    // the front, so the newest lines stay. The cursor is the last entry read,
    // wherever the cut falls.
    let mut shown: Vec<(String, Option<u64>)> = Vec::new();
    let mut cursor = None;
    for entry_line in stdout.lines() {
        let Some(entry) = parse_entry(entry_line) else {
            continue;
        };
        cursor = Some(entry.cursor);
        shown.extend(
            display_lines(&entry.message, engine)
                .into_iter()
                .map(|text| (text, entry.time)),
        );
    }
    let truncated = killed || cut_to_caps(&mut shown, lines);
    TailAnswer {
        lines: shown,
        cursor,
        truncated,
    }
}

/// The caps on the shown lines, the oldest cut first: down to the asked
/// `lines`, then to [`TAIL_BYTES`] of text. True when a line was cut.
fn cut_to_caps(shown: &mut Vec<(String, Option<u64>)>, lines: usize) -> bool {
    let mut cut = false;
    if shown.len() > lines {
        shown.drain(..shown.len() - lines);
        cut = true;
    }
    let mut bytes: usize = shown.iter().map(|(text, _)| text.len()).sum();
    let mut start = 0usize;
    while start < shown.len() && bytes > TAIL_BYTES {
        bytes -= shown[start].0.len();
        start += 1;
        cut = true;
    }
    if start > 0 {
        shown.drain(..start);
    }
    cut
}

/// The tail: the journal's answer (its shown lines, the cursor and whether it
/// was cut), in frames of at most [`MAX_FRAME`] bytes once escaped, the last
/// carrying `cursor`, `truncated` and `"done": true`, an empty log one such
/// frame. The caps keep the newest: the asked [`lines`], then [`TAIL_BYTES`]
/// of text, applied where the child is read (ARCHITECTURE.md "Amended after
/// the built observer met LV4's tests"); `truncated` when a cap or the 5 s
/// kill cut the answer.
fn serve_tail<S: Write>(
    stream: &mut S,
    log: &Log,
    lines: usize,
    deps: &Deps,
) -> Result<(), ObserverError> {
    let answer = match deps.journal.read_tail(log, lines) {
        Ok(answer) => answer,
        Err(error @ ObserverError::Io(_)) => return Err(error),
        Err(error) => return refuse(stream, error),
    };
    let shown: Vec<Value> = answer
        .lines
        .iter()
        .map(|(text, time)| line_element(text, *time))
        .collect();
    let cursor = answer.cursor.map_or(Value::Null, Value::String);
    for frame in tail_frames(&shown, &cursor, answer.truncated) {
        write_frame(stream, frame.as_bytes()).map_err(ObserverError::Io)?;
    }
    Ok(())
}

/// What a follow's source gave within the wait.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Polled {
    Line(String),
    /// Lines of a log file, already as they are shown (Windows, OW6).
    Shown(Shown<(String, Option<u64>)>),
    /// Nothing arrived within the wait.
    Quiet,
    /// The child ended.
    End,
}

/// One read of a log file's follow.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Shown<L = String> {
    pub lines: Vec<L>,
    pub cursor: String,
    /// The lines are the first of another file than the cursor's.
    pub restarted: bool,
    /// Bytes were skipped, never shown.
    pub gap: bool,
}

/// The frames of one [`Shown`]: the restart, the gap, then the lines. The
/// cursor is past every line, so the last frame alone carries it: a client
/// that lost the connection between two frames sees lines again, and misses
/// none.
fn shown_frames<L: ShownLine>(shown: &Shown<L>) -> Vec<Value> {
    let elems = shown.lines.iter().map(ShownLine::element).collect();
    let mut lines: Vec<Value> = element_frames(elems, &shown.cursor)
        .iter()
        .filter_map(|body| serde_json::from_str(body).ok())
        .collect();
    if let Some((_, earlier)) = lines.split_last_mut() {
        for frame in earlier {
            frame["cursor"] = Value::Null;
        }
    }
    let mut frames = Vec::new();
    if shown.restarted {
        let cursor = lines.is_empty().then_some(&shown.cursor);
        frames.push(json!({ "lines": [], "cursor": cursor, "restarted": true }));
    }
    if shown.gap {
        frames.push(json!({ "gap": true }));
    }
    frames.append(&mut lines);
    frames
}

/// A line of a [`Shown`]: with its time, or a text alone, which has none.
pub trait ShownLine {
    fn element(&self) -> Value;
}

impl ShownLine for String {
    fn element(&self) -> Value {
        line_element(self, None)
    }
}

impl ShownLine for (String, Option<u64>) {
    fn element(&self) -> Value {
        line_element(&self.0, self.1)
    }
}

/// Whether the log is an engine's, whose debug lines are not shown.
fn is_engine(log: &Log) -> bool {
    matches!(log, Log::Instance(_))
}

/// A follow's journal lines, read with a bounded wait so a quiet log can
/// heartbeat. `wait` is how long one call may block.
pub trait FollowSource: Send {
    fn next_line(&mut self, wait: Duration) -> io::Result<Polled>;
}

/// The default [`Journal::follow_source`]: a [`FollowSource`] over a
/// `BufRead` read synchronously, `next_line` blocking in `read_line` (the
/// wait ignored). The real journal (runtime) overrides the method with a
/// polled reader, so a quiet log still heartbeats there.
struct BlockingSource<R: BufRead> {
    reader: R,
}

impl<R: BufRead + Send> FollowSource for BlockingSource<R> {
    fn next_line(&mut self, _: Duration) -> io::Result<Polled> {
        let mut line = String::new();
        let n = self.reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(Polled::End);
        }
        // The line goes out without its newline; the entry parse takes
        // either.
        if line.ends_with('\n') {
            line.pop();
        }
        Ok(Polled::Line(line))
    }
}

/// What a follow's schedule asks of the loop at a moment of the clock.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Tick {
    pub heartbeat: bool,
    pub recheck: bool,
}

/// The follow's two timers, on seconds of a monotonic clock, each on its own
/// last time (both starting at [`FollowSchedule::new`]): the heartbeat fires
/// once at least [`HEARTBEAT_SECS`] past the last heartbeat, the re-check
/// once at least [`RECHECK_SECS`] past the last one, the two independent. A
/// clock that skips the exact second still gets the fire, late, and never
/// two within an interval.
pub struct FollowSchedule {
    last_heartbeat: u64,
    last_recheck: u64,
}
impl FollowSchedule {
    pub fn new(now: u64) -> Self {
        FollowSchedule {
            last_heartbeat: now,
            last_recheck: now,
        }
    }
    /// What is due at `now`: the heartbeat once [`HEARTBEAT_SECS`] are past
    /// the last one, the re-check once [`RECHECK_SECS`] are past the last
    /// one; a fire moves its own last time to `now`.
    pub fn tick(&mut self, now: u64) -> Tick {
        let heartbeat = now.saturating_sub(self.last_heartbeat) >= HEARTBEAT_SECS;
        let recheck = now.saturating_sub(self.last_recheck) >= RECHECK_SECS;
        if heartbeat {
            self.last_heartbeat = now;
        }
        if recheck {
            self.last_recheck = now;
        }
        Tick { heartbeat, recheck }
    }
}

/// The follow loop with heartbeats: one `{"heartbeat": true}` opening frame
/// before the first poll, so a follow on a quiet log has a frame the bff
/// reads while it waits for its first line (LV5c); then every line's entry
/// out as the frames, `{"heartbeat": true}` every [`HEARTBEAT_SECS`] of the
/// clock on a quiet log, the membership re-checked every [`RECHECK_SECS`] of
/// the clock (a quiet log too), a `not-authorized` frame and
/// Err(NotAuthorized) when it drops; Ok when the source ends. The opening
/// frame is the cadence's own frame and does not reset or count toward the
/// schedule, which starts at the start clock.
pub fn follow_loop<S: io::Write>(
    stream: &mut S,
    source: &mut dyn FollowSource,
    engine: bool,
    principal: &str,
    deps: &Deps,
) -> Result<(), ObserverError> {
    let mut schedule = FollowSchedule::new(deps.clock.now_secs());
    // The opening heartbeat, written before the first poll of the source
    // (LV5c).
    write_frame(stream, json!({ "heartbeat": true }).to_string().as_bytes())
        .map_err(ObserverError::Io)?;
    loop {
        let polled = source.next_line(POLL_WAIT).map_err(ObserverError::Io)?;
        // The end ends the loop before the schedule runs: the last poll does
        // not heartbeat.
        if let Polled::End = polled {
            return Ok(());
        }
        let tick = schedule.tick(deps.clock.now_secs());
        if tick.heartbeat {
            write_frame(stream, json!({ "heartbeat": true }).to_string().as_bytes())
                .map_err(ObserverError::Io)?;
        }
        if tick.recheck && !deps.members.is_member(principal) {
            return refuse(stream, ObserverError::NotAuthorized);
        }
        let frames = match polled {
            Polled::Line(line) => {
                let Some(entry) = parse_entry(&line) else {
                    continue;
                };
                follow_frames(
                    &display_lines(&entry.message, engine),
                    entry.time,
                    &entry.cursor,
                )
            }
            Polled::Shown(shown) => shown_frames(&shown).iter().map(Value::to_string).collect(),
            Polled::Quiet | Polled::End => continue,
        };
        for body in frames {
            write_frame(stream, body.as_bytes()).map_err(ObserverError::Io)?;
        }
    }
}

/// The follow: the source's lines out in frames of at most [`FOLLOW_LINES`]
/// lines and at most [`MAX_FRAME`] bytes of body once escaped, in order, each
/// frame carrying the entry's cursor; the heartbeat every [`HEARTBEAT_SECS`]
/// and the membership re-check every [`RECHECK_SECS`] of the clock run through
/// [`follow_loop`], the stream ending with a `not-authorized` frame when the
/// membership drops (ARCHITECTURE.md, LV "Who may read").
fn serve_follow<S: Write>(
    stream: &mut S,
    log: &Log,
    after: Option<&str>,
    principal: &str,
    deps: &Deps,
) -> Result<(), ObserverError> {
    // The source polls with a bound (the real journal's does), so a quiet log
    // still heartbeats and re-checks.
    let mut source = match deps.journal.open_follow(log, after) {
        Ok(source) => source,
        Err(error @ ObserverError::Io(_)) => return Err(error),
        Err(error) => return refuse(stream, error),
    };
    follow_loop(stream, &mut *source, is_engine(log), principal, deps)
}

/// The `Live` answer: one frame, the sampler's newest sample in the wire
/// shape (null before the first step) and `done` true, then the connection
/// ends (ARCHITECTURE.md, "The wire").
fn serve_live<S: Write>(stream: &mut S, deps: &Deps) -> Result<(), ObserverError> {
    write_frame(stream, deps.sampler.live().to_string().as_bytes()).map_err(ObserverError::Io)
}

/// The `Speeds` answer, one frame.
#[cfg(any(target_os = "linux", windows))]
fn serve_speeds<S: Write>(
    stream: &mut S,
    range: &str,
    tier: usize,
    config: &str,
    instance: Option<&str>,
    deps: &Deps,
) -> Result<(), ObserverError> {
    let now = deps.sampler.history_now();
    let body = history::speeds(deps.store, now, range, tier, config, instance);
    write_frame(stream, body.to_string().as_bytes()).map_err(ObserverError::Io)
}

/// The `5m` answer, one frame: the error frame `journal-unavailable` when the
/// journal was not read, never an answer with what was.
#[cfg(any(target_os = "linux", windows))]
fn serve_speeds_live<S: Write>(
    stream: &mut S,
    config: Option<&str>,
    instance: Option<&str>,
    deps: &Deps,
) -> Result<(), ObserverError> {
    let now = deps.sampler.history_now();
    let window = deps
        .journal
        .live()
        .and_then(|live| live.window(deps.store, now, deps.clock.now_secs()));
    let body = match window {
        Some(window) => history::live(&window, config, instance),
        None => json!({ "error": JOURNAL_UNAVAILABLE_KEY }),
    };
    write_frame(stream, body.to_string().as_bytes()).map_err(ObserverError::Io)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn serve_speeds_live<S: Write>(
    stream: &mut S,
    _config: Option<&str>,
    _instance: Option<&str>,
    _deps: &Deps,
) -> Result<(), ObserverError> {
    refuse(stream, ObserverError::BadRequest)
}

/// The `SpeedsList` answer, one frame.
#[cfg(any(target_os = "linux", windows))]
fn serve_speeds_list<S: Write>(stream: &mut S, deps: &Deps) -> Result<(), ObserverError> {
    let body = history::list(deps.store);
    write_frame(stream, body.to_string().as_bytes()).map_err(ObserverError::Io)
}

/// macOS keeps no store: there the request is none of the observer's.
#[cfg(not(any(target_os = "linux", windows)))]
fn serve_speeds<S: Write>(
    stream: &mut S,
    _range: &str,
    _tier: usize,
    _config: &str,
    _instance: Option<&str>,
    _deps: &Deps,
) -> Result<(), ObserverError> {
    refuse(stream, ObserverError::BadRequest)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn serve_speeds_list<S: Write>(stream: &mut S, _deps: &Deps) -> Result<(), ObserverError> {
    refuse(stream, ObserverError::BadRequest)
}

/// The `History` answer: the tier's newest `last` buckets of every series, in
/// name order, or of `only` alone (none when it is not held), in frames of at most [`MAX_FRAME`] bytes each, a series whole in one
/// frame, the last frame carrying `done`, then the connection ends
/// (ARCHITECTURE.md, "The wire").
fn serve_history<S: Write>(
    stream: &mut S,
    tier: usize,
    last: usize,
    only: Option<&str>,
    deps: &Deps,
) -> Result<(), ObserverError> {
    let now = deps.sampler.history_now();
    // The sampler's lock is shared with the 1 s step and `Live`, so it is
    // held for the plain copy alone; the JSON is built after it is released.
    let (step, rows) = deps.sampler.with_history(|h| {
        let rows: Vec<(String, Vec<pai_core::node_sample::Bucket>)> = h
            .series_names()
            .iter()
            .filter(|name| only.is_none_or(|only| only == name.as_str()))
            .map(|name| {
                let mut buckets = h.buckets(name, tier, now);
                buckets.drain(..buckets.len().saturating_sub(last));
                (name.clone(), buckets)
            })
            .collect();
        (TIERS[tier].step_s, rows)
    });
    // Each series is serialized once here, and the frames are packed from
    // those strings alone.
    let series: Vec<String> = rows
        .iter()
        .map(|(name, buckets)| {
            let buckets: Vec<Value> = buckets
                .iter()
                .map(|b| json!([b.start, b.min, b.avg, b.max, b.count]))
                .collect();
            json!({ "name": name, "buckets": buckets }).to_string()
        })
        .collect();
    for frame in history_frames(step, &series) {
        write_frame(stream, frame.as_bytes()).map_err(ObserverError::Io)?;
    }
    Ok(())
}

/// The body of a History frame: the `series` strings, each one series' JSON,
/// joined into the fixed skeleton with the tier's `step`, and `done` when the
/// frame is the last one (ARCHITECTURE.md, "The wire").
fn history_body(step: u64, series: &[&str], done: bool) -> String {
    let joined = series.join(",");
    if done {
        format!("{{\"step\":{step},\"series\":[{joined}],\"done\":true}}")
    } else {
        format!("{{\"step\":{step},\"series\":[{joined}]}}")
    }
}

/// The History answer's frames: `series` in order, each whole in one frame,
/// packed into frames of at most [`MAX_FRAME`] bytes of body once serialized,
/// the last carrying `done`; a history with no series is one frame with an
/// empty `series` (ARCHITECTURE.md, "The wire").
fn history_frames(step: u64, series: &[String]) -> Vec<String> {
    // A series alone always fits a frame (at most 720 buckets of five
    // numbers, ARCHITECTURE.md, "The wire"), so the byte cap splits a frame;
    // it never drops a series. Every frame is counted as if it carried
    // `done`, the largest body it can have.
    let skeleton = history_body(step, &[], true).len();
    let mut frames = Vec::new();
    let mut chunk: Vec<&str> = Vec::new();
    let mut used = skeleton;
    for text in series {
        let elem = text.len();
        // A new frame starts when this series would push the body past the
        // frame cap.
        if !chunk.is_empty() && used + 1 + elem > MAX_FRAME as usize {
            frames.push(history_body(step, &chunk, false));
            chunk.clear();
            used = skeleton;
        }
        chunk.push(text);
        used = if chunk.len() == 1 {
            skeleton + elem
        } else {
            used + elem + 1
        };
    }
    frames.push(history_body(step, &chunk, true));
    frames
}

/// The body of a follow frame: `lines` as `{"text", "time"}` elements and the
/// entry's `cursor`, as the serializer writes it.
fn follow_body(cursor: &str, lines: &[&Value]) -> String {
    json!({ "lines": lines, "cursor": cursor }).to_string()
}

/// The follow frame bodies of one entry's `shown` lines, each carrying the
/// entry's `time`.
fn follow_frames(shown: &[String], time: Option<u64>, cursor: &str) -> Vec<String> {
    let elems = shown.iter().map(|text| line_element(text, time)).collect();
    element_frames(elems, cursor)
}

/// The follow frame bodies of lines already as their wire elements: frames of
/// at most [`FOLLOW_LINES`] lines, and every body at most [`MAX_FRAME`] bytes
/// once escaped. A line alone always fits (at most 2 048 characters, cut by
/// [`display_lines`]), so the byte cap splits a frame; it never drops a line.
fn element_frames(elems: Vec<Value>, cursor: &str) -> Vec<String> {
    let sizes: Vec<usize> = elems.iter().map(|elem| elem.to_string().len()).collect();
    let skeleton = follow_body(cursor, &[]).len();
    let mut frames = Vec::new();
    let mut chunk: Vec<&Value> = Vec::new();
    let mut used = skeleton;
    for (elem, size) in elems.iter().zip(&sizes) {
        // A new frame starts at the line cap or when this line would push
        // the escaped body past the frame cap.
        if !chunk.is_empty()
            && (chunk.len() >= FOLLOW_LINES || used + 1 + size > MAX_FRAME as usize)
        {
            frames.push(follow_body(cursor, &chunk));
            chunk.clear();
            used = skeleton;
        }
        chunk.push(elem);
        used = if chunk.len() == 1 {
            skeleton + size
        } else {
            used + size + 1
        };
    }
    if !chunk.is_empty() {
        frames.push(follow_body(cursor, &chunk));
    }
    frames
}

/// The body of a tail frame that is not the last: the `lines` already as
/// `{"text", "time"}` elements, as the serializer writes it (ARCHITECTURE.md,
/// LV "The wire").
fn tail_body(lines: &[&Value]) -> String {
    json!({ "lines": lines }).to_string()
}

/// The body of the last tail frame: the `lines`, with the `cursor`,
/// `truncated` and `"done": true`, as the serializer writes it.
fn tail_done_body(lines: &[&Value], cursor: &Value, truncated: bool) -> String {
    json!({
        "lines": lines,
        "cursor": cursor,
        "truncated": truncated,
        "done": true
    })
    .to_string()
}

/// The tail answer's frames: the `lines` in order, packed into frames of at
/// most [`MAX_FRAME`] bytes of body once escaped, the last carrying `cursor`,
/// `truncated` and `done`; an empty answer is one done frame (ARCHITECTURE.md,
/// LV "The wire"). Every frame is packed as if it were the last, the largest
/// body, so no frame goes over the cap. A line alone always fits (at most
/// 2 048 characters, cut by [`display_lines`]), so no frame is empty.
fn tail_frames(lines: &[Value], cursor: &Value, truncated: bool) -> Vec<String> {
    let skeleton = tail_done_body(&[], cursor, truncated).len();
    let mut frames = Vec::new();
    let mut chunk: Vec<&Value> = Vec::new();
    let mut used = skeleton;
    for line in lines {
        let size = line.to_string().len();
        // A new frame starts when this line would push the body past the cap.
        if !chunk.is_empty() && used + 1 + size > MAX_FRAME as usize {
            frames.push(tail_body(&chunk));
            chunk.clear();
            used = skeleton;
        }
        chunk.push(line);
        used = if chunk.len() == 1 {
            skeleton + size
        } else {
            used + size + 1
        };
    }
    frames.push(tail_done_body(&chunk, cursor, truncated));
    frames
}

/// At most `max` connections at once: the dispatcher takes a [`Permit`] per
/// accepted connection and refuses the next when none is free
/// (ARCHITECTURE.md, LV "Bounds").
pub struct ConnLimit {
    used: AtomicUsize,
    max: usize,
}

/// One connection's slot: dropping it gives the slot back.
pub struct Permit<'l> {
    limit: &'l ConnLimit,
}

impl ConnLimit {
    /// A limit of at most `max` connections.
    pub fn new(max: usize) -> Self {
        ConnLimit {
            used: AtomicUsize::new(0),
            max,
        }
    }
    /// Take a slot, None when all `max` are held.
    pub fn try_acquire(&self) -> Option<Permit<'_>> {
        if self.used.fetch_add(1, Ordering::SeqCst) < self.max {
            Some(Permit { limit: self })
        } else {
            self.used.fetch_sub(1, Ordering::SeqCst);
            None
        }
    }
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        self.limit.used.fetch_sub(1, Ordering::SeqCst);
    }
}
