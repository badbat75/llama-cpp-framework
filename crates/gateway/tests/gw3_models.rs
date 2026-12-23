//! GW3a: the table and the probes, and `GET /v1/models` (ARCHITECTURE.md, "The
//! gateway (R11", "The table and health"): a row counts when the source names
//! the model for that backend and the backend lists it; probes of running
//! instances only, 2 s bound, 1 MiB, down at 2 failed probes or at once on a
//! refused connection; each name once, sorted, the design's fields.

mod common;

use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

/// The ids `GET /v1/models` lists, in the order it lists them.
async fn listed(gw: &pai_gateway::Gateway, key: &Drawn) -> Vec<String> {
    let auth = bearer(key);
    let (status, body) = call(&gw.router(), "/v1/models", &[("authorization", &auth)]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let json: Value = serde_json::from_str(&body).expect("a JSON body");
    json["data"]
        .as_array()
        .expect("a data array")
        .iter()
        .map(|row| row["id"].as_str().expect("an id").to_string())
        .collect()
}

#[tokio::test]
async fn gw3_lists_each_running_model_once_sorted() {
    let key = drawn("0000000a", 0xa1);
    let (one, _) = backend_on_loopback(listing(&["beta", "alpha"])).await;
    let (two, _) = backend_on_loopback(listing(&["beta"])).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![
            backend(
                "llama.cpp-00000001",
                one,
                "running",
                &[("alpha", "p1"), ("beta", "p2")],
            ),
            backend("llama.cpp-00000002", two, "running", &[("beta", "p2")]),
        ],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    assert_eq!(listed(&gw, &key).await, ["alpha", "beta"]);
}

#[tokio::test]
async fn gw3_a_listed_entry_has_the_design_fields() {
    let key = drawn("0000000a", 0xa1);
    let (addr, _) = backend_on_loopback(listing(&["alpha"])).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    let auth = bearer(&key);
    let (status, body) = call(&gw.router(), "/v1/models", &[("authorization", &auth)]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["object"], "list", "{body}");
    assert_eq!(
        json["data"][0],
        json!({"id": "alpha", "object": "model", "created": 0, "owned_by": "private-ai", "tags": []}),
        "{body}"
    );
}

#[tokio::test]
async fn gw3_a_row_counts_only_when_the_backend_lists_it_and_the_source_names_it() {
    let key = drawn("0000000a", 0xa1);
    // The backend lists alpha and delta; the source names alpha and gamma for it.
    let (addr, _) = backend_on_loopback(listing(&["alpha", "delta"])).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1"), ("gamma", "p3")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    assert_eq!(listed(&gw, &key).await, ["alpha"]);
}

#[tokio::test]
async fn gw3_a_row_of_another_source_than_preset_is_not_listed() {
    let key = drawn("0000000a", 0xa1);
    let reply = Reply::Json(json!({
        "object": "list",
        "data": [{"id": "alpha", "status": {"value": "loaded"}, "source": "cache"}],
    }));
    let (addr, _) = backend_on_loopback(reply).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    assert!(listed(&gw, &key).await.is_empty());
}

#[tokio::test]
async fn gw3_a_stopped_instance_is_neither_probed_nor_listed() {
    let key = drawn("0000000a", 0xa1);
    let (addr, stub) = backend_on_loopback(listing(&["alpha"])).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "stopped",
            &[("alpha", "p1")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    assert_eq!(stub.hits(), 0, "a stopped instance was probed");
    assert!(listed(&gw, &key).await.is_empty());
}

#[tokio::test]
async fn gw3_one_failed_probe_keeps_a_backend_up() {
    let key = drawn("0000000a", 0xa1);
    let (addr, stub) = backend_on_loopback(listing(&["alpha"])).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    stub.set(Reply::Status(StatusCode::INTERNAL_SERVER_ERROR));
    gw.probe_round().await;
    assert_eq!(listed(&gw, &key).await, ["alpha"]);
}

#[tokio::test]
async fn gw3_two_failed_probes_take_a_backend_down_and_its_next_answer_brings_it_back() {
    let key = drawn("0000000a", 0xa1);
    let (addr, stub) = backend_on_loopback(listing(&["alpha"])).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    stub.set(Reply::Status(StatusCode::INTERNAL_SERVER_ERROR));
    gw.probe_round().await;
    gw.probe_round().await;
    assert!(
        listed(&gw, &key).await.is_empty(),
        "still listed after two failed probes"
    );
    stub.set(listing(&["alpha"]));
    gw.probe_round().await;
    assert_eq!(listed(&gw, &key).await, ["alpha"]);
}

#[tokio::test]
async fn gw3_a_refused_connection_takes_a_backend_down_at_once() {
    let key = drawn("0000000a", 0xa1);
    let (live, _) = backend_on_loopback(listing(&["alpha"])).await;
    let (gw, _log) = new_gateway();
    let up = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            live,
            "running",
            &[("alpha", "p1")],
        )],
    );
    let source = FakeSource::answering(up);
    gw.pull(&source);
    gw.probe_round().await;
    assert_eq!(listed(&gw, &key).await, ["alpha"]);

    // The same instance now answers at an address nothing listens on: one probe.
    let dead = refused_address().await;
    source.set(Ok(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            dead,
            "running",
            &[("alpha", "p1")],
        )],
    )));
    gw.pull(&source);
    gw.probe_round().await;
    assert!(
        listed(&gw, &key).await.is_empty(),
        "one refused probe did not take it down"
    );
}

