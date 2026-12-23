//! SH10a tests (ARCHITECTURE.md, "The history of the engines' speeds, and the
//! live charts", (10); DATA-MODEL.md 3.2, `speed_spans`): the `before` and
//! `after` of each mark of the `Speeds` answer, read through the wire.

use super::sh3_tests::*;
use super::sh4_tests::{only, speeds};
use super::store;
use rusqlite::Connection;
use serde_json::{json, Value};

const S1: &str = "1111aaaa";
const S2: &str = "2222bbbb";
const S3: &str = "3333cccc";
const S4: &str = "4444dddd";

/// Journal lines, one second apart unless `at` is moved.
struct Log {
    lines: Vec<String>,
    at: u64,
}

impl Log {
    fn new() -> Log {
        Log {
            lines: Vec::new(),
            at: T,
        }
    }

    fn push(&mut self, count: usize, message: &Value) -> &mut Log {
        for _ in 0..count {
            self.at += 1;
            let cursor = format!("c{}", self.lines.len());
            self.lines.push(line(&cursor, self.at, message.clone()));
        }
        self
    }
}

/// An answer reading 100 tokens in `secs` seconds under these values; `None`
/// leaves one out.
fn answer(secs: u64, settings: Option<&str>, version: Option<&str>) -> Value {
    let mut m = reading(A, 100, secs);
    if let Some(s) = settings {
        m["settings"] = json!(s);
    }
    if let Some(v) = version {
        m["engine_version"] = json!(v);
    }
    m
}

fn set(settings: &str) -> Value {
    answer(1, Some(settings), Some("1.0"))
}

fn filled(log: &Log) -> Node {
    let mut node = Node::new();
    // A commit is not due before `NOW`.
    node.now = (log.at + 30).max(NOW);
    node.journal(&log.lines);
    node.minute();
    node
}

/// Figures to a thousandth.
fn rounded(v: &Value) -> Value {
    match v {
        Value::Number(n) if n.is_f64() => {
            json!((n.as_f64().unwrap() * 1000.0).round() / 1000.0)
        }
        Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), rounded(v))).collect(),
        other => other.clone(),
    }
}

/// The marks of `A`, newest first, then by kind.
fn marks(node: &Node, at: u64, range: &str) -> Vec<Value> {
    let answer = speeds(node, at, range, A);
    let mut marks = only(&answer)["marks"].as_array().expect("marks").clone();
    marks.sort_by_key(|m| {
        (
            u64::MAX - m["t"].as_u64().unwrap(),
            m["kind"].as_str().map(str::to_string),
        )
    });
    marks.iter().map(rounded).collect()
}

/// A side with too few answers for a figure.
fn few(answers: u64) -> Value {
    json!({"answers": answers, "prefill": null, "generation": null})
}

/// A side of answers that only read.
fn read_side(answers: u64, rate: f64, context: f64) -> Value {
    json!({"answers": answers, "prefill": {"rate": rate, "context": context},
        "generation": null})
}

/// `(before, after)` of each mark.
fn sides(marks: &[Value]) -> Vec<(Value, Value)> {
    marks
        .iter()
        .map(|m| (m["before"].clone(), m["after"].clone()))
        .collect()
}

/// The first answer after the change began before the mark's time: it counts
/// with the settings it names. All 40 are in one step of the range.
#[test]
fn sh10_each_side_is_the_answers_of_its_settings_to_the_answer() {
    let mut log = Log::new();
    log.push(20, &set(S1))
        .push(20, &answer(2, Some(S2), Some("1.0")));
    let node = filled(&log);
    let got = marks(&node, log.at + 30, "1y");
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["t"], T + 21);
    assert_eq!(
        sides(&got),
        [(read_side(20, 100.0, 100.0), read_side(20, 50.0, 100.0))]
    );
}

#[test]
fn sh10_under_twenty_answers_a_side_gives_only_its_count() {
    let mut log = Log::new();
    log.push(19, &set(S1)).push(20, &set(S2));
    let node = filled(&log);
    assert_eq!(
        sides(&marks(&node, log.at + 30, "1h")),
        [(few(19), read_side(20, 100.0, 100.0))]
    );
}

#[test]
fn sh10_the_generation_of_a_side_is_its_tokens_over_its_seconds() {
    let mut log = Log::new();
    let old = with(json!({"settings": S1}));
    let new = with(json!({"settings": S2}));
    // 13 s of request each: apart enough not to matter.
    log.push(20, &old).push(20, &new);
    let node = filled(&log);
    let got = sides(&marks(&node, log.at + 30, "1h"));
    assert_eq!(
        got[0].0,
        json!({"answers": 20, "prefill": {"rate": 300.0, "context": 1000.0},
            "generation": {"rate": 10.0, "context": 1000.0}})
    );
}

#[test]
fn sh10_the_length_of_a_side_is_weighted_by_time() {
    let of = |secs: u64, context: u64| {
        let mut m = answer(secs, Some(S1), None);
        m["cache_n"] = json!(context - 100);
        m
    };
    let mut log = Log::new();
    log.push(10, &of(1, 1000))
        .push(10, &of(4, 6000))
        .push(1, &set(S2));
    let node = filled(&log);
    let got = sides(&marks(&node, log.at + 30, "1h"));
    assert_eq!(got[0].0, read_side(20, 40.0, 5000.0));
}

