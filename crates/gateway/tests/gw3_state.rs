//! GW3a: the pull and the last good answer (ARCHITECTURE.md, "Where its
//! configuration comes from", "The last good answer"): a source that does not
//! answer changes nothing, a bad answer is no answer and keeps the last one.

mod common;

use axum::http::StatusCode;
use common::*;
use pai_core::client::{ClientError, GatewayConfig, GatewayKey};

async fn models_status(router: &axum::Router, key: &Drawn) -> StatusCode {
    let auth = bearer(key);
    call(router, "/v1/models", &[("authorization", &auth)])
        .await
        .0
}

#[tokio::test]
async fn gw3_the_source_gone_changes_nothing() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(&[&key], vec![]));
    gw.pull(&source);
    source.set(FakeSource::gone());
    gw.pull(&source);
    let router = gw.router();
    assert_eq!(models_status(&router, &key).await, StatusCode::OK);
}

#[tokio::test]
async fn gw3_a_bad_hash_is_no_answer_and_the_last_one_stays() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(&[&key], vec![]));
    gw.pull(&source);
    let mut bad = config(&[], vec![]);
    bad.keys = vec![GatewayKey {
        id: key.id.clone(),
        sha256: key.sha256[..63].to_string(),
    }];
    source.set(Ok(bad));
    gw.pull(&source);
    assert_eq!(models_status(&gw.router(), &key).await, StatusCode::OK);
}

#[tokio::test]
async fn gw3_an_address_that_is_no_socket_address_is_no_answer_and_the_last_one_stays() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(&[&key], vec![]));
    gw.pull(&source);
    let mut bad = config(&[], vec![]);
    bad.backends = vec![backend(
        "llama.cpp-00000001",
        "127.0.0.1:0".parse().unwrap(),
        "running",
        &[],
    )];
    bad.backends[0].address = "localhost:8080".into();
    source.set(Ok(bad));
    gw.pull(&source);
    assert_eq!(models_status(&gw.router(), &key).await, StatusCode::OK);
}

#[tokio::test]
async fn gw3_an_unknown_state_word_is_no_answer_and_the_last_one_stays() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(&[&key], vec![]));
    gw.pull(&source);
    let addr = "127.0.0.1:8081".parse().unwrap();
    source.set(Ok(config(
        &[],
        vec![backend("llama.cpp-00000001", addr, "sleeping", &[])],
    )));
    gw.pull(&source);
    assert_eq!(models_status(&gw.router(), &key).await, StatusCode::OK);
}

#[tokio::test]
async fn gw3_a_first_bad_answer_leaves_no_answer() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    let mut bad = config(&[&key], vec![]);
    bad.backends = vec![backend(
        "llama.cpp-00000001",
        "127.0.0.1:8081".parse().unwrap(),
        "running",
        &[],
    )];
    bad.backends[0].address = "not an address".into();
    gw.pull(&FakeSource::answering(bad));
    assert_eq!(
        models_status(&gw.router(), &key).await,
        StatusCode::SERVICE_UNAVAILABLE
    );
}

#[tokio::test]
async fn gw3_a_failed_pull_before_any_answer_is_503() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(&[&key], vec![]));
    source.set(Err(ClientError::Other(
        "the manager does not answer".into(),
    )));
    gw.pull(&source);
    assert_eq!(
        models_status(&gw.router(), &key).await,
        StatusCode::SERVICE_UNAVAILABLE
    );
}

/// The status of `GET /v1/models` for `key` after a good answer that holds it,
/// then `bad`. A bad answer that is taken as the answer drops the key: 401.
async fn after_bad_answer(key: &Drawn, bad: GatewayConfig) -> StatusCode {
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(&[key], vec![]));
    gw.pull(&source);
    source.set(Ok(bad));
    gw.pull(&source);
    models_status(&gw.router(), key).await
}

