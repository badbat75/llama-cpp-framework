//! GW4m (ARCHITECTURE.md, "Metrics" and the slice's Done when): `GET /metrics`
//! in the Prometheus text format, behind the key rule of every route. The text
//! is read by a small reader below, so a malformed line fails a test. No
//! `metrics.rs` API is pinned: the design names none, so everything goes through
//! `Gateway::router` and a served gateway.

mod common;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use common::relay::*;
use common::*;

const P: &str = "pai_gateway_";
const CHAT: &str = "/v1/chat/completions";
const ALPHA: &str = r#"{"model":"alpha","messages":[]}"#;
const BUCKETS: [&str; 12] = [
    "0.1", "0.25", "0.5", "1", "2.5", "5", "10", "30", "60", "120", "300", "600",
];

// ---- a reader of the text format 0.0.4 -------------------------------------

struct Sample {
    name: String,
    labels: BTreeMap<String, String>,
    value: f64,
}

struct Metrics {
    samples: Vec<Sample>,
    types: HashMap<String, String>,
    helps: HashMap<String, String>,
}

fn parse_labels(text: &str) -> (BTreeMap<String, String>, &str) {
    // `text` starts after the `{`; returns the labels and what follows the `}`.
    let mut labels = BTreeMap::new();
    let mut rest = text;
    loop {
        if let Some(after) = rest.strip_prefix('}') {
            return (labels, after);
        }
        let eq = rest
            .find("=\"")
            .unwrap_or_else(|| panic!("bad label in {text:?}"));
        let key = rest[..eq].to_string();
        assert!(
            !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "bad label name {key:?}"
        );
        let mut value = String::new();
        let mut chars = rest[eq + 2..].char_indices();
        let end = loop {
            let (at, c) = chars
                .next()
                .unwrap_or_else(|| panic!("unterminated label in {text:?}"));
            match c {
                '"' => break at,
                '\\' => match chars.next().map(|(_, c)| c) {
                    Some('n') => value.push('\n'),
                    Some('\\') => value.push('\\'),
                    Some('"') => value.push('"'),
                    other => panic!("bad escape {other:?} in {text:?}"),
                },
                '\n' => panic!("raw newline in a label of {text:?}"),
                c => value.push(c),
            }
        };
        labels.insert(key, value);
        rest = &rest[eq + 2 + end + 1..];
        rest = rest.strip_prefix(',').unwrap_or(rest);
    }
}

fn parse(text: &str) -> Metrics {
    assert!(text.ends_with('\n'), "the text must end with a newline");
    let mut m = Metrics {
        samples: vec![],
        types: HashMap::new(),
        helps: HashMap::new(),
    };
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("# HELP ") {
            let (name, help) = rest
                .split_once(' ')
                .unwrap_or_else(|| panic!("bad HELP {line:?}"));
            m.helps.insert(name.to_string(), help.to_string());
        } else if let Some(rest) = line.strip_prefix("# TYPE ") {
            let (name, kind) = rest
                .split_once(' ')
                .unwrap_or_else(|| panic!("bad TYPE {line:?}"));
            assert!(
                ["counter", "gauge", "histogram"].contains(&kind),
                "type {kind:?} in {line:?}"
            );
            m.types.insert(name.to_string(), kind.to_string());
        } else if line.starts_with('#') {
            continue;
        } else {
            let name_end = line
                .find(['{', ' '])
                .unwrap_or_else(|| panic!("bad sample {line:?}"));
            let name = line[..name_end].to_string();
            let (labels, rest) = if line[name_end..].starts_with('{') {
                parse_labels(&line[name_end + 1..])
            } else {
                (BTreeMap::new(), &line[name_end..])
            };
            let value = rest.trim();
            let value: f64 = match value {
                "+Inf" => f64::INFINITY,
                v => v
                    .parse()
                    .unwrap_or_else(|_| panic!("bad value in {line:?}")),
            };
            m.samples.push(Sample {
                name,
                labels,
                value,
            });
        }
    }
    m
}

impl Metrics {
    /// The sum of the samples named `name` whose labels include `filter`.
    fn sum(&self, name: &str, filter: &[(&str, &str)]) -> f64 {
        self.samples
            .iter()
            .filter(|s| s.name == format!("{P}{name}") && matches(&s.labels, filter))
            .map(|s| s.value)
            .sum()
    }

