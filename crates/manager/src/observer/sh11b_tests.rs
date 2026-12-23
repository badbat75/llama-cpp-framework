//! SH11b (ARCHITECTURE.md, "The history of the engines' speeds, and the live
//! charts", (11)(a) to (d) and (i); DATA-MODEL.md 3.2, `speed_runs`): llama.cpp's
//! speeds read from the instance's own journal. The fake `journalctl` and the
//! temporary store are SH3's; the lines are invented, in the engine's shapes.

use super::sh3_tests::{msg, reading, with, Node, A, B, T};
use super::store;
use serde_json::{json, Value};

const UNIT: &str = "llama.cpp@11111111.service";
const BACKEND: &str = "llama.cpp-11111111";
const GATEWAY: &str = "private-ai-gateway.service";
const RUN: &str = "0123456789abcdef0123456789abcdef";
const RUN2: &str = "fedcba9876543210fedcba9876543210";
const VERSION: &str = "1:1.2.0+pai6+b13550";
const SETTINGS: &str = "df4f53c2";
/// `[prompt_tokens, prompt_s, gen_tokens, gen_s]` of the usual answer.
const ONE: [f64; 4] = [900.0, 3.0, 100.0, 10.0];

/// One journal entry of `unit`'s invocation `run`.
fn said(unit: &str, run: &str, at: u64, message: &str) -> String {
    json!({"__CURSOR": "", "__REALTIME_TIMESTAMP": (at * 1_000_000).to_string(),
        "_SYSTEMD_UNIT": unit, "_SYSTEMD_INVOCATION_ID": run, "MESSAGE": message})
    .to_string()
}

fn engine(at: u64, message: &str) -> String {
    said(UNIT, RUN, at, message)
}

/// Gives each line its own cursor, in the order given.
fn numbered(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let mut v: Value = serde_json::from_str(l).unwrap();
            v["__CURSOR"] = json!(format!("s=0;i={i}"));
            v.to_string()
        })
        .collect()
}

fn read(node: &mut Node, lines: &[String]) {
    node.journal(&numbered(lines));
    node.minute();
}

fn model(config: &str, name: &str) -> Value {
    json!({"config": config, "settings": SETTINGS, "name": name, "use": "text"})
}

fn launch(models: &[Value]) -> String {
    json!({"event": "launch", "version": VERSION, "models": models}).to_string()
}

fn spawn(name: &str, port: u16) -> String {
    format!("0.03.235.402 I srv          load: spawning server instance with name={name} on port {port}")
}

fn timing(port: u16, slot: u32, task: u64, what: &str, ms: u64, tokens: u64) -> String {
    format!("[{port}] 0.44.046.443 I slot print_timing: id  {slot} | task {task} | {what} = {ms:>10}.00 ms / {tokens:>5} tokens (    3.33 ms per token,   300.00 tokens per second)")
}

fn release(port: u16, slot: u32, task: u64, held: u64) -> String {
    format!("[{port}] 0.44.046.476 I slot      release: id  {slot} | task {task} | stop processing: n_tokens = {held}, truncated = 0")
}

/// The lines of the usual answer on port 40001: what `msg()` says of it.
fn answer_messages() -> Vec<String> {
    vec![
        timing(40001, 0, 5, "prompt eval time", 3000, 900),
        timing(40001, 0, 5, "       eval time", 10_000, 101),
        release(40001, 0, 5, 1100),
    ]
}

fn answered(at: u64) -> Vec<String> {
    answer_messages().iter().map(|m| engine(at, m)).collect()
}

/// A run of `alpha`, configuration `A`, with its child.
fn started(at: u64) -> Vec<String> {
    vec![
        engine(at, &launch(&[model(A, "alpha")])),
        engine(at, &spawn("alpha", 40001)),
    ]
}

/// The gateway's line of an answer.
fn gateway(at: u64, message: Value) -> String {
    said(GATEWAY, "9999", at, &message.to_string())
}

/// `msg()` with what the launch says of its configuration.
fn full() -> Value {
    with(json!({"settings": SETTINGS, "engine_version": VERSION}))
}

