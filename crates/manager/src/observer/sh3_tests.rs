//! SH3 tests (ARCHITECTURE.md, "The history of the engines' speeds, and the
//! live charts"): the gateway's journal lines read by a fake `journalctl` (a
//! shell script, never the real one) and committed to a store in a temporary
//! folder, read back by the tables of DATA-MODEL.md 3.2. The clock is given.

use super::sampler::{Reader, Sampler};
use super::speeds::{read, Feed, JournalReader};
use super::store::{self, Committer, Outcome};
use pai_core::node_sample::{History, RamUse, Sample};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// 10:00:00 UTC of a day, and that day's start.
pub(super) const T: u64 = 1_800_007_200;
pub(super) const DAY: u64 = T - 36_000;
pub(super) const NOW: u64 = T + 60;
pub(super) const A: &str = "aaaaaaaa";
pub(super) const B: &str = "bbbbbbbb";
pub(super) const I1: &str = "llama.cpp-11111111";
pub(super) const I2: &str = "strata-22222222";

const FAKE: &str = r#"dir=$1; shift
printf '%s\n' "$*" >> "$dir/argv"
# As journalctl does: in JSON a long MESSAGE is null unless --all is given.
entries=$dir/entries
case " $* " in *" --all "*) ;; *)
  entries=$dir/capped
  sed -E '/.{4096}/s/"MESSAGE":"([^"\\]|\\.)*"/"MESSAGE":null/' "$dir/entries" > "$entries";;
