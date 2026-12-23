//! SH11c (ARCHITECTURE.md, "The history of the engines' speeds, and the live
//! charts", (11)(f)2): a run that speaks for itself, whose timed gateway
//! answers are never counted from its journal, is named in `unread`.
//!
//! Assumed where the design is silent: `unread` holds instance ids without the
//! engine; a journal answer starts the count of 20 again; the observer's journal
//! line names the instance.

use super::sh3_tests::{reading, with, Node, A, NOW, T};
use super::sh4_tests::answer;
use pai_core::engine::Engine;
use serde_json::{json, Value};

const UNIT: &str = "llama.cpp@11111111.service";
const RUN: &str = "0123456789abcdef0123456789abcdef";
const INSTANCE: &str = "11111111";

const RUN2: &str = "fedcba9876543210fedcba9876543210";

/// The instances the node's record holds, under the redirected root.
fn record(engine: Engine, ids: &[&str]) {
    let dir = pai_core::paths::engine_config_dir_of(engine);
    std::fs::create_dir_all(&dir).unwrap();
    let text: String = ids.iter().map(|id| format!("[{id}]\n")).collect();
    std::fs::write(dir.join("instances.ini"), text).unwrap();
}

/// Points this process at a node of `root` with both instances in its record.
fn node_at(root: &tempfile::TempDir) {
    pai_core::paths::redirect_for_tests(root.path());
    record(Engine::LlamaCpp, &[INSTANCE]);
    record(Engine::Strata, &["22222222"]);
}

/// Runs the test `name` alone in a child, on such a node.
fn on_a_node(name: &str, body: impl FnOnce()) {
    let module = module_path!().split_once("::").unwrap().1;
    pai_core::isolated::isolated(&format!("{module}::{name}"), || {
        let root = tempfile::tempdir().unwrap();
        node_at(&root);
        body();
    });
}

/// The lines of a node, in order, each with its own cursor.
#[derive(Default)]
struct Journal(Vec<String>);

impl Journal {
    /// Each line a second after the one before: a gateway line at the saved
    /// time is skipped as read.
    fn said(&mut self, unit: &str, message: String) {
        let at = T - 100 + self.0.len() as u64;
        let cursor = format!("s=0;i={}", self.0.len());
        self.0.push(
            json!({"__CURSOR": cursor, "__REALTIME_TIMESTAMP": (at * 1_000_000).to_string(),
                "_SYSTEMD_UNIT": unit, "_SYSTEMD_INVOCATION_ID": RUN, "MESSAGE": message})
            .to_string(),
        );
    }

    fn engine(&mut self, message: &str) {
        self.said(UNIT, message.to_string());
    }

    fn launch(&mut self, usage: &str) {
        let line = json!({"event": "launch", "version": "1", "models": [
            {"config": A, "settings": "df4f53c2", "name": "alpha", "use": usage}]});
        self.engine(&line.to_string());
        self.engine("0.03 I srv load: spawning server instance with name=alpha on port 40001");
    }

    fn gateway(&mut self, times: usize, message: &Value) {
        for _ in 0..times {
            self.said("private-ai-gateway.service", message.to_string());
        }
    }

    /// One answer in the engine's own lines.
    fn engine_answer(&mut self) {
        for line in [
            "[40001] 0.44 I slot print_timing: id  0 | task 5 | prompt eval time =    3000.00 ms /   900 tokens",
            "[40001] 0.44 I slot print_timing: id  0 | task 5 |        eval time =   10000.00 ms /   101 tokens",
            "[40001] 0.44 I slot      release: id  0 | task 5 | stop processing: n_tokens = 1100, truncated = 0",
        ] {
            self.engine(line);
        }
    }

    fn minute(&self, node: &mut Node) {
        node.journal(&self.0);
        node.minute();
    }
}

fn unread(node: &Node) -> Value {
    let request = json!({"Speeds": {"principal": "alice", "range": "24h", "config": A}});
    answer(node, NOW + 600, &request)["unread"].clone()
}

fn named() -> Value {
    json!([INSTANCE])
}

/// A speaking run and `times` gateway answers, read in one minute.
fn after_gateway_answers(times: usize) -> (Node, Journal) {
    let (mut node, mut journal) = (Node::new(), Journal::default());
    journal.launch("text");
    journal.gateway(times, &reading(A, 500, 1));
    journal.minute(&mut node);
    (node, journal)
}