    fn has(&self, name: &str, filter: &[(&str, &str)]) -> bool {
        self.samples
            .iter()
            .any(|s| s.name == format!("{P}{name}") && matches(&s.labels, filter))
    }
}

fn matches(labels: &BTreeMap<String, String>, filter: &[(&str, &str)]) -> bool {
    filter
        .iter()
        .all(|(k, v)| labels.get(*k).map(String::as_str) == Some(*v))
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

// ---- the rig ---------------------------------------------------------------

/// One scrape of a served gateway with its key.
async fn scrape(rig: &Rig) -> (u16, String) {
    let live = send(
        rig.addr,
        "GET",
        "/metrics",
        &[("authorization", &rig.bearer())],
        vec![],
    )
    .await
    .unwrap();
    let status = live.status;
    (
        status,
        String::from_utf8_lossy(&live.all().await).into_owned(),
    )
}

async fn metrics(rig: &Rig) -> Metrics {
    let (status, text) = scrape(rig).await;
    assert_eq!(status, 200, "{text}");
    parse(&text)
}

/// Scrapes until `ready` holds (a request's line is written when its guard drops,
/// which can be a moment after the client has the body), bounded.
async fn metrics_when(rig: &Rig, ready: impl Fn(&Metrics) -> bool) -> Metrics {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let m = metrics(rig).await;
        if ready(&m) {
            return m;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the metrics never reached the state"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn chat(rig: &Rig, body: &str) -> u16 {
    post(rig.addr, CHAT, &[("authorization", &rig.bearer())], body)
        .await
        .0
}

async fn alpha_rig(up: &Upstream) -> Rig {
    rig(&[("llm", up, &[("alpha", "p1")][..])], None).await
}

const TIMED_1: &str = r#"{"usage":{"prompt_tokens":15,"completion_tokens":21},"timings":{"prompt_n":10,"prompt_ms":100.0,"cache_n":5,"predicted_n":21,"predicted_ms":400.0,"draft_n":8,"draft_n_accepted":6}}"#;
const TIMED_2: &str = r#"{"usage":{"prompt_tokens":37,"completion_tokens":11},"timings":{"prompt_n":30,"prompt_ms":250.0,"cache_n":7,"predicted_n":11,"predicted_ms":200.0}}"#;

// ---- who may read it -------------------------------------------------------

#[tokio::test]
async fn gw4m_metrics_needs_a_key_while_the_node_has_one() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let router = gw.router();
    let (status, headers, _) = call_full(&router, "GET", "/metrics", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "no key");
    assert_eq!(
        headers.get("www-authenticate").map(|v| v.to_str().unwrap()),
        Some("Bearer")
    );
    let wrong = bearer(&drawn("0000000a", 0xb2));
    let (status, _) = call(&router, "/metrics", &[("authorization", &wrong)]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "a wrong key");
    let ok = bearer(&key);
    let (status, _) = call(&router, "/metrics", &[("authorization", &ok)]).await;
    assert_eq!(status, StatusCode::OK, "the key reads it");
}

#[tokio::test]
async fn gw4m_metrics_answers_with_no_key_while_the_node_is_keyless() {
    let (gw, _log) = new_gateway();
    let mut c = config(&[], vec![]);
    c.keyless = true;
    gw.pull(&FakeSource::answering(c));
    let (status, text) = call(&gw.router(), "/metrics", &[]).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    parse(&text);
}

#[tokio::test]
async fn gw4m_metrics_is_503_before_the_first_answer_and_post_is_405() {
    let (gw, _log) = new_gateway();
    let (status, _) = call(&gw.router(), "/metrics", &[]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let key = drawn("0000000a", 0xa1);
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let ok = bearer(&key);
    let (status, headers, _) =
        call_full(&gw.router(), "POST", "/metrics", &[("authorization", &ok)]).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        headers.get("allow").map(|v| v.to_str().unwrap()),
        Some("GET")
    );
}

// ---- the format ------------------------------------------------------------

#[tokio::test]
async fn gw4m_the_content_type_is_the_text_format() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let ok = bearer(&key);
    let (status, headers, _) =
        call_full(&gw.router(), "GET", "/metrics", &[("authorization", &ok)]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get("content-type").map(|v| v.to_str().unwrap()),
        Some("text/plain; version=0.0.4")
    );
}

