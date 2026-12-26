//! OW5 (`ARCHITECTURE.md`, "The observer on Windows", (5)): the engines' lines
//! for the speeds, read from the instances' log files where there is no
//! journal. A file is one run, named by its first line, the launch line with
//! its wall time; how far it was read is kept with the run, so a file renamed
//! at a restart is the same file. A line's time is, for llama.cpp, the engine's
//! own clock over the start of its process; for Strata, the launcher's stamp in
//! front of it (5b).

#[cfg(test)]
#[path = "engine_files_strata_tests.rs"]
mod strata_tests;
#[cfg(test)]
#[path = "engine_files_tests.rs"]
mod tests;

use super::engine_lines::{Place, Runs, Said};
use super::speeds::{ended, Batch, Feed, Position, Saved};
use pai_core::engine::Engine;
use pai_core::file_log::stamp_us;
use pai_core::speeds::{LLAMA_SPAWN, LLAMA_SPAWN_PORT};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The longest line read; a longer one is skipped.
const LINE_MAX: u64 = 64 * 1024;
/// The most bytes one minute's read takes: the rest waits for the next.
const READ_MAX: u64 = 64 * 1024 * 1024;
/// The most bytes of a file's end the live read takes.
const LIVE_MAX: u64 = 8 * 1024 * 1024;
/// The most child processes of a run whose start is kept.
const PORTS_MAX: usize = 64;
/// The position's cursor: each run holds its own.
const CURSOR: &str = "files";

/// The log of one instance: the current run's file.
#[derive(Debug, Clone)]
pub(super) struct EngineLog {
    pub engine: Engine,
    pub instance: String,
    pub file: PathBuf,
}

/// Where the previous run's file of `file` is.
fn previous(file: &Path) -> PathBuf {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    file.with_file_name(format!("{stem}.previous.log"))
}

/// One minute's read at the wall time `now_s`, into `feed`. A file that cannot
/// be read stops no other; the first failure is the answer.
pub(super) fn read(logs: &[EngineLog], feed: &Feed, now_s: u64) -> io::Result<()> {
    let Saved { position, mut runs } = feed.saved();
    let before = runs.clone();
    let mut series = HashMap::new();
    let mut left = READ_MAX;
    let mut failed = Ok(());
    // The runs whose files are still there, and whether every file was opened.
    let mut there = HashSet::new();
    let mut all_opened = true;
    for log in logs {
        for file in [previous(&log.file), log.file.clone()] {
            let read = Run::open(&file, log, &runs, now_s).and_then(|run| {
                let Some(mut run) = run else {
                    return Ok(true);
                };
                there.insert(run.id.clone());
                let whole = run.read(&mut runs, &mut left, |_, _, said| {
                    if let Said::Ended(e) = said {
                        ended(&mut series, e, now_s);
                    }
                });
                runs.set_place(&run.id, run.place);
                whole
            });
            match read {
                Ok(true) => {}
                // The current file waits until the one before it is read.
                Ok(false) => {
                    all_opened = false;
                    break;
                }
                Err(e) => {
                    failed = failed.and(Err(e));
                    all_opened = false;
                    break;
                }
            }
        }
    }
    // A run is known for as long as its file is there, or the file would be
    // read again from its start: `prune` goes by the launches' times, and the
    // clock may have been set back between two of them.
    if all_opened {
        let mut held = runs.clone();
        runs.prune(now_s);
        held.0.retain(|id, _| there.contains(id));
        runs.0.append(&mut held.0);
    }
    if runs != before {
        feed.put(Some(Batch {
            from: position,
            to: Position {
                cursor: CURSOR.to_string(),
                at_us: now_s.saturating_mul(1_000_000),
            },
            series,
            runs,
        }));
    }
    failed
}

/// The end of every run's file, for the live minutes: what each line says,
/// with its run and time. A log that cannot be read is left out: the minute's
/// read is the one that says it.
pub(super) fn replay(
    logs: &[EngineLog],
    runs: &mut Runs,
    now_s: u64,
    mut said: impl FnMut(&str, u64, Said),
) {
    for log in logs {
        for file in [previous(&log.file), log.file.clone()] {
            if replay_file(&file, log, runs, now_s, &mut said).is_err() {
                break;
            }
        }
    }
}

fn replay_file(
    file: &Path,
    log: &EngineLog,
    runs: &mut Runs,
    now_s: u64,
    said: impl FnMut(&str, u64, Said),
) -> io::Result<()> {
    let Some(mut run) = Run::open(file, log, runs, now_s)? else {
        return Ok(());
    };
    let len = run.lines.get_ref().metadata()?.len();
    run.place.offset = len.saturating_sub(LIVE_MAX);
    if run.place.offset > 0 {
        // From inside a line: what is left of it is no line.
        run.place.offset = run.skip_line()?;
    }
    let mut all = u64::MAX;
    run.read(runs, &mut all, said)?;
    Ok(())
}

/// A run's file, open.
struct Run {
    engine: Engine,
    instance: String,
    id: String,
    launch_us: u64,
    /// The launch line.
    launch: String,
    place: Place,
    now_us: u64,
    lines: BufReader<File>,
}

/// What the first line of a run's file says.
struct Launched {
    id: String,
    launch_us: u64,
    /// The launch line.
    launch: String,
    lines: BufReader<File>,
}