esac
after=
for a in "$@"; do case "$a" in --after-cursor=*) after=${a#--after-cursor=};; esac; done
if [ -f "$dir/fail" ]; then cat "$entries"; exit 1; fi
if [ -f "$dir/block" ]; then cat "$entries"; : > "$dir/started"; exec sleep 120; fi
if [ -n "$after" ] && [ -f "$dir/vacuumed" ] && ! grep -q "\"__CURSOR\":\"$after\"" "$entries"; then
  cat "$entries"
elif [ -n "$after" ]; then
  grep -q "\"__CURSOR\":\"$after\"" "$entries" || exit 1
  sed -n "/\"__CURSOR\":\"$after\"/,\$p" "$entries" | sed 1d
else
  cat "$entries"
fi
"#;

/// The gateway's message of one good answer, ended at `T + 12`.
pub(super) fn msg() -> Value {
    json!({"event": "request", "route": "/v1/chat/completions", "status": 200,
        "outcome": "done", "ms": 13_000, "model": "alpha", "backend": I1, "config": A,
        "prompt_n": 900, "prompt_ms": 3000.0, "cache_n": 100,
        "predicted_n": 101, "predicted_ms": 10_000.0})
}

/// `msg()` with `fields` over it; a `null` removes the field.
pub(super) fn with(fields: Value) -> Value {
    let mut m = msg();
    let map = m.as_object_mut().unwrap();
    for (k, v) in fields.as_object().unwrap() {
        if v.is_null() {
            map.remove(k);
        } else {
            map.insert(k.clone(), v.clone());
        }
    }
    m
}

/// A good answer reading `tokens` in `secs` seconds and writing nothing.
pub(super) fn reading(config: &str, tokens: u64, secs: u64) -> Value {
    with(
        json!({"config": config, "ms": secs * 1000, "prompt_n": tokens,
        "prompt_ms": secs * 1000, "cache_n": 0, "predicted_n": null, "predicted_ms": null}),
    )
}

/// One journal entry as `journalctl -o json` prints it.
fn entry(cursor: &str, at_s: u64, message: &str) -> String {
    json!({"__CURSOR": cursor, "__REALTIME_TIMESTAMP": (at_s * 1_000_000).to_string(),
        "_SYSTEMD_UNIT": "private-ai-gateway.service", "MESSAGE": message})
    .to_string()
}

pub(super) fn line(cursor: &str, at_s: u64, message: Value) -> String {
    entry(cursor, at_s, &message.to_string())
}

pub(super) struct Node {
    pub(super) tmp: tempfile::TempDir,
    pub(super) store: PathBuf,
    pub(super) feed: Arc<Feed>,
    committer: Committer,
    pub(super) now: u64,
}

pub(super) fn sampler() -> Sampler {
    let reader: Reader = Box::new(|_, _| Sample {
        gpus: Vec::new(),
        ram: Ok(RamUse {
            total_mib: 1000,
            used_mib: 500,
        }),
        cpu: Ok(250),
    });
    Sampler::with_reader(PathBuf::new(), reader)
}

impl Node {
    pub(super) fn new() -> Node {
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join("state");
        std::fs::create_dir(&store).unwrap();
        std::fs::write(tmp.path().join("journalctl.sh"), FAKE).unwrap();
        std::fs::write(tmp.path().join("entries"), "").unwrap();
        let (feed, committer) = Node::open(&store, NOW);
        Node {
            tmp,
            store,
            feed,
            committer,
            now: NOW,
        }
    }

    fn open(store: &std::path::Path, now: u64) -> (Arc<Feed>, Committer) {
        let feed = Arc::new(Feed::new(store));
        let committer = Committer::new(store, now - 60).with_speeds(Arc::clone(&feed));
        (feed, committer)
    }

    /// The observer stops and starts again over the same store.
    pub(super) fn restart(&mut self) {
        (self.feed, self.committer) = Node::open(&self.store, self.now);
    }

    pub(super) fn journal(&self, lines: &[String]) {
        let mut text = lines.join("\n");
        text.push('\n');
        std::fs::write(self.tmp.path().join("entries"), text).unwrap();
    }

    pub(super) fn reader(&self) -> JournalReader {
        JournalReader {
            program: "/bin/sh".into(),
            prefix: [
                self.tmp.path().join("journalctl.sh"),
                self.tmp.path().into(),
            ]
            .iter()
            .map(|p| p.to_str().unwrap().to_string())
            .collect(),
            max_entries: 50_000,
            kill_after: Duration::from_secs(5),
            line_max: 64 * 1024,
        }
    }

    fn read(&self) {
        read(&self.reader(), &self.feed, self.now);
    }

    fn commit(&mut self) -> Outcome {
        let outcome = self.committer.tick(&sampler(), self.now);
        self.now += 60;
        outcome
    }

    /// One minute: the read, then the commit.
    pub(super) fn minute(&mut self) {
        self.read();
        self.commit();
    }

    /// The fake's argv, one line per run.
    fn runs(&self) -> Vec<String> {
        std::fs::read_to_string(self.tmp.path().join("argv"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    pub(super) fn query<R>(
        &self,
        sql: &str,
        map: impl Fn(&rusqlite::Row) -> rusqlite::Result<R>,
    ) -> Vec<R> {
        let path = self.store.join(store::FILE);
        let Ok(conn) = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE) else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(sql) else {
            return Vec::new();
        };
        let rows = stmt.query_map([], |r| map(r)).unwrap();
        rows.map(Result::unwrap).collect()
    }

    /// `(start, [prompt_tokens, prompt_s, gen_tokens, gen_s])` of one tier,
    /// every series of `config` added, rounded to a thousandth.
    pub(super) fn steps(&self, config: &str, tier: u32) -> Vec<(u64, [f64; 4])> {
        let sql = format!(
            "SELECT start, SUM(prompt_tokens), SUM(prompt_s), SUM(gen_tokens), SUM(gen_s) \
             FROM speeds JOIN speed_series ON speed_series.id = speeds.series \
             WHERE config = '{config}' AND tier = {tier} GROUP BY start ORDER BY start"
        );
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        self.query(&sql, |r| {
            let start: i64 = r.get(0)?;
            Ok((
                start as u64,
                [
                    round(r.get(1)?),
                    round(r.get(2)?),
                    round(r.get(3)?),
                    round(r.get(4)?),
                ],
            ))
        })
    }

    /// The day's `[prompt_tokens, prompt_s, gen_tokens, gen_s]` of `config`.
    pub(super) fn day(&self, config: &str) -> [f64; 4] {
        self.steps(config, 5)
            .first()
            .map_or([0.0; 4], |(_, sums)| *sums)
    }

    /// `(answers, untimed)` of the day, every series.
    pub(super) fn counts(&self) -> (i64, i64) {
        self.query(
            "SELECT TOTAL(answers), TOTAL(untimed) FROM speeds WHERE tier = 5",
            |r| Ok((r.get::<_, f64>(0)? as i64, r.get::<_, f64>(1)? as i64)),
        )
        .first()
        .copied()
        .unwrap_or_default()
    }

    /// `(config, instance, engine, name)` of every series.
    pub(super) fn series(&self) -> Vec<[String; 4]> {
        self.query(
            "SELECT config, instance, engine, name FROM speed_series ORDER BY config, instance",
            |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]),
        )
    }
}

/// `msg()`'s day sums.
const ONE: [f64; 4] = [900.0, 3.0, 100.0, 10.0];
const TWO: [f64; 4] = [1800.0, 6.0, 200.0, 20.0];

#[test]
fn sh3_an_answer_fills_the_five_second_steps() {
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, msg())]);
    node.minute();
    assert_eq!(
        node.steps(A, 0),
        [
            (T - 5, [300.0, 1.0, 0.0, 0.0]),
            (T, [600.0, 2.0, 30.0, 3.0]),
            (T + 5, [0.0, 0.0, 50.0, 5.0]),
            (T + 10, [0.0, 0.0, 20.0, 2.0]),
        ]
    );
    assert_eq!(node.steps(A, 5), [(DAY, ONE)]);
    assert_eq!(node.counts(), (1, 0));
    assert_eq!(
        node.series(),
        [[A, "11111111", "llama.cpp", "alpha"].map(str::to_string)]
    );
}