#[tokio::test]
async fn gw4m_every_sample_has_a_type_a_help_and_the_prefix() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED_1)).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let m = metrics_when(&rig, |m| m.has("requests_total", &[("route", CHAT)])).await;
    assert!(!m.samples.is_empty());
    for s in &m.samples {
        assert!(s.name.starts_with(P), "{}", s.name);
        let family = ["_bucket", "_sum", "_count"]
            .iter()
            .find_map(|suffix| {
                s.name
                    .strip_suffix(suffix)
                    .filter(|f| m.types.get(*f).map(String::as_str) == Some("histogram"))
            })
            .unwrap_or(&s.name);
        assert!(m.types.contains_key(family), "no TYPE for {}", s.name);
        assert!(
            m.helps.get(family).is_some_and(|h| !h.is_empty()),
            "no HELP for {family}"
        );
    }
}

#[tokio::test]
async fn gw4m_the_designs_rows_have_their_types() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED_1)).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let m = metrics_when(&rig, |m| m.has("requests_total", &[("route", CHAT)])).await;
    let want = [
        ("requests_total", "counter"),
        ("prompt_tokens_processed_total", "counter"),
        ("prompt_seconds_total", "counter"),
        ("prompt_tokens_cached_total", "counter"),
        ("generated_tokens_total", "counter"),
        ("generation_steps_total", "counter"),
        ("generation_seconds_total", "counter"),
        ("draft_tokens_total", "counter"),
        ("draft_tokens_accepted_total", "counter"),
        ("untimed_prompt_tokens_total", "counter"),
        ("untimed_generated_tokens_total", "counter"),
        ("first_byte_seconds", "histogram"),
        ("request_seconds", "histogram"),
        ("in_flight", "gauge"),
        ("backend_up", "gauge"),
        ("config_age_seconds", "gauge"),
        ("build_info", "gauge"),
    ];
    for (name, kind) in want {
        assert_eq!(
            m.types.get(&format!("{P}{name}")).map(String::as_str),
            Some(kind),
            "{name}"
        );
    }
}

/// The bucket samples of one histogram family, grouped by the labels but `le`.
type HistogramSeries = BTreeMap<BTreeMap<String, String>, Vec<(f64, f64, String)>>;

#[tokio::test]
async fn gw4m_every_histogram_ends_in_inf_equal_to_its_count() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED_1)).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let m = metrics_when(&rig, |m| {
        m.has("request_seconds_count", &[("model", "alpha")])
    })
    .await;
    let histograms: Vec<&String> = m
        .types
        .iter()
        .filter(|(_, kind)| kind.as_str() == "histogram")
        .map(|(name, _)| name)
        .collect();
    assert!(histograms.len() >= 2, "{histograms:?}");
    for name in histograms {
        // Group the buckets by the labels but `le`.
        let mut series: HistogramSeries = BTreeMap::new();
        for s in m
            .samples
            .iter()
            .filter(|s| s.name == format!("{name}_bucket"))
        {
            let mut labels = s.labels.clone();
            let le = labels
                .remove("le")
                .unwrap_or_else(|| panic!("{name} bucket with no le"));
            let bound = if le == "+Inf" {
                f64::INFINITY
            } else {
                le.parse().unwrap()
            };
            series.entry(labels).or_default().push((bound, s.value, le));
        }
        for (labels, buckets) in series {
            let (last_bound, last_count, last_le) = buckets.last().unwrap();
            assert!(
                last_bound.is_infinite() && last_le == "+Inf",
                "{name} {labels:?} ends at {last_le}"
            );
            assert!(
                buckets
                    .windows(2)
                    .all(|w| w[0].0 < w[1].0 && w[0].1 <= w[1].1),
                "{name} {labels:?} not ascending and cumulative: {buckets:?}"
            );
            let count: Vec<f64> = m
                .samples
                .iter()
                .filter(|s| s.name == format!("{name}_count") && s.labels == labels)
                .map(|s| s.value)
                .collect();
            assert_eq!(
                count,
                vec![*last_count],
                "{name} {labels:?}: +Inf is not the count"
            );
            assert!(
                m.samples
                    .iter()
                    .any(|s| s.name == format!("{name}_sum") && s.labels == labels),
                "{name} {labels:?} has no _sum"
            );
        }
    }
}

#[tokio::test]
async fn gw4m_the_buckets_are_the_designs() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED_1)).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let m = metrics_when(&rig, |m| {
        m.has("request_seconds_count", &[("model", "alpha")])
    })
    .await;
    let les: Vec<&str> = m
        .samples
        .iter()
        .filter(|s| s.name == format!("{P}request_seconds_bucket") && s.labels["model"] == "alpha")
        .map(|s| s.labels["le"].as_str())
        .collect();
    let mut want: Vec<&str> = BUCKETS.to_vec();
    want.push("+Inf");
    assert_eq!(les, want);
}

