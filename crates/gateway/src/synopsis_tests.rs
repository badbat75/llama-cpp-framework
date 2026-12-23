//! GS111g1: `Shared::synopsis()` (ARCHITECTURE.md, "The routing synopsis for the web UI").

use crate::probe::{Health, Outcome, Rank};
use crate::state::{Answer, Backend, BackendState, Key, Model};
use crate::{router, Gateway, LogSink, Shared};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;

struct NullLog;

impl LogSink for NullLog {
    fn line(&self, _line: &str) {}
}

const ADDRESS: &str = "127.0.0.1:20000";

fn shared() -> Arc<Shared> {
    Gateway::new(Arc::new(NullLog)).shared.clone()
}

fn backend(name: &str, state: BackendState, models: &[&str]) -> Backend {
    Backend {
        name: name.into(),
        address: ADDRESS.parse().unwrap(),
        state,
        startable: false,
        models: models
            .iter()
            .map(|m| Model {
                name: (*m).into(),
                profile: "p1".into(),
                tags: Vec::new(),
                usage: None,
                config: None,
            })
            .collect(),
    }
}

fn install(shared: &Shared, backends: Vec<Backend>) {
    shared.install(Answer {
        keys: vec![],
        backends,
        keyless: true,
    });
}

/// A health at `address` that last listed `names`.
fn up_with(address: &str, names: &[&str]) -> Health {
    let mut health = Health::new(address.parse::<SocketAddr>().unwrap(), 1);
    let listed: BTreeMap<String, Rank> = names
        .iter()
        .map(|n| ((*n).to_string(), Rank::Ready))
        .collect();
    health.apply(Outcome::Listed(listed));
    health
}

fn set_health(shared: &Shared, name: &str, health: Health) {
    shared.lock().health.insert(name.into(), health);
}

/// The synopsis, with `available` checked against what `/v1/models` lists.
fn synopsis(shared: &Shared) -> Value {
    let value = shared.synopsis().expect("an answer was installed");
    let available: Vec<String> = shared.listed().into_iter().collect();
    assert_eq!(
        value["available"],
        json!(available),
        "available is Shared::listed()"
    );
    value
}

#[test]
fn gs111_before_the_first_answer_the_synopsis_is_not_ready() {
    assert_eq!(shared().synopsis(), Err("not-ready"));
}

#[test]
fn gs111_a_running_row_that_lists_its_model_is_listed_and_routed() {
    let shared = shared();
    install(
        &shared,
        vec![backend(
            "llama.cpp-0f902a3d",
            BackendState::Running,
            &["alpha"],
        )],
    );
    set_health(&shared, "llama.cpp-0f902a3d", up_with(ADDRESS, &["alpha"]));
    let value = synopsis(&shared);
    assert_eq!(value["available"], json!(["alpha"]));
    assert_eq!(
        value["backends"],
        json!([{"name": "llama.cpp-0f902a3d", "state": "running", "health": "up", "startable": false,
                "models": [{"name": "alpha", "listed": true, "routed": true, "endpoints": null}]}])
    );
}

#[test]
fn gs111_the_rename_case_is_up_but_not_listed_and_not_routed() {
    let shared = shared();
    install(
        &shared,
        vec![backend(
            "llama.cpp-0f902a3d",
            BackendState::Running,
            &["configured"],
        )],
    );
    set_health(
        &shared,
        "llama.cpp-0f902a3d",
        up_with(ADDRESS, &["renamed"]),
    );
    let value = synopsis(&shared);
    assert_eq!(value["available"], json!([]));
    assert_eq!(value["backends"][0]["health"], "up");
    assert_eq!(
        value["backends"][0]["models"],
        json!([{"name": "configured", "listed": false, "routed": false, "endpoints": null}])
    );
}