/// The first run of `journalctl` on a node with no cursor.
#[test]
fn sh3_the_first_read_asks_the_gateways_last_thirty_days() {
    let mut node = Node::new();
    node.minute();
    let runs = node.runs();
    assert_eq!(runs.len(), 1, "{runs:?}");
    let mut argv: Vec<&str> = runs[0].split(' ').collect();
    argv.sort_unstable();
    let mut want = [
        "SYSLOG_IDENTIFIER=pai-manager",
        "SYSLOG_IDENTIFIER=pai-gateway",
        "--all",
        "-o",
        "json",
        "--output-fields=MESSAGE,_SYSTEMD_UNIT,_SYSTEMD_INVOCATION_ID",
        "--no-pager",
        "-q",
        "--since=-30d",
    ];
    want.sort_unstable();
    assert_eq!(argv, want);
}

/// 100 tokens in 1 s and 100 in 4 s are 200 tokens in 5 s, 40 t/s.
#[test]
fn sh3_a_steps_speed_is_tokens_over_seconds() {
    let mut node = Node::new();
    node.journal(&[
        line("c1", T + 1, reading(A, 100, 1)),
        line("c2", T + 4, reading(A, 100, 4)),
    ]);
    node.minute();
    assert_eq!(node.steps(A, 0), [(T, [200.0, 5.0, 0.0, 0.0])]);
}

#[test]
fn sh3_a_stop_between_the_read_and_the_commit_loses_nothing() {
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, msg())]);
    node.read();
    node.restart();
    node.minute();
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

#[test]
fn sh3_a_stop_after_the_commit_counts_nothing_twice() {
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, msg())]);
    node.minute();
    node.restart();
    node.journal(&[line("c1", T + 12, msg()), line("c2", T + 40, msg())]);
    node.minute();
    assert_eq!(node.day(A), TWO);
    let runs = node.runs();
    assert!(runs[1].contains("--after-cursor=c1"), "{runs:?}");
    assert!(!runs[1].contains("--since"), "{runs:?}");
}

/// The rows and the cursor are one transaction: a cursor that cannot be
/// written leaves no sum either.
#[test]
fn sh3_the_sums_and_the_cursor_are_one_transaction() {
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, msg())]);
    node.minute();
    assert_eq!(node.day(A), ONE);
    let conn = Connection::open(node.store.join(store::FILE)).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER t1 BEFORE INSERT ON speed_cursor BEGIN SELECT RAISE(ABORT, 'x'); END; \
         CREATE TRIGGER t2 BEFORE UPDATE ON speed_cursor BEGIN SELECT RAISE(ABORT, 'x'); END;",
    )
    .unwrap();
    node.journal(&[line("c1", T + 12, msg()), line("c2", T + 40, msg())]);
    node.minute();
    assert_eq!(node.day(A), ONE);
    conn.execute_batch("DROP TRIGGER t1; DROP TRIGGER t2;")
        .unwrap();
    node.minute();
    assert_eq!(node.day(A), TWO);
}

/// The read goes on only from a cursor that was saved, and a batch read twice
/// is counted once.
#[test]
fn sh3_a_failed_commit_is_read_again() {
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, msg())]);
    let mut failing = Committer::with_saver(
        &node.store,
        NOW - 60,
        Box::new(|| Err(std::io::Error::other("no"))),
    )
    .with_speeds(Arc::clone(&node.feed));
    node.read();
    assert_eq!(failing.tick(&sampler(), node.now), Outcome::Failed);
    node.minute();
    assert_eq!(node.day(A), ONE);
    let runs = node.runs();
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert!(!runs[1].contains("--after-cursor"), "{runs:?}");
}

