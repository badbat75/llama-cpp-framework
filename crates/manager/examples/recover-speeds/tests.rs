//! SH9 tests: invented journal lines in the real shapes, a store in a
//! temporary folder made by the observer itself. No journal is read and no
//! store of the node is touched.

use super::{run, Lines};
use pai_core::node_sample::{RamUse, Sample};
use pai_manager::observer::sampler::{Reader, Sampler};
use pai_manager::observer::speeds::{read, Feed, JournalReader};
use pai_manager::observer::store::{self, Committer, Outcome};
use rusqlite::{types::Value as Sql, Connection};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// 10:00:00 UTC of a day, and that day's start.
const T: u64 = 1_800_007_200;
const DAY: u64 = T - 36_000;
/// The gateway's first line, the cut (its first line with `config`), now.
const GW: u64 = T - 1000;
const CUT: u64 = T + 100;
const NOW: u64 = T + 200;

const C1: &str = "1111aaaa";
const C2: &str = "2222bbbb";
const LLAMA: &str = "llama.cpp-33334444";
const LLAMA_UNIT: &str = "llama.cpp@33334444.service";
const STRATA: &str = "strata-55556666";
const STRATA_UNIT: &str = "strata@55556666.service";
const GATEWAY_UNIT: &str = "private-ai-gateway.service";
const BACKUP: &str = "metrics.db.before-sh9";

/// One journal entry at `ms` milliseconds after the Unix epoch.
fn entry(unit: &str, ms: u64, message: &str) -> String {
    json!({"__CURSOR": format!("s=0;i={ms}"), "__REALTIME_TIMESTAMP": (ms * 1000).to_string(),
        "_SYSTEMD_UNIT": unit, "MESSAGE": message})
    .to_string()
}

/// A request line of the gateway from before it said `config`.
fn old(backend: &str, model: &str, prompt: u64, written: u64, ms: u64) -> Value {
    json!({"event": "request", "route": "/v1/chat/completions", "status": 200,
        "outcome": "done", "ms": ms, "model": model, "backend": backend,
        "prompt_tokens": prompt, "completion_tokens": written,
        "user_agent": "sentinel-user-agent"})
}

/// `old` as the usual answer: 1000 tokens of prompt, 101 written, 13 s.
fn plain() -> Value {
    old(LLAMA, "alpha", 1000, 101, 13_000)
}

fn gw(at_ms: u64, message: &Value) -> String {
    entry(GATEWAY_UNIT, at_ms, &message.to_string())
}

/// The line that makes `CUT`: an answer the observer counts itself.
fn cut_message() -> Value {
    json!({"event": "request", "outcome": "done", "status": 200, "ms": 13_000,
        "model": "alpha", "backend": LLAMA, "config": C1, "prompt_tokens": 1000,
        "completion_tokens": 77, "prompt_n": 500, "prompt_ms": 2000.0, "cache_n": 500,
        "predicted_n": 77, "predicted_ms": 4000.0})
}

fn cut_line() -> String {
    gw(CUT * 1000, &cut_message())
}

/// What llama.cpp's child on `port` says at the end of an answer: `read`
/// tokens read in 3 s, `written` in 10 s, `held` in the slot.
fn llama(at_ms: u64, port: u16, read: u64, written: u64, held: u64) -> Vec<String> {
    let task = at_ms % 100_000;
    [
        format!("[{port}] 0.44.046.443 I slot print_timing: id  0 | task {task} | prompt eval time =    3000.00 ms /   {read} tokens (    3.33 ms per token,   300.00 tokens per second)"),
        format!("[{port}] 0.44.046.446 I slot print_timing: id  0 | task {task} |        eval time =   10000.00 ms /   {written} tokens (   99.01 ms per token,    10.10 tokens per second)"),
        format!("[{port}] 0.44.046.446 I slot print_timing: id  0 | task {task} |       total time =   13000.00 ms /  {} tokens", read + written),
        format!("[{port}] 0.44.046.476 I slot      release: id  0 | task {task} | stop processing: n_tokens = {held}, truncated = 0"),
    ]
    .iter()
    .map(|m| entry(LLAMA_UNIT, at_ms, m))
    .collect()
}

