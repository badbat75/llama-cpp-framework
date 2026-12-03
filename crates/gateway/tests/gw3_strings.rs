//! GW3a: the gateway's texts are in `crates/core/strings/cli.toml`, the one
//! strings file every program reads (AGENTS.md, "No user-visible text in the
//! code"; `pai-core`'s `strings_lint` checks the keys of every crate).

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::Value;

fn cli_texts() -> std::collections::HashMap<String, String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/strings/cli.toml");
    pai_core::strings::parse(&std::fs::read_to_string(path).expect("read cli.toml"))
}

fn message(body: &str) -> String {
    let json: Value = serde_json::from_str(body).expect("a JSON body");
    json["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

#[tokio::test]
async fn gw3_the_error_messages_are_texts_of_cli_toml() {
    let texts = cli_texts();
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    let router = gw.router();
    let (status, body) = call(&router, "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(
        texts.values().any(|text| *text == message(&body)),
        "the 503 message is not in cli.toml: {body}"
    );

    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let (status, body) = call(&router, "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert!(
        texts.values().any(|text| *text == message(&body)),
        "the 401 message is not in cli.toml: {body}"
    );
}

#[tokio::test]
async fn gw3_the_404_405_and_508_messages_are_texts_of_cli_toml() {
    let texts = cli_texts();
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let router = gw.router();
    let auth = bearer(&key);
    let cases = [
        (
            "GET",
            "/slots",
            vec![("authorization", auth.as_str())],
            StatusCode::NOT_FOUND,
        ),
        (
            "POST",
            "/v1/models",
            vec![("authorization", auth.as_str())],
            StatusCode::METHOD_NOT_ALLOWED,
        ),
        (
            "GET",
            "/v1/models",
            vec![
                ("authorization", auth.as_str()),
                ("x-private-ai-gateway", "1"),
            ],
            StatusCode::LOOP_DETECTED,
        ),
    ];
    for (method, path, headers, expected) in cases {
        let (status, _, body) = call_full(&router, method, path, &headers).await;
        assert_eq!(status, expected, "{body}");
        assert!(
            texts.values().any(|text| *text == message(&body)),
            "{status}: the message is not in cli.toml: {body}"
        );
    }
}
