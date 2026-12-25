//! SH11e (`ARCHITECTURE.md` (11)(e)): the last 5 minutes, made when asked from
//! the engines' and the gateway's journal lines, over the runs the store holds.
//! Nothing is written. One read, or its failure, serves everybody for 4 s.

use super::bounded_lines::BoundedLines;
#[cfg(any(windows, all(test, target_os = "linux")))]
use super::engine_files::EngineLog;
use super::engine_lines::{self, Ended, Progress, Runs, Said};
use super::history::Phase;
use super::speeds::{self, JournalReader, GATEWAY_UNIT};
use super::store;
use pai_core::speeds::{overlap, spread, Answer, Step};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::ChildStdout;
use std::sync::{Arc, Mutex};

pub(super) const STEP_S: u64 = 5;
pub(super) const PLACES: usize = 60;
const WINDOW: Step = Step {
    step_s: STEP_S,
    steps: PLACES as u64,
};
/// The seconds of journal asked for: the window and what led into it.
const READ_S: u64 = 360;
/// The seconds one read serves.
const SHARED_S: u64 = 4;

/// What one place of one series holds.
#[derive(Default, Clone, Copy)]
pub(super) struct Place {
    pub prompt: Phase,
    pub generation: Phase,
}

pub(super) struct Series {
    pub engine: &'static str,
    pub name: String,
    pub places: [Place; PLACES],
}

/// What one read made.
pub(super) struct Window {
    pub start: u64,
    /// By (configuration, instance): those with a point.
    pub series: BTreeMap<(String, String), Series>,
    pub runs: Runs,
    /// The instances not being read, as the store holds them: what the replay
    /// reads of the last minutes does not clear one.
    pub unread: Vec<String>,
}

/// When the last read was made, on the monotonic clock, and what it gave.
type Last = Option<(u64, Option<Arc<Window>>)>;

/// The engines' log files at this moment; None when they cannot be named.
#[cfg(any(windows, all(test, target_os = "linux")))]
pub(super) type Logs = Box<dyn Fn() -> Option<Vec<EngineLog>> + Send + Sync>;

/// Where the engines' lines are.
enum Source {
    Journal(JournalReader),
    /// OW5: Windows.
    #[cfg(any(windows, all(test, target_os = "linux")))]
    Files(Logs),
}

/// The maker of the live answers.
pub struct Live {
    source: Source,
    last: Mutex<Last>,
}

impl Live {
    pub fn new(reader: JournalReader) -> Live {
        Live {
            source: Source::Journal(reader),
            last: Mutex::new(None),
        }
    }

    #[cfg(any(windows, all(test, target_os = "linux")))]
    pub(super) fn of_files(logs: Logs) -> Live {
        Live {
            source: Source::Files(logs),
            last: Mutex::new(None),
        }
    }

    /// The window at the wall time `now_s`, or the one read less than 4 s
    /// before on the clock `mono_s`; None when the journal was not read.
    pub(super) fn window(&self, dir: &Path, now_s: u64, mono_s: u64) -> Option<Arc<Window>> {
        // Held over the read, so readers at once share one child.
        let mut last = self
            .last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((at, window)) = last.as_ref() {
            if mono_s.saturating_sub(*at) < SHARED_S {
                return window.clone();
            }
        }
        let window = self.read(dir, now_s).map(Arc::new);
        *last = Some((mono_s, window.clone()));
        window
    }

    fn read(&self, dir: &Path, now_s: u64) -> Option<Window> {
        let runs = store::speed_read(dir)?.runs;
        let unread = runs.unread().into_iter().map(str::to_string).collect();
        #[cfg_attr(not(any(windows, test)), allow(unused_mut))]
        let mut fold = Fold {
            window: Window {
                start: store::oldest_start(&WINDOW, now_s),
                series: BTreeMap::new(),
                runs,
                unread,
            },
            requests: HashMap::new(),
        };
        let since_s = now_s.saturating_sub(READ_S);
        // Linux has the journal alone.
        #[allow(clippy::infallible_destructuring_match)]
        let reader = match &self.source {
            Source::Journal(reader) => reader,
            #[cfg(any(windows, all(test, target_os = "linux")))]
            Source::Files(logs) => {
                let mut runs = std::mem::take(&mut fold.window.runs);
                super::engine_files::replay(&logs()?, &mut runs, now_s, |id, at_us, said| {
                    // An older line only says what the runs are.
                    if at_us / 1_000_000 >= since_s {
                        fold.said(id, at_us, said);
                    }
                })
                .ok()?;
                fold.window.runs = runs;
                return Some(fold.window);
            }
        };
        let line_max = reader.line_max;
        let since = format!("--since=@{since_s}");
        // Past the bound journalctl gives the newest lines.
        let newest = format!("--lines={}", reader.max_entries);
        let child = speeds::child(reader, &[&since, &newest], move |stdout| {
            (fold.lines(stdout, line_max), false)
        })
        .ok()?;
        // The lines come oldest first: a stopped read lacks the newest.
        child.status.filter(|s| s.success())?;
        child.folded.map(|(window, _)| window)
    }
}

