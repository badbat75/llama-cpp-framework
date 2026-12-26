//! ST2: Strata's log files read for the speeds: each line's time is the stamp
//! the launcher wrote in front of it.

use super::*;
use crate::observer::engine_lines::Run as KnownRun;
use crate::observer::live::Live;
use pai_core::engine::Engine;
use pai_core::file_log::stamp_text;
use pai_core::speeds::Sums;
use serde_json::json;
use std::io::Write;

const NOW_S: u64 = 1_800_000_000;
/// The engine's launch, 100 s before now.
const LAUNCH_US: u64 = (NOW_S - 100) * 1_000_000;
const CONFIG: &str = "17bb7add";
const ID: &str = "a1b2c3d4";

struct Node {
    dir: tempfile::TempDir,
    feed: Feed,
}

impl Node {
    fn new() -> Node {
        let dir = tempfile::tempdir().unwrap();
        let feed = Feed::new(dir.path());
        Node { dir, feed }
    }

    fn file(&self) -> PathBuf {
        self.dir.path().join(format!("strata@{ID}.log"))
    }

    fn logs(&self) -> Vec<EngineLog> {
        vec![EngineLog {
            engine: Engine::Strata,
            instance: ID.into(),
            file: self.file(),
        }]
    }

    fn write(&self, text: &str) {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.file())
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    fn restart_instance(&self) {
        std::fs::rename(self.file(), previous(&self.file())).unwrap();
    }

    /// The observer starts again with what the store keeps of the runs.
    fn restart_observer(&mut self) {
        let mut saved = self.feed.saved();
        for run in saved.runs.0.values_mut() {
            let kept = KnownRun::stored(run.instance.clone(), run.engine, run.last_s, &run.state());
            *run = kept.expect("a stored run reads back");
        }
        self.feed = Feed::new(self.dir.path());
        self.feed.set_saved(saved);
    }

    /// One minute's read, committed; what it counted.
    fn batch(&self, now_s: u64) -> Option<Batch> {
        read(&self.logs(), &self.feed, now_s).unwrap();
        let batch = self.feed.take()?;
        self.feed.set_saved(Saved {
            position: Some(batch.to.clone()),
            runs: batch.runs.clone(),
        });
        Some(batch)
    }

    fn answers(&self, now_s: u64) -> u64 {
        self.batch(now_s).map_or(0, |b| all(&b).answers)
    }
}

fn all(batch: &Batch) -> Sums {
    let mut sums = Sums::default();
    for series in batch.series.values() {
        for ((tier, _), step) in &series.sums {
            if *tier == 0 {
                sums += *step;
            }
        }
    }
    sums
}

/// The launch line is the file's first and carries no stamp.
fn launch(at_us: u64) -> String {
    format!(
        "{{\"event\":\"launch\",\"at\":{at_us},\"version\":\"1.2.0\",\"models\":[{{\"config\":\"{CONFIG}\",\
         \"settings\":\"df4f53c2\",\"use\":\"text\",\"name\":\"swift\"}}]}}\n"
    )
}

fn speeds(event: serde_json::Value) -> String {
    format!("[strata] speeds {event}\n")
}

/// A line as the launcher writes it, read at `before_s` seconds before now.
fn at(before_s: u64, text: &str) -> String {
    let us = (NOW_S - before_s) * 1_000_000 + 123_456;
    format!("{} {text}", stamp_text(us).unwrap())
}

fn start() -> String {
    at(99, &speeds(json!({"event": "start"})))
}

fn ended() -> String {
    speeds(
        json!({"event": "end", "id": "0a1b2c3d4e5f", "finish": "stop",
        "prompt_n": 900, "prompt_ms": 3000.0, "cache_n": 100,
        "predicted_n": 101, "predicted_ms": 10000.0}),
    )
}

#[test]
fn st2_a_strata_answer_counts_at_its_stamps_time() {
    let node = Node::new();
    node.write(&(launch(LAUNCH_US) + &start() + &at(60, &ended()) + &at(20, &ended())));
    let batch = node.batch(NOW_S).expect("a batch");
    let series = &batch.series[&(CONFIG.to_string(), ID.to_string())];
    assert_eq!((series.engine, series.name.as_str()), ("strata", "swift"));
    assert_eq!((series.first_s, series.last_s), (NOW_S - 60, NOW_S - 20));
    let sums = all(&batch);
    assert_eq!((sums.answers, sums.prompt_tokens.round()), (2, 1800.0));
}

#[test]
fn st2_a_strata_file_is_counted_once_across_a_rename_and_an_observer_restart() {
    let mut node = Node::new();
    node.write(&(launch(LAUNCH_US) + &start() + &at(80, &ended())));
    assert_eq!(node.answers(NOW_S), 1);
    node.write(&at(70, &ended()));
    node.restart_instance();
    node.restart_observer();
    node.write(&(launch(LAUNCH_US + 50_000_000) + &start() + &at(40, &ended())));
    assert_eq!(node.answers(NOW_S), 2);
    node.restart_observer();
    assert_eq!(node.answers(NOW_S + 60), 0);
    // The run survives the restart with its `speeds` start line seen.
    node.write(&at(30, &ended()));
    assert_eq!(node.answers(NOW_S + 120), 1);
}

