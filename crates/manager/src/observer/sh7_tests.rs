//! SH7 tests, the observer's part (ARCHITECTURE.md, "The history of the
//! engines' speeds, and the live charts", (5) and (7); DATA-MODEL.md 3.2,
//! `speed_marks`): a line's `engine_version` and `settings`, and the marks the
//! `Speeds` answer gives where one differs from the last.

use super::sh3_tests::*;
use super::sh4_tests::{only, speeds};
use rusqlite::Connection;
use serde_json::{json, Value};

const OLD: &str = "1111aaaa";
const NEW: &str = "2222bbbb";

/// An answer ended at `at` with these values; `null` leaves one out.
fn answered(cursor: &str, at: u64, version: Value, settings: Value) -> String {
    let message = with(json!({"engine_version": version, "settings": settings}));
    line(cursor, at, message)
}

/// The marks of `A` over `range` at `at`, by time then kind, without their
/// sides (`sh10_tests.rs`).
fn marks(node: &Node, at: u64, range: &str) -> Vec<Value> {
    let answer = speeds(node, at, range, A);
    let mut marks = only(&answer)["marks"].as_array().expect("marks").clone();
    marks.sort_by_key(|m| {
        (
            u64::MAX - m["t"].as_u64().unwrap(),
            m["kind"].as_str().map(str::to_string),
        )
    });
    for mark in &mut marks {
        let mark = mark.as_object_mut().expect("a mark");
        mark.remove("before");
        mark.remove("after");
    }
    marks
}

fn mark(t: u64, kind: &str, version: Option<&str>) -> Value {
    json!({"t": t, "instance": "11111111", "kind": kind, "version": version})
}

#[test]
fn sh7_a_series_first_answer_and_an_unchanged_one_are_no_mark() {
    let mut node = Node::new();
    node.journal(&[
        answered("c1", T + 1, json!("0.1.91"), json!(OLD)),
        answered("c2", T + 20, json!("0.1.91"), json!(OLD)),
    ]);
    node.minute();
    assert_eq!(marks(&node, T + 60, "1h"), Vec::<Value>::new());
}

#[test]
fn sh7_a_change_is_marked_at_the_first_answer_after_it_newest_first() {
    let mut node = Node::new();
    node.journal(&[
        answered("c1", T + 1, json!("0.1.91"), json!(OLD)),
        answered("c2", T + 10, json!("0.1.91"), json!(NEW)),
        answered("c3", T + 20, json!("0.1.92"), json!(NEW)),
        answered("c4", T + 30, json!("0.1.92"), json!(NEW)),
    ]);
    node.minute();
    assert_eq!(
        marks(&node, T + 60, "1h"),
        [
            mark(T + 20, "version", Some("0.1.92")),
            mark(T + 10, "settings", None),
        ]
    );
    let raw = speeds(&node, T + 60, "1h", A);
    assert_eq!(only(&raw)["marks"][0]["t"], T + 20, "newest first");
}

#[test]
fn sh7_both_changed_at_once_are_two_marks_of_one_time() {
    let mut node = Node::new();
    node.journal(&[
        answered("c1", T + 1, json!("0.1.91"), json!(OLD)),
        answered("c2", T + 10, json!("0.1.92"), json!(NEW)),
    ]);
    node.minute();
    assert_eq!(
        marks(&node, T + 60, "1h"),
        [
            mark(T + 10, "settings", None),
            mark(T + 10, "version", Some("0.1.92")),
        ]
    );
}

/// An answer given while the instance waits for a restart says neither: it is
/// no change, and nothing is forgotten.
#[test]
fn sh7_an_answer_without_the_values_changes_nothing() {
    let mut node = Node::new();
    node.journal(&[
        answered("c1", T + 1, json!("0.1.91"), json!(OLD)),
        answered("c2", T + 10, Value::Null, Value::Null),
        answered("c3", T + 20, json!("0.1.91"), json!(OLD)),
    ]);
    node.minute();
    assert_eq!(marks(&node, T + 60, "1h"), Vec::<Value>::new());
}

/// An instance launched before the upgrade says no version until its next
/// start: a value first known is no mark.
#[test]
fn sh7_a_value_first_known_is_no_mark() {
    let mut node = Node::new();
    node.journal(&[
        answered("c1", T + 1, Value::Null, json!(OLD)),
        answered("c2", T + 10, json!("0.1.91"), json!(OLD)),
        answered("c3", T + 20, json!("0.1.92"), json!(OLD)),
    ]);
    node.minute();
    assert_eq!(
        marks(&node, T + 60, "1h"),
        [mark(T + 20, "version", Some("0.1.92"))]
    );
}