// ---- what is counted -------------------------------------------------------

#[tokio::test]
async fn gw4m_a_request_is_counted_with_its_labels() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED_1)).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let m = metrics_when(&rig, |m| m.has("requests_total", &[("route", CHAT)])).await;
    let done = [
        ("model", "alpha"),
        ("backend", "llm"),
        ("route", CHAT),
        ("status", "200"),
        ("outcome", "done"),
    ];
    assert_eq!(m.sum("requests_total", &done), 1.0);
    assert_eq!(
        m.sum(
            "request_seconds_count",
            &[("model", "alpha"), ("backend", "llm")]
        ),
        1.0
    );
    assert_eq!(
        m.sum("first_byte_seconds_count", &[("model", "alpha")]),
        0.0,
        "first_byte_seconds is for streams only"
    );
}

#[tokio::test]
async fn gw4m_a_refused_request_has_empty_model_backend_and_unknown_route() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED_1)).await;
    let rig = alpha_rig(&up).await;
    let (status, _, _) = post(
        rig.addr,
        "/nowhere",
        &[("authorization", &rig.bearer())],
        "{}",
    )
    .await;
    assert_eq!(status, 404);
    let (status, _, _) = post(rig.addr, "/v1/chat/completions", &[], ALPHA).await;
    assert_eq!(status, 401);
    let m = metrics_when(&rig, |m| {
        m.sum("requests_total", &[("status", "401")]) == 1.0
    })
    .await;
    let blank = [("model", ""), ("backend", ""), ("route", "")];
    assert_eq!(
        m.sum(
            "requests_total",
            &[
                blank[0],
                blank[1],
                blank[2],
                ("status", "404"),
                ("outcome", "refused")
            ]
        ),
        1.0
    );
    // A 401's route is a relay path, still with no model or backend.
    assert_eq!(
        m.sum(
            "requests_total",
            &[
                ("model", ""),
                ("backend", ""),
                ("route", CHAT),
                ("status", "401")
            ]
        ),
        1.0
    );
}

#[tokio::test]
async fn gw4m_two_timed_answers_sum_their_timings_and_cached_stays_apart() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED_1)).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    up.set(json_answer(TIMED_2));
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let m = metrics_when(&rig, |m| m.sum("requests_total", &[("route", CHAT)]) == 2.0).await;
    let l = [("model", "alpha"), ("backend", "llm")];
    assert_eq!(
        m.sum("prompt_tokens_processed_total", &l),
        40.0,
        "prompt_n, cache excluded"
    );
    assert_eq!(m.sum("prompt_tokens_cached_total", &l), 12.0, "cache_n");
    assert!(
        near(m.sum("prompt_seconds_total", &l), 0.35),
        "prompt_ms in seconds"
    );
    assert_eq!(m.sum("generated_tokens_total", &l), 32.0, "predicted_n");
    assert_eq!(
        m.sum("generation_steps_total", &l),
        30.0,
        "max(predicted_n - 1, 0)"
    );
    assert!(
        near(m.sum("generation_seconds_total", &l), 0.6),
        "predicted_ms in seconds"
    );
    assert_eq!(
        m.sum("draft_tokens_total", &l),
        8.0,
        "draft_n, only where a draft ran"
    );
    assert_eq!(m.sum("draft_tokens_accepted_total", &l), 6.0);
    assert_eq!(m.sum("untimed_prompt_tokens_total", &l), 0.0);
    assert_eq!(m.sum("untimed_generated_tokens_total", &l), 0.0);
}

#[tokio::test]
async fn gw4m_an_answer_with_usage_alone_moves_the_untimed_pair_and_no_seconds() {
    let usage = r#"{"usage":{"prompt_tokens":4,"completion_tokens":9}}"#;
    let up = Upstream::start(&["alpha"], json_answer(usage)).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let m = metrics_when(&rig, |m| m.sum("requests_total", &[("route", CHAT)]) == 1.0).await;
    let l = [("model", "alpha"), ("backend", "llm")];
    assert_eq!(m.sum("untimed_prompt_tokens_total", &l), 4.0);
    assert_eq!(m.sum("untimed_generated_tokens_total", &l), 9.0);
    for name in [
        "prompt_seconds_total",
        "generation_seconds_total",
        "prompt_tokens_processed_total",
        "generated_tokens_total",
        "generation_steps_total",
    ] {
        assert_eq!(m.sum(name, &l), 0.0, "{name}");
    }
}

