//! GW9b: every row of `GET /v1/models` has `tags` (ARCHITECTURE.md, "Tags on
//! model profiles", (6)): those of the profile the balance would serve the name
//! under, `[]` for none, a held name's too.

mod common;

use std::net::SocketAddr;

use axum::http::StatusCode;
use common::*;
use pai_core::client::GatewayBackend;
use pai_gateway::Gateway;
use serde_json::{json, Value};

/// A backend whose models are `(name, profile, tags)`.
fn tagged(
    name: &str,
    address: SocketAddr,
    state: &str,
    models: &[(&str, &str, &[&str])],
) -> GatewayBackend {
    let names: Vec<(&str, &str)> = models.iter().map(|(n, p, _)| (*n, *p)).collect();
    let mut row = backend(name, address, state, &names);
    for (model, (.., tags)) in row.models.iter_mut().zip(models) {
        model.tags = tags.iter().map(|t| t.to_string()).collect();
    }
    row
}

/// The rows of the list as `(id, tags)`, in its order.
async fn rows(gw: &Gateway, headers: &[(&str, &str)]) -> Vec<(String, Value)> {
    let (status, body) = call(&gw.router(), "/v1/models", headers).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let body: Value = serde_json::from_str(&body).expect("a JSON body");
    body["data"]
        .as_array()
        .expect("a data array")
        .iter()
        .map(|row| {
            let id = row["id"].as_str().expect("an id").to_string();
            (id, row["tags"].clone())
        })
        .collect()
}

fn row(id: &str, tags: Value) -> (String, Value) {
    (id.into(), tags)
}

#[tokio::test]
async fn gw9b_each_row_has_its_tags_and_no_tag_is_a_row() {
    let key = drawn("0000000a", 0xa1);
    let (addr, _) = backend_on_loopback(listing(&["alpha", "beta"])).await;
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(
        &[&key],
        vec![tagged(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1", &["coding", "chat"]), ("beta", "p2", &[])],
        )],
    )));
    gw.probe_round().await;
    let auth = bearer(&key);
    assert_eq!(
        rows(&gw, &[("authorization", &auth)]).await,
        [
            row("alpha", json!(["coding", "chat"])),
            row("beta", json!([]))
        ]
    );
    // Who may read the list is unchanged: a node with keys asks for one.
    let (status, body) = call(&gw.router(), "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert!(!body.contains("coding"), "{body}");
}

#[tokio::test]
async fn gw9b_a_name_of_two_profiles_shows_those_of_the_one_the_balance_picks() {
    let (one, _) = backend_on_loopback(listing(&["alpha"])).await;
    let (two, stub) = backend_on_loopback(listing(&["alpha"])).await;
    let gone = refused_address().await;
    let (gw, _log) = new_gateway();
    // The second by name comes first in the answer: the order of the answer is not the rule.
    let answer = |first: SocketAddr| {
        let mut answer = config(
            &[],
            vec![
                tagged(
                    "llama.cpp-00000002",
                    two,
                    "running",
                    &[("alpha", "p2", &["second"])],
                ),
                tagged(
                    "llama.cpp-00000001",
                    first,
                    "running",
                    &[("alpha", "p1", &["first"])],
                ),
            ],
        );
        answer.keyless = true;
        FakeSource::answering(answer)
    };
    gw.pull(&answer(one));
    gw.probe_round().await;
    assert_eq!(rows(&gw, &[]).await, [row("alpha", json!(["first"]))]);
    // The first by name goes down: the name is now served under the other profile.
    gw.pull(&answer(gone));
    gw.probe_round().await;
    assert!(stub.hits() >= 1);
    assert_eq!(rows(&gw, &[]).await, [row("alpha", json!(["second"]))]);
}

#[tokio::test]
async fn gw9b_a_held_name_has_its_tags() {
    let (gw, _log) = new_gateway();
    let stopped = refused_address().await;
    let mut held = tagged(
        "llama.cpp-00000001",
        stopped,
        "stopped",
        &[("alpha", "p1", &["chat"])],
    );
    held.startable = true;
    let mut answer = config(&[], vec![held]);
    answer.keyless = true;
    gw.pull(&FakeSource::answering(answer));
    assert_eq!(rows(&gw, &[]).await, [row("alpha", json!(["chat"]))]);
}

#[tokio::test]
async fn gw9b_a_changed_tag_list_shows_at_the_next_pull() {
    let (addr, _) = backend_on_loopback(listing(&["alpha"])).await;
    let (gw, _log) = new_gateway();
    let answer = |tags: &[&str]| {
        let mut answer = config(
            &[],
            vec![tagged(
                "llama.cpp-00000001",
                addr,
                "running",
                &[("alpha", "p1", tags)],
            )],
        );
        answer.keyless = true;
        FakeSource::answering(answer)
    };
    gw.pull(&answer(&["chat"]));
    gw.probe_round().await;
    assert_eq!(rows(&gw, &[]).await, [row("alpha", json!(["chat"]))]);
    // No probe in between: the pull alone brings the new list.
    gw.pull(&answer(&["coding"]));
    assert_eq!(rows(&gw, &[]).await, [row("alpha", json!(["coding"]))]);
}

#[tokio::test]
async fn gw9b_a_held_name_of_two_profiles_shows_those_of_the_instance_it_would_start() {
    let (gw, _log) = new_gateway();
    let stopped = refused_address().await;
    // The first by name is unmarked, so a held request starts the second.
    let unmarked = tagged(
        "llama.cpp-00000001",
        stopped,
        "stopped",
        &[("alpha", "p1", &["unmarked"])],
    );
    let mut marked = tagged(
        "llama.cpp-00000002",
        stopped,
        "stopped",
        &[("alpha", "p2", &["marked"])],
    );
    marked.startable = true;
    let mut answer = config(&[], vec![unmarked, marked]);
    answer.keyless = true;
    gw.pull(&FakeSource::answering(answer));
    assert_eq!(rows(&gw, &[]).await, [row("alpha", json!(["marked"]))]);
}