/// Every table of the history, but the runs and the cursor.
fn history(node: &Node) -> Vec<String> {
    let mut all = Vec::new();
    for sql in [
        "SELECT config, instance, engine, name, first, last FROM speed_series ORDER BY 1, 2",
        "SELECT config, tier, start, round(prompt_tokens, 3), round(prompt_s, 3), \
         round(cached_tokens, 3), round(gen_tokens, 3), round(gen_s, 3), round(prompt_ctx, 1), \
         round(gen_ctx, 1), answers, untimed FROM speeds JOIN speed_series ON id = series \
         ORDER BY 1, 2, 3",
        "SELECT config, at, engine_version, settings FROM speed_marks \
         JOIN speed_series ON id = series ORDER BY 1, 2",
        "SELECT config, at, round(prompt_tokens, 3), round(prompt_s, 3), round(gen_tokens, 3), \
         round(gen_s, 3), answers FROM speed_spans JOIN speed_series ON id = series ORDER BY 1, 2",
    ] {
        all.extend(node.query(sql, |r| {
            let width = r.as_ref().column_count();
            let cells: rusqlite::Result<Vec<rusqlite::types::Value>> =
                (0..width).map(|i| r.get(i)).collect();
            Ok(format!("{:?}", cells?))
        }));
    }
    all
}

#[test]
fn sh11b_an_answer_sent_to_the_port_gives_what_its_gateway_line_would() {
    let mut expected = Node::new();
    read(&mut expected, &[gateway(T + 12, full())]);
    assert_eq!(expected.day(A), ONE, "the control");
    let mut node = Node::new();
    let mut lines = started(T - 100);
    lines.extend(answered(T + 12));
    read(&mut node, &lines);
    assert_eq!(history(&node), history(&expected));
}

/// The gateway's line before the launch counts; the one after it, which says
/// other figures to tell them apart, adds nothing.
fn changeover() -> Vec<String> {
    let mut lines = vec![gateway(T - 200, reading(A, 500, 1))];
    lines.extend(started(T - 100));
    lines.extend(answered(T + 12));
    lines.push(gateway(T + 12, with(json!({"prompt_n": 777}))));
    lines
}

const CHANGED_OVER: [f64; 4] = [1400.0, 4.0, 100.0, 10.0];

#[test]
fn sh11b_the_gateways_line_counts_until_the_instance_speaks_and_not_after() {
    let mut node = Node::new();
    read(&mut node, &changeover());
    assert_eq!(node.day(A), CHANGED_OVER);
    assert_eq!(node.counts(), (2, 0));
}

#[test]
fn sh11b_an_instance_with_no_launch_line_goes_on_as_today() {
    let mut node = Node::new();
    let mut lines = vec![engine(T - 100, &spawn("alpha", 40001))];
    lines.extend(answered(T + 12));
    lines.push(gateway(T + 12, msg()));
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

#[test]
fn sh11b_strata_with_a_launch_line_and_no_start_line_keeps_the_gateways() {
    let mut node = Node::new();
    let strata = "strata@22222222.service";
    let lines = [
        said(strata, RUN, T - 100, &launch(&[model(A, "alpha")])),
        gateway(T + 12, with(json!({"backend": "strata-22222222"}))),
    ];
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
}

#[test]
fn sh11b_a_restart_of_the_engine_without_a_launch_line_gives_the_gateway_back() {
    let mut node = Node::new();
    let mut lines = started(T - 100);
    lines.push(gateway(T - 50, reading(A, 111, 1)));
    lines.push(said(UNIT, RUN2, T - 20, &spawn("alpha", 40001)));
    lines.push(gateway(T + 12, msg()));
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
}

#[test]
fn sh11b_a_batch_cut_between_any_two_lines_gives_the_same_sums() {
    let lines = numbered(&changeover());
    for cut in 1..lines.len() {
        let mut node = Node::new();
        node.journal(&lines[..cut]);
        node.minute();
        node.restart();
        node.journal(&lines);
        node.minute();
        assert_eq!(node.day(A), CHANGED_OVER, "cut after {cut} lines");
        assert_eq!(node.counts(), (2, 0), "cut after {cut} lines");
    }
}

#[test]
fn sh11b_two_children_and_two_slots_keep_their_own() {
    let mut node = Node::new();
    let mut lines = vec![
        engine(T - 100, &launch(&[model(A, "alpha"), model(B, "beta")])),
        engine(T - 100, &spawn("alpha", 40001)),
        engine(T - 100, &spawn("beta", 40002)),
    ];
    // The same task number on both children, two slots on the first.
    for m in [
        timing(40001, 0, 5, "prompt eval time", 3000, 900),
        timing(40002, 0, 5, "prompt eval time", 2000, 400),
        timing(40001, 1, 6, "prompt eval time", 1000, 300),
        timing(40002, 0, 5, "       eval time", 5000, 51),
        timing(40001, 0, 5, "       eval time", 10_000, 101),
        timing(40001, 1, 6, "       eval time", 2000, 21),
        release(40001, 1, 6, 400),
        release(40002, 0, 5, 500),
        release(40001, 0, 5, 1100),
    ] {
        lines.push(engine(T + 12, &m));
    }
    read(&mut node, &lines);
    assert_eq!(node.day(A), [1200.0, 4.0, 120.0, 12.0]);
    assert_eq!(node.day(B), [400.0, 2.0, 50.0, 5.0]);
}

#[test]
fn sh11b_a_restart_with_another_configuration_splits_there() {
    let mut node = Node::new();
    let mut lines = started(T - 100);
    lines.extend(answered(T - 50));
    lines.push(said(UNIT, RUN2, T - 20, &launch(&[model(B, "alpha")])));
    lines.push(said(UNIT, RUN2, T - 20, &spawn("alpha", 40001)));
    lines.extend(
        answer_messages()
            .iter()
            .map(|m| said(UNIT, RUN2, T + 12, m)),
    );
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.day(B), ONE);
    assert_eq!(node.counts(), (2, 0));
}