/// The usual answer's engine lines: 900 read, 101 written.
fn answer(at_ms: u64) -> Vec<String> {
    llama(at_ms, 40001, 900, 101, 1100)
}

fn spawn(at_ms: u64, name: &str, port: u16) -> String {
    entry(
        LLAMA_UNIT,
        at_ms,
        &format!("0.03.235.402 I srv          load: spawning server instance with name={name} on port {port}"),
    )
}

/// The engine's journal opens with the child of "alpha".
fn engine(answers: &[Vec<String>]) -> Vec<String> {
    let mut lines = vec![spawn(DAY * 1000 + 1, "alpha", 40001)];
    lines.extend(answers.concat());
    lines
}

fn strata(at_ms: u64, tokens: u64, speed: &str, cancel: &str) -> String {
    entry(
        STRATA_UNIT,
        at_ms,
        &format!("[strata] done: {tokens} tokens in 10 s ({speed} tok/s) (stop, cancel={cancel}), expert cache 99.6% hit [request 000000000000, 2027-01-15 10:00:00]"),
    )
}

fn sampler() -> Sampler {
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

/// A temporary folder with the observer's store, as the observer leaves it
/// after reading the gateway's `lines` at `now`.
struct Node {
    tmp: tempfile::TempDir,
    store: PathBuf,
    journals: HashMap<&'static str, Vec<String>>,
    /// The (unit, since) pairs the program asked for.
    asked: Vec<(String, u64)>,
}

fn observed(lines: &[String], now: u64) -> Node {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join("state");
    std::fs::create_dir(&store).unwrap();
    let script = tmp.path().join("journalctl.sh");
    std::fs::write(&script, "cat \"$1/entries\"\n").unwrap();
    std::fs::write(tmp.path().join("entries"), lines.join("\n") + "\n").unwrap();
    let reader = JournalReader {
        program: "/bin/sh".into(),
        prefix: [script.as_path(), tmp.path()]
            .iter()
            .map(|p| p.to_str().unwrap().to_string())
            .collect(),
        max_entries: 1000,
        kill_after: Duration::from_secs(5),
        line_max: 64 * 1024,
    };
    let feed = Arc::new(Feed::new(&store));
    let mut committer = Committer::new(&store, now - 60).with_speeds(Arc::clone(&feed));
    read(&reader, &feed, now);
    assert_eq!(committer.tick(&sampler(), now), Outcome::Committed);
    Node {
        tmp,
        store,
        journals: HashMap::new(),
        asked: Vec::new(),
    }
}

fn tie(config: &str, instance: &str, from: u64) -> [String; 2] {
    ["--tie".into(), format!("{config},{instance},{from}")]
}

/// The two usual ties and the gateway's moment.
fn args(write: bool) -> Vec<String> {
    let mut a: Vec<String> = [tie(C1, LLAMA, DAY), tie(C2, STRATA, DAY)].concat();
    a.extend(["--gateway-since".into(), GW.to_string()]);
    if write {
        a.push("--write".into());
    }
    a
}

impl Node {
    fn new() -> Node {
        observed(&[], NOW)
    }

    /// The gateway's journal; the cut's line is added.
    fn gateway(mut self, mut lines: Vec<String>) -> Node {
        lines.push(cut_line());
        self.journals.insert(GATEWAY_UNIT, lines);
        self
    }

    fn journal(mut self, unit: &'static str, lines: Vec<String>) -> Node {
        self.journals.insert(unit, lines);
        self
    }

    /// The usual answer with its gateway line.
    fn one_answer() -> Node {
        Node::new()
            .gateway(vec![gw((T + 12) * 1000, &plain())])
            .journal(LLAMA_UNIT, engine(&[answer((T + 11) * 1000)]))
    }

    fn run_with(&mut self, args: &[String], now: u64) -> (Result<(), String>, String) {
        let mut out = Vec::new();
        let (journals, asked) = (&self.journals, &mut self.asked);
        let result = run(
            args,
            &self.store,
            &mut |unit, since| {
                asked.push((unit.to_string(), since));
                let lines = journals.get(unit).cloned().unwrap_or_default();
                Ok(Box::new(lines.into_iter()) as Lines)
            },
            now,
            &mut out,
        );
        (result, String::from_utf8(out).unwrap())
    }

    fn write(&mut self) {
        self.run_with(&args(true), NOW).0.unwrap();
    }

    fn db(&self) -> PathBuf {
        self.store.join(store::FILE)
    }

    fn rows(&self, sql: &str) -> Vec<Vec<Sql>> {
        rows(&self.db(), sql)
    }

    /// Every series and every step, by the configuration, not the row's id.
    fn speeds(&self) -> Vec<Vec<Sql>> {
        let mut all = self.rows(
            "SELECT config, instance, engine, name, first, last FROM speed_series \
             ORDER BY config, instance",
        );
        all.extend(self.rows(
            "SELECT config, instance, tier, start, round(prompt_tokens, 3), \
             round(prompt_s, 3), round(cached_tokens, 3), round(gen_tokens, 3), \
             round(gen_s, 3), round(prompt_ctx, 1), round(gen_ctx, 1), answers, untimed \
             FROM speeds JOIN speed_series ON speed_series.id = speeds.series \
             ORDER BY config, instance, tier, start",
        ));
        all
    }

    /// Of one configuration, the 1 day step: answers and tokens read and
    /// written.
    fn day(&self, config: &str) -> (i64, f64, f64) {
        let found = self.rows(&format!(
            "SELECT SUM(answers), SUM(prompt_tokens), SUM(gen_tokens) FROM speeds \
             JOIN speed_series ON speed_series.id = speeds.series \
             WHERE config = '{config}' AND tier = 5"
        ));
        match found[0][..] {
            [Sql::Integer(a), Sql::Real(p), Sql::Real(g)] => (a, p, g),
            _ => (0, 0.0, 0.0),
        }
    }
}

fn rows(db: &Path, sql: &str) -> Vec<Vec<Sql>> {
    let conn = Connection::open(db).unwrap();
    let mut stmt = conn.prepare(sql).unwrap();
    let width = stmt.column_count();
    let found = stmt
        .query_map([], |r| (0..width).map(|i| r.get(i)).collect())
        .unwrap();
    found.map(Result::unwrap).collect()
}

#[test]
fn sh9_llama_answer_gives_the_observers_own_sums() {
    let seen = json!({"event": "request", "outcome": "done", "status": 200, "ms": 13_000,
        "model": "alpha", "backend": LLAMA, "config": C1, "prompt_n": 900,
        "prompt_ms": 3000.0, "cache_n": 100, "predicted_n": 101, "predicted_ms": 10_000.0});
    // The observer's journal entry, at the gateway line's own time.
    let expected = observed(&[gw((T + 12) * 1000, &seen)], NOW).speeds();
    let mut node = Node::one_answer();
    node.write();
    assert_eq!(node.speeds(), expected);
    let tiers = node.rows("SELECT DISTINCT tier FROM speeds");
    assert_eq!(tiers.len(), 6);
    for unit in [LLAMA_UNIT, STRATA_UNIT] {
        assert!(
            node.asked.contains(&(unit.to_string(), DAY)),
            "{:?}",
            node.asked
        );
    }
}

#[test]
fn sh9_strata_gives_generation_with_context_and_no_prefill() {
    // 101 tokens at 10.1 tok/s: 10 s. No prompt time, so no prefill.
    let seen = json!({"event": "request", "outcome": "done", "status": 200, "ms": 13_000,
        "model": "beta", "backend": STRATA, "config": C2, "prompt_n": 1000,
        "predicted_n": 101, "predicted_ms": 10_000.0});
    let expected = observed(&[gw((T + 12) * 1000, &seen)], NOW).speeds();
    let mut node = Node::new()
        .gateway(vec![gw(
            (T + 12) * 1000,
            &old(STRATA, "beta", 1000, 101, 13_000),
        )])
        .journal(
            STRATA_UNIT,
            vec![strata((T + 12) * 1000 - 20, 101, "10.1", "False")],
        );
    node.write();
    assert_eq!(node.speeds(), expected);
    assert_eq!(node.day(C2), (1, 0.0, 100.0));
}

#[test]
fn sh9_no_gateway_line_or_two_candidates_drops_the_answer() {
    let lines = vec![
        // The one good answer.
        gw((T - 500) * 1000, &plain()),
        // One gateway line for two engine lines.
        gw((T - 300) * 1000, &plain()),
        // Two gateway lines for one engine line.
        gw((T - 200) * 1000, &plain()),
        gw((T - 198) * 1000, &plain()),
        // 4 s from its engine line, and another count of tokens written.
        gw((T - 96) * 1000, &plain()),
        gw((T - 50) * 1000, &old(LLAMA, "alpha", 1000, 55, 13_000)),
    ];
    let engine = engine(&[
        answer((T - 500) * 1000),
        answer((T - 301) * 1000),
        answer((T - 299) * 1000),
        answer((T - 199) * 1000),
        answer((T - 100) * 1000),
        answer((T - 50) * 1000),
    ]);
    let mut node = Node::new().gateway(lines).journal(LLAMA_UNIT, engine);
    node.write();
    assert_eq!(node.day(C1), (1, 900.0, 100.0));
}

#[test]
fn sh9_an_engine_line_alone_counts_only_before_the_gateway() {
    // Before the gateway the context is n_tokens + 1 - written = 1000.
    let alone = observed(
        &[gw(
            (GW - 100) * 1000,
            &json!({"event": "request", "outcome": "done", "status": 200, "ms": 13_000,
                "model": "alpha", "backend": LLAMA, "config": C1, "prompt_n": 900,
                "prompt_ms": 3000.0, "cache_n": 100, "predicted_n": 101,
                "predicted_ms": 10_000.0}),
        )],
        NOW,
    )
    .speeds();
    let mut node = Node::new().gateway(Vec::new()).journal(
        LLAMA_UNIT,
        engine(&[answer((GW - 100) * 1000), answer((GW + 100) * 1000)]),
    );
    node.write();
    assert_eq!(node.speeds(), alone);
}

#[test]
fn sh9_the_day_of_the_cut_holds_both_parts() {
    // The store holds what the observer recorded at the cut.
    let mut node = observed(&[cut_line()], NOW)
        .gateway(vec![
            gw((T + 12) * 1000, &plain()),
            // A line with no `config` after the cut adds nothing.
            gw((CUT + 50) * 1000, &plain()),
        ])
        .journal(
            LLAMA_UNIT,
            engine(&[
                answer((T + 11) * 1000),
                llama((CUT - 1) * 1000 + 999, 40001, 500, 77, 1076),
                answer((CUT + 49) * 1000),
            ]),
        );
    node.write();
    assert_eq!(node.day(C1), (2, 1400.0, 176.0));
    let series = node.rows("SELECT first, last, name FROM speed_series");
    assert_eq!(
        series,
        vec![vec![
            Sql::Integer((T + 12) as i64),
            Sql::Integer(CUT as i64),
            Sql::Text("alpha".into())
        ]]
    );
}

#[test]
fn sh9_each_tie_counts_from_its_own_start() {
    let mut node = Node::new()
        .gateway(vec![
            gw((T - 300) * 1000, &plain()),
            gw((T - 100) * 1000, &plain()),
            gw((T - 300) * 1000, &old(STRATA, "beta", 1000, 51, 13_000)),
            gw((T - 100) * 1000, &old(STRATA, "BETA", 1000, 61, 13_000)),
        ])
        .journal(
            LLAMA_UNIT,
            engine(&[answer((T - 300) * 1000), answer((T - 100) * 1000)]),
        )
        .journal(
            STRATA_UNIT,
            vec![
                strata((T - 300) * 1000, 51, "10.0", "False"),
                strata((T - 100) * 1000, 61, "10.0", "False"),
            ],
        );
    let mut a: Vec<String> = [tie(C1, LLAMA, T - 200), tie(C2, STRATA, DAY)].concat();
    a.extend(["--gateway-since".into(), GW.to_string(), "--write".into()]);
    node.run_with(&a, NOW).0.unwrap();
    assert_eq!(node.day(C1), (1, 900.0, 100.0));
    // A tie with no served name takes every name.
    assert_eq!(node.day(C2), (2, 0.0, 110.0));
}

#[test]
fn sh9_a_served_name_follows_the_child_to_its_new_port() {
    let at = |s: u64| (GW - 500 + s) * 1000;
    let engine = vec![spawn(at(0), "alpha", 40001), spawn(at(1), "gamma", 40002)]
        .into_iter()
        .chain(llama(at(20), 40001, 900, 101, 1100))
        .chain(llama(at(40), 40002, 700, 101, 900))
        // The children start again, the names on new ports.
        .chain([spawn(at(50), "gamma", 40001), spawn(at(51), "alpha", 40003)])
        .chain(llama(at(70), 40003, 800, 101, 1000))
        .chain(llama(at(90), 40001, 600, 101, 800))
        .collect();
    let mut node = Node::new().gateway(Vec::new()).journal(LLAMA_UNIT, engine);
    let a = vec![
        "--tie".into(),
        format!("{C1},{LLAMA},{DAY},alpha"),
        "--gateway-since".into(),
        GW.to_string(),
        "--write".into(),
    ];
    let (result, out) = node.run_with(&a, NOW);
    result.unwrap();
    assert_eq!(node.day(C1), (2, 1700.0, 200.0));
    // What no tie takes is listed by its served name.
    assert!(out.contains("gamma"), "{out}");
}

#[test]
fn sh9_cancelled_failed_and_nonsense_answers_are_left_out() {
    let failed = |outcome: &str| {
        let mut m = plain();
        m["outcome"] = json!(outcome);
        m
    };
    let mut foreign = answer((T - 100) * 1000);
    for line in &mut foreign {
        *line = line.replace(LLAMA_UNIT, "ssh.service");
    }
    let mut node = Node::new()
        .gateway(vec![
            gw((T - 500) * 1000, &plain()),
            gw((T - 400) * 1000, &failed("cancelled")),
            gw((T - 300) * 1000, &failed("error")),
            // Phases of 13 s in a request of 2 s: untimed.
            gw((T - 200) * 1000, &old(LLAMA, "alpha", 1000, 101, 2000)),
            gw((T - 100) * 1000, &plain()),
            gw((T - 80) * 1000, &old(STRATA, "beta", 1000, 51, 13_000)),
            gw((T - 60) * 1000, &{
                let mut m = old(STRATA, "beta", 1000, 61, 13_000);
                m["outcome"] = json!("cancelled");
                m
            }),
            "not json".into(),
            entry(GATEWAY_UNIT, 1, "{\"event\":\"request\""),
        ])
        .journal(
            LLAMA_UNIT,
            engine(&[
                answer((T - 500) * 1000),
                answer((T - 400) * 1000),
                answer((T - 300) * 1000),
                answer((T - 200) * 1000),
                foreign,
            ]),
        )
        .journal(
            STRATA_UNIT,
            vec![
                strata((T - 80) * 1000, 51, "0.0", "False"),
                strata((T - 60) * 1000, 61, "10.0", "True"),
            ],
        );
    node.write();
    assert_eq!(node.day(C1), (1, 900.0, 100.0));
    assert_eq!(node.day(C2), (0, 0.0, 0.0));
    let untimed = node.rows("SELECT * FROM speeds WHERE untimed > 0");
    assert!(untimed.is_empty(), "{untimed:?}");
}

#[test]
fn sh9_an_old_answer_stays_only_in_the_steps_that_reach_it() {
    let mut node = Node::one_answer();
    // Two days later the 5 s, 20 s and 2 min steps no longer reach it.
    node.run_with(&args(true), NOW + 2 * 86_400).0.unwrap();
    let tiers = node.rows("SELECT DISTINCT tier FROM speeds ORDER BY tier");
    let want: Vec<Vec<Sql>> = [3, 4, 5].map(|t| vec![Sql::Integer(t)]).to_vec();
    assert_eq!(tiers, want);
}

#[test]
fn sh9_a_second_write_changes_nothing() {
    let mut node = Node::one_answer();
    node.write();
    let first = node.speeds();
    assert!(!first.is_empty());
    std::fs::remove_file(node.store.join(BACKUP)).unwrap();
    node.write();
    assert_eq!(node.speeds(), first);
}

#[test]
fn sh9_without_write_the_store_is_untouched() {
    let mut node = Node::one_answer();
    let before = std::fs::read(node.db()).unwrap();
    let (result, out) = node.run_with(&args(false), NOW);
    result.unwrap();
    assert!(out.contains(C1), "no report: {out:?}");
    assert!(!out.contains("sentinel"), "a message is printed: {out}");
    assert_eq!(std::fs::read(node.db()).unwrap(), before);
    assert!(!node.store.join(BACKUP).exists());
}

#[test]
fn sh9_the_copy_holds_the_store_as_it_was() {
    let mut node = observed(&[cut_line()], NOW)
        .gateway(vec![gw((T + 12) * 1000, &plain())])
        .journal(LLAMA_UNIT, engine(&[answer((T + 11) * 1000)]));
    let sql = "SELECT * FROM speeds ORDER BY series, tier, start";
    let before = node.rows(sql);
    node.write();
    assert_ne!(node.rows(sql), before);
    assert_eq!(rows(&node.store.join(BACKUP), sql), before);
}

#[test]
fn sh9_a_copy_already_there_stops_the_run() {
    let mut node = Node::one_answer();
    std::fs::write(node.store.join(BACKUP), "earlier").unwrap();
    let (result, _) = node.run_with(&args(true), NOW);
    assert!(result.is_err());
    assert_eq!(std::fs::read(node.store.join(BACKUP)).unwrap(), b"earlier");
    assert!(node.speeds().is_empty());
}

/// Holds the store past the program's wait (5 s), so it takes that long.
#[test]
fn sh9_a_store_held_by_another_is_left_as_it_was() {
    let mut node = Node::one_answer();
    let holder = Connection::open(node.db()).unwrap();
    holder.execute_batch("BEGIN IMMEDIATE").unwrap();
    let (result, _) = node.run_with(&args(true), NOW);
    assert!(result.is_err());
    holder.execute_batch("ROLLBACK").unwrap();
    assert!(node.speeds().is_empty());
    assert!(!node.store.join(BACKUP).exists(), "its own copy stays");
}

#[test]
fn sh9_cursor_and_marks_are_left_as_they_were() {
    let mut said = cut_message();
    said["settings"] = json!("abcdef01");
    said["engine_version"] = json!("1.0");
    let mut node = observed(&[gw(CUT * 1000, &said)], NOW)
        .gateway(vec![gw((T + 12) * 1000, &plain())])
        .journal(LLAMA_UNIT, engine(&[answer((T + 11) * 1000)]));
    let state = |n: &Node| {
        (
            n.rows("SELECT * FROM speed_cursor"),
            n.rows("SELECT * FROM speed_marks"),
        )
    };
    let before = state(&node);
    assert_eq!((before.0.len(), before.1.len()), (1, 1));
    node.write();
    assert_eq!(node.day(C1).0, 2);
    assert_eq!(state(&node), before);
}

#[test]
fn sh9_a_wrong_or_missing_argument_is_refused() {
    let gate = ["--gateway-since".to_string(), GW.to_string()];
    let good = tie(C1, LLAMA, DAY);
    let with_tie = |value: &str| {
        let mut a = vec!["--tie".to_string(), value.to_string()];
        a.extend(gate.clone());
        a
    };
    let cases: Vec<Vec<String>> = vec![
        Vec::new(),
        gate.to_vec(),
        good.to_vec(),
        [&good[..], &gate[..1]].concat(),
        [&good[..], &["--gateway-since".into(), "soon".into()]].concat(),
        [&good[..], &gate[..], &["--tie".into()]].concat(),
        [&good[..], &gate[..], &["--wrte".into()]].concat(),
        with_tie(&format!("{C1},{LLAMA}")),
        with_tie(&format!("nothexid,{LLAMA},{DAY}")),
        with_tie(&format!("{C1},vllm-33334444,{DAY}")),
        with_tie(&format!("{C1},llama.cpp-../x,{DAY}")),
        with_tie(&format!("{C1},{LLAMA},yesterday")),
        [&good[..], &gate[..], &gate[..]].concat(),
    ];
    let mut node = Node::one_answer();
    let before = std::fs::read(node.db()).unwrap();
    for mut case in cases {
        case.push("--write".into());
        assert!(node.run_with(&case, NOW).0.is_err(), "taken: {case:?}");
    }
    assert_eq!(std::fs::read(node.db()).unwrap(), before);
    assert!(!node.store.join(BACKUP).exists());
}

#[test]
fn sh9_a_journal_that_does_not_read_writes_nothing() {
    let node = Node::one_answer();
    let before = std::fs::read(node.db()).unwrap();
    let result = run(
        &args(true),
        &node.store,
        &mut |_, _| Err(std::io::Error::other("no journal")),
        NOW,
        &mut Vec::new(),
    );
    assert!(result.is_err());
    assert_eq!(std::fs::read(node.db()).unwrap(), before);
    assert!(!node.store.join(BACKUP).exists());
}

#[test]
fn sh9_a_missing_or_foreign_store_is_refused_and_not_set_aside() {
    let mut node = Node::one_answer();
    std::fs::remove_file(node.db()).unwrap();
    assert!(node.run_with(&args(true), NOW).0.is_err());
    assert!(!node.db().exists(), "a store was made");
    Connection::open(node.db())
        .unwrap()
        .execute_batch("CREATE TABLE speeds (other INTEGER)")
        .unwrap();
    let before = std::fs::read(node.db()).unwrap();
    assert!(node.run_with(&args(true), NOW).0.is_err());
    assert_eq!(std::fs::read(node.db()).unwrap(), before);
    assert!(!node.tmp.path().join("state/metrics.db.bad").exists());
}

#[test]
fn sh9_a_gateway_journal_with_no_config_line_is_refused() {
    // Without it there is no cut.
    let mut node = Node::one_answer();
    node.journals
        .insert(GATEWAY_UNIT, vec![gw((T + 12) * 1000, &plain())]);
    let before = std::fs::read(node.db()).unwrap();
    assert!(node.run_with(&args(true), NOW).0.is_err());
    assert_eq!(std::fs::read(node.db()).unwrap(), before);
    assert!(!node.store.join(BACKUP).exists());
}

#[test]
fn sh9_two_ties_that_could_take_one_answer_are_refused() {
    let two = |first: &str, second: &str| {
        vec![
            "--tie".to_string(),
            format!("{C1},{LLAMA},{DAY}{first}"),
            "--tie".into(),
            format!("{C2},{LLAMA},{T}{second}"),
            "--gateway-since".into(),
            GW.to_string(),
        ]
    };
    let mut node = Node::one_answer();
    for (first, second) in [
        ("", ""),
        (",alpha", ""),
        ("", ",alpha"),
        (",alpha", ",alpha"),
    ] {
        let case = two(first, second);
        assert!(node.run_with(&case, NOW).0.is_err(), "taken: {case:?}");
    }
    node.run_with(&two(",alpha", ",gamma"), NOW).0.unwrap();
}

#[test]
fn sh9_a_child_with_no_known_name_is_left_out_and_counted() {
    // Nothing says what the child on port 40009 serves.
    let lines = engine(&[
        answer((GW - 300) * 1000),
        llama((GW - 200) * 1000, 40009, 700, 101, 900),
        llama((GW - 100) * 1000, 40009, 600, 101, 800),
    ]);
    let mut node = Node::new().gateway(Vec::new()).journal(LLAMA_UNIT, lines);
    let (result, out) = node.run_with(&args(true), NOW);
    result.unwrap();
    assert_eq!(node.day(C1), (1, 900.0, 100.0));
    assert!(
        out.lines()
            .any(|l| l.trim_start().starts_with("2 ") && l.contains("name not known")),
        "{out}"
    );
}