#[tokio::test]
async fn gw4m_cached_tokens_of_a_usage_only_answer_go_to_the_cached_counter() {
    let usage = r#"{"usage":{"prompt_tokens":20,"completion_tokens":2,"prompt_tokens_details":{"cached_tokens":8}}}"#;
    let up = Upstream::start(&["alpha"], json_answer(usage)).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let m = metrics_when(&rig, |m| m.sum("requests_total", &[("route", CHAT)]) == 1.0).await;
    let l = [("model", "alpha"), ("backend", "llm")];
    assert_eq!(m.sum("prompt_tokens_cached_total", &l), 8.0);
    assert_eq!(
        m.sum("untimed_prompt_tokens_total", &l),
        12.0,
        "cached taken out"
    );
}

#[tokio::test]
async fn gw4m_a_cancelled_stream_counts_once_and_adds_no_token() {
    let release = Arc::new(tokio::sync::Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b"data: {\"choices\":[]}\n\n".to_vec(),
            rest: b"data: [DONE]\n\n".to_vec(),
            release,
        },
    )
    .await;
    let rig = alpha_rig(&up).await;
    let mut live = send(
        rig.addr,
        "POST",
        CHAT,
        &[("authorization", &rig.bearer())],
        br#"{"model":"alpha","messages":[],"stream":true}"#.to_vec(),
    )
    .await
    .unwrap();
    assert!(live.next_chunk().await.is_some());
    drop(live);
    let m = metrics_when(&rig, |m| m.sum("requests_total", &[("route", CHAT)]) >= 1.0).await;
    let l = [("model", "alpha"), ("backend", "llm")];
    assert_eq!(
        m.sum(
            "requests_total",
            &[("route", CHAT), ("outcome", "client-closed")]
        ),
        1.0
    );
    assert_eq!(m.sum("request_seconds_count", &l), 1.0, "in the histograms");
    assert_eq!(
        m.sum("first_byte_seconds_count", &l),
        1.0,
        "the first byte did arrive"
    );
    for name in [
        "generated_tokens_total",
        "prompt_tokens_processed_total",
        "untimed_prompt_tokens_total",
        "untimed_generated_tokens_total",
    ] {
        assert_eq!(m.sum(name, &l), 0.0, "{name}");
    }
}

#[tokio::test]
async fn gw4m_100_unknown_model_names_add_no_series() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED_1)).await;
    let rig = alpha_rig(&up).await;
    let key = rig.bearer();
    let headers = [("authorization", key.as_str())];
    post(
        rig.addr,
        CHAT,
        &headers,
        r#"{"model":"unknown-0","messages":[]}"#,
    )
    .await;
    let first = metrics_when(&rig, |m| m.sum("requests_total", &[("route", CHAT)]) == 1.0).await;
    for n in 1..100 {
        let body = format!(r#"{{"model":"unknown-{n}","messages":[]}}"#);
        post(rig.addr, CHAT, &headers, &body).await;
    }
    let (_, text) = {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let (status, text) = scrape(&rig).await;
            if parse(&text).sum("requests_total", &[("route", CHAT)]) == 100.0 {
                break (status, text);
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the 100 requests were not counted"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let after = parse(&text);
    assert_eq!(
        after.samples.len(),
        first.samples.len(),
        "a series per unknown name"
    );
    assert!(
        !text.contains("unknown-"),
        "a name the source never gave is in the text"
    );
    assert_eq!(
        after.sum("requests_total", &[("model", ""), ("backend", "")]),
        100.0
    );
}

#[tokio::test]
async fn gw4m_a_label_value_is_escaped_by_the_text_formats_rule() {
    let name = "a\"b\\c";
    let up = Upstream::start(&[name], json_answer(TIMED_1)).await;
    let rig = rig(&[("llm", &up, &[(name, "p1")][..])], None).await;
    let body = serde_json::json!({"model": name, "messages": []}).to_string();
    assert_eq!(chat(&rig, &body).await, 200);
    let _ = metrics_when(&rig, |m| m.sum("requests_total", &[("route", CHAT)]) == 1.0).await;
    let (_, text2) = scrape(&rig).await;
    assert!(text2.contains(r#"model="a\"b\\c""#), "{text2}");
    assert_eq!(parse(&text2).sum("requests_total", &[("model", name)]), 1.0);
}

#[tokio::test]
async fn gw4m_no_key_id_key_text_or_address_is_in_the_text() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED_1)).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    post(rig.addr, CHAT, &[], ALPHA).await;
    let _ = metrics_when(&rig, |m| m.sum("requests_total", &[("route", CHAT)]) == 2.0).await;
    let (_, text2) = scrape(&rig).await;
    for secret in [
        rig.key.id.as_str(),
        rig.key.text.as_str(),
        rig.key.sha256.as_str(),
        "127.0.0.1",
        &up.addr.port().to_string(),
    ] {
        assert!(!text2.contains(secret), "{secret} is in the text:\n{text2}");
    }
    assert!(!text2.contains("key"), "a label or help names a key");
}

// ---- gauges ----------------------------------------------------------------

#[tokio::test]
async fn gw4m_the_gateways_own_state_is_in_the_text() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED_1)).await;
    let rig = alpha_rig(&up).await;
    let m = metrics(&rig).await;
    assert_eq!(m.sum("backend_up", &[("backend", "llm")]), 1.0);
    assert_eq!(m.sum("in_flight", &[("backend", "llm")]), 0.0);
    assert!(m.has("config_age_seconds", &[]));
    assert!(m.sum("config_age_seconds", &[]) >= 0.0);
    let info: Vec<&Sample> = m
        .samples
        .iter()
        .filter(|s| s.name == format!("{P}build_info"))
        .collect();
    assert_eq!(info.len(), 1);
    assert_eq!(info[0].value, 1.0);
    assert!(!info[0].labels["version"].is_empty());
}