#[test]
fn sh11b_a_second_launch_line_changes_nothing() {
    let mut node = Node::new();
    let mut lines = started(T - 100);
    lines.push(engine(T - 90, &launch(&[model(B, "alpha")])));
    lines.extend(answered(T + 12));
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.day(B), [0.0; 4]);
}

#[test]
fn sh11b_a_line_of_another_unit_with_the_identifier_is_skipped() {
    let mut node = Node::new();
    let other = "session-3.scope";
    let mut lines = started(T - 100);
    for m in [
        timing(40001, 0, 8, "prompt eval time", 1000, 5000),
        timing(40001, 0, 8, "       eval time", 1000, 5000),
        release(40001, 0, 8, 10_000),
    ] {
        lines.push(said(other, RUN, T - 60, &m));
    }
    // A gateway line for an instance with no run: only its unit keeps it out.
    let mut forged = reading(A, 5000, 1);
    forged["backend"] = json!("llama.cpp-33333333");
    lines.push(said(other, "8888", T - 40, &forged.to_string()));
    lines.extend(answered(T + 12));
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

/// Both end with the release alone.
#[test]
fn sh11b_an_aborted_answer_and_an_embedding_give_nothing() {
    let mut node = Node::new();
    let mut lines = started(T - 100);
    lines.push(engine(T - 50, &release(40001, 0, 3, 700)));
    lines.push(engine(
        T - 40,
        &timing(40001, 0, 4, "prompt eval time", 9000, 9000),
    ));
    lines.push(engine(T - 30, &release(40001, 0, 4, 9000)));
    lines.extend(answered(T + 12));
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

#[test]
fn sh11b_only_a_name_the_launch_said_is_counted() {
    let mut node = Node::new();
    let mut lines = started(T - 100);
    lines.push(engine(T - 90, &spawn("gamma", 40002)));
    for m in [
        timing(40002, 0, 8, "prompt eval time", 1000, 5000),
        timing(40002, 0, 8, "       eval time", 1000, 5000),
        release(40002, 0, 8, 10_000),
    ] {
        lines.push(engine(T - 50, &m));
    }
    lines.extend(answered(T + 12));
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.series().len(), 1, "{:?}", node.series());
}

/// A launch with no name known does not speak for its run: the gateway's
/// line is all there is.
#[test]
fn sh11b_a_launch_with_no_models_leaves_the_gateway_counting() {
    let mut node = Node::new();
    let mut lines = vec![
        engine(T - 100, &launch(&[])),
        engine(T - 100, &spawn("alpha", 40001)),
    ];
    lines.extend(answered(T + 12));
    lines.push(gateway(T + 12, msg()));
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

#[test]
fn sh11b_a_launch_with_no_use_or_an_unknown_one_still_names_its_run() {
    let mut node = Node::new();
    let mut none = model(A, "alpha");
    none.as_object_mut().unwrap().remove("use");
    let mut unknown = model(B, "beta");
    unknown["use"] = json!("vision");
    let mut lines = vec![
        engine(T - 100, &launch(&[none, unknown])),
        engine(T - 100, &spawn("alpha", 40001)),
        engine(T - 100, &spawn("beta", 40002)),
    ];
    lines.extend(answered(T + 12));
    for m in [
        timing(40002, 0, 5, "prompt eval time", 2000, 400),
        timing(40002, 0, 5, "       eval time", 5000, 51),
        release(40002, 0, 5, 500),
    ] {
        lines.push(engine(T + 12, &m));
    }
    lines.push(gateway(T + 12, with(json!({"prompt_n": 777}))));
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.day(B), [400.0, 2.0, 50.0, 5.0]);
}

/// The function name llama.cpp puts before a line's slot is not a fixed text.
#[test]
fn sh11b_the_function_name_of_a_timing_line_is_not_read() {
    let mut node = Node::new();
    let mut lines = started(T - 100);
    lines.extend(
        answer_messages()
            .iter()
            .map(|m| engine(T + 12, &m.replace("print_timing:", "    renamed:"))),
    );
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
}

/// A run is there from its launch line, and the newest of an instance stays.
#[test]
fn sh11b_a_launch_with_no_answer_is_stored_with_its_use_and_kept() {
    let mut node = Node::new();
    let mut embedder = model(A, "alpha");
    embedder["use"] = json!("embedding");
    let lines = [engine(T - 100, &launch(&[embedder]))];
    let runs = |node: &Node| {
        node.query("SELECT run, state FROM speed_runs", |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
    };
    for later in [0, 3 * 86_400] {
        node.now += later;
        read(&mut node, &lines);
        let kept = runs(&node);
        assert_eq!(kept.len(), 1, "after {later} s: {kept:?}");
        assert_eq!(kept[0].0, RUN);
        assert!(kept[0].1.contains("\"embedding\""), "{kept:?}");
    }
}

#[test]
fn sh11b_the_run_is_kept_and_an_older_silent_one_goes() {
    let mut node = Node::new();
    let runs = |node: &Node| {
        node.query(
            "SELECT run, instance, engine, last FROM speed_runs ORDER BY last",
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? as u64,
                ))
            },
        )
    };
    let row = |run: &str, last: u64| {
        let instance = BACKEND.trim_start_matches("llama.cpp-");
        (
            run.to_string(),
            instance.to_string(),
            "llama.cpp".into(),
            last,
        )
    };
    let mut lines = started(T - 100);
    read(&mut node, &lines);
    assert_eq!(runs(&node), [row(RUN, T - 100)]);
    let later = T + 700;
    lines.push(said(UNIT, RUN2, later, &launch(&[model(A, "alpha")])));
    node.now = later + 60;
    read(&mut node, &lines);
    assert_eq!(runs(&node), [row(RUN2, later)]);
}

