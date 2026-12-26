//! OW5: an engine's log files read for the speeds: the times worked out from
//! the lines, each answer counted once over restarts of both programs.

use super::*;
use crate::observer::live::Live;
use pai_core::speeds::Sums;
use std::io::Write;

const NOW_S: u64 = 1_800_000_000;
/// The engine's launch, 100 s before now.
const LAUNCH_US: u64 = (NOW_S - 100) * 1_000_000;
const CONFIG: &str = "17bb7add";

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
        self.dir.path().join("llama-server@a1b2c3d4.log")
    }

    fn logs(&self) -> Vec<EngineLog> {
        vec![EngineLog {
            engine: pai_core::engine::Engine::LlamaCpp,
            instance: "a1b2c3d4".into(),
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

    /// The instance starts again: its file becomes the previous one.
    fn restart(&self) {
        std::fs::rename(self.file(), previous(&self.file())).unwrap();
    }

    /// One minute's read, committed; the answers it counted.
    fn read(&self, now_s: u64) -> u64 {
        read(&self.logs(), &self.feed, now_s).unwrap();
        let Some(batch) = self.feed.take() else {
            return 0;
        };
        let n = all(&batch).answers;
        self.feed.set_saved(Saved {
            position: Some(batch.to),
            runs: batch.runs,
        });
        n
    }
}

/// The sums of the finest step of the batch.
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

fn launch(at_us: u64) -> String {
    format!(
        "{{\"event\":\"launch\",\"at\":{at_us},\"version\":\"1.2.0\",\"models\":[{{\"config\":\"{CONFIG}\",\
         \"settings\":\"df4f53c2\",\"use\":\"text\",\"name\":\"swift\"}}]}}\n"
    )
}

/// The router names its child 5 s after its own start.
const SPAWN: &str =
    "0.05.000.000 I srv          load: spawning server instance with name=swift on port 63028\n";

/// Task `task`'s ending, `min_s` on the child's clock: 100 ms read, 2 s written.
fn ended(task: u32, min_s: &str) -> [String; 3] {
    let line =
        |text: &str| format!("[63028] {min_s}.000.000 I slot x: id  0 | task {task} | {text}\n");
    [
        line("prompt eval time =     100.00 ms /    50 tokens (    2.00 ms per token,   500.00 tokens per second)"),
        line("       eval time =    2000.00 ms /   101 tokens (   20.00 ms per token,    50.00 tokens per second)"),
        line("stop processing: n_tokens = 150, truncated = 0"),
    ]
}

/// The line's time is the engine's clock over its launch: a child's starts
/// where the router named it.
#[test]
fn ow5_an_answer_counts_at_its_own_time() {
    let node = Node::new();
    // 5 s and 1 min 10 s after the launch: 25 s before now.
    node.write(&(launch(LAUNCH_US) + SPAWN + &ended(7, "1.10").concat()));
    read(&node.logs(), &node.feed, NOW_S).unwrap();
    let batch = node.feed.take().expect("a batch");
    let series = &batch.series[&(CONFIG.to_string(), "a1b2c3d4".to_string())];
    assert_eq!(
        (series.engine, series.name.as_str()),
        ("llama.cpp", "swift")
    );
    assert_eq!(series.last_s, NOW_S - 25);
    let sums = all(&batch);
    assert_eq!((sums.answers, sums.prompt_tokens.round()), (1, 50.0));
    assert_eq!((sums.gen_tokens.round(), sums.gen_s.round()), (100.0, 2.0));
}

/// A read may end between any two lines of an answer, or within one.
#[test]
fn ow5_an_answer_cut_by_reads_counts_once() {
    let node = Node::new();
    let [prompt, eval, stop] = ended(7, "1.10");
    let (half, rest) = eval.split_at(60);
    node.write(&(launch(LAUNCH_US) + SPAWN + &prompt + half));
    assert_eq!(node.read(NOW_S), 0);
    node.write(rest);
    assert_eq!(node.read(NOW_S), 0);
    node.write(&stop);
    assert_eq!(node.read(NOW_S), 1);
    assert_eq!(node.read(NOW_S), 0);
}

/// What the instance wrote before a restart is read from the previous file,
/// once: also when its run is long forgotten.
#[test]
fn ow5_a_restart_loses_and_doubles_nothing() {
    let node = Node::new();
    node.write(&(launch(LAUNCH_US) + SPAWN + &ended(7, "0.10").concat()));
    assert_eq!(node.read(NOW_S), 1);
    node.write(&ended(9, "0.20").concat());
    node.restart();
    node.write(&(launch(LAUNCH_US + 50_000_000) + SPAWN + &ended(7, "0.10").concat()));
    assert_eq!(node.read(NOW_S), 2);
    node.write(&ended(9, "0.20").concat());
    // The run before is dropped by now.
    assert_eq!(node.read(NOW_S + 1200), 1);
    assert_eq!(node.read(NOW_S + 1260), 0);
}

/// A clock set back between two starts makes the new run the older one: its
/// answers count all the same, and once, however long it is silent.
#[test]
fn od3_a_run_started_after_the_clock_was_set_back_is_read_once() {
    let node = Node::new();
    node.write(&(launch(LAUNCH_US) + SPAWN + &ended(7, "0.10").concat()));
    assert_eq!(node.read(NOW_S), 1);
    node.restart();
    node.write(&(launch(LAUNCH_US - 50_000_000) + SPAWN + &ended(7, "0.10").concat()));
    assert_eq!(node.read(NOW_S), 1, "the new run's answer");
    assert_eq!(node.read(NOW_S + 1200), 0);
    assert_eq!(node.read(NOW_S + 1260), 0, "the same answer again");
    node.write(&ended(9, "0.20").concat());
    assert_eq!(node.read(NOW_S + 1320), 1);
}

/// The log of an engine launched before this version names no start.
#[test]
fn ow5_a_log_with_no_launch_line_gives_nothing() {
    let node = Node::new();
    node.write(&(SPAWN.to_string() + &ended(7, "0.10").concat()));
    assert_eq!(node.read(NOW_S), 0);
}

/// The last 5 minutes hold what the store has not read yet, and an answer
/// older than them is not in.
#[test]
fn ow5_the_live_minutes_come_from_the_file() {
    let node = Node::new();
    let long_ago = LAUNCH_US - 3_600_000_000;
    let old = ended(7, "0.10").concat();
    node.write(&(launch(long_ago) + SPAWN + &old + &ended(9, "61.10").concat()));
    let logs = node.logs();
    let live = Live::of_files(Box::new(move || Some(logs.clone())));
    let window = live.window(node.dir.path(), NOW_S, 0).expect("read");
    let (key, series) = window.series.iter().next().expect("a point");
    assert_eq!(key.0, CONFIG);
    let written: f64 = series.places.iter().map(|p| p.generation.tokens).sum();
    assert_eq!(written.round(), 100.0);
}

/// Logs that cannot be named are a failure, never an idle engine.
#[test]
fn ow5_no_list_of_logs_is_no_window() {
    let dir = tempfile::tempdir().unwrap();
    let live = Live::of_files(Box::new(|| None));
    assert!(live.window(dir.path(), NOW_S, 0).is_none());
}
