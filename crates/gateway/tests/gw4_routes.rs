//! GW4a: the relay's routes, the headers each way, the body and the status of the
//! answer (ARCHITECTURE.md, "The relay"). Each test is one behaviour, bounded.

mod common;

use common::relay::*;

const CHAT: &str = r#"{"model":"alpha","messages":[]}"#;
const ROUTES: &[&str] = &[
    "/v1/chat/completions",
    "/v1/completions",
    "/v1/responses",
    "/v1/embeddings",
    "/v1/rerank",
];

#[tokio::test]
async fn gw4_each_relay_route_reaches_the_backend_that_serves_the_model() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    for route in ROUTES {
        let (status, _, _) = post(
            rig.addr,
            route,
            &[
                ("authorization", &rig.bearer()),
                ("content-type", "application/json"),
            ],
            CHAT,
        )
        .await;
        assert_eq!(status, 200, "{route}");
    }
    let paths: Vec<String> = up.seen().into_iter().map(|s| s.path).collect();
    assert_eq!(paths, ROUTES, "each route reached the backend in turn");
}

#[tokio::test]
async fn gw4_chat_and_embeddings_reach_two_instances_through_one_address() {
    let llm = Upstream::start(&["alpha"], json_answer("{}")).await;
    let emb = Upstream::start(&["beta"], json_answer("{}")).await;
    let rig = rig(
        &[
            ("llm", &llm, &[("alpha", "p1")][..]),
            ("emb", &emb, &[("beta", "p2")][..]),
        ],
        None,
    )
    .await;
    let auth = rig.bearer();
    let (s1, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        CHAT,
    )
    .await;
    let (s2, _, _) = post(
        rig.addr,
        "/v1/embeddings",
        &[("authorization", &auth)],
        r#"{"model":"beta","input":"x"}"#,
    )
    .await;
    assert_eq!((s1, s2), (200, 200));
    assert_eq!(llm.hits(), 1, "the chat went to the instance serving alpha");
    assert_eq!(
        emb.hits(),
        1,
        "the embeddings went to the instance serving beta"
    );
}

#[tokio::test]
async fn gw4_a_get_on_a_relay_route_is_405_that_names_post() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let live = send(
        rig.addr,
        "GET",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        Vec::new(),
    )
    .await
    .unwrap();
    assert_eq!(live.status, 405);
    assert_eq!(live.headers.get("allow").unwrap(), "POST");
    assert_eq!(up.hits(), 0);
}

#[tokio::test]
async fn gw4_a_post_on_models_is_405_that_names_get() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, head, _) = post(
        rig.addr,
        "/v1/models",
        &[("authorization", &rig.bearer())],
        "{}",
    )
    .await;
    assert_eq!(status, 405);
    assert_eq!(head.get("allow").unwrap(), "GET");
}

#[tokio::test]
async fn gw4_a_path_off_the_allow_list_is_404_route_not_found() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    for path in ["/v1/stream", "/slots"] {
        let (status, _, body) =
            post(rig.addr, path, &[("authorization", &rig.bearer())], CHAT).await;
        assert_eq!(status, 404, "{path}");
        assert!(body.contains("route_not_found"), "{path}: {body}");
    }
    assert_eq!(up.hits(), 0);
}

#[tokio::test]
async fn gw4_the_body_bytes_go_up_unchanged() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let body = "{ \"model\" : \"alpha\", \"z\": 1, \"a\": \"\\u00e9\\n\", \"tools\": [{\"b\":2,\"a\":1}] }";
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        body,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        up.seen()[0].body,
        body.as_bytes(),
        "the body arrived byte for byte"
    );
}

#[tokio::test]
async fn gw4_the_client_key_is_never_forwarded() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[
            ("authorization", &rig.bearer()),
            ("x-api-key", &rig.key.text),
        ],
        CHAT,
    )
    .await;
    assert_eq!(status, 200);
    let seen = &up.seen()[0];
    assert!(!seen.has("authorization"), "{seen:?}");
    assert!(!seen.has("x-api-key"), "{seen:?}");
}

#[tokio::test]
async fn gw4_client_headers_outside_the_list_are_not_forwarded() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[
            ("authorization", &rig.bearer()),
            ("cookie", "session=1"),
            ("origin", "https://example.invalid"),
            ("x-conversation-id", "conv-1"),
            ("user-agent", "client/1"),
        ],
        CHAT,
    )
    .await;
    assert_eq!(status, 200);
    let seen = &up.seen()[0];
    for name in ["cookie", "origin", "x-conversation-id", "user-agent"] {
        assert!(!seen.has(name), "{name} was forwarded: {seen:?}");
    }
}

#[tokio::test]
async fn gw4_the_listed_headers_go_up_with_the_backend_host_and_the_loop_guard() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[
            ("authorization", &rig.bearer()),
            ("content-type", "application/json"),
            ("accept", "text/event-stream"),
        ],
        CHAT,
    )
    .await;
    assert_eq!(status, 200);
    let seen = &up.seen()[0];
    assert_eq!(seen.header("content-type"), Some("application/json"));
    assert_eq!(seen.header("accept"), Some("text/event-stream"));
    assert_eq!(seen.header("host"), Some(up.addr.to_string().as_str()));
    assert_eq!(
        seen.header("content-length"),
        Some(CHAT.len().to_string().as_str())
    );
    assert_eq!(seen.header("x-private-ai-gateway"), Some("1"));
}

#[tokio::test]
async fn gw4_the_query_string_is_not_forwarded() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions?api_key=leak",
        &[("authorization", &rig.bearer())],
        CHAT,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(up.seen()[0].path, "/v1/chat/completions");
}

#[tokio::test]
async fn gw4_the_answers_status_content_type_and_retry_after_are_passed() {
    let up = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 429,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Retry-After".into(), "5".into()),
            ],
            body: br#"{"error":"busy"}"#.to_vec(),
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        CHAT.into(),
    )
    .await
    .unwrap();
    assert_eq!(live.status, 429);
    assert_eq!(
        live.headers.get("content-type").unwrap(),
        "application/json"
    );
    assert_eq!(live.headers.get("retry-after").unwrap(), "5");
    assert_eq!(live.all().await, br#"{"error":"busy"}"#);
}

#[tokio::test]
async fn gw4_a_backend_error_is_relayed_as_it_is() {
    let up = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 400,
            headers: vec![],
            body: b"bad tokens".to_vec(),
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        CHAT,
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(body, "bad tokens");
}

#[tokio::test]
async fn gw4_other_upstream_headers_are_not_relayed() {
    let up = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 200,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Set-Cookie".into(), "a=b".into()),
                ("X-Upstream".into(), "1".into()),
            ],
            body: b"{}".to_vec(),
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        CHAT.into(),
    )
    .await
    .unwrap();
    assert!(live.headers.get("set-cookie").is_none());
    assert!(live.headers.get("x-upstream").is_none());
}

#[tokio::test]
async fn gw4_the_answer_is_marked_no_store() {
    let up = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 200,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Cache-Control".into(), "max-age=60".into()),
            ],
            body: b"{}".to_vec(),
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        CHAT.into(),
    )
    .await
    .unwrap();
    assert_eq!(live.headers.get("cache-control").unwrap(), "no-store");
}