/// A malformed cursor, the one `journalctl` exits 1 on: read from the last
/// counted line's time, and only later lines are taken.
#[test]
fn sh3_a_dropped_cursor_counts_no_line_twice() {
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, msg()), line("c2", T + 40, msg())]);
    node.minute();
    node.journal(&[line("c1", T + 12, msg()), line("c3", T + 80, msg())]);
    node.now = T + 120;
    node.minute();
    node.minute();
    assert_eq!(node.day(A), [2700.0, 9.0, 300.0, 30.0]);
    let runs = node.runs();
    assert!(
        runs.iter()
            .skip(1)
            .any(|r| r.ends_with(&format!("--since=@{}", T + 40))),
        "{runs:?}"
    );
}

/// A cursor the journal no longer holds: `journalctl` exits 0 and prints from
/// the nearest entry by time, that one included, or every line when the cursor
/// is older than them all. No line at or before the saved time counts again.
#[test]
fn sh3_a_vacuumed_cursor_counts_no_line_twice() {
    let counted = [line("c1", T + 12, msg()), line("c2", T + 40, msg())];
    let nearest = line("x2", T + 40, msg());
    let new = line("c3", T + 80, msg());
    let all = vec![counted[0].clone(), nearest.clone(), new.clone()];
    let some = vec![nearest, new];
    for (case, answer) in [("all", all), ("from the nearest", some)] {
        let mut node = Node::new();
        node.journal(&counted);
        node.minute();
        std::fs::write(node.tmp.path().join("vacuumed"), "").unwrap();
        node.journal(&answer);
        node.now = T + 120;
        node.minute();
        assert_eq!(node.day(A), [2700.0, 9.0, 300.0, 30.0], "{case}");
        assert_eq!(node.counts(), (3, 0), "{case}");
    }
}

/// The clock was ahead, then corrected: the saved time is in the future. The
/// lines written before the correction is seen may be lost, later ones count,
/// and none counted before counts again.
#[test]
fn sh3_a_saved_time_in_the_future_does_not_stop_the_count() {
    let mut node = Node::new();
    let mut lines = vec![line("c0", T + 12, msg())];
    node.journal(&lines);
    node.minute();
    lines.push(line("c1", T + 3000, msg()));
    node.journal(&lines);
    node.now = T + 3600;
    node.minute();
    assert_eq!(node.day(A), TWO);
    lines.push(line("c2", T + 80, msg()));
    node.journal(&lines);
    node.now = T + 120;
    node.minute();
    let after = node.day(A)[0];
    assert!([1800.0, 2700.0].contains(&after), "{after}");
    lines.push(line("c3", T + 140, msg()));
    node.journal(&lines);
    node.minute();
    assert_eq!(node.day(A)[0], after + 900.0);
    node.minute();
    assert_eq!(node.day(A)[0], after + 900.0);
}

#[test]
fn sh3_a_journalctl_that_cannot_run_keeps_the_position() {
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, msg())]);
    node.minute();
    let mut reader = node.reader();
    reader.program = node.tmp.path().join("no-such-program");
    read(&reader, &node.feed, node.now);
    node.commit();
    node.journal(&[line("c1", T + 12, msg()), line("c2", T + 40, msg())]);
    node.minute();
    assert_eq!(node.day(A), TWO);
}

/// A `journalctl` that fails, with a cursor or without one and again at the
/// `--since` fallback, gives no batch: none of what it printed counts.
#[test]
fn sh3_a_failing_journalctl_drops_the_read() {
    let mut node = Node::new();
    let fail = node.tmp.path().join("fail");
    let mut lines = vec![line("c1", T + 12, msg())];
    node.journal(&lines);
    std::fs::write(&fail, "").unwrap();
    node.minute();
    assert_eq!(node.day(A), [0.0; 4]);
    std::fs::remove_file(&fail).unwrap();
    node.minute();
    assert_eq!(node.day(A), ONE);
    lines.push(line("c2", T + 40, msg()));
    node.journal(&lines);
    std::fs::write(&fail, "").unwrap();
    node.minute();
    assert_eq!(node.day(A), ONE);
    std::fs::remove_file(&fail).unwrap();
    node.minute();
    assert_eq!(node.day(A), TWO);
}

