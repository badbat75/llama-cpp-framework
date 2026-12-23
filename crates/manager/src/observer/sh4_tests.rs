//! SH4 tests (ARCHITECTURE.md, "The history of the engines' speeds, and the
//! live charts", (7) and (8)): the observer's `Speeds` and `SpeedsList` over
//! `serve_connection`, the store filled as SH3 fills it. The clock is given.
//!
//! Assumed where the design is silent: the requests are
//! `{"Speeds": {"principal", "range", "config", "instance"?}}` and
//! `{"SpeedsList": {"principal"}}`, each answered by one frame of the route's
//! own shape with `done: true`; a bad argument is `metrics-bad-request`, as
//! `History`'s.

use super::sh3_tests::*;
use super::*;
use pai_core::client::pipe::{read_frame, write_frame};
use serde_json::{json, Value};
use std::io::{Cursor, Read, Write};
use std::time::{Duration, SystemTime};

const BFF: u32 = 997;
const I3: &str = "llama.cpp-33333333";

struct Duplex {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}

impl Read for Duplex {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.input.read(buf)
    }
}

impl Write for Duplex {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.output.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct NoJournal;

impl Journal for NoJournal {
    fn tail(&self, _: &[String]) -> io::Result<Vec<u8>> {
        panic!("a speeds request reads no journal")
    }
    fn follow(&self, _: &[String]) -> io::Result<Box<dyn BufRead + Send>> {
        panic!("a speeds request reads no journal")
    }
}

struct Pai(bool);

impl Members for Pai {
    fn is_member(&self, _: &str) -> bool {
        self.0
    }
}

struct Still;

impl Clock for Still {
    fn now_secs(&self) -> u64 {
        0
    }
}

/// The frames answering `request` at the wall time `at`.
fn frames(node: &Node, at: u64, member: bool, request: &Value) -> Vec<Value> {
    let wall = sampler();
    wall.step(SystemTime::UNIX_EPOCH + Duration::from_secs(at));
    let mut bytes = Vec::new();
    write_frame(&mut bytes, request.to_string().as_bytes()).unwrap();
    let mut stream = Duplex {
        input: Cursor::new(bytes),
        output: Vec::new(),
    };
    let deps = Deps {
        journal: &NoJournal,
        members: &Pai(member),
        clock: &Still,
        sampler: &wall,
        store: &node.store,
    };
    let _ = serve_connection(&mut stream, BFF, BFF, &deps);
    let mut out = Cursor::new(stream.output);
    let mut frames = Vec::new();
    while let Some(body) = read_frame(&mut out).unwrap() {
        frames.push(serde_json::from_slice(&body).unwrap());
    }
    frames
}

/// The one frame of a good answer.
fn answer(node: &Node, at: u64, request: &Value) -> Value {
    let mut all = frames(node, at, true, request);
    assert_eq!(all.len(), 1, "{all:?}");
    let frame = all.remove(0);
    assert_eq!(frame["done"], true, "{frame}");
    frame
}

pub(super) fn speeds(node: &Node, at: u64, range: &str, config: &str) -> Value {
    let request = json!({"Speeds": {"principal": "alice", "range": range, "config": config}});
    answer(node, at, &request)
}

fn of_instance(node: &Node, at: u64, range: &str, instance: &str) -> Value {
    let request = json!({"Speeds": {"principal": "alice", "range": range, "config": A,
        "instance": instance}});
    answer(node, at, &request)
}

fn list(node: &Node, at: u64) -> Vec<Value> {
    let frame = answer(node, at, &json!({"SpeedsList": {"principal": "alice"}}));
    let mut all = frame["configurations"]
        .as_array()
        .expect("configurations")
        .clone();
    all.sort_by_key(|c| c["config"].to_string());
    all
}

/// The one configuration of an answer.
pub(super) fn only(answer: &Value) -> &Value {
    let all = answer["configurations"].as_array().expect("configurations");
    assert_eq!(all.len(), 1, "{answer}");
    &all[0]
}

/// `(place, point)` of every place that is not `null`, of `places` in all.
fn held(configuration: &Value, chart: &str, places: usize) -> Vec<(usize, Value)> {
    let all = configuration[chart].as_array().expect(chart);
    assert_eq!(all.len(), places, "{chart}");
    all.iter()
        .enumerate()
        .filter(|(_, p)| !p.is_null())
        .map(|(i, p)| (i, p.clone()))
        .collect()
}

/// A figure that may carry a rounding, to a thousandth.
fn round(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!((n.as_f64().unwrap() * 1000.0).round() / 1000.0),
        Value::Array(a) => a.iter().map(round).collect(),
        Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), round(v))).collect(),
        other => other.clone(),
    }
}