/// The earlier value is older than the range asked, and held across a restart
/// of the observer.
#[test]
fn sh7_a_mark_whose_earlier_value_is_older_than_the_range_is_still_told() {
    let mut node = Node::new();
    node.journal(&[answered("c1", T + 1, json!("0.1.91"), json!(OLD))]);
    node.minute();
    node.restart();
    node.now = T + 7260;
    node.journal(&[
        answered("c1", T + 1, json!("0.1.91"), json!(OLD)),
        answered("c2", T + 7200, json!("0.1.91"), json!(NEW)),
    ]);
    node.minute();
    assert_eq!(
        marks(&node, T + 7300, "1h"),
        [mark(T + 7200, "settings", None)]
    );
}

#[test]
fn sh7_values_that_are_nonsense_make_no_mark() {
    let mut node = Node::new();
    let long = "1".repeat(129);
    node.journal(&[
        answered("c1", T + 1, json!("0.1.91"), json!(OLD)),
        answered("c2", T + 10, json!("0.1\n92"), json!("not hex!")),
        answered("c3", T + 20, json!(long), json!("1111aaaa0")),
        answered("c4", T + 30, json!(7), json!({"a": 1})),
        answered("c5", T + 40, json!("0.1.91"), json!(OLD)),
    ]);
    node.minute();
    assert_eq!(marks(&node, T + 60, "1h"), Vec::<Value>::new());
}

/// A store of SH3 holds no `speed_marks`: it reads, keeps its sums and is not
/// set aside.
#[test]
fn sh7_a_store_without_marks_is_opened_without_loss() {
    let mut node = Node::new();
    node.journal(&[answered("c1", T + 1, Value::Null, Value::Null)]);
    node.minute();
    let path = node.store.join(super::store::FILE);
    Connection::open(&path)
        .unwrap()
        .execute_batch("DROP TABLE IF EXISTS speed_marks")
        .unwrap();
    let before = speeds(&node, T + 60, "1h", A);
    assert_eq!(only(&before)["marks"], json!([]));

    node.restart();
    node.journal(&[
        answered("c1", T + 1, Value::Null, Value::Null),
        answered("c2", T + 90, json!("0.1.91"), json!(OLD)),
        answered("c3", T + 100, json!("0.1.92"), json!(OLD)),
    ]);
    node.now = T + 120;
    node.minute();
    assert_eq!(
        marks(&node, T + 130, "1h"),
        [mark(T + 100, "version", Some("0.1.92"))]
    );
    let answers = node.query("SELECT TOTAL(answers) FROM speeds WHERE tier = 5", |r| {
        r.get::<_, f64>(0)
    });
    assert_eq!(answers, [3.0]);
    assert!(!node.store.join("metrics.db.bad").exists());
}

/// The stderr of `test` run alone in a child of this binary with `CHILD` set.
fn stderr_of(test: &str) -> String {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("observer::sh7_tests::{test}"),
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("1 passed"), "{said}\n{err}");
    err
}

const CHILD: &str = "PAI_SH7_CHILD";
/// Printed by the child before each read, so a line is told by its read.
const MARK: &str = "--read--";
const SENTINEL: &str = "sentinel-from-the-journal";

/// The non-empty lines each read wrote.
fn per_read(stderr: &str) -> Vec<usize> {
    stderr
        .split(MARK)
        .skip(1)
        .map(|part| part.lines().filter(|l| !l.trim().is_empty()).count())
        .collect()
}

#[test]
fn sh7_a_failing_journalctl_is_logged_once_a_streak_without_its_content() {
    if std::env::var_os(CHILD).is_none() {
        let err = stderr_of("sh7_a_failing_journalctl_is_logged_once_a_streak_without_its_content");
        assert_eq!(per_read(&err), [1, 0, 0, 1, 0], "{err}");
        assert!(!err.contains(SENTINEL), "{err}");
        return;
    }
    let node = Node::new();
    let mut message = msg();
    message["model"] = json!(SENTINEL);
    node.journal(&[line("c1", T + 1, message)]);
    let fail = node.tmp.path().join("fail");
    for failing in [true, true, false, true, true] {
        if failing {
            std::fs::write(&fail, "").unwrap();
        } else {
            std::fs::remove_file(&fail).unwrap();
        }
        eprintln!("{MARK}");
        super::speeds::read(&node.reader(), &node.feed, node.now);
    }
}

#[test]
fn sh7_a_journalctl_that_cannot_start_is_logged_once_a_streak() {
    if std::env::var_os(CHILD).is_none() {
        let err = stderr_of("sh7_a_journalctl_that_cannot_start_is_logged_once_a_streak");
        assert_eq!(per_read(&err), [1, 0, 0, 1], "{err}");
        return;
    }
    let node = Node::new();
    for starts in [false, false, true, false] {
        let mut reader = node.reader();
        if !starts {
            reader.program = node.tmp.path().join("no-journalctl");
        }
        eprintln!("{MARK}");
        super::speeds::read(&reader, &node.feed, node.now);
    }
}