/// A batch read after a cursor the store no longer holds at the commit is
/// dropped whole, and the lines are read again from what the store holds.
#[test]
fn sh3_a_batch_read_after_a_cursor_the_store_lost_is_read_again() {
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, msg())]);
    node.minute();
    node.journal(&[line("c1", T + 12, msg()), line("c2", T + 40, msg())]);
    node.read();
    Connection::open(node.store.join(store::FILE))
        .unwrap()
        .execute_batch("DELETE FROM speed_cursor; DELETE FROM speeds; DELETE FROM speed_series;")
        .unwrap();
    node.commit();
    assert_eq!(node.day(A), [0.0; 4]);
    node.minute();
    assert_eq!(node.day(A), TWO);
    assert!(node.runs().last().unwrap().ends_with("--since=-30d"));
}

#[test]
fn sh3_at_most_so_many_entries_a_read_the_rest_at_the_next() {
    let mut node = Node::new();
    let lines: Vec<String> = (1..=5)
        .map(|i| line(&format!("c{i}"), T + i, reading(A, 10, 1)))
        .collect();
    node.journal(&lines);
    let mut reader = node.reader();
    reader.max_entries = 2;
    for want in [20.0, 40.0, 50.0] {
        read(&reader, &node.feed, node.now);
        node.commit();
        assert_eq!(node.day(A)[0], want);
    }
}

/// A child that goes on past its time is killed; what it wrote counts.
#[test]
fn sh3_a_slow_journalctl_is_killed_and_its_lines_count() {
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, msg())]);
    std::fs::write(node.tmp.path().join("block"), "").unwrap();
    let mut reader = node.reader();
    reader.kill_after = Duration::from_millis(500);
    let at = Instant::now();
    read(&reader, &node.feed, node.now);
    assert!(at.elapsed() < Duration::from_secs(30));
    node.commit();
    assert_eq!(node.day(A), ONE);
}

/// A read under way holds neither the sampler's step nor the commit.
#[test]
fn sh3_a_blocked_journalctl_leaves_the_samples_on_time() {
    let mut node = Node::new();
    std::fs::write(node.tmp.path().join("block"), "").unwrap();
    let mut reader = node.reader();
    reader.kill_after = Duration::from_secs(4);
    let feed = Arc::clone(&node.feed);
    let now = node.now;
    let reading = std::thread::spawn(move || read(&reader, &feed, now));
    let started = node.tmp.path().join("started");
    let deadline = Instant::now() + Duration::from_secs(3);
    while !started.exists() {
        assert!(Instant::now() < deadline, "journalctl never ran");
        std::thread::sleep(Duration::from_millis(5));
    }
    let sampler = sampler();
    let at = Instant::now();
    sampler.step_guarded(SystemTime::UNIX_EPOCH + Duration::from_secs(now));
    assert_eq!(node.committer.tick(&sampler, now), Outcome::Committed);
    assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
    assert!(!reading.is_finished(), "the read was not under way");
    reading.join().unwrap();
}

/// The role wires the read on a thread of its own, never the sampling one.
#[test]
fn sh3_the_observer_role_starts_the_speeds_reader() {
    let text = include_str!("../manager.rs");
    let role = &text[text.find("fn observer_role").unwrap()..];
    let role = &role[..role.find("\n}\n").unwrap()];
    assert!(role.contains("speeds::start("), "no reading thread");
    let sampling = role.contains("start_sampling(") && role.contains("Some(feed)");
    assert!(sampling, "no batches for the sampling thread");
    let shared = include_str!("role.rs");
    assert!(shared.contains(".with_speeds("), "no commit of the batches");
    // The first commit empties `buckets`: what the store held comes back first.
    let restored = shared.find("sampler.restore(store::load(");
    let commit = shared.find("tick_guarded(");
    assert!(
        restored.is_some() && restored < commit,
        "no restore before the first commit"
    );
}