#[tokio::test]
async fn gw4m_a_down_backend_is_backend_up_zero() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED_1)).await;
    let rig = alpha_rig(&up).await;
    up.stop();
    for _ in 0..2 {
        rig.gateway.probe_round().await;
    }
    let m = metrics(&rig).await;
    assert_eq!(m.sum("backend_up", &[("backend", "llm")]), 0.0);
    assert!(
        m.has("backend_up", &[("backend", "llm")]),
        "a down backend keeps its series"
    );
}

#[tokio::test]
async fn gw4m_in_flight_counts_a_request_that_holds_a_place() {
    let release = Arc::new(tokio::sync::Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b"data: {\"choices\":[]}\n\n".to_vec(),
            rest: b"data: [DONE]\n\n".to_vec(),
            release: release.clone(),
        },
    )
    .await;
    let rig = alpha_rig(&up).await;
    let mut live = send(
        rig.addr,
        "POST",
        CHAT,
        &[("authorization", &rig.bearer())],
        br#"{"model":"alpha","messages":[],"stream":true}"#.to_vec(),
    )
    .await
    .unwrap();
    assert!(live.next_chunk().await.is_some());
    assert_eq!(
        metrics(&rig).await.sum("in_flight", &[("backend", "llm")]),
        1.0
    );
    release.notify_one();
    live.all().await;
    metrics_when(&rig, |m| m.sum("in_flight", &[("backend", "llm")]) == 0.0).await;
}

// ---- GW4m review findings ---------------------------------------------------

/// The request lines of the log for `route`, parsed.
fn route_lines(rig: &Rig, route: &str) -> Vec<serde_json::Value> {
    rig.log
        .lines()
        .iter()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| v["event"] == "request" && v["route"] == route)
        .collect()
}