#[test]
fn st2_strata_progress_lines_give_the_live_points() {
    let node = Node::new();
    let progress = |read: u64, generated: u64| {
        speeds(json!({"event": "progress", "id": "r1", "prompt_read": read,
            "generated": generated}))
    };
    node.write(
        &(launch(LAUNCH_US)
            + &start()
            + &at(50, &progress(100, 0))
            + &at(48, &progress(600, 0))
            + &at(46, &progress(600, 40))),
    );
    let logs = node.logs();
    let live = Live::of_files(Box::new(move || Some(logs.clone())));
    let window = live.window(node.dir.path(), NOW_S, 0).expect("read");
    let (key, series) = window.series.iter().next().expect("a point");
    assert_eq!((key.0.as_str(), series.engine), (CONFIG, "strata"));
    let read: f64 = series.places.iter().map(|p| p.prompt.tokens).sum();
    let written: f64 = series.places.iter().map(|p| p.generation.tokens).sum();
    assert_eq!((read.round(), written.round()), (500.0, 40.0));
}

/// Three progress lines of one request: 500 tokens read, 40 written.
fn progressing() -> String {
    let progress = |read: u64, generated: u64| {
        speeds(json!({"event": "progress", "id": "r1", "prompt_read": read,
            "generated": generated}))
    };
    at(50, &progress(100, 0)) + &at(48, &progress(600, 0)) + &at(46, &progress(600, 40))
}

/// The tokens read and written in the live minutes of `logs`, over the store
/// in `dir`.
fn live_tokens(logs: Vec<EngineLog>, dir: &Path) -> (f64, f64) {
    let live = Live::of_files(Box::new(move || Some(logs.clone())));
    let window = live.window(dir, NOW_S, 0).expect("a window");
    let places = || window.series.values().flat_map(|s| s.places.iter());
    let read: f64 = places().map(|p| p.prompt.tokens).sum();
    let written: f64 = places().map(|p| p.generation.tokens).sum();
    (read.round(), written.round())
}

#[test]
fn st2_a_log_that_cannot_be_read_leaves_the_others_their_live_points() {
    let node = Node::new();
    node.write(&(launch(LAUNCH_US) + &start() + &progressing()));
    // A directory where a log should be: it cannot be read as a file.
    let bad = node.dir.path().join("strata@deadbeef.log");
    std::fs::create_dir(&bad).unwrap();
    let mut logs = vec![EngineLog {
        engine: Engine::LlamaCpp,
        instance: "deadbeef".into(),
        file: bad,
    }];
    logs.extend(node.logs());
    assert_eq!(live_tokens(logs, node.dir.path()), (500.0, 40.0));
}

/// The `speeds` start line is past the end the live read takes: that the run
/// spoke is known from the store.
#[test]
fn st2_a_strata_log_over_the_live_limit_still_gives_its_live_points() {
    let node = Node::new();
    node.write(&(launch(LAUNCH_US) + &start()));
    let feed = std::sync::Arc::new(Feed::new(node.dir.path()));
    read(&node.logs(), &feed, NOW_S).unwrap();
    let mut committer =
        crate::observer::store::Committer::new(node.dir.path(), 0).with_speeds(feed);
    // Never stepped: the commit is the speeds' alone.
    let sampler = crate::observer::sampler::Sampler::with_reader(
        PathBuf::new(),
        Box::new(|_, _| unreachable!("the sampler is not stepped")),
    );
    let outcome = committer.tick(&sampler, NOW_S);
    assert_eq!(outcome, crate::observer::store::Outcome::Committed);

    let filler = at(70, &format!("{}\n", "x".repeat(1000)));
    node.write(&filler.repeat((LIVE_MAX as usize / filler.len()) + 100));
    node.write(&progressing());
    assert!(std::fs::metadata(node.file()).unwrap().len() > LIVE_MAX);

    // With no store the start line is not seen: the file is over the limit.
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(live_tokens(node.logs(), empty.path()), (0.0, 0.0));
    assert_eq!(live_tokens(node.logs(), node.dir.path()), (500.0, 40.0));
}

/// The same lines count with a launch line, and not without one.
#[test]
fn st2_a_strata_file_with_no_launch_line_gives_nothing() {
    let lines = start() + &at(20, &ended());
    let without = Node::new();
    without.write(&lines);
    assert_eq!(without.answers(NOW_S), 0);
    let with = Node::new();
    with.write(&(launch(LAUNCH_US) + &lines));
    assert_eq!(with.answers(NOW_S), 1);
}

#[test]
fn st2_a_strata_line_with_no_stamp_is_skipped() {
    let node = Node::new();
    let bad_stamp = format!("2026-13-99T99:99:99.000000Z {}", ended());
    node.write(&(launch(LAUNCH_US) + &start() + &ended() + &bad_stamp + &at(20, &ended())));
    assert_eq!(node.answers(NOW_S), 1);
}

#[test]
fn st2_a_stamp_in_the_future_counts_as_now() {
    let node = Node::new();
    let ahead = stamp_text((NOW_S + 3600) * 1_000_000).unwrap();
    node.write(&(launch(LAUNCH_US) + &start() + &format!("{ahead} {}", ended())));
    let batch = node.batch(NOW_S).expect("a batch");
    let series = &batch.series[&(CONFIG.to_string(), ID.to_string())];
    assert_eq!(series.last_s, NOW_S);
}