/// A backend named `name` at `addr`, serving `alpha` under `profile`.
fn backend_at(name: &str, addr: &str, profile: &str) -> pai_core::client::GatewayBackend {
    let mut b = backend(
        name,
        "127.0.0.1:8081".parse().unwrap(),
        "running",
        &[("alpha", profile)],
    );
    b.address = addr.into();
    b
}

#[tokio::test]
async fn gw3_two_backends_of_one_name_are_no_answer_and_the_last_one_stays() {
    let key = drawn("0000000a", 0xa1);
    let mut bad = config(&[], vec![]);
    bad.backends = vec![
        backend_at("llama.cpp-00000001", "127.0.0.1:8081", "p1"),
        backend_at("llama.cpp-00000001", "127.0.0.1:8082", "p2"),
    ];
    assert_eq!(after_bad_answer(&key, bad).await, StatusCode::OK);
}

#[tokio::test]
async fn gw3_two_keys_of_one_id_are_no_answer_and_the_last_one_stays() {
    let key = drawn("0000000a", 0xa1);
    let other = drawn("0000000a", 0xb2);
    let mut bad = config(&[], vec![]);
    bad.keys = vec![
        GatewayKey {
            id: key.id.clone(),
            sha256: other.sha256.clone(),
        },
        GatewayKey {
            id: key.id.clone(),
            sha256: key.sha256.clone(),
        },
    ];
    assert_eq!(after_bad_answer(&key, bad).await, StatusCode::OK);
}

#[tokio::test]
async fn gw3_port_zero_is_no_answer_and_the_last_one_stays() {
    let key = drawn("0000000a", 0xa1);
    let mut bad = config(&[], vec![]);
    bad.backends = vec![backend_at("llama.cpp-00000001", "127.0.0.1:0", "p1")];
    assert_eq!(after_bad_answer(&key, bad).await, StatusCode::OK);
}

#[tokio::test]
async fn gw3_an_empty_model_profile_is_no_answer_and_the_last_one_stays() {
    let key = drawn("0000000a", 0xa1);
    let mut bad = config(&[], vec![]);
    bad.backends = vec![backend_at("llama.cpp-00000001", "127.0.0.1:8081", "")];
    assert_eq!(after_bad_answer(&key, bad).await, StatusCode::OK);
}

/// Waits, bounded, until the stub has had `n` requests.
async fn wait_hits(stub: &Stub, n: usize) {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while stub.hits() < n {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the probe did not arrive");
}

/// Waits, bounded, for a spawned probe round to finish.
async fn finished(round: tokio::task::JoinHandle<()>) {
    tokio::time::timeout(std::time::Duration::from_secs(5), round)
        .await
        .expect("the probe round did not finish")
        .expect("the probe round panicked");
}

#[tokio::test]
async fn gw3_a_running_stopped_running_at_one_address_discards_the_old_probe() {
    let key = drawn("0000000a", 0xa1);
    let (addr, stub) = backend_on_loopback(Reply::Gated).await;
    let (gw, _log) = new_gateway();
    let gw = std::sync::Arc::new(gw);
    let running = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    let source = FakeSource::answering(running.clone());
    gw.pull(&source);
    // The old probe is held by the stub: it will answer "up, alpha" once released.
    let old = tokio::spawn({
        let gw = gw.clone();
        async move { gw.probe_round().await }
    });
    wait_hits(&stub, 1).await;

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
    source.set(Ok(running));
    gw.pull(&source);

    // A new probe of the same address starts, and fails, while the old one is held.
    stub.set(Reply::Status(StatusCode::INTERNAL_SERVER_ERROR));
    let new = tokio::spawn({
        let gw = gw.clone();
        async move { gw.probe_round().await }
    });
    wait_hits(&stub, 2).await;
    finished(new).await;

    stub.gate.notify_one();
    finished(old).await;
    let auth = bearer(&key);
    let (_, body) = call(&gw.router(), "/v1/models", &[("authorization", &auth)]).await;
    assert!(
        !body.contains("alpha"),
        "the old probe's up answer was applied: {body}"
    );
}
