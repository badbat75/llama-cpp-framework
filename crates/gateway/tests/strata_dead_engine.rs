//! A Strata server whose engine process died keeps answering: `GET /v1/models`
//! is 200 with an empty `data` (and `/health` 200 with `loaded: false`), and the
//! next request for the model starts the engine again. The gateway says such a
//! backend is down, once, and still sends it that request when no other backend
//! serves the model.

mod common;

use common::relay::*;
use serde_json::{json, Value};

const BACKEND: &str = "strata-00000001";
const CHAT: &str = "/v1/chat/completions";
const ALPHA: &str = r#"{"model":"alpha","messages":[]}"#;

/// Strata's listing with its engine up: a row with no `source` key.
const ENGINE_UP: &str = r#"{"object":"list","data":[{"id":"alpha","object":"model","owned_by":"strata","status":{"value":"loaded"}}]}"#;

/// Strata's listing once its engine process is gone.
const ENGINE_DEAD: &str = r#"{"object":"list","data":[]}"#;

/// A Strata backend probed up, then probed twice with its engine dead.
async fn dead_engine_rig() -> (Upstream, Rig) {
    let up = Upstream::start(&[], json_answer("{}")).await;
    up.set_listing(ENGINE_UP);
    let rig = rig(&[(BACKEND, &up, &[("alpha", "p1")][..])], None).await;
    up.set_listing(ENGINE_DEAD);
    rig.gateway.probe_round().await;
    rig.gateway.probe_round().await;
    (up, rig)
}

/// The states the log gave the backend, in order.
fn states(rig: &Rig, backend: &str) -> Vec<String> {
    rig.log
        .lines()
        .iter()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|line| line["event"] == json!("backend") && line["backend"] == json!(backend))
        .filter_map(|line| line["state"].as_str().map(str::to_string))
        .collect()
}

#[tokio::test]
async fn a_strata_backend_listing_no_model_is_logged_down_once() {
    let (_up, rig) = dead_engine_rig().await;
    rig.gateway.probe_round().await;
    assert_eq!(states(&rig, BACKEND), ["up", "down"]);
}

#[tokio::test]
async fn a_request_still_reaches_a_strata_backend_that_lists_no_model() {
    let (up, rig) = dead_engine_rig().await;
    let (status, _, body) = post(rig.addr, CHAT, &[("authorization", &rig.bearer())], ALPHA).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(up.hits(), 1);
}

#[tokio::test]
async fn a_strata_backend_listing_its_model_again_is_logged_up_once() {
    let (up, rig) = dead_engine_rig().await;
    up.set_listing(ENGINE_UP);
    rig.gateway.probe_round().await;
    rig.gateway.probe_round().await;
    assert_eq!(states(&rig, BACKEND), ["up", "down", "up"]);
}

#[tokio::test]
async fn a_healthy_backend_gets_every_request_while_the_strata_one_lists_nothing() {
    let dead = Upstream::start(&[], json_answer("{}")).await;
    dead.set_listing(ENGINE_DEAD);
    let healthy = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(
        &[
            (BACKEND, &dead, &[("alpha", "p1")][..]),
            ("llama.cpp-00000002", &healthy, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    for _ in 0..3 {
        let (status, _, body) =
            post(rig.addr, CHAT, &[("authorization", &rig.bearer())], ALPHA).await;
        assert_eq!(status, 200, "{body}");
    }
    assert_eq!((healthy.hits(), dead.hits()), (3, 0));
}

#[tokio::test]
async fn a_dead_strata_backend_that_fails_a_request_is_not_tried_again_for_it() {
    let (up, rig) = dead_engine_rig().await;
    up.set(Script::Answer {
        status: 503,
        headers: vec![],
        body: b"crash loop".to_vec(),
    });
    let (status, _, body) = post(rig.addr, CHAT, &[("authorization", &rig.bearer())], ALPHA).await;
    assert_eq!((status, body.as_str()), (503, "crash loop"));
    assert_eq!(up.hits(), 1);
}

#[tokio::test]
async fn a_llama_cpp_backend_listing_no_model_stays_up() {
    const ROUTER: &str = "llama.cpp-00000002";
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[(ROUTER, &up, &[("alpha", "p1")][..])], None).await;
    up.set_listing(ENGINE_DEAD);
    rig.gateway.probe_round().await;
    rig.gateway.probe_round().await;
    assert_eq!(states(&rig, ROUTER), ["up"]);
}