/// Today's store has the sums, the marks and the cursor, and no runs.
#[test]
fn sh11b_a_store_of_today_opens_with_all_it_holds() {
    let mut node = Node::new();
    let mut lines = vec![gateway(T - 200, full())];
    read(&mut node, &lines);
    node.query("DROP TABLE IF EXISTS speed_runs", |_| Ok(()));
    let before = history(&node);
    assert_eq!(node.day(A), ONE);
    node.restart();
    lines.extend(started(T - 100));
    lines.extend(answered(T + 12));
    read(&mut node, &lines);
    assert_eq!(node.day(A), [1800.0, 6.0, 200.0, 20.0]);
    assert!(!node.store.join("metrics.db.bad").exists());
    let after = history(&node);
    let marks = |all: &[String]| all.iter().filter(|r| r.contains(VERSION)).count();
    assert_eq!(marks(&after), marks(&before), "no new mark: {after:?}");
}

#[test]
fn sh11b_a_lost_store_rebuilds_both_sources_in_their_order() {
    let mut node = Node::new();
    read(&mut node, &changeover());
    assert_eq!(node.day(A), CHANGED_OVER);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(node.store.join(format!("{}{suffix}", store::FILE)));
    }
    node.restart();
    node.minute();
    assert_eq!(node.day(A), CHANGED_OVER);
    assert_eq!(node.counts(), (2, 0));
}

/// The lines of one answer share their microsecond: a read ending among them
/// leaves the rest to count, and counts nothing again.
#[test]
fn sh11b_two_answers_of_one_microsecond_cut_by_a_restart_count_once_each() {
    let mut lines = started(T - 100);
    lines.extend(answered(T + 12));
    for m in [
        timing(40001, 1, 6, "prompt eval time", 1000, 300),
        timing(40001, 1, 6, "       eval time", 2000, 21),
        release(40001, 1, 6, 400),
    ] {
        lines.push(engine(T + 12, &m));
    }
    let lines = numbered(&lines);
    let mut node = Node::new();
    node.journal(&lines[..lines.len() - 1]);
    node.minute();
    node.restart();
    node.journal(&lines);
    node.minute();
    node.restart();
    node.minute();
    assert_eq!(node.day(A), [1200.0, 4.0, 120.0, 12.0]);
    assert_eq!(node.counts(), (2, 0));
}

