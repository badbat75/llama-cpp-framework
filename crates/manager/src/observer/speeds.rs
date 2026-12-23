//! SH3 (ARCHITECTURE.md, "The history of the engines' speeds, and the live
//! charts"): the engines' and the gateway's journal lines, read after a cursor
//! on a thread of their own and folded into sums; the committer writes them
//! with the cursor in the transaction of its minute (`store.rs`). An answer
//! counts from one source: its engine's lines when the instance's newest run
//! speaks for itself (`engine_lines.rs`), else the gateway's line. No
//! request's text is kept.

use super::engine_lines::{self, Runs};
use super::runtime::BoundedLines;
use super::store::{self, Outcome};
use pai_core::speeds::{spread, Answer, Sums, TIERS};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

/// Seconds between two reads.
const READ_EVERY: Duration = Duration::from_secs(60);
/// How long the reader of a killed child may take to hand over what it read.
const PICKUP: Duration = Duration::from_secs(1);
/// The most series held, in a batch and in the store.
pub const SERIES_MAX: usize = 128;
/// The gateway's unit, whose lines are its requests'.
const GATEWAY_UNIT: &str = "private-ai-gateway.service";
/// The most characters of a served name.
pub const NAME_MAX_CHARS: usize = 128;

/// The journal read: the program is `journalctl` in the role; a test names
/// another, `prefix` going before the argv.
pub struct JournalReader {
    pub program: PathBuf,
    pub prefix: Vec<String>,
    pub max_entries: usize,
    pub kill_after: Duration,
    pub line_max: usize,
}

/// Where the sums go up to: the last line's cursor and its time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Position {
    pub cursor: String,
    pub at_us: u64,
}

/// One series of a batch: a configuration on an instance.
#[derive(Debug, Default)]
pub(super) struct Series {
    pub engine: &'static str,
    pub name: String,
    pub first_s: u64,
    pub last_s: u64,
    /// By (tier, start of the step).
    pub sums: BTreeMap<(usize, u64), Sums>,
    /// The second of each answer whose values differ from the ones before it
    /// in this batch, with them, oldest first (SH7), and the sums of the
    /// answers since that name their settings (SH10).
    pub values: Vec<(u64, Values, Sums)>,
}

/// The engine version and the settings hash an answer's line says.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Values {
    pub engine_version: Option<String>,
    pub settings: Option<String>,
}

impl Values {
    /// These, with `before`'s where an answer says none: a line with no value
    /// is no change.
    pub(super) fn over(self, before: &Values) -> Values {
        Values {
            engine_version: self
                .engine_version
                .or_else(|| before.engine_version.clone()),
            settings: self.settings.or_else(|| before.settings.clone()),
        }
    }
}

/// What one read found: the series by (configuration, instance), read after
/// `from` and ending at `to`, and the engines' runs as they are there.
pub(super) struct Batch {
    pub from: Option<Position>,
    pub to: Position,
    pub series: HashMap<(String, String), Series>,
    pub runs: Runs,
}

/// What the store holds beside the sums: how far they go, and the runs there.
#[derive(Debug, Clone, Default)]
pub(super) struct Saved {
    pub position: Option<Position>,
    pub runs: Runs,
}

#[derive(Default)]
struct State {
    /// What the store holds, as last seen.
    saved: Saved,
    batch: Option<Batch>,
    /// One line for a streak of failed reads.
    streak: store::StreakLog,
}

/// The handoff between the reading thread and the committer.
pub struct Feed(Mutex<State>);