#[test]
fn sh11c_20_gateway_answers_with_none_from_the_journal_are_told_in_every_range() {
    on_a_node(
        "sh11c_20_gateway_answers_with_none_from_the_journal_are_told_in_every_range",
        || {
            let (node, _) = after_gateway_answers(20);
            for range in ["1h", "4h", "24h", "7d", "30d", "1y"] {
                let request =
                    json!({"Speeds": {"principal": "alice", "range": range, "config": A}});
                assert_eq!(
                    answer(&node, NOW + 600, &request)["unread"],
                    named(),
                    "{range}"
                );
            }
            let list = answer(&node, NOW, &json!({"SpeedsList": {"principal": "alice"}}));
            assert_eq!(list["unread"], named(), "{list}");
        },
    );
}

#[test]
fn sh11c_19_give_none_and_neither_do_failed_or_untimed_answers() {
    on_a_node(
        "sh11c_19_give_none_and_neither_do_failed_or_untimed_answers",
        || {
            let (mut node, mut journal) = after_gateway_answers(19);
            journal.gateway(5, &with(json!({"outcome": "error"})));
            journal.gateway(
                5,
                &with(json!({"prompt_n": null, "prompt_ms": null, "cache_n": null,
                "predicted_n": null, "predicted_ms": null})),
            );
            journal.minute(&mut node);
            assert_eq!(unread(&node), json!([]));
        },
    );
}

#[test]
fn sh11c_an_embedders_answers_give_none() {
    on_a_node("sh11c_an_embedders_answers_give_none", || {
        let (mut node, mut journal) = (Node::new(), Journal::default());
        journal.launch("embedding");
        let embedded = with(
            json!({"route": "/v1/embeddings", "prompt_n": null, "prompt_ms": null,
            "cache_n": null, "predicted_n": null, "predicted_ms": null}),
        );
        journal.gateway(25, &embedded);
        journal.minute(&mut node);
        assert_eq!(unread(&node), json!([]));
    });
}

/// Even with timings on their lines: their journal ends them with no figures.
#[test]
fn sh11c_a_timed_line_of_an_embedder_or_a_reranker_does_not_count() {
    on_a_node(
        "sh11c_a_timed_line_of_an_embedder_or_a_reranker_does_not_count",
        || {
            for usage in ["embedding", "rerank"] {
                let (mut node, mut journal) = (Node::new(), Journal::default());
                journal.launch(usage);
                journal.gateway(25, &reading(A, 500, 1));
                journal.minute(&mut node);
                assert_eq!(unread(&node), json!([]), "{usage}");
            }
        },
    );
}

#[test]
fn sh11c_a_removed_instance_is_no_longer_unread() {
    on_a_node("sh11c_a_removed_instance_is_no_longer_unread", || {
        let (node, _) = after_gateway_answers(20);
        assert_eq!(
            unread(&node),
            named(),
            "the control: in the record, not running"
        );
        record(Engine::LlamaCpp, &["33333333"]);
        assert_eq!(unread(&node), json!([]));
        let list = answer(&node, NOW, &json!({"SpeedsList": {"principal": "alice"}}));
        assert_eq!(list["unread"], json!([]), "{list}");
    });
}

#[test]
fn sh11c_a_newer_run_clears_it() {
    on_a_node("sh11c_a_newer_run_clears_it", || {
        let (mut node, mut journal) = after_gateway_answers(20);
        assert_eq!(unread(&node), named(), "the control");
        let line = json!({"event": "launch", "version": "1", "models": [
            {"config": A, "settings": "df4f53c2", "name": "alpha", "use": "text"}]});
        journal.said(UNIT, line.to_string());
        let last = journal.0.pop().unwrap().replace(RUN, RUN2);
        journal.0.push(last);
        journal.minute(&mut node);
        assert_eq!(unread(&node), json!([]));
    });
}