fn filled(lines: &[String]) -> Node {
    let mut node = Node::new();
    node.journal(lines);
    node.minute();
    node
}

#[test]
fn sh4_a_day_has_its_points_its_average_and_its_places() {
    let node = filled(&[line("c1", T + 12, msg())]);
    let answer = round(&speeds(&node, NOW, "24h", A));
    let start = T - 719 * 120;
    assert_eq!(answer["range"], "24h");
    assert_eq!(answer["step"].as_f64(), Some(120.0));
    assert_eq!(answer["start"].as_f64(), Some(start as f64));
    let c = only(&answer);
    let point =
        |i: u64, rate: f64| round(&json!({"t": start + 120 * i, "rate": rate, "context": 1000}));
    assert_eq!(
        held(c, "prefill", 720),
        [(718, point(718, 300.0)), (719, point(719, 300.0))]
    );
    assert_eq!(held(c, "generation", 720), [(719, point(719, 10.0))]);
    let mut rest = c.clone();
    let rest = rest.as_object_mut().unwrap();
    rest.remove("prefill");
    rest.remove("generation");
    assert_eq!(
        Value::Object(rest.clone()),
        round(&json!({"config": A, "name": "alpha", "engine": "llama.cpp",
            "instances": ["11111111"], "untimed": 0, "marks": [],
            "average": {"prefill": {"rate": 300, "context": 1000},
                "generation": {"rate": 10, "context": 1000}}}))
    );
}

#[test]
fn sh4_each_range_has_its_step_its_places_and_the_step_still_filling_last() {
    let node = filled(&[line("c1", T + 12, msg())]);
    for (range, step, places) in [
        ("1h", 5, 720),
        ("4h", 20, 720),
        ("24h", 120, 720),
        ("7d", 900, 672),
        ("30d", 3600, 720),
        ("1y", 86_400, 366),
    ] {
        let answer = speeds(&node, T + 12, range, A);
        let start = (((T + 12) / step) - (places as u64 - 1)) * step;
        assert_eq!(answer["step"].as_f64(), Some(step as f64), "{range}");
        assert_eq!(answer["start"].as_f64(), Some(start as f64), "{range}");
        let points = held(only(&answer), "generation", places);
        let last = points.last().unwrap_or_else(|| panic!("{range}: no point"));
        assert_eq!(last.0, places - 1, "{range}");
    }
}

/// A reading of `tokens` in `secs` seconds with the context `context`.
fn timed(cursor: &str, at: u64, backend: &str, context: u64, secs: u64) -> String {
    let mut message = reading(A, 100, secs);
    message["backend"] = json!(backend);
    message["cache_n"] = json!(context - 100);
    line(cursor, at, message)
}

#[test]
fn sh4_two_instances_are_one_series_of_their_sums_and_instance_gives_one() {
    let node = filled(&[
        timed("c1", T + 1, I1, 1000, 1),
        timed("c2", T + 8, I3, 6000, 4),
    ]);
    let both = speeds(&node, NOW, "24h", A);
    let c = only(&both);
    let points = held(c, "prefill", 720);
    assert_eq!(points.len(), 1, "{points:?}");
    assert_eq!(points[0].1["rate"].as_f64(), Some(40.0), "not 62.5");
    assert_eq!(points[0].1["context"].as_f64(), Some(5000.0), "by time");
    assert_eq!(c["instances"], json!(["11111111", "33333333"]));
    let one = of_instance(&node, NOW, "24h", "33333333");
    let c = only(&one);
    assert_eq!(held(c, "prefill", 720)[0].1["rate"].as_f64(), Some(25.0));
    assert_eq!(c["average"]["prefill"]["rate"].as_f64(), Some(25.0));
    assert_eq!(
        c["instances"],
        json!(["11111111", "33333333"]),
        "all of the configuration's"
    );
}

#[test]
fn sh4_the_average_is_of_the_sums_not_of_the_points() {
    let mut node = Node::new();
    node.now = T + 200;
    node.journal(&[
        timed("c1", T + 1, I1, 1000, 1),
        timed("c2", T + 128, I1, 6000, 4),
    ]);
    node.minute();
    let answer = speeds(&node, T + 200, "24h", A);
    let c = only(&answer);
    let rates: Vec<f64> = held(c, "prefill", 720)
        .iter()
        .filter_map(|(_, p)| p["rate"].as_f64())
        .collect();
    assert_eq!(rates, [100.0, 25.0]);
    assert_eq!(c["average"]["prefill"]["rate"].as_f64(), Some(40.0));
    assert_eq!(c["average"]["prefill"]["context"].as_f64(), Some(5000.0));
    assert_eq!(c["average"]["generation"], Value::Null, "nothing written");
    assert_eq!(held(c, "generation", 720), []);
}

