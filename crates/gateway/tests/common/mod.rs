//! Shared fixtures of the GW3a tests: drawn keys, a fake source, a log sink
//! that keeps its lines, stub backends on loopback and an in-process request.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use http_body_util::BodyExt;
use pai_core::api_keys;
use pai_core::client::{ClientError, GatewayBackend, GatewayConfig, GatewayKey, GatewayModel};
use pai_gateway::{Gateway, Limits, LogSink, Source};
use serde_json::{json, Value};
use tower::ServiceExt;

/// A key drawn for a test: its text (the one the client holds), its id and the
/// hash the source keeps.
pub struct Drawn {
    pub text: String,
    pub id: String,
    pub sha256: String,
}

/// A key of record `id`, its secret all `secret`.
pub fn drawn(id: &str, secret: u8) -> Drawn {
    let text = api_keys::generate(id, &[secret; 32]).as_str().to_string();
    Drawn {
        sha256: api_keys::hash(&text),
        text,
        id: id.to_string(),
    }
}

/// The `Authorization` value of a key.
pub fn bearer(key: &Drawn) -> String {
    format!("Bearer {}", key.text)
}

/// The answer of a manager holding `keys` and `backends`.
pub fn config(keys: &[&Drawn], backends: Vec<GatewayBackend>) -> GatewayConfig {
    GatewayConfig {
        revision: "rev-1".into(),
        keys: keys
            .iter()
            .map(|k| GatewayKey {
                id: k.id.clone(),
                sha256: k.sha256.clone(),
            })
            .collect(),
        options: json!({}),
        backends,
        keyless: false,
    }
}

/// One instance of an answer: `name`, its address, its state word and its
/// models as `(name, profile)`.
pub fn backend(
    name: &str,
    address: SocketAddr,
    state: &str,
    models: &[(&str, &str)],
) -> GatewayBackend {
    GatewayBackend {
        engine_version: None,
        name: name.into(),
        address: address.to_string(),
        state: state.into(),
        group: None,
        startable: false,
        models: models
            .iter()
            .map(|(name, profile)| GatewayModel {
                settings: None,
                config: None,
                name: (*name).into(),
                profile: (*profile).into(),
                tags: Vec::new(),
                usage: None,
            })
            .collect(),
    }
}

/// A source that answers what it was last set to.
pub struct FakeSource(Mutex<Result<GatewayConfig, ClientError>>);

impl FakeSource {
    pub fn answering(answer: GatewayConfig) -> FakeSource {
        FakeSource(Mutex::new(Ok(answer)))
    }

    pub fn set(&self, answer: Result<GatewayConfig, ClientError>) {
        *self.0.lock().unwrap() = answer;
    }

    /// The source is gone: the manager does not answer.
    pub fn gone() -> Result<GatewayConfig, ClientError> {
        Err(ClientError::Other("the manager does not answer".into()))
    }
}

impl Source for FakeSource {
    fn gateway_config(&self) -> Result<GatewayConfig, ClientError> {
        self.0.lock().unwrap().clone()
    }
}

/// A log sink that keeps every line.
#[derive(Default)]
pub struct Memory(Mutex<Vec<String>>);

impl Memory {
    pub fn lines(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

impl LogSink for Memory {
    fn line(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_string());
    }
}

/// A gateway with no answer yet, and the log it writes.
pub fn new_gateway() -> (Gateway, Arc<Memory>) {
    let log = Arc::new(Memory::default());
    (Gateway::new(log.clone()), log)
}

/// A gateway with no answer yet, `limits`, and the log it writes.
pub fn new_gateway_with(limits: Limits) -> (Gateway, Arc<Memory>) {
    let log = Arc::new(Memory::default());
    (Gateway::new(log.clone()).with_limits(limits), log)
}

pub mod relay;

/// One request through the router, with no socket: the status and the body text.
pub async fn call(router: &Router, path: &str, headers: &[(&str, &str)]) -> (StatusCode, String) {
    let (status, _, body) = call_full(router, "GET", path, headers).await;
    (status, body)
}

/// One request of `method` through the router: the status, the response headers
/// and the body text. Repeated names in `headers` are sent as repeated headers.
pub async fn call_full(
    router: &Router,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, HeaderMap, String) {
    let mut builder = Request::builder().method(method).uri(path);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let response = router
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let head = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, head, String::from_utf8_lossy(&bytes).into_owned())
}

/// What a stub backend answers to `GET /v1/models`.
#[derive(Clone)]
pub enum Reply {
    /// The body as given, status 200.
    Json(Value),
    /// An empty answer with this status.
    Status(StatusCode),
    /// A valid answer that lists `m` and weighs more than 1 MiB.
    Oversize,
    /// An answer that never comes.
    Silent,
    /// The listing of `alpha`, sent once the stub's `gate` is notified.
    Gated,
    /// A 302 whose `Location` is the listing path of the given address.
    Redirect(SocketAddr),
    /// A 200 whose body is this text, not JSON.
    Text(&'static str),
}

/// A stub backend's reply and the number of requests it has had.
#[derive(Clone)]
pub struct Stub {
    pub reply: Arc<Mutex<Reply>>,
    pub hits: Arc<AtomicUsize>,
    pub gate: Arc<tokio::sync::Notify>,
}

impl Stub {
    pub fn set(&self, reply: Reply) {
        *self.reply.lock().unwrap() = reply;
    }

    pub fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

/// The body of a backend that lists `names` under the router's `preset` source.
pub fn listing(names: &[&str]) -> Reply {
    Reply::Json(listing_body(names))
}

/// The body of [`listing`].
pub fn listing_body(names: &[&str]) -> Value {
    let rows: Vec<Value> = names
        .iter()
        .map(|name| json!({"id": name, "status": {"value": "loaded"}, "source": "preset"}))
        .collect();
    json!({"object": "list", "data": rows})
}

/// A stub backend on a loopback ephemeral port, answering `GET /v1/models` as
/// `reply` says.
pub async fn backend_on_loopback(reply: Reply) -> (SocketAddr, Stub) {
    let stub = Stub {
        reply: Arc::new(Mutex::new(reply)),
        hits: Arc::new(AtomicUsize::new(0)),
        gate: Arc::new(tokio::sync::Notify::new()),
    };
    let shared = stub.clone();
    let app = Router::new().route(
        "/v1/models",
        get(move || {
            let shared = shared.clone();
            async move {
                shared.hits.fetch_add(1, Ordering::SeqCst);
                let reply = shared.reply.lock().unwrap().clone();
                match reply {
                    Reply::Json(body) => Json(body).into_response(),
                    Reply::Status(status) => status.into_response(),
                    Reply::Oversize => Json(json!({
                        "object": "list",
                        "data": [{"id": "m", "status": {"value": "loaded"}, "source": "preset"}],
                        "pad": "x".repeat(1024 * 1024),
                    }))
                    .into_response(),
                    Reply::Silent => std::future::pending::<axum::response::Response>().await,
                    Reply::Redirect(to) => (
                        StatusCode::FOUND,
                        [("location", format!("http://{to}/v1/models"))],
                    )
                        .into_response(),
                    Reply::Text(text) => text.into_response(),
                    Reply::Gated => {
                        shared.gate.notified().await;
                        Json(listing_body(&["alpha"])).into_response()
                    }
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (addr, stub)
}

/// An address with nothing listening on it: a connection to it is refused.
pub async fn refused_address() -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap()
}