#[test]
fn sh11c_the_count_goes_on_over_minutes_and_a_restart_of_the_observer() {
    on_a_node(
        "sh11c_the_count_goes_on_over_minutes_and_a_restart_of_the_observer",
        || {
            let (mut node, mut journal) = after_gateway_answers(10);
            assert_eq!(unread(&node), json!([]), "10 are too few");
            node.restart();
            journal.gateway(10, &reading(A, 500, 1));
            journal.minute(&mut node);
            assert_eq!(unread(&node), named());
            node.restart();
            assert_eq!(unread(&node), named(), "and it is kept");
        },
    );
}

#[test]
fn sh11c_the_next_answer_read_from_the_journal_clears_it() {
    on_a_node(
        "sh11c_the_next_answer_read_from_the_journal_clears_it",
        || {
            let (mut node, mut journal) = after_gateway_answers(20);
            assert_eq!(unread(&node), named(), "the control");
            journal.engine_answer();
            journal.minute(&mut node);
            assert_eq!(unread(&node), json!([]));
        },
    );
}

#[test]
fn sh11c_an_answer_from_the_journal_starts_the_count_again() {
    on_a_node(
        "sh11c_an_answer_from_the_journal_starts_the_count_again",
        || {
            let (mut node, mut journal) = after_gateway_answers(19);
            journal.engine_answer();
            journal.gateway(19, &reading(A, 500, 1));
            journal.minute(&mut node);
            assert_eq!(unread(&node), json!([]), "19 in a row, twice");
            journal.gateway(1, &reading(A, 500, 1));
            journal.minute(&mut node);
            assert_eq!(unread(&node), named(), "the 20th in a row");
        },
    );
}

#[test]
fn sh11c_with_an_instance_asked_it_is_that_id_or_nothing() {
    on_a_node(
        "sh11c_with_an_instance_asked_it_is_that_id_or_nothing",
        || {
            let (node, _) = after_gateway_answers(20);
            for (instance, expected) in [(INSTANCE, named()), ("33333333", json!([]))] {
                let request = json!({"Speeds": {"principal": "alice", "range": "24h", "config": A,
                "instance": instance}});
                assert_eq!(
                    answer(&node, NOW, &request)["unread"],
                    expected,
                    "{instance}"
                );
            }
        },
    );
}

#[test]
fn sh11c_an_instance_on_the_gateways_lines_is_never_unread() {
    on_a_node(
        "sh11c_an_instance_on_the_gateways_lines_is_never_unread",
        || {
            let (mut node, mut journal) = (Node::new(), Journal::default());
            journal.gateway(25, &reading(A, 500, 1));
            journal.minute(&mut node);
            assert_eq!(node.counts(), (25, 0), "the control: they are counted");
            assert_eq!(unread(&node), json!([]));
        },
    );
}

#[test]
fn sh11c_strata_that_speaks_is_told_too() {
    on_a_node("sh11c_strata_that_speaks_is_told_too", || {
        let (mut node, mut journal) = (Node::new(), Journal::default());
        let strata = "strata@22222222.service";
        let launch = json!({"event": "launch", "version": "1", "models": [
            {"config": A, "settings": "df4f53c2", "name": "alpha", "use": "text"}]});
        journal.said(strata, launch.to_string());
        journal.said(strata, "[strata] speeds {\"event\": \"start\"}".to_string());
        journal.gateway(20, &with(json!({"backend": "strata-22222222"})));
        journal.minute(&mut node);
        assert_eq!(unread(&node), json!(["22222222"]));
    });
}

/// Set in the child that runs one test to have its standard error.
const CHILD: &str = "PAI_SH11C_CHILD";

#[test]
fn sh11c_the_observer_writes_one_line_in_its_journal() {
    let name = "sh11c_the_observer_writes_one_line_in_its_journal";
    if std::env::var_os(CHILD).is_some() {
        let root = tempfile::tempdir().unwrap();
        node_at(&root);
        let (mut node, mut journal) = after_gateway_answers(20);
        journal.gateway(20, &reading(A, 500, 1));
        journal.minute(&mut node);
        node.restart();
        journal.gateway(20, &reading(A, 500, 1));
        journal.minute(&mut node);
        return;
    }
    let module = module_path!().split_once("::").unwrap().1;
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("{module}::{name}"), "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
    let errors = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = errors.lines().filter(|l| l.contains(INSTANCE)).collect();
    assert_eq!(lines.len(), 1, "stderr: {errors}");
}