/// How far one phase of a request under way has been laid.
#[derive(Default, Clone, Copy)]
struct Mark {
    /// The last count, and llama.cpp's seconds for it or Strata's time of its
    /// last change.
    last: Option<(u64, f64)>,
    /// The tokens and seconds no longer to be laid at the ending.
    tokens: u64,
    seconds: f64,
}

/// What a line adds: `tokens` over the `seconds` before its time.
type Added = Option<(u64, f64)>;

impl Mark {
    /// llama.cpp: the tokens so far over the seconds it says they took. A
    /// first line of a request begun before the window only sets the base.
    fn timed(&mut self, tokens: u64, seconds: f64, at_s: f64, start_s: f64) -> Added {
        let added = match self.last {
            Some((n, s)) => Some((tokens.saturating_sub(n), seconds - s)),
            None => (at_s - seconds >= start_s).then_some((tokens, seconds)),
        };
        self.last = Some((tokens, seconds));
        (self.tokens, self.seconds) = (tokens, seconds);
        added
    }

    /// Strata: a count alone, so the seconds are those since it last changed.
    /// The first count, and one lower than before, only set the base.
    fn counted(&mut self, tokens: u64, at_s: f64) -> Added {
        let before = self.last;
        if before.is_some_and(|(n, _)| n == tokens) {
            return None;
        }
        self.last = Some((tokens, at_s));
        let (n, since) = before.filter(|(n, _)| *n < tokens)?;
        let added = (tokens - n, at_s - since);
        self.tokens += added.0;
        self.seconds += added.1;
        Some(added)
    }

    /// What of the phase's own figures is still to be laid.
    fn rest(&self, tokens: u64, seconds: f64) -> (u64, f64) {
        (tokens.saturating_sub(self.tokens), seconds - self.seconds)
    }
}

/// The two phases of a request under way.
#[derive(Default, Clone, Copy)]
struct Request {
    read: Mark,
    written: Mark,
}

type Pick = fn(&mut Place) -> &mut Phase;

struct Fold {
    window: Window,
    /// By (run, request).
    requests: HashMap<(String, String), Request>,
}

impl Fold {
    fn lines(mut self, stdout: ChildStdout, line_max: usize) -> Window {
        let mut lines = BoundedLines::new(BufReader::new(stdout), line_max);
        let mut line = String::new();
        loop {
            line.clear();
            if matches!(lines.read_line(&mut line), Ok(0) | Err(_)) {
                return self.window;
            }
            self.line(&line);
        }
    }

    fn line(&mut self, line: &str) {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let at_us = entry["__REALTIME_TIMESTAMP"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok());
        let (Some(at_us), Some(unit), Some(message)) = (
            at_us,
            entry["_SYSTEMD_UNIT"].as_str(),
            entry["MESSAGE"].as_str(),
        ) else {
            return;
        };
        if unit == GATEWAY_UNIT {
            self.gateway(message, at_us);
        } else if let Some(instance) = engine_lines::instance_of(unit) {
            let id = entry["_SYSTEMD_INVOCATION_ID"].as_str().unwrap_or("");
            if let Some(said) = self.window.runs.line(instance, id, at_us, message) {
                self.said(id, at_us, said);
            }
        }
    }

    /// What a line of the run `id` says of a request.
    fn said(&mut self, id: &str, at_us: u64, said: Said) {
        match said {
            Said::Progress(p) => self.progress(id, at_us, &p),
            Said::Ended(e) => self.ended(id, &e),
        }
    }

