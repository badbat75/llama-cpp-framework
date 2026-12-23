//! SH11d, second half (ARCHITECTURE.md (11)(a) to (d); patches/strata/README.md):
//! Strata's speeds read from the `[strata] speeds <json>` lines of the
//! instance's own journal. The lines are invented, in the patch's shapes.

use super::sh3_tests::{reading, with, Node, A, T};
use serde_json::{json, Value};

const UNIT: &str = "strata@22222222.service";
const BACKEND: &str = "strata-22222222";
const RUN: &str = "0123456789abcdef0123456789abcdef";
const VERSION: &str = "0.2.40+pai4";
const SETTINGS: &str = "df4f53c2";
/// `[prompt_tokens, prompt_s, gen_tokens, gen_s]` of the usual answer.
const ONE: [f64; 4] = [900.0, 3.0, 100.0, 10.0];

fn entry(unit: &str, at: u64, message: String) -> String {
    json!({"__REALTIME_TIMESTAMP": (at * 1_000_000).to_string(),
        "_SYSTEMD_UNIT": unit, "_SYSTEMD_INVOCATION_ID": RUN, "MESSAGE": message})
    .to_string()
}

fn strata(at: u64, message: impl Into<String>) -> String {
    entry(UNIT, at, message.into())
}

fn launch_of(models: Value) -> String {
    strata(
        T - 100,
        json!({"event": "launch", "version": VERSION, "models": models}).to_string(),
    )
}

fn launch() -> String {
    launch_of(json!([{"config": A, "settings": SETTINGS, "name": "alpha", "use": "text"}]))
}

/// The patch's line, as `json.dumps` writes it.
fn speeds(event: Value) -> String {
    format!("[strata] speeds {event}")
}

fn start() -> String {
    strata(T - 90, speeds(json!({"event": "start"})))
}

/// An `end` of the usual answer, `fields` over it.
fn end_with(fields: Value) -> Value {
    let mut end = json!({"event": "end", "id": "0a1b2c3d4e5f", "finish": "stop",
        "prompt_n": 900, "prompt_ms": 3000.0, "cache_n": 100,
        "predicted_n": 101, "predicted_ms": 10000.0});
    for (k, v) in fields.as_object().unwrap() {
        end[k] = v.clone();
    }
    end
}

fn end(at: u64, fields: Value) -> String {
    strata(at, speeds(end_with(fields)))
}

/// The gateway's line of the usual answer.
fn gateway(at: u64, fields: Value) -> String {
    let mut message = with(json!({"backend": BACKEND, "settings": SETTINGS,
        "engine_version": VERSION}));
    for (k, v) in fields.as_object().unwrap() {
        message[k] = v.clone();
    }
    entry("private-ai-gateway.service", at, message.to_string())
}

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

fn read(lines: &[String]) -> Node {
    let mut node = Node::new();
    node.journal(&numbered(lines));
    node.minute();
    node
}

/// Everything the history holds of an answer.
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
fn sh11d_an_ended_answer_gives_the_five_numbers_of_its_timings() {
    let expected = read(&[gateway(T + 12, json!({}))]);
    assert_eq!(expected.day(A), ONE, "the control");
    let node = read(&[launch(), start(), end(T + 12, json!({}))]);
    assert_eq!(history(&node), history(&expected));
}