/// Waits (bounded) for `n` request lines of `route`.
async fn lines_reach(rig: &Rig, route: &str, n: usize) -> Vec<serde_json::Value> {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let lines = route_lines(rig, route);
        if lines.len() >= n {
            return lines;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "{n} log lines of {route} never came"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

const COUNT_KEYS: [&str; 2] = ["prompt_tokens", "completion_tokens"];
const COUNTERS: [&str; 9] = [
    "prompt_tokens_processed_total",
    "prompt_tokens_cached_total",
    "generated_tokens_total",
    "generation_steps_total",
    "draft_tokens_total",
    "draft_tokens_accepted_total",
    "untimed_prompt_tokens_total",
    "untimed_generated_tokens_total",
    "prompt_seconds_total",
];

// GW4m review 1: counts are read only as JSON integers, as before the slice.
// RED: `number()` takes `as_f64() as u64`, so 5.0 logs 5, 1.5 logs 1, -3.0 logs 0
// and 1e30 saturates to u64::MAX, in the log and in the counters.
#[tokio::test]
async fn gw4m_a_float_or_negative_count_adds_nothing_to_the_log_or_the_counters() {
    let bodies = [
        r#"{"usage":{"prompt_tokens":5.0,"completion_tokens":2.5}}"#,
        r#"{"usage":{"prompt_tokens":1.5,"completion_tokens":-3.0}}"#,
        r#"{"usage":{"prompt_tokens":1e30,"completion_tokens":1e30}}"#,
        r#"{"timings":{"prompt_n":5.0,"cache_n":1.5,"predicted_n":-2.0,"draft_n":1e30,"draft_n_accepted":2.5}}"#,
        r#"{"usage":{"prompt_tokens":-1,"completion_tokens":-1}}"#,
    ];
    let up = Upstream::start(&["alpha"], json_answer(bodies[0])).await;
    let rig = alpha_rig(&up).await;
    for (at, body) in bodies.iter().enumerate() {
        up.set(json_answer(body));
        assert_eq!(chat(&rig, ALPHA).await, 200, "body {at}");
    }
    let lines = lines_reach(&rig, CHAT, bodies.len()).await;
    for line in &lines {
        for key in COUNT_KEYS {
            assert!(
                line.get(key).is_none_or(|v| v.is_null()),
                "{key} logged for a non-integer count: {line}"
            );
        }
    }
    let m = metrics_when(&rig, |m| {
        m.sum("requests_total", &[("route", CHAT)]) == bodies.len() as f64
    })
    .await;
    for name in COUNTERS {
        assert_eq!(
            m.sum(name, &[]),
            0.0,
            "{name} moved for a non-integer count"
        );
    }
}

// GW4m review 2: a timing never makes a counter go down. RED: a negative
// `*_ms` is added as a negative number of seconds. (A NaN or infinite value
// cannot be written in JSON: serde_json refuses the number, so the whole
// answer is unread; not pinned.)
#[tokio::test]
async fn gw4m_a_negative_timing_adds_nothing_to_the_seconds_counters() {
    let body =
        r#"{"timings":{"prompt_n":3,"prompt_ms":-500.0,"predicted_n":2,"predicted_ms":-100.0}}"#;
    let up = Upstream::start(&["alpha"], json_answer(body)).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let m = metrics_when(&rig, |m| m.sum("requests_total", &[("route", CHAT)]) == 1.0).await;
    let l = [("model", "alpha"), ("backend", "llm")];
    assert_eq!(
        m.sum("prompt_tokens_processed_total", &l),
        3.0,
        "the counts still count"
    );
    assert_eq!(m.sum("generated_tokens_total", &l), 2.0);
    assert!(
        m.sum("prompt_seconds_total", &l) >= 0.0,
        "prompt seconds went down"
    );
    assert!(
        m.sum("generation_seconds_total", &l) >= 0.0,
        "generation seconds went down"
    );
}

// GW4m review 3: a scrape is no traffic. Guard (green on day one: line.rs
// skips the route); it pins the rule against a regression.
#[tokio::test]
async fn gw4m_scrapes_are_not_counted_but_their_lines_are_written() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = alpha_rig(&up).await;
    for _ in 0..3 {
        assert_eq!(scrape(&rig).await.0, 200);
    }
    // A refused scrape: no key, and a wrong method.
    let (status, _, _) = post(
        rig.addr,
        "/metrics",
        &[("authorization", &rig.bearer())],
        "",
    )
    .await;
    assert_eq!(status, 405);
    let none = send(rig.addr, "GET", "/metrics", &[], vec![])
        .await
        .unwrap();
    assert_eq!(none.status, 401);
    let _ = none.all().await;
    let ok = lines_reach(&rig, "/metrics", 3).await;
    assert!(
        ok.iter().filter(|l| l["status"] == 200).count() >= 3,
        "the lines are still written"
    );
    let m = metrics_when(&rig, |_| true).await;
    assert!(
        !m.has("requests_total", &[("route", "/metrics")]),
        "a scrape was counted"
    );
    assert!(
        !m.has("requests_total", &[("route", "")]),
        "a scrape was counted under no route"
    );
    assert_eq!(
        m.sum("requests_total", &[]),
        0.0,
        "no traffic yet, no sample"
    );
}

// GW4m review 4: `queued` moves. Guard if the coder's gauge already follows
// `waiting`; red if it is stuck.
#[tokio::test]
async fn gw4m_queued_is_one_while_a_request_waits_and_zero_after() {
    let release = Arc::new(tokio::sync::Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let mut limits = pai_gateway::Limits::DESIGN;
    limits.in_flight = 1;
    limits.queue_length = 1;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], Some(limits)).await;
    assert_eq!(metrics(&rig).await.sum("queued", &[]), 0.0);
    let go = |rig: &Rig| {
        let (addr, auth) = (rig.addr, rig.bearer());
        tokio::spawn(async move {
            send(
                addr,
                "POST",
                CHAT,
                &[("authorization", &auth)],
                ALPHA.as_bytes().to_vec(),
            )
            .await
        })
    };
    let first = go(&rig);
    up.wait_hits(1).await;
    let waiter = go(&rig);
    let m = metrics_when(&rig, |m| m.sum("queued", &[]) == 1.0).await;
    assert!(m.has("queued", &[]), "queued has no labels");
    up.set(json_answer("{}"));
    release.notify_one();
    first.await.unwrap().unwrap().all().await;
    waiter.await.unwrap().unwrap().all().await;
    metrics_when(&rig, |m| m.sum("queued", &[]) == 0.0).await;
}