#[test]
fn sh10_an_answer_without_usable_timings_is_not_counted() {
    let mut bare = answer(1, Some(S1), Some("1.0"));
    bare.as_object_mut().unwrap().remove("prompt_n");
    let mut log = Log::new();
    log.push(2, &set(S1)).push(3, &bare).push(1, &set(S2));
    let node = filled(&log);
    assert_eq!(sides(&marks(&node, log.at + 30, "1h")), [(few(2), few(1))]);
}

/// Settings, version, settings: each stretch between two changes is the
/// `after` of one and the `before` of the next.
#[test]
fn sh10_a_stretch_ends_at_the_neighbouring_change_of_either_kind() {
    let mut log = Log::new();
    log.push(1, &set(S1))
        .push(2, &set(S2))
        .push(3, &answer(1, Some(S2), Some("2.0")))
        .push(4, &answer(1, Some(S3), Some("2.0")));
    let node = filled(&log);
    assert_eq!(
        sides(&marks(&node, log.at + 30, "1h")),
        [(few(3), few(4)), (few(2), few(3)), (few(1), few(2))]
    );
}

#[test]
fn sh10_two_marks_of_one_moment_have_the_same_sides() {
    let mut log = Log::new();
    log.push(2, &set(S1))
        .push(3, &answer(1, Some(S2), Some("2.0")));
    let node = filled(&log);
    let got = marks(&node, log.at + 30, "1h");
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(sides(&got), [(few(2), few(3)), (few(2), few(3))]);
}

#[test]
fn sh10_a_version_first_known_does_not_cut_a_stretch() {
    let mut log = Log::new();
    log.push(2, &answer(1, Some(S1), None))
        .push(3, &set(S1))
        .push(1, &set(S2));
    let node = filled(&log);
    assert_eq!(sides(&marks(&node, log.at + 30, "1h")), [(few(5), few(1))]);
}

/// No settings, only a version, or nonsense for them: in the charts, in no
/// side.
#[test]
fn sh10_a_line_that_does_not_name_its_settings_is_in_no_side() {
    let mut log = Log::new();
    log.push(2, &set(S1))
        .push(1, &answer(1, None, None))
        .push(1, &answer(1, None, Some("1.0")))
        .push(1, &answer(1, Some("not hex!"), Some("1.0")))
        .push(3, &set(S2))
        .push(1, &answer(1, None, None));
    let node = filled(&log);
    assert_eq!(sides(&marks(&node, log.at + 30, "1h")), [(few(2), few(3))]);
    let charted = node.query("SELECT TOTAL(answers) FROM speeds WHERE tier = 5", |r| {
        r.get::<_, f64>(0)
    });
    assert_eq!(charted, [9.0]);
}

/// The second stretch is older than the range asked and counts whole.
#[test]
fn sh10_a_side_reaches_past_the_range_to_the_neighbouring_change() {
    let mut log = Log::new();
    log.push(1, &set(S1)).push(3, &set(S2));
    log.at = T + 7200;
    log.push(1, &set(S3));
    let node = filled(&log);
    let got = marks(&node, log.at + 30, "1h");
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(sides(&got), [(few(3), few(1))]);
}

#[test]
fn sh10_the_sides_are_the_same_at_every_range_and_after_the_steps_expire() {
    let mut log = Log::new();
    log.push(20, &set(S1)).push(20, &set(S2));
    let mut node = filled(&log);
    let want = [(read_side(20, 100.0, 100.0), read_side(20, 100.0, 100.0))];
    assert_eq!(sides(&marks(&node, log.at + 30, "1h")), want);
    assert_eq!(sides(&marks(&node, log.at + 30, "1y")), want);
    node.now = T + 3 * 86_400;
    node.minute();
    assert_eq!(sides(&marks(&node, node.now, "7d")), want);
}