#[test]
fn sh11d_with_the_launch_and_start_lines_the_gateways_line_adds_nothing() {
    let node = read(&[
        launch(),
        start(),
        end(T + 12, json!({})),
        gateway(T + 12, json!({"prompt_n": 777})),
    ]);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

#[test]
fn sh11d_without_the_start_line_the_gateways_line_counts() {
    let node = read(&[
        launch(),
        end(T + 12, json!({"prompt_n": 777})),
        gateway(T + 12, json!({})),
    ]);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

#[test]
fn sh11d_the_start_line_without_a_named_model_leaves_the_gateway_counting() {
    for first in [None, Some(launch_of(json!([])))] {
        let mut lines: Vec<String> = first.into_iter().collect();
        lines.extend([
            start(),
            end(T + 12, json!({"prompt_n": 777})),
            gateway(T + 12, json!({})),
        ]);
        let node = read(&lines);
        assert_eq!(node.day(A), ONE, "{lines:?}");
        assert_eq!(node.counts(), (1, 0));
    }
}

/// Another thread's text can come before the marker, a broken line's too.
#[test]
fn sh11d_the_json_after_the_last_marker_is_read_wherever_it_stands() {
    let started = format!(
        "127.0.0.1 - - \"GET /x\" 200 {}",
        speeds(json!({"event": "start"}))
    );
    let ended = format!(
        "[strata] 12 tokens [strata] speeds {{\"event\": \"e{}",
        speeds(end_with(json!({})))
    );
    let trailing = format!(
        "{} and more text",
        speeds(end_with(json!({"prompt_n": 5000, "predicted_n": 5000})))
    );
    let node = read(&[
        launch(),
        strata(T - 90, started),
        strata(T + 12, ended),
        strata(T + 12, trailing),
        strata(T + 12, "[strata] speeds not json"),
        strata(T + 12, "[strata] speeds "),
    ]);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

#[test]
fn sh11d_cancel_disconnect_error_and_an_end_with_no_numbers_do_not_count() {
    let mut lines = vec![launch(), start()];
    for finish in ["cancel", "disconnect", "error"] {
        lines.push(end(
            T + 12,
            json!({"finish": finish, "prompt_n": 5000, "predicted_n": 5000}),
        ));
    }
    lines.push(end(
        T + 12,
        json!({"prompt_n": null, "prompt_ms": null, "cache_n": null,
            "predicted_n": null, "predicted_ms": null}),
    ));
    lines.push(end(T + 12, json!({"finish": "length"})));
    let node = read(&lines);
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0), "nothing untimed either");
}

#[test]
fn sh11d_each_mcp_round_is_an_answer() {
    let mut lines = vec![launch(), start()];
    for (id, finish) in [
        ("aaaaaaaaaaaa", "tool_calls"),
        ("bbbbbbbbbbbb", "tool_calls"),
        ("cccccccccccc", "stop"),
    ] {
        lines.push(end(T + 12, json!({"id": id, "finish": finish})));
    }
    // The gateway has the last round alone.
    lines.push(gateway(T + 12, json!({})));
    let node = read(&lines);
    assert_eq!(node.day(A), [2700.0, 9.0, 300.0, 30.0]);
    assert_eq!(node.counts(), (3, 0));
}

#[test]
fn sh11d_two_requests_side_by_side_keep_their_own() {
    let progress = |id: &str, read: Value, generated: u64| {
        strata(
            T + 5,
            speeds(json!({"event": "progress", "id": id, "prompt_read": read,
                "generated": generated})),
        )
    };
    let node = read(&[
        launch(),
        start(),
        progress("aaaaaaaaaaaa", json!(null), 0),
        progress("bbbbbbbbbbbb", json!(400), 0),
        progress("aaaaaaaaaaaa", json!(900), 40),
        progress("bbbbbbbbbbbb", json!(300), 10),
        end(
            T + 12,
            json!({"id": "bbbbbbbbbbbb", "prompt_n": 300, "prompt_ms": 1000.0,
                "cache_n": 0, "predicted_n": 21, "predicted_ms": 2000.0}),
        ),
        end(T + 12, json!({"id": "aaaaaaaaaaaa"})),
    ]);
    assert_eq!(node.day(A), [1200.0, 4.0, 120.0, 12.0]);
    assert_eq!(node.counts(), (2, 0));
}

#[test]
fn sh11d_the_start_line_is_remembered_over_a_restart_of_the_observer() {
    let lines = numbered(&[
        launch(),
        start(),
        end(T + 12, json!({})),
        gateway(T + 12, json!({"prompt_n": 777})),
    ]);
    let mut node = Node::new();
    node.journal(&lines[..2]);
    node.minute();
    node.restart();
    node.journal(&lines);
    node.minute();
    assert_eq!(node.day(A), ONE);
    assert_eq!(node.counts(), (1, 0));
}

/// An answer of the gateway before the start line is one the instance did not
/// speak for.
#[test]
fn sh11d_the_instance_changes_over_at_its_start_line() {
    let before = entry("private-ai-gateway.service", T - 200, {
        let mut m = reading(A, 500, 1);
        m["backend"] = json!(BACKEND);
        m.to_string()
    });
    let node = read(&[
        before,
        launch(),
        start(),
        end(T + 12, json!({})),
        gateway(T + 12, json!({"prompt_n": 777})),
    ]);
    assert_eq!(node.day(A), [1400.0, 4.0, 100.0, 10.0]);
    assert_eq!(node.counts(), (2, 0));
}