impl Feed {
    /// The feed over the store in `dir`, at the position saved there.
    pub fn new(dir: &Path) -> Self {
        Feed(Mutex::new(State {
            saved: store::speed_saved(dir),
            batch: None,
            streak: store::StreakLog::new(),
        }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The batch waiting to be written, taken: a failed commit reads again.
    pub(super) fn take(&self) -> Option<Batch> {
        self.state().batch.take()
    }

    /// What the store holds after a commit.
    pub(super) fn set_saved(&self, saved: Saved) {
        self.state().saved = saved;
    }
}

/// The reading thread: at once, then once a minute, until the process ends.
pub fn start(reader: JournalReader, feed: Arc<Feed>) {
    std::thread::spawn(move || loop {
        let now_s = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        read(&reader, &feed, now_s);
        std::thread::sleep(READ_EVERY);
    });
}

/// One minute's read at the wall time `now_s`.
pub fn read(reader: &JournalReader, feed: &Feed, now_s: u64) {
    let Saved {
        position: from,
        runs,
    } = feed.state().saved.clone();
    // A saved time past now is a clock set ahead and since corrected: it
    // counts as now, or every line would be skipped until the clock passed it.
    let now_us = now_s.saturating_mul(1_000_000);
    if let Some(p) = from.as_ref().filter(|p| p.at_us > now_us) {
        let to = Position {
            cursor: p.cursor.clone(),
            at_us: now_us,
        };
        feed.state().batch = Some(Batch {
            from,
            to,
            series: HashMap::new(),
            runs,
        });
        return;
    }
    let since = |p: &Position| format!("--since=@{}", p.at_us / 1_000_000);
    let start = match &from {
        None => "--since=-30d".to_string(),
        Some(p) if super::valid_cursor(&p.cursor) => format!("--after-cursor={}", p.cursor),
        Some(p) => since(p),
    };
    let mut read = run(reader, &start, from.clone(), runs.clone(), now_s);
    // A cursor journalctl refuses: the saved time stands in for it.
    if let (Err(_), Some(p)) = (&read, &from) {
        read = run(reader, &since(p), from.clone(), runs, now_s);
    }
    let mut state = feed.state();
    match read {
        Ok(batch) => {
            state.streak.note(&Outcome::Committed, "");
            if batch.is_some() {
                state.batch = batch;
            }
        }
        // The streak says whether this is its first; the line is the read's
        // own, with the reason and nothing the journal holds.
        Err(reason) => {
            if state.streak.note(&Outcome::Failed, &reason).is_some() {
                eprintln!(
                    "{}",
                    crate::strings::fill("observer-journal-failed", &[&reason])
                );
            }
        }
    }
}

/// One child: its batch, None when it gave no new line; why, when it could not
/// start or ended with a failure of its own. A child killed at the time or
/// entry bound keeps what it wrote.
fn run(
    reader: &JournalReader,
    start: &str,
    from: Option<Position>,
    runs: Runs,
    now_s: u64,
) -> Result<Option<Batch>, String> {
    let child = Command::new(&reader.program)
        .args(&reader.prefix)
        // The identifiers, not the units: naming units with a pattern lists
        // every unit of the journal. The unit of a line says whose it is.
        .args([
            "SYSLOG_IDENTIFIER=pai-manager",
            "SYSLOG_IDENTIFIER=pai-gateway",
            // Without it a long message, a launch line's, reads as null.
            "--all",
            "-o",
            "json",
            "--output-fields=MESSAGE,_SYSTEMD_UNIT,_SYSTEMD_INVOCATION_ID",
            "--no-pager",
            "-q",
            start,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = child.map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().expect("the child's stdout is piped");
    let (max_entries, line_max) = (reader.max_entries, reader.line_max);
    let (tx, rx) = mpsc::channel();
    let at = Instant::now();
    std::thread::spawn(move || {
        let _ = tx.send(fold(stdout, from, runs, now_s, max_entries, line_max));
    });
    let folded = rx.recv_timeout(reader.kill_after).ok();
    // A child whose output ended on its own is waited for, so its exit
    // status is its own.
    let mut status = None;
    if matches!(folded, Some((_, false))) {
        loop {
            match child.try_wait() {
                Ok(None) if at.elapsed() < reader.kill_after => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Ok(done) => break status = done,
                Err(_) => break,
            }
        }
    }
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some(failed) = status.filter(|s| !s.success()) {
        return Err(failed.to_string());
    }
    let folded = folded.or_else(|| rx.recv_timeout(PICKUP).ok());
    Ok(folded.and_then(|(batch, _)| batch))
}

/// The lines of `stdout` from `from` on and not later than now, at most
/// `max_entries` of them; true when that bound ended the read.
fn fold(
    stdout: ChildStdout,
    from: Option<Position>,
    mut runs: Runs,
    now_s: u64,
    max_entries: usize,
    line_max: usize,
) -> (Option<Batch>, bool) {
    let after_us = from.as_ref().map_or(0, |p| p.at_us);
    let now_us = now_s.saturating_mul(1_000_000);
    let mut lines = BoundedLines::new(BufReader::new(stdout), line_max);
    let mut series = HashMap::new();
    let mut to: Option<Position> = None;
    let mut taken = 0;
    let mut line = String::new();
    while taken < max_entries {
        line.clear();
        if matches!(lines.read_line(&mut line), Ok(0) | Err(_)) {
            break;
        }
        let Ok(entry) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let cursor = entry["__CURSOR"].as_str();
        let at_us = entry["__REALTIME_TIMESTAMP"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok());
        let (Some(cursor), Some(at_us)) = (cursor, at_us) else {
            continue;
        };
        // The journal does not always honour a cursor, so the time decides;
        // a line of the future is never the position. The lines of an
        // engine's answer can share their time, so at the saved time only the
        // saved line and a gateway's line, an answer by itself, are left out.
        // A journal that lacks the saved line and gives back a whole answer of
        // that very microsecond would count it twice: accepted as negligible.
        let unit = entry["_SYSTEMD_UNIT"].as_str();
        let read = from.as_ref().is_some_and(|p| p.cursor == cursor)
            || at_us < after_us
            || (at_us == after_us && unit == Some(GATEWAY_UNIT));
        if read || at_us > now_us || !super::valid_cursor(cursor) {
            continue;
        }
        taken += 1;
        let at_max = to.as_ref().map_or(after_us, |p| p.at_us).max(at_us);
        to = Some(Position {
            cursor: cursor.to_string(),
            at_us: at_max,
        });
        // The unit, never the identifier, says whose a line is: any local
        // program can choose the second.
        let (Some(unit), Some(message)) = (unit, entry["MESSAGE"].as_str()) else {
            continue;
        };
        if unit == GATEWAY_UNIT {
            add(&mut series, &runs, message, at_us, now_s);
        } else if let Some(instance) = engine_lines::instance_of(unit) {
            let id = entry["_SYSTEMD_INVOCATION_ID"].as_str().unwrap_or("");
            if let Some(e) = runs.line(instance, id, at_us, message) {
                let key = (e.config, e.instance);
                count(
                    &mut series,
                    key,
                    e.engine,
                    &e.name,
                    e.values,
                    &e.answer,
                    now_s,
                );
            }
        }
    }
    runs.prune(now_s);
    let batch = to.map(|to| Batch {
        from,
        to,
        series,
        runs,
    });
    (batch, taken >= max_entries)
}

/// Whether `text` may be stored as a name or a version.
pub(super) fn valid_said(text: &str) -> bool {
    !text.is_empty()
        && text.chars().count() <= NAME_MAX_CHARS
        && !text.chars().any(char::is_control)
}

/// One message of the gateway into the batch, when it is the line of a good
/// answer of an instance that does not report its own.
fn add(
    all: &mut HashMap<(String, String), Series>,
    runs: &Runs,
    message: &str,
    end_us: u64,
    now_s: u64,
) {
    let Ok(m) = serde_json::from_str::<Value>(message) else {
        return;
    };
    if m["event"] != "request" || m["outcome"] != "done" {
        return;
    }
    let (Some(config), Some(backend), Some(name), Some(ms)) = (
        m["config"].as_str(),
        m["backend"].as_str(),
        m["model"].as_str(),
        m["ms"].as_u64(),
    ) else {
        return;
    };
    let Some((engine, instance)) = ["llama.cpp", "strata"].into_iter().find_map(|engine| {
        let id = backend.strip_prefix(engine)?.strip_prefix('-')?;
        Some((engine, id))
    }) else {
        return;
    };
    if !pai_core::ids::is_generated_id(config)
        || !pai_core::paths::valid_instance_id(instance)
        || name.chars().count() > NAME_MAX_CHARS
        || name.chars().any(char::is_control)
        || runs.speaks(engine, instance)
    {
        return;
    }
    let answer = Answer {
        end_us,
        ms,
        prompt_n: m["prompt_n"].as_u64(),
        prompt_ms: m["prompt_ms"].as_f64(),
        cache_n: m["cache_n"].as_u64(),
        predicted_n: m["predicted_n"].as_u64(),
        predicted_ms: m["predicted_ms"].as_f64(),
    };
    let said = Values {
        engine_version: m["engine_version"]
            .as_str()
            .filter(|v| valid_said(v))
            .map(str::to_string),
        settings: m["settings"]
            .as_str()
            .filter(|s| pai_core::ids::is_generated_id(s))
            .map(str::to_string),
    };
    let key = (config.to_string(), instance.to_string());
    count(all, key, engine, name, said, &answer, now_s);
}

/// One good answer into its series of the batch.
fn count(
    all: &mut HashMap<(String, String), Series>,
    key: (String, String),
    engine: &'static str,
    name: &str,
    said: Values,
    answer: &Answer,
    now_s: u64,
) {
    let end_s = answer.end_us / 1_000_000;
    // The bound holds within a batch too: the most silent series gives way.
    if all.len() >= SERIES_MAX && !all.contains_key(&key) {
        let silent = all.iter().min_by_key(|(_, s)| s.last_s);
        if let Some(silent) = silent.map(|(key, _)| key.clone()) {
            all.remove(&silent);
        }
    }
    let series = all.entry(key).or_insert_with(|| Series {
        first_s: end_s,
        ..Series::default()
    });
    series.engine = engine;
    series.name = name.to_string();
    let named = said.settings.is_some();
    if said != Values::default() {
        let before = series.values.last().map(|(_, v, _)| v.clone());
        let now = said.over(before.as_ref().unwrap_or(&Values::default()));
        if before.as_ref() != Some(&now) {
            series.values.push((end_s, now, Sums::default()));
        }
    }
    if let Some((_, _, sums)) = series.values.last_mut().filter(|_| named) {
        // The answer whole, as its steps add up to it.
        for step in spread(answer, TIERS[TIERS.len() - 1].step_s).into_values() {
            *sums += step;
        }
    }
    series.first_s = series.first_s.min(end_s);
    series.last_s = series.last_s.max(end_s);
    fold_answer(&mut series.sums, answer, now_s);
}

/// `answer` into `sums`, by (tier, start of the step): each tier's steps that
/// are within its life at `now_s`.
pub fn fold_answer(sums: &mut BTreeMap<(usize, u64), Sums>, answer: &Answer, now_s: u64) {
    for (tier, t) in TIERS.iter().enumerate() {
        let oldest = store::oldest_start(t, now_s);
        for (start, step) in spread(answer, t.step_s) {
            if start >= oldest {
                *sums.entry((tier, start)).or_default() += step;
            }
        }
    }
}