    /// An answer of a run that does not report its own, whole.
    fn gateway(&mut self, message: &str, end_us: u64) {
        let Some(g) = speeds::gateway_answer(message, end_us) else {
            return;
        };
        if self.window.runs.speaks(g.engine, &g.instance) {
            return;
        }
        for (start, sums) in spread(&g.answer, STEP_S) {
            let key = (&g.config, &g.instance);
            let phases = [
                (sums.prompt_tokens, sums.prompt_s),
                (sums.gen_tokens, sums.gen_s),
            ];
            if phases.iter().all(|(_, seconds)| *seconds <= 0.0) {
                continue;
            }
            if let Some(place) = self.place(key, g.engine, &g.name, start) {
                for (phase, (tokens, seconds)) in [&mut place.prompt, &mut place.generation]
                    .into_iter()
                    .zip(phases)
                {
                    phase.tokens += tokens;
                    phase.seconds += seconds;
                }
            }
        }
    }

    fn progress(&mut self, run: &str, at_us: u64, p: &Progress) {
        let at_s = at_us as f64 / 1e6;
        let start_s = self.window.start as f64;
        let key = (run.to_string(), p.request.clone());
        let request = self.requests.entry(key).or_default();
        let read = p.read.and_then(|(n, seconds)| match seconds {
            Some(seconds) => request.read.timed(n, seconds, at_s, start_s),
            None => request.read.counted(n, at_s),
        });
        let written = p.written.and_then(|(n, seconds)| match seconds {
            Some(seconds) => request.written.timed(n, seconds, at_s, start_s),
            // Its time starts at the last line with nothing written.
            None if n == 0 => {
                request.written.last = Some((0, at_s));
                None
            }
            None => request.written.counted(n, at_s),
        });
        let of = (&p.config, &p.instance);
        self.lay(of, p.engine, &p.name, read, at_us, |p| &mut p.prompt);
        self.lay(of, p.engine, &p.name, written, at_us, |p| &mut p.generation);
    }

    /// What remains of the answer's own figures, just before each phase's end.
    fn ended(&mut self, run: &str, e: &Ended) {
        let request = self
            .requests
            .remove(&(run.to_string(), e.request.clone()))
            .unwrap_or_default();
        let a: &Answer = &e.answer;
        if spread(a, STEP_S).values().any(|s| s.untimed > 0) {
            return;
        }
        let writing_us = (a.predicted_ms.unwrap_or(0.0).max(0.0) * 1000.0) as u64;
        let read = a
            .prompt_n
            .zip(a.prompt_ms)
            .map(|(n, ms)| request.read.rest(n, ms / 1000.0));
        // The first token is the reading's, as in the history.
        let written = a
            .predicted_n
            .zip(a.predicted_ms)
            .map(|(n, ms)| request.written.rest(n.saturating_sub(1), ms / 1000.0));
        let of = (&e.config, &e.instance);
        let gen_from = a.end_us.saturating_sub(writing_us);
        self.lay(of, e.engine, &e.name, read, gen_from, |p| &mut p.prompt);
        self.lay(of, e.engine, &e.name, written, a.end_us, |p| {
            &mut p.generation
        });
    }

    /// `added` over the seconds that end at `end_us`; tokens over no time have
    /// no speed.
    fn lay(
        &mut self,
        key: (&String, &String),
        engine: &'static str,
        name: &str,
        added: Added,
        end_us: u64,
        pick: Pick,
    ) {
        let Some((tokens, seconds)) = added.filter(|(n, s)| *n > 0 && *s > 0.0) else {
            return;
        };
        let from_us = end_us.saturating_sub((seconds * 1e6).round() as u64);
        // Only what is in the window is walked, with its share of the tokens.
        let start_us = self.window.start * 1_000_000;
        let (from_in, end_in) = (
            from_us.max(start_us),
            end_us.min(start_us + WINDOW.step_s * WINDOW.steps * 1_000_000),
        );
        if end_in <= from_in {
            return;
        }
        let tokens = tokens as f64 * (end_in - from_in) as f64 / (end_us - from_us) as f64;
        overlap(from_in, end_in, STEP_S, |start, part, secs| {
            if let Some(place) = self.place(key, engine, name, start) {
                let phase = pick(place);
                phase.tokens += tokens * part;
                phase.seconds += secs;
            }
        });
    }

    /// The place of the step at `start`, when it is in the window.
    fn place(
        &mut self,
        (config, instance): (&String, &String),
        engine: &'static str,
        name: &str,
        start: u64,
    ) -> Option<&mut Place> {
        let at = usize::try_from(start.checked_sub(self.window.start)? / STEP_S).ok()?;
        if at >= PLACES {
            return None;
        }
        let series = self
            .window
            .series
            .entry((config.clone(), instance.clone()))
            .or_insert_with(|| Series {
                engine,
                name: name.to_string(),
                places: [Place::default(); PLACES],
            });
        series.places.get_mut(at)
    }
}