#[test]
fn gs111_health_is_unknown_before_the_first_probe_and_down_after_two_failed() {
    let shared = shared();
    install(
        &shared,
        vec![backend(
            "llama.cpp-0f902a3d",
            BackendState::Running,
            &["alpha"],
        )],
    );
    // no health row at all
    assert_eq!(synopsis(&shared)["backends"][0]["health"], "unknown");
    // a row made, not probed
    set_health(
        &shared,
        "llama.cpp-0f902a3d",
        Health::new(ADDRESS.parse().unwrap(), 1),
    );
    assert_eq!(synopsis(&shared)["backends"][0]["health"], "unknown");
    // one failed probe does not take it down, the second does
    let mut health = Health::new(ADDRESS.parse().unwrap(), 1);
    health.apply(Outcome::Failed);
    set_health(&shared, "llama.cpp-0f902a3d", health.clone());
    assert_eq!(synopsis(&shared)["backends"][0]["health"], "unknown");
    health.apply(Outcome::Failed);
    set_health(&shared, "llama.cpp-0f902a3d", health);
    let value = synopsis(&shared);
    assert_eq!(value["backends"][0]["health"], "down");
    assert_eq!(
        value["backends"][0]["models"],
        json!([{"name": "alpha", "listed": false, "routed": false, "endpoints": null}])
    );
}

#[test]
fn gs111_a_stopped_row_is_unknown_and_keeps_its_names() {
    let shared = shared();
    install(
        &shared,
        vec![backend(
            "strata-00ab12cd",
            BackendState::Stopped,
            &["alpha", "beta"],
        )],
    );
    set_health(
        &shared,
        "strata-00ab12cd",
        up_with(ADDRESS, &["alpha", "beta"]),
    );
    let value = synopsis(&shared);
    assert_eq!(value["available"], json!([]));
    assert_eq!(value["backends"][0]["state"], "stopped");
    assert_eq!(value["backends"][0]["health"], "unknown");
    assert_eq!(
        value["backends"][0]["models"],
        json!([{"name": "alpha", "listed": false, "routed": false, "endpoints": null},
               {"name": "beta", "listed": false, "routed": false, "endpoints": null}])
    );
}

#[test]
fn gs111_a_health_at_another_address_is_unknown() {
    let shared = shared();
    install(
        &shared,
        vec![backend(
            "llama.cpp-0f902a3d",
            BackendState::Running,
            &["alpha"],
        )],
    );
    set_health(
        &shared,
        "llama.cpp-0f902a3d",
        up_with("127.0.0.1:20001", &["alpha"]),
    );
    let value = synopsis(&shared);
    assert_eq!(value["available"], json!([]));
    assert_eq!(value["backends"][0]["health"], "unknown");
    assert_eq!(value["backends"][0]["models"][0]["routed"], false);
}

#[test]
fn gs111_the_state_word_is_the_sources() {
    let shared = shared();
    install(
        &shared,
        vec![
            backend("llama.cpp-00000001", BackendState::Starting, &["a"]),
            backend("llama.cpp-00000002", BackendState::Failed, &["b"]),
        ],
    );
    let value = synopsis(&shared);
    assert_eq!(value["backends"][0]["state"], "starting");
    assert_eq!(value["backends"][1]["state"], "failed");
}

#[test]
fn gs111_the_path_and_endpoints_are_the_relay_routes_then_models() {
    let shared = shared();
    install(&shared, vec![]);
    let value = synopsis(&shared);
    let mut endpoints: Vec<&str> = router::RELAY_ROUTES.to_vec();
    endpoints.push("/v1/models");
    assert_eq!(
        value["paths"],
        json!([{"path": "/v1", "endpoints": endpoints}])
    );
}

#[test]
fn gs111_the_text_holds_no_address_key_hash_keyless_or_revision() {
    let shared = shared();
    let hash = "ab".repeat(32);
    shared.install(Answer {
        keys: vec![Key {
            id: "0a1b2c3d".into(),
            sha256: hash.clone(),
        }],
        backends: vec![backend(
            "llama.cpp-0f902a3d",
            BackendState::Running,
            &["alpha"],
        )],
        keyless: false,
    });
    set_health(&shared, "llama.cpp-0f902a3d", up_with(ADDRESS, &["alpha"]));
    // positive control: the row is in the text
    let text = synopsis(&shared).to_string();
    assert!(text.contains("llama.cpp-0f902a3d"), "{text}");
    for banned in [
        "address",
        "127.0.0.1",
        "20000",
        hash.as_str(),
        "0a1b2c3d",
        "sha256",
        "keyless",
        "revision",
        "key",
    ] {
        assert!(!text.contains(banned), "{banned:?} in {text}");
    }
}