#[test]
fn sh10_each_instance_has_its_own_sides() {
    let other = |settings: &str| {
        let mut m = set(settings);
        m["backend"] = json!("llama.cpp-33333333");
        m
    };
    let mut log = Log::new();
    log.push(1, &set(S1))
        .push(5, &other(S3))
        .push(2, &set(S2))
        .push(6, &other(S4));
    let node = filled(&log);
    let got: Vec<(Value, Value, Value)> = marks(&node, log.at + 30, "1h")
        .iter()
        .map(|m| {
            (
                m["instance"].clone(),
                m["before"].clone(),
                m["after"].clone(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (json!("33333333"), few(5), few(6)),
            (json!("11111111"), few(1), few(2)),
        ]
    );
}

#[test]
fn sh10_later_answers_add_to_the_stretch_the_store_holds_after_a_restart() {
    let mut log = Log::new();
    log.push(2, &set(S1)).push(3, &set(S2));
    let mut node = filled(&log);
    node.restart();
    log.push(4, &set(S2));
    node.journal(&log.lines);
    node.minute();
    assert_eq!(sides(&marks(&node, node.now, "1h")), [(few(2), few(7))]);
}

/// The sums and the cursor are one transaction.
#[test]
fn sh10_a_failed_commit_and_a_restart_count_no_answer_twice() {
    let mut log = Log::new();
    log.push(2, &set(S1)).push(3, &set(S2));
    let mut node = filled(&log);
    let conn = Connection::open(node.store.join(store::FILE)).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER t1 BEFORE INSERT ON speed_cursor BEGIN SELECT RAISE(ABORT, 'x'); END; \
         CREATE TRIGGER t2 BEFORE UPDATE ON speed_cursor BEGIN SELECT RAISE(ABORT, 'x'); END;",
    )
    .unwrap();
    log.push(4, &set(S2));
    node.journal(&log.lines);
    node.minute();
    conn.execute_batch("DROP TRIGGER t1; DROP TRIGGER t2;")
        .unwrap();
    node.restart();
    node.minute();
    node.restart();
    node.minute();
    assert_eq!(sides(&marks(&node, node.now, "1h")), [(few(2), few(7))]);
}

/// A store of SH7 holds no `speed_spans`: it opens with everything kept, is
/// given the table empty, and nothing is counted back into it.
#[test]
fn sh10_a_store_without_the_sums_gains_the_table_and_knows_no_earlier_side() {
    let mut log = Log::new();
    log.push(2, &set(S1)).push(2, &set(S2)).push(2, &set(S3));
    let mut node = filled(&log);
    Connection::open(node.store.join(store::FILE))
        .unwrap()
        .execute_batch("DROP TABLE IF EXISTS speed_spans")
        .unwrap();
    let got = marks(&node, node.now, "1h");
    assert_eq!(
        got.len(),
        2,
        "the marks are read without the table: {got:?}"
    );

    node.restart();
    log.push(2, &set(S3)).push(1, &set(S4));
    node.journal(&log.lines);
    node.minute();
    assert!(!node.store.join("metrics.db.bad").exists());
    let charted = node.query("SELECT TOTAL(answers) FROM speeds WHERE tier = 5", |r| {
        r.get::<_, f64>(0)
    });
    assert_eq!(charted, [9.0], "the sums of the steps are kept");

    let got = marks(&node, node.now, "1h");
    assert_eq!(got.len(), 3, "{got:?}");
    assert_eq!(sides(&got[..1]), [(few(2), few(1))]);
    assert_eq!(got[1].get("before"), Some(&Value::Null), "{got:?}");
    // The newest old mark counts the answers since the install.
    assert_eq!(got[1]["after"], few(2), "{got:?}");
    let unknown = json!({"t": T + 3, "instance": "11111111", "kind": "settings",
        "version": null, "before": null, "after": null});
    assert_eq!(got[2], unknown);
}

/// The live store's shape: one series whose only mark is its first known
/// values, and no sums.
#[test]
fn sh10_the_first_change_after_the_install_has_the_answers_since_it_before() {
    let mut log = Log::new();
    log.push(3, &set(S1));
    let mut node = filled(&log);
    Connection::open(node.store.join(store::FILE))
        .unwrap()
        .execute_batch("DROP TABLE IF EXISTS speed_spans")
        .unwrap();
    node.restart();
    log.push(2, &set(S1));
    node.journal(&log.lines);
    node.minute();
    log.push(1, &set(S2));
    node.journal(&log.lines);
    node.minute();
    assert_eq!(sides(&marks(&node, node.now, "1h")), [(few(2), few(1))]);
}

#[test]
fn sh10_a_sums_table_of_another_shape_sets_the_store_aside() {
    let mut log = Log::new();
    log.push(1, &set(S1));
    let mut node = filled(&log);
    Connection::open(node.store.join(store::FILE))
        .unwrap()
        .execute_batch("DROP TABLE IF EXISTS speed_spans; CREATE TABLE speed_spans (x)")
        .unwrap();
    node.restart();
    node.minute();
    assert!(node.store.join("metrics.db.bad").exists());
}

/// The times of the rows of `speed_spans`.
fn spans(node: &Node) -> Vec<i64> {
    node.query("SELECT at FROM speed_spans ORDER BY at", |r| r.get(0))
}

#[test]
fn sh10_sums_go_with_their_mark() {
    let mut log = Log::new();
    log.push(1, &set(S1)).push(1, &set(S2)).push(1, &set(S3));
    let mut node = filled(&log);
    let at = |s: u64| (T + s) as i64;
    assert_eq!(spans(&node), [at(1), at(2), at(3)]);
    // A year on: the two marks before the newest old one go.
    log.at = T + 370 * 86_400;
    log.push(1, &set(S3));
    node.now = log.at + 30;
    node.journal(&log.lines);
    node.minute();
    assert_eq!(spans(&node), [at(3)]);
}

#[test]
fn sh10_sums_go_with_their_series() {
    let mut log = Log::new();
    log.push(1, &set(S1)).push(1, &set(S2));
    let mut node = filled(&log);
    assert_eq!(spans(&node).len(), 2);
    node.now = T + 370 * 86_400;
    node.minute();
    assert_eq!(spans(&node), Vec::<i64>::new());
}