#[tokio::test]
async fn gw3_an_answer_over_1_mib_is_a_failed_probe() {
    let key = drawn("0000000a", 0xa1);
    let (heavy, _) = backend_on_loopback(Reply::Oversize).await;
    let (light, _) = backend_on_loopback(listing(&["omega"])).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![
            backend("llama.cpp-00000001", heavy, "running", &[("m", "p1")]),
            backend("llama.cpp-00000002", light, "running", &[("omega", "p2")]),
        ],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    assert_eq!(listed(&gw, &key).await, ["omega"]);
}

#[tokio::test]
async fn gw3_a_probe_past_the_bound_is_a_failed_probe() {
    let key = drawn("0000000a", 0xa1);
    let (silent, _) = backend_on_loopback(Reply::Silent).await;
    let (light, _) = backend_on_loopback(listing(&["omega"])).await;
    let log = Arc::new(Memory::default());
    let gw = pai_gateway::Gateway::new(log).with_probe_bound(Duration::from_millis(100));
    let answer = config(
        &[&key],
        vec![
            backend("llama.cpp-00000001", silent, "running", &[("m", "p1")]),
            backend("llama.cpp-00000002", light, "running", &[("omega", "p2")]),
        ],
    );
    gw.pull(&FakeSource::answering(answer));
    tokio::time::timeout(Duration::from_secs(10), gw.probe_round())
        .await
        .expect("the probe round did not return within its bound");
    // GW7a2: one timeout leaves a row not probed yet, so still listed; the
    // second takes it out.
    assert_eq!(listed(&gw, &key).await, ["m", "omega"]);
    gw.probe_round().await;
    assert_eq!(listed(&gw, &key).await, ["omega"]);
}

#[tokio::test]
async fn gw3_the_listing_carries_no_path_of_the_backend() {
    let key = drawn("0000000a", 0xa1);
    let reply = Reply::Json(json!({
        "object": "list",
        "data": [{
            "id": "alpha",
            "status": {"value": "loaded"},
            "source": "preset",
            "path": "/mnt/models/alpha.gguf",
            "argv": ["--model", "/mnt/models/alpha.gguf"],
        }],
    }));
    let (addr, _) = backend_on_loopback(reply).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    let auth = bearer(&key);
    let (status, body) = call(&gw.router(), "/v1/models", &[("authorization", &auth)]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("alpha"), "the model is not listed: {body}");
    assert!(
        !body.contains("/mnt") && !body.contains(".gguf") && !body.contains("argv"),
        "{body}"
    );
}

#[tokio::test]
async fn gw3_a_row_with_no_source_is_not_listed() {
    let key = drawn("0000000a", 0xa1);
    let reply = Reply::Json(json!({
        "object": "list",
        "data": [{"id": "alpha", "status": {"value": "loaded"}}],
    }));
    let (addr, _) = backend_on_loopback(reply).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    assert!(listed(&gw, &key).await.is_empty());
}