// GW4m review 5: an empty `timings` object falls back to usage, as a
// usage-only answer does. RED: `Some(Timings::default())` is fed, so the
// untimed pair stays 0.
#[tokio::test]
async fn gw4m_an_empty_timings_object_falls_back_to_usage() {
    let body = r#"{"usage":{"prompt_tokens":4,"completion_tokens":9},"timings":{}}"#;
    let up = Upstream::start(&["alpha"], json_answer(body)).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let m = metrics_when(&rig, |m| m.sum("requests_total", &[("route", CHAT)]) == 1.0).await;
    let l = [("model", "alpha"), ("backend", "llm")];
    assert_eq!(m.sum("untimed_prompt_tokens_total", &l), 4.0);
    assert_eq!(m.sum("untimed_generated_tokens_total", &l), 9.0);
}

// GW4m review 6 (architect): `failovers_total`, a counter by `model`, moves by
// 1 for each request whose log line has `retried: true`, and not for a
// first-try answer. RED: the family does not exist.
#[tokio::test]
async fn gw4m_a_first_try_answer_leaves_failovers_with_help_and_type_and_no_sample() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = alpha_rig(&up).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let m = metrics_when(&rig, |m| m.sum("requests_total", &[("route", CHAT)]) == 1.0).await;
    assert_eq!(
        m.types
            .get(&format!("{P}failovers_total"))
            .map(String::as_str),
        Some("counter")
    );
    assert!(m.helps.contains_key(&format!("{P}failovers_total")));
    assert!(!m.has("failovers_total", &[]), "a first try is no failover");
}

#[tokio::test]
async fn gw4m_a_refused_connect_retried_on_the_second_backend_moves_failovers_by_one() {
    let a = Upstream::start(&["alpha"], json_answer("{}")).await;
    let b = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    a.stop();
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let lines = lines_reach(&rig, CHAT, 1).await;
    assert_eq!(lines[0]["retried"], true, "{}", lines[0]);
    let m = metrics_when(&rig, |m| m.sum("requests_total", &[("route", CHAT)]) == 1.0).await;
    assert_eq!(m.sum("failovers_total", &[("model", "alpha")]), 1.0);
    assert_eq!(
        m.sum("failovers_total", &[]),
        1.0,
        "one sample set, by model"
    );
    assert!(
        m.samples
            .iter()
            .filter(|s| s.name == format!("{P}failovers_total"))
            .all(|s| s.labels.keys().eq(["model"])),
        "failovers_total is labelled by model only"
    );
}

#[tokio::test]
async fn gw4m_failovers_help_does_not_say_the_request_was_answered() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = alpha_rig(&up).await;
    let m = metrics(&rig).await;
    let help = &m.helps[&format!("{P}failovers_total")];
    assert!(
        !help.contains("answered"),
        "a second backend tried counts, whatever it answered: {help:?}"
    );
}

#[tokio::test]
async fn gw4m_a_backend_never_chosen_has_an_in_flight_series_at_zero() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = alpha_rig(&up).await;
    let m = metrics(&rig).await;
    assert!(
        m.has("in_flight", &[("backend", "llm")]),
        "no in_flight series before the first request"
    );
    assert_eq!(m.sum("in_flight", &[("backend", "llm")]), 0.0);
}