#[test]
fn gw7a1_the_synopsis_says_whether_a_request_may_start_a_backend() {
    let shared = shared();
    let mut marked = backend("llama.cpp-00000001", BackendState::Stopped, &["a"]);
    marked.startable = true;
    let unmarked = backend("llama.cpp-00000002", BackendState::Stopped, &["b"]);
    install(&shared, vec![marked, unmarked]);
    let value = synopsis(&shared);
    assert_eq!(value["backends"][0]["startable"], json!(true), "{value}");
    assert_eq!(value["backends"][1]["startable"], json!(false), "{value}");
}

/// LT2: the synopsis puts on each model the paths of its engine and use; no use (an older
/// manager) or a word not known is `null`, never a guess.
#[test]
fn lt2_each_model_of_the_synopsis_says_the_paths_it_answers() {
    let row = |name: &str, models: Value| {
        json!({"name": name, "address": ADDRESS, "state": "stopped", "group": null,
               "startable": false, "models": models})
    };
    let model =
        |name: &str, usage: &str| json!({"name": name, "profile": "p1", "tags": [], "use": usage});
    let config = pai_core::client::gateway_config_of(&json!({
        "revision": "r", "keys": [], "options": {}, "keyless": true,
        "backends": [
            row("llama.cpp-00000001", json!([
                model("M", "text"),
                model("E", "embedding"),
                model("X", "vision"),
                {"name": "old", "profile": "p1", "tags": []},
            ])),
            row("strata-00000002", json!([model("M", "text")])),
        ],
    }))
    .expect("a configuration");
    let shared = shared();
    shared.install(Answer::from_config(&config).expect("installed"));
    let value = synopsis(&shared);
    let paths = |row: usize| -> Vec<Value> {
        value["backends"][row]["models"]
            .as_array()
            .expect("models")
            .iter()
            .map(|m| m["endpoints"].clone())
            .collect()
    };
    assert_eq!(
        paths(0),
        vec![
            json!(["/v1/chat/completions", "/v1/completions", "/v1/responses"]),
            json!(["/v1/embeddings"]),
            Value::Null,
            Value::Null,
        ],
        "{value}"
    );
    assert_eq!(
        paths(1),
        vec![json!(["/v1/chat/completions", "/v1/responses"])],
        "{value}"
    );
}

/// SH2: each model of the synopsis says its configuration's id, when the source does.
#[test]
fn sh2_each_model_of_the_synopsis_says_its_config() {
    use pai_core::client::{GatewayBackend, GatewayConfig, GatewayModel};
    let model = |name: &str, config: Option<&str>| GatewayModel {
        name: name.into(),
        profile: "p1".into(),
        config: config.map(str::to_string),
        ..Default::default()
    };
    let config = GatewayConfig {
        revision: "r".into(),
        keys: vec![],
        options: json!({}),
        keyless: true,
        backends: vec![GatewayBackend {
            engine_version: None,
            name: "llama.cpp-00000001".into(),
            address: ADDRESS.into(),
            state: "stopped".into(),
            group: None,
            startable: false,
            models: vec![model("new", Some("d4e5f6a7")), model("old", None)],
        }],
    };
    let shared = shared();
    shared.install(Answer::from_config(&config).expect("installed"));
    let value = synopsis(&shared);
    let got: Vec<&Value> = value["backends"][0]["models"]
        .as_array()
        .expect("models")
        .iter()
        .map(|m| &m["config"])
        .collect();
    assert_eq!(got, vec![&json!("d4e5f6a7"), &Value::Null], "{value}");
}