#[tokio::test]
async fn gw3_a_strata_row_with_no_source_is_listed() {
    let key = drawn("0000000a", 0xa1);
    let reply = Reply::Json(json!({
        "object": "list",
        "data": [{"id": "alpha", "status": {"value": "loaded"}}],
    }));
    let (addr, _) = backend_on_loopback(reply).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "strata-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    assert_eq!(listed(&gw, &key).await, vec!["alpha".to_string()]);
}

#[tokio::test]
async fn gw3_an_address_change_resets_the_health_at_once() {
    let key = drawn("0000000a", 0xa1);
    let (old, _) = backend_on_loopback(listing(&["alpha"])).await;
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            old,
            "running",
            &[("alpha", "p1")],
        )],
    ));
    gw.pull(&source);
    gw.probe_round().await;
    assert_eq!(listed(&gw, &key).await, ["alpha"]);

    // The same instance moves to an address nothing answers on: no probe has run yet.
    let moved = refused_address().await;
    source.set(Ok(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            moved,
            "running",
            &[("alpha", "p1")],
        )],
    )));
    gw.pull(&source);
    // GW7a2: not probed at its new address yet, so listed (a request for it
    // is held, gw7a2_hold.rs).
    assert_eq!(listed(&gw, &key).await, ["alpha"]);
}

#[tokio::test]
async fn gw3_a_row_gone_is_not_listed_at_once() {
    let key = drawn("0000000a", 0xa1);
    let (addr, _) = backend_on_loopback(listing(&["alpha"])).await;
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    ));
    gw.pull(&source);
    gw.probe_round().await;
    source.set(Ok(config(&[&key], vec![])));
    gw.pull(&source);
    assert!(listed(&gw, &key).await.is_empty());
}

#[tokio::test]
async fn gw3_a_row_that_leaves_running_is_not_listed_at_once() {
    let key = drawn("0000000a", 0xa1);
    let (addr, _) = backend_on_loopback(listing(&["alpha"])).await;
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    ));
    gw.pull(&source);
    gw.probe_round().await;
    source.set(Ok(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "stopped",
            &[("alpha", "p1")],
        )],
    )));
    gw.pull(&source);
    assert!(listed(&gw, &key).await.is_empty());
}

#[tokio::test]
async fn gw3_a_probe_in_flight_for_the_old_address_is_discarded() {
    let key = drawn("0000000a", 0xa1);
    let (old, old_stub) = backend_on_loopback(Reply::Gated).await;
    let (gw, _log) = new_gateway();
    let gw = Arc::new(gw);
    let source = FakeSource::answering(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            old,
            "running",
            &[("alpha", "p1")],
        )],
    ));
    gw.pull(&source);
    let round = tokio::spawn({
        let gw = gw.clone();
        async move { gw.probe_round().await }
    });
    tokio::time::timeout(Duration::from_secs(5), async {
        while old_stub.hits() == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the old address was never probed");

    // The row moves while its probe waits; the old answer then arrives.
    let moved = refused_address().await;
    source.set(Ok(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            moved,
            "running",
            &[("alpha", "p1")],
        )],
    )));
    gw.pull(&source);
    gw.probe_round().await;
    old_stub.gate.notify_one();
    tokio::time::timeout(Duration::from_secs(5), round)
        .await
        .expect("the probe round did not finish")
        .expect("the probe round panicked");
    assert!(
        listed(&gw, &key).await.is_empty(),
        "the old address's answer was kept"
    );
}

#[tokio::test]
async fn gw3_a_pull_names_the_rows_due_a_probe() {
    let key = drawn("0000000a", 0xa1);
    let (one, _) = backend_on_loopback(listing(&["alpha"])).await;
    let (two, _) = backend_on_loopback(listing(&["beta"])).await;
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(
        &[&key],
        vec![
            backend("llama.cpp-00000001", one, "running", &[("alpha", "p1")]),
            backend("llama.cpp-00000002", two, "running", &[("beta", "p2")]),
        ],
    ));
    gw.pull(&source);
    assert_eq!(gw.due_rows(), ["llama.cpp-00000001", "llama.cpp-00000002"]);
}