impl Launched {
    /// None when there is no file, and when it does not begin with a launch
    /// that says its time.
    fn open(file: &Path, instance: &str) -> io::Result<Option<Launched>> {
        let file = match File::open(file) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut lines = BufReader::new(file);
        let mut first = Vec::new();
        lines
            .by_ref()
            .take(LINE_MAX)
            .read_until(b'\n', &mut first)?;
        if first.last() != Some(&b'\n') {
            return Ok(None);
        }
        let launch = String::from_utf8_lossy(&first).trim_end().to_string();
        let said: Value = serde_json::from_str(&launch).unwrap_or_default();
        let Some(launch_us) = said["at"].as_u64().filter(|_| said["event"] == "launch") else {
            return Ok(None);
        };
        // An invocation id is letters and digits alone.
        let id = format!("{}{launch_us:x}", instance.replace('-', ""));
        Ok(Some(Launched {
            id,
            launch_us,
            launch,
            lines,
        }))
    }
}

impl Run {
    /// The run of `file`, one of the two of `log`; None when it names no run,
    /// and for a previous one not known while the current one is: it was read
    /// whole, the current file being read only after it.
    fn open(file: &Path, log: &EngineLog, runs: &Runs, now_s: u64) -> io::Result<Option<Run>> {
        let Some(launched) = Launched::open(file, &log.instance)? else {
            return Ok(None);
        };
        let known = runs.place(&launched.id);
        if known.is_none() && file != log.file {
            let current = Launched::open(&log.file, &log.instance)?;
            if current.is_some_and(|current| runs.place(&current.id).is_some()) {
                return Ok(None);
            }
        }
        Ok(Some(Run {
            engine: log.engine,
            instance: log.instance.clone(),
            id: launched.id,
            launch_us: launched.launch_us,
            launch: launched.launch,
            place: known.unwrap_or_default(),
            now_us: now_s.saturating_mul(1_000_000),
            lines: launched.lines,
        }))
    }

    /// The lines from the run's place to the file's end, or until `left` bytes
    /// are used: false then. A line not ended yet waits.
    fn read(
        &mut self,
        runs: &mut Runs,
        left: &mut u64,
        mut said: impl FnMut(&str, u64, Said),
    ) -> io::Result<bool> {
        let instance = self.instance.clone();
        let of = (self.engine.name(), instance.as_str());
        // The run is known from its first line, wherever the read starts.
        runs.line(of, &self.id, self.launch_us, &self.launch);
        self.lines.seek(SeekFrom::Start(self.place.offset))?;
        let mut line = Vec::new();
        // The bytes of a line over the bound read so far.
        let mut over = 0;
        while *left > 0 {
            line.clear();
            let n = self
                .lines
                .by_ref()
                .take(LINE_MAX)
                .read_until(b'\n', &mut line)? as u64;
            *left = left.saturating_sub(n);
            if line.last() != Some(&b'\n') {
                if n < LINE_MAX {
                    return Ok(true);
                }
                over += n;
                continue;
            }
            let whole = over == 0;
            self.place.offset += over + n;
            over = 0;
            let text = String::from_utf8_lossy(&line);
            let text = text.trim_end();
            if !whole || text.starts_with('{') {
                continue;
            }
            let timed = match self.engine {
                Engine::LlamaCpp => self.time(text).map(|at_us| (at_us, text)),
                Engine::Strata => self.stamped(text),
            };
            let Some((at_us, text)) = timed else {
                continue;
            };
            if let Some(s) = runs.line(of, &self.id, at_us, text) {
                said(&self.id, at_us, s);
            }
        }
        Ok(false)
    }

    /// Where the line after the one at the place begins.
    fn skip_line(&mut self) -> io::Result<u64> {
        self.lines.seek(SeekFrom::Start(self.place.offset))?;
        self.lines.skip_until(b'\n')?;
        self.lines.stream_position()
    }

    /// A Strata line's time, its stamp and never later than now, and the text
    /// after it. None for a line with no stamp.
    fn stamped<'a>(&self, line: &'a str) -> Option<(u64, &'a str)> {
        let (stamp, text) = line.split_once(' ')?;
        Some((stamp_us(stamp)?.min(self.now_us), text))
    }

    /// The wall time of a line, never later than now: a clock set back since
    /// the launch would put it in the future. None for a line with no stamp or
    /// of a child whose start is not known.
    fn time(&mut self, line: &str) -> Option<u64> {
        let (start_us, rest) = match line.strip_prefix('[') {
            None => (self.launch_us, line),
            Some(child) => {
                let (port, rest) = child.split_once(']')?;
                let port: u16 = port.trim().parse().ok()?;
                let start = self.place.starts.iter().find(|(p, _)| *p == port)?;
                (start.1, rest)
            }
        };
        let at_us = start_us.saturating_add(stamp(rest)?).min(self.now_us);
        // The router names a child as it starts it.
        if !line.starts_with('[') {
            let port = line
                .split_once(LLAMA_SPAWN)
                .and_then(|(_, rest)| rest.rsplit_once(LLAMA_SPAWN_PORT))
                .and_then(|(_, port)| port.trim().parse::<u16>().ok());
            if let Some(port) = port {
                self.place.starts.retain(|(p, _)| *p != port);
                if self.place.starts.len() >= PORTS_MAX {
                    self.place.starts.remove(0);
                }
                self.place.starts.push((port, at_us));
            }
        }
        Some(at_us)
    }
}

/// The microseconds of the stamp a line begins with, llama.cpp's
/// `<minutes>.<seconds>.<ms>.<us>` since its process started.
fn stamp(line: &str) -> Option<u64> {
    let mut parts = line.split_whitespace().next()?.split('.');
    let mut us: u64 = 0;
    for unit in [60_000_000, 1_000_000, 1000, 1] {
        let n: u64 = parts.next()?.parse().ok()?;
        us = us.checked_add(n.checked_mul(unit)?)?;
    }
    parts.next().is_none().then_some(us)
}