#[test]
fn sh4_a_series_with_no_work_in_the_range_keeps_its_entry_all_null() {
    let node = filled(&[line("c1", T + 12, msg())]);
    let answer = speeds(&node, T + 7200, "1h", A);
    let c = only(&answer);
    assert_eq!(held(c, "prefill", 720), []);
    assert_eq!(held(c, "generation", 720), []);
    assert_eq!(c["average"], json!({"prefill": null, "generation": null}));
    assert_eq!(c["untimed"], 0);
    assert_eq!(c["instances"], json!(["11111111"]));
}

#[test]
fn sh4_untimed_counts_the_ranges_answers() {
    let bare = with(json!({"prompt_n": null, "prompt_ms": null, "cache_n": null,
        "predicted_n": null, "predicted_ms": null}));
    let node = filled(&[line("c1", T + 12, bare.clone()), line("c2", T + 13, bare)]);
    let answer = speeds(&node, NOW, "1h", A);
    assert_eq!(only(&answer)["untimed"], 2);
    let later = speeds(&node, T + 7200, "1h", A);
    assert_eq!(only(&later)["untimed"], 0);
}

#[test]
fn sh4_an_id_nobody_knows_is_an_empty_list() {
    let node = filled(&[line("c1", T + 12, msg())]);
    assert_eq!(speeds(&node, NOW, "24h", B)["configurations"], json!([]));
    let other = of_instance(&node, NOW, "24h", "99999999");
    assert_eq!(other["configurations"], json!([]));
}

#[test]
fn sh4_a_missing_or_broken_store_reads_empty() {
    let node = Node::new();
    assert_eq!(speeds(&node, NOW, "24h", A)["configurations"], json!([]));
    assert_eq!(list(&node, NOW), Vec::<Value>::new());
    std::fs::write(node.store.join(super::store::FILE), "not a database").unwrap();
    assert_eq!(speeds(&node, NOW, "24h", A)["configurations"], json!([]));
    assert_eq!(list(&node, NOW), Vec::<Value>::new());
}

#[test]
fn sh4_the_list_names_each_configuration_once_with_its_latest_name() {
    let mut old = reading(A, 100, 1);
    old["model"] = json!("old");
    let mut new = reading(A, 100, 1);
    new["model"] = json!("new");
    new["backend"] = json!(I3);
    let mut bare = with(
        json!({"config": B, "backend": I2, "model": "beta", "prompt_n": null,
        "prompt_ms": null, "cache_n": null, "predicted_n": null, "predicted_ms": null}),
    );
    bare["ms"] = json!(10);
    let node = filled(&[
        line("c1", T + 1, old),
        line("c2", T + 8, new),
        line("c3", T + 20, bare),
    ]);
    assert_eq!(
        list(&node, NOW),
        [
            json!({"config": A, "name": "new", "engine": "llama.cpp",
                "instances": ["11111111", "33333333"], "first": T + 1, "last": T + 8}),
            json!({"config": B, "name": "beta", "engine": "strata",
                "instances": ["22222222"], "first": T + 20, "last": T + 20}),
        ]
    );
}

#[test]
fn sh4_a_user_out_of_pai_reads_nothing() {
    let node = filled(&[line("c1", T + 12, msg())]);
    for request in [
        json!({"Speeds": {"principal": "eve", "range": "24h", "config": A}}),
        json!({"SpeedsList": {"principal": "eve"}}),
    ] {
        let frames = frames(&node, NOW, false, &request);
        assert_eq!(frames, [json!({"error": "not-authorized"})], "{request}");
    }
}

/// The arguments are judged before the membership, as `History`'s.
#[test]
fn sh4_a_bad_argument_is_refused_before_the_membership() {
    let node = Node::new();
    for request in [
        json!({"Speeds": {"principal": "alice", "range": "5m", "config": A}}),
        json!({"Speeds": {"principal": "alice", "range": "2h", "config": A}}),
        json!({"Speeds": {"principal": "alice", "config": A}}),
        json!({"Speeds": {"principal": "alice", "range": "1h"}}),
        json!({"Speeds": {"principal": "alice", "range": "1h", "config": "x' OR 1=1"}}),
        json!({"Speeds": {"principal": "alice", "range": "1h", "config": A, "instance": "../x"}}),
        json!({"Speeds": {"range": "1h", "config": A}}),
        json!({"SpeedsList": {}}),
    ] {
        let frames = frames(&node, NOW, false, &request);
        assert_eq!(
            frames,
            [json!({"error": "metrics-bad-request"})],
            "{request}"
        );
    }
}