#[test]
fn sh11b_at_most_128_runs_the_most_silent_going() {
    let mut node = Node::new();
    let lines: Vec<String> = (0..129)
        .map(|i| {
            let unit = format!("llama.cpp@{:08x}.service", 0x1000 + i);
            said(
                &unit,
                &format!("{i:032x}"),
                T - 500 + i,
                &launch(&[model(A, "alpha")]),
            )
        })
        .collect();
    read(&mut node, &lines);
    let runs = node.query("SELECT run FROM speed_runs ORDER BY run", |r| {
        r.get::<_, String>(0)
    });
    assert_eq!(runs.len(), 128);
    assert_eq!(runs[0], format!("{:032x}", 1), "the first one went");
}

#[test]
fn sh11b_at_most_64_child_ports_the_oldest_going() {
    let mut node = Node::new();
    let mut lines = vec![engine(T - 100, &launch(&[model(A, "alpha")]))];
    lines.extend((0..65).map(|i| engine(T - 100, &spawn("alpha", 40001 + i))));
    for (port, tokens) in [(40001, 5000), (40065, 900)] {
        for m in [
            timing(port, 0, 5, "prompt eval time", 3000, tokens),
            timing(port, 0, 5, "       eval time", 10_000, 101),
            release(port, 0, 5, 9000),
        ] {
            lines.push(engine(T + 12, &m));
        }
    }
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

#[test]
fn sh11b_at_most_64_open_requests_the_oldest_going() {
    let mut node = Node::new();
    let mut lines = started(T - 100);
    lines.extend((1..=65).map(|task| {
        let tokens = if task == 65 { 900 } else { 5000 };
        engine(
            T - 50,
            &timing(40001, 0, task, "prompt eval time", 3000, tokens),
        )
    }));
    for task in [1, 65] {
        lines.push(engine(
            T + 12,
            &timing(40001, 0, task, "       eval time", 10_000, 101),
        ));
        lines.push(engine(T + 12, &release(40001, 0, task, 9000)));
    }
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

#[test]
fn sh11b_a_launch_line_longer_than_4096_bytes_names_its_run() {
    let mut models: Vec<Value> = (0..49)
        .map(|i| {
            model(
                &format!("{:08x}", 0x1000 + i),
                &format!("a-model-of-the-pool-{i:02}"),
            )
        })
        .collect();
    models.push(model(A, "alpha"));
    let line = launch(&models);
    assert!(line.len() > 4096, "{}", line.len());
    let mut node = Node::new();
    let mut lines = vec![
        engine(T - 100, &line),
        engine(T - 100, &spawn("alpha", 40001)),
    ];
    lines.extend(answered(T + 12));
    lines.push(gateway(T + 12, with(json!({"prompt_n": 777}))));
    read(&mut node, &lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

/// A restart loop inside one batch: its own superseded runs make the room.
#[test]
fn sh11b_at_128_runs_a_superseded_one_goes_before_an_idle_instances_newest() {
    let mut node = Node::new();
    let idle = format!("{:032x}", 0xaaaa);
    let mut lines = vec![said(UNIT, &idle, T - 500, &launch(&[model(A, "alpha")]))];
    lines.extend((0..128).map(|i| {
        said(
            "llama.cpp@22222222.service",
            &format!("{i:032x}"),
            T - 300 + i,
            &launch(&[model(B, "beta")]),
        )
    }));
    read(&mut node, &lines);
    let runs = node.query("SELECT run FROM speed_runs", |r| r.get::<_, String>(0));
    assert!(runs.contains(&idle), "the idle instance's newest went");
    assert!(runs.contains(&format!("{:032x}", 127)), "the loop's newest");
    assert!(runs.len() <= 128, "{}", runs.len());
}

#[test]
fn sh11b_a_childs_name_the_launch_did_not_say_is_not_stored() {
    let mut node = Node::new();
    let mut lines = started(T - 100);
    lines.push(engine(T - 90, &spawn("text of no model", 40002)));
    read(&mut node, &lines);
    let state = node.query("SELECT state FROM speed_runs", |r| r.get::<_, String>(0));
    assert_eq!(state.len(), 1);
    assert!(state[0].contains("40001"), "the control: {state:?}");
    assert!(!state[0].contains("text of no model"), "{state:?}");
}

/// The port is another child's from then on, named or not.
#[test]
fn sh11b_an_unknown_name_on_a_port_takes_the_old_name_off_it() {
    let mut node = Node::new();
    let mut lines = started(T - 100);
    lines.push(engine(T - 90, &spawn("gamma", 40001)));
    lines.extend(answered(T + 12));
    read(&mut node, &lines);
    assert_eq!(node.day(A), [0.0; 4]);
}