/// Hostile entries are skipped and the reader goes on to the good line after
/// them.
#[test]
fn sh3_hostile_lines_are_skipped() {
    let hostile = [
        "not json".to_string(),
        json!({"__CURSOR": "h1", "__REALTIME_TIMESTAMP": "soon", "MESSAGE": msg().to_string()})
            .to_string(),
        json!({"__CURSOR": "h2", "__REALTIME_TIMESTAMP": "1", "MESSAGE": [1, 2]}).to_string(),
        entry("h3", T, "not json"),
        entry("h4", T, "[1]"),
        line("h5", T, with(json!({"event": "backend"}))),
        line("h6", T, with(json!({"outcome": "refused"}))),
        line("h7", T, with(json!({"outcome": "client-closed"}))),
        line("h8", T, with(json!({"config": null}))),
        line("h9", T, with(json!({"config": "AAAAAAAA"}))),
        line("h10", T, with(json!({"config": "aaaaaaa"}))),
        line("h11", T, with(json!({"config": "../../et"}))),
        line("h12", T, with(json!({"config": 12345678}))),
        line("h13", T, with(json!({"backend": null}))),
        line("h14", T, with(json!({"backend": "other-11111111"}))),
        line("h15", T, with(json!({"backend": "llama.cpp-../x"}))),
        line("h16", T, with(json!({"model": "x".repeat(129)}))),
        line("h17", T, with(json!({"model": "a\nb"}))),
        line("h18", T, with(json!({"model": "a\u{7}b"}))),
        line("h19", T + 3600, msg()),
        line("h20", T, with(json!({"model": "y".repeat(70_000)}))),
    ];
    let mut node = Node::new();
    let mut lines = hostile.to_vec();
    lines.push(line("c1", T + 12, with(json!({"model": "m".repeat(128)}))));
    node.journal(&lines);
    node.minute();
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
    assert_eq!(node.series().len(), 1, "{:?}", node.series());
}

/// A line of the future as the last one does not move the saved time forward.
#[test]
fn sh3_a_future_line_is_not_the_position() {
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, msg()), line("h1", T + 86_400, msg())]);
    node.minute();
    let at = node.query("SELECT at FROM speed_cursor", |r| r.get::<_, i64>(0));
    assert_eq!(at, [((T + 12) * 1_000_000) as i64]);
}

/// Counts no engine could give add no tokens; times that are absurd do not
/// stall the read.
#[test]
fn sh3_absurd_figures_add_nothing() {
    let lines = [
        line("h1", T, with(json!({"prompt_n": -3, "predicted_n": 5.5}))),
        line(
            "h2",
            T,
            with(json!({"prompt_n": "900", "predicted_n": 1e300})),
        ),
        line(
            "h3",
            T,
            with(json!({"prompt_n": u64::MAX, "predicted_n": u64::MAX})),
        ),
        line(
            "h4",
            T,
            with(
                json!({"ms": u64::MAX, "prompt_ms": 1e17, "predicted_ms": 1e17,
                "prompt_n": null, "predicted_n": null}),
            ),
        ),
        line(
            "h5",
            T,
            with(json!({"prompt_ms": -1.0, "predicted_ms": -1.0})),
        ),
        line("c1", T + 12, msg()),
    ];
    let (done, result) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut node = Node::new();
        node.journal(&lines);
        node.minute();
        let _ = done.send(node.day(A));
    });
    let day = result
        .recv_timeout(Duration::from_secs(20))
        .expect("the read stalled or died");
    assert_eq!([day[0], day[2]], [ONE[0], ONE[2]], "{day:?}");
    assert!(day.iter().all(|v| v.is_finite()), "{day:?}");
}

#[test]
fn sh3_good_answers_without_timings_and_lying_ones_are_untimed() {
    let none = with(json!({"prompt_n": null, "prompt_ms": null, "cache_n": null,
        "predicted_n": null, "predicted_ms": null}));
    let lying = with(json!({"ms": 11_000}));
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, none), line("c2", T + 13, lying)]);
    node.minute();
    assert_eq!(node.counts(), (0, 2));
    assert_eq!(node.day(A), [0.0; 4]);
}

/// One series per (configuration, instance); the name is the last one given.
#[test]
fn sh3_a_series_is_a_configuration_on_an_instance() {
    let mut node = Node::new();
    node.journal(&[
        line("c1", T + 1, msg()),
        line("c2", T + 2, with(json!({"backend": I2}))),
        line("c3", T + 3, with(json!({"config": B}))),
        line("c4", T + 4, with(json!({"model": "renamed"}))),
    ]);
    node.minute();
    let want = [
        [A, "11111111", "llama.cpp", "renamed"],
        [A, "22222222", "strata", "alpha"],
        [B, "11111111", "llama.cpp", "alpha"],
    ]
    .map(|s| s.map(str::to_string));
    assert_eq!(node.series(), want);
}