#[tokio::test]
async fn gw3_probe_due_probes_only_the_rows_due() {
    let key = drawn("0000000a", 0xa1);
    let (one, one_stub) = backend_on_loopback(listing(&["alpha"])).await;
    let (two, two_stub) = backend_on_loopback(listing(&["beta"])).await;
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            one,
            "running",
            &[("alpha", "p1")],
        )],
    ));
    gw.pull(&source);
    gw.probe_due().await;
    assert_eq!(one_stub.hits(), 1, "the due row was not probed");

    // The next pull adds a row; the first is unchanged and not due again.
    source.set(Ok(config(
        &[&key],
        vec![
            backend("llama.cpp-00000001", one, "running", &[("alpha", "p1")]),
            backend("llama.cpp-00000002", two, "running", &[("beta", "p2")]),
        ],
    )));
    gw.pull(&source);
    assert_eq!(gw.due_rows(), ["llama.cpp-00000002"]);
    gw.probe_due().await;
    assert_eq!(one_stub.hits(), 1, "an unchanged row was probed again");
    assert_eq!(two_stub.hits(), 1, "the new row was not probed");
}

#[tokio::test]
async fn gw3_a_listing_that_is_not_json_is_a_failed_probe() {
    let key = drawn("0000000a", 0xa1);
    let (bad, _) = backend_on_loopback(Reply::Text("not json")).await;
    let (good, _) = backend_on_loopback(listing(&["omega"])).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![
            backend("llama.cpp-00000001", bad, "running", &[("m", "p1")]),
            backend("llama.cpp-00000002", good, "running", &[("omega", "p2")]),
        ],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    assert_eq!(listed(&gw, &key).await, ["omega"]);
}

#[tokio::test]
async fn gw3_a_listing_without_data_is_a_failed_probe() {
    let key = drawn("0000000a", 0xa1);
    let (bad, _) = backend_on_loopback(Reply::Json(json!({"object": "list"}))).await;
    let (good, _) = backend_on_loopback(listing(&["omega"])).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![
            backend("llama.cpp-00000001", bad, "running", &[("m", "p1")]),
            backend("llama.cpp-00000002", good, "running", &[("omega", "p2")]),
        ],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    assert_eq!(listed(&gw, &key).await, ["omega"]);
}

#[tokio::test]
async fn gw3_one_failed_first_probe_is_not_listed() {
    let key = drawn("0000000a", 0xa1);
    let (addr, _) = backend_on_loopback(Reply::Status(StatusCode::INTERNAL_SERVER_ERROR)).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    assert!(listed(&gw, &key).await.is_empty());
}

#[tokio::test]
async fn gw3_a_redirect_is_a_failed_probe_and_is_not_followed() {
    let key = drawn("0000000a", 0xa1);
    let (target, target_stub) = backend_on_loopback(listing(&["alpha"])).await;
    let (redirecting, _) = backend_on_loopback(Reply::Redirect(target)).await;
    let (gw, _log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            redirecting,
            "running",
            &[("alpha", "p1")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    assert!(
        listed(&gw, &key).await.is_empty(),
        "the redirect was taken as an answer"
    );
    assert_eq!(target_stub.hits(), 0, "the redirect was followed");
}

/// GW6a, GW7a2: a stopped instance marked startable is not probed, and its
/// request is held with nothing sent to it.
#[tokio::test]
async fn gw6a_a_stopped_startable_instance_is_not_probed_and_holds_its_request() {
    let key = drawn("0000000a", 0xa1);
    let (addr, stub) = backend_on_loopback(listing(&["alpha"])).await;
    let (gw, _log) = new_gateway();
    let mut row = backend("llama.cpp-00000001", addr, "stopped", &[("alpha", "p1")]);
    row.startable = true;
    row.group = Some("llms".into());
    gw.pull(&FakeSource::answering(config(&[&key], vec![row])));
    gw.probe_round().await;
    let auth = bearer(&key);
    let request = axum::http::Request::post("/v1/chat/completions")
        .header("authorization", &auth)
        .header("content-type", "application/json")
        .body(axum::body::Body::from(r#"{"model":"alpha","messages":[]}"#))
        .expect("a request");
    let answer = tokio::spawn(tower::ServiceExt::oneshot(gw.router(), request));
    tokio::time::timeout(Duration::from_secs(3), async {
        while gw.held() != 1 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the request was not held");
    answer.abort();
    assert_eq!(stub.hits(), 0, "a stopped instance was reached");
}