#[test]
fn sh3_the_129th_series_removes_the_most_silent() {
    let config = |i: u64| format!("{i:08x}");
    let mut node = Node::new();
    let mut lines: Vec<String> = (0..128)
        .map(|i| line(&format!("c{i}"), T - 500 + i, reading(&config(i), 10, 1)))
        .collect();
    node.journal(&lines);
    node.minute();
    assert_eq!(node.series().len(), 128);
    lines.push(line("new", T, reading(&config(128), 10, 1)));
    node.journal(&lines);
    node.minute();
    let kept: Vec<String> = node.series().into_iter().map(|s| s[0].clone()).collect();
    assert_eq!(kept, (1..=128).map(config).collect::<Vec<_>>());
    let rows = node.query("SELECT COUNT(DISTINCT series) FROM speeds", |r| {
        r.get::<_, i64>(0)
    });
    assert_eq!(rows, [128], "the removed series' rows stay");
}

#[test]
fn sh3_expired_rows_go_at_each_commit() {
    let mut node = Node::new();
    // Ended two hours ago: past the 1 h of the 5 s steps already.
    node.journal(&[line("c1", T - 7188, msg())]);
    node.minute();
    assert_eq!(node.steps(A, 0), []);
    assert_eq!(node.steps(A, 1).len(), 2);
    // Three hours on, with no new line, the 4 h steps still hold it; a day on
    // they do not, the day's step does.
    node.now = T + 3600;
    node.commit();
    assert_eq!(node.steps(A, 1).len(), 2);
    node.now = T + 86_400;
    node.commit();
    assert_eq!(node.steps(A, 1), []);
    assert_eq!(node.day(A), ONE);
}

/// A store of today holds `buckets` alone: it opens with them kept.
#[test]
fn sh3_todays_store_keeps_its_buckets() {
    let mut old = History::new();
    for t in 0..600 {
        old.add("cpu", T - 600 + t, t);
    }
    let mut node = Node::new();
    store::save(&node.store, &old).unwrap();
    node.restart();
    node.journal(&[line("c1", T + 12, msg())]);
    // Restored before the first commit, as the role does.
    let sampler = sampler();
    sampler.restore(store::load(&node.store, node.now));
    node.read();
    assert_eq!(node.committer.tick(&sampler, node.now), Outcome::Committed);
    assert_eq!(node.day(A), ONE);
    let back = store::load(&node.store, NOW);
    assert_eq!(back.buckets("cpu", 1, NOW), old.buckets("cpu", 1, NOW));
    assert!(!node.store.join("metrics.db.bad").exists());
}

/// A store set aside, corrupt or with another schema, takes its cursor with
/// it: the history comes back from the journal.
#[test]
fn sh3_a_store_set_aside_is_rebuilt_from_the_journal() {
    for bad in ["garbage", "schema"] {
        let mut node = Node::new();
        node.journal(&[line("c1", T + 12, msg())]);
        node.minute();
        assert_eq!(node.day(A), ONE, "{bad}");
        let path = node.store.join(store::FILE);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(node.store.join(format!("{}{suffix}", store::FILE)));
        }
        if bad == "garbage" {
            std::fs::write(&path, vec![0x5a; 4096]).unwrap();
        } else {
            Connection::open(&path)
                .unwrap()
                .execute_batch(
                    "CREATE TABLE speeds (x); CREATE TABLE speed_cursor \
                     (id INTEGER PRIMARY KEY CHECK (id = 1), cursor TEXT, at INTEGER); \
                     INSERT INTO speed_cursor VALUES (1, 'c1', 0);",
                )
                .unwrap();
        }
        node.restart();
        node.minute();
        assert_eq!(node.day(A), ONE, "{bad}");
        assert!(node.store.join("metrics.db.bad").exists(), "{bad}");
        assert!(node.runs()[1].contains("--since=-30d"), "{bad}");
    }
}

/// A store lost under the running observer: cursor and sums are only ever
/// dropped together, so the history comes back.
#[test]
fn sh3_a_store_lost_while_running_is_rebuilt() {
    let mut node = Node::new();
    node.journal(&[line("c1", T + 12, msg())]);
    node.minute();
    assert_eq!(node.day(A), ONE);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(node.store.join(format!("{}{suffix}", store::FILE)));
    }
    node.journal(&[line("c1", T + 12, msg()), line("c2", T + 40, msg())]);
    node.minute();
    node.minute();
    node.minute();
    assert_eq!(node.day(A), TWO);
}
