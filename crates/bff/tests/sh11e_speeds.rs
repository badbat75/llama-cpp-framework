#![cfg(unix)]
//! SH11e: `GET /api/gateway/speeds?range=5m` is the observer's answer
//! (ARCHITECTURE.md (11)(e) and (h); brief 138 section 5), through the router
//! with a fake manager, a fake authenticator, the FAKE session clock and a
//! fake observer on a unix socket. A fake gateway stands beside it and is never
//! to be asked. It replaces SH5's tests of the gateway's live points.
//!
//! Assumed where the design is silent: a `use` outside the three words reads as
//! not said; an entry's `average` stays `null` and `marks` empty.

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
mod hermetic;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::pipe::{read_frame, write_frame};
use pai_core::client::{ClientError, InstanceInfo, InstanceState, ManagerClient, ManagerFile};
use serde_json::{json, Value};
use std::io::Read;
use std::net::SocketAddr;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(500);
const DEADLINE: Duration = Duration::from_secs(10);
const SPEEDS: &str = "/api/gateway/speeds?range=5m";
const START: u64 = 1_800_000_000;
const CONFIG: &str = "4be1c09d";

struct FakeManager;

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec![])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Active)
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        Ok(vec![])
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Ok(None)
    }
    fn write_file(&self, _n: &str, _c: &str, _k: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _e: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn authenticate(&self, _u: &str, _p: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
}

struct FakeAuth;

impl Authenticator for FakeAuth {
    fn authenticate(&self, user: &str, _password: &str) -> Result<Identity, AuthError> {
        Ok(Identity {
            user: user.to_string(),
        })
    }
}

/// A service's socket: one reply to each request, or silence.
struct Gateway {
    _dir: tempfile::TempDir,
    path: PathBuf,
    requests: Arc<Mutex<Vec<Value>>>,
}

impl Gateway {
    fn absent() -> Gateway {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("observer.sock");
        Gateway {
            _dir: dir,
            path,
            requests: Arc::default(),
        }
    }

    /// `None`: reads the request and never answers.
    fn replying(reply: Option<Value>) -> Gateway {
        let gateway = Gateway::absent();
        let listener = UnixListener::bind(&gateway.path).expect("bind");
        let requests = gateway.requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let (requests, reply) = (requests.clone(), reply.clone());
                std::thread::spawn(move || {
                    let Ok(Some(body)) = read_frame(&mut stream) else {
                        return;
                    };
                    requests
                        .lock()
                        .unwrap()
                        .push(serde_json::from_slice(&body).expect("a JSON request"));
                    match reply {
                        Some(v) => {
                            let _ = write_frame(&mut stream, v.to_string().as_bytes());
                        }
                        None => while matches!(stream.read(&mut [0u8; 64]), Ok(n) if n > 0) {},
                    }
                });
            }
        });
        gateway
    }

    fn requests(&self) -> Vec<Value> {
        self.requests.lock().unwrap().clone()
    }
}

struct App {
    router: Router,
    now: Arc<Mutex<Instant>>,
    observer: Gateway,
    gateway: Gateway,
}

/// The router over `observer`, its gateway a socket that records what it gets.
fn app(observer: Gateway) -> App {
    let connect: Connect = Arc::new(|_: Option<&str>| Ok(Box::new(FakeManager) as Client));
    let now = Arc::new(Mutex::new(Instant::now()));
    let read = now.clone();
    let gateway = Gateway::replying(Some(json!({"start": START, "series": [], "done": true})));
    App {
        router: pai_bff::router_with_gateway_and_observer(
            hermetic::wrap(connect),
            TIMEOUT,
            Arc::new(FakeAuth),
            Arc::new(move || *read.lock().unwrap()),
            [0; 16],
            gateway.path.clone(),
            observer.path.clone(),
        ),
        now,
        observer,
        gateway,
    }
}

impl App {
    fn advance(&self, minutes: u64) {
        *self.now.lock().unwrap() += Duration::from_secs(60 * minutes);
    }

    async fn send(
        &self,
        method: Method,
        uri: &str,
        cookie: Option<&str>,
        body: Body,
    ) -> (StatusCode, Option<String>, Vec<u8>) {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let mut request = builder.body(body).expect("request");
        request.extensions_mut().insert(ConnectInfo(
            "127.0.0.1:51222".parse::<SocketAddr>().expect("address"),
        ));
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .unwrap_or_else(|_| panic!("no answer to {uri}"))
            .expect("infallible");
        let status = response.status();
        let cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_string());
        let body = response.into_body().collect().await.expect("body");
        (status, cookie, body.to_bytes().to_vec())
    }

    async fn sign_in(&self) -> String {
        let body = json!({"username": "alice", "password": "x"}).to_string();
        let (status, cookie, _) = self
            .send(Method::POST, "/api/session", None, Body::from(body))
            .await;
        assert_eq!(status, StatusCode::OK);
        cookie.expect("a cookie")
    }

    async fn get(&self, uri: &str, cookie: Option<&str>) -> (StatusCode, Value) {
        let (status, _, body) = self.send(Method::GET, uri, cookie, Body::empty()).await;
        let body = serde_json::from_slice(&body)
            .unwrap_or_else(|e| panic!("{uri} {status}: not JSON ({e}): {body:?}"));
        (status, body)
    }

    async fn assert_error(&self, uri: &str, cookie: Option<&str>, status: u16, key: &str) {
        let (got, body) = self.get(uri, cookie).await;
        assert_eq!((got.as_u16(), &body["key"]), (status, &json!(key)), "{uri}");
    }
}

fn point(t: u64, rate: f64) -> Value {
    json!({"t": t, "rate": rate, "context": null, "secret": "no"})
}

fn configuration(extra: Value) -> Value {
    let mut entry = json!({"config": CONFIG, "name": "Swift", "engine": "strata",
        "instances": ["0f902a3d", "0f902a3e"], "untimed": 0, "average": null,
        "marks": [], "prefill": [point(START, 812.4), null],
        "generation": [null, point(START + 5, 44.0)], "secret": "no"});
    for (k, v) in extra.as_object().unwrap() {
        entry[k] = v.clone();
    }
    entry
}

fn frame(configurations: Vec<Value>, extra: Value) -> Value {
    let mut frame = json!({"range": "5m", "step": 5, "start": START,
        "configurations": configurations, "secret": "no", "done": true});
    for (k, v) in extra.as_object().unwrap() {
        frame[k] = v.clone();
    }
    frame
}

async fn answer_to(reply: Value) -> Value {
    let app = app(Gateway::replying(Some(reply)));
    let cookie = app.sign_in().await;
    let (status, body) = app.get(SPEEDS, Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

#[tokio::test]
async fn sh11e_5m_is_asked_of_the_observer_and_never_of_the_gateway() {
    let app = app(Gateway::replying(Some(frame(vec![], json!({})))));
    let cookie = app.sign_in().await;
    for query in ["", "&config=4be1c09d&instance=0f902a3d&poll=1"] {
        let (status, body) = app.get(&format!("{SPEEDS}{query}"), Some(&cookie)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let asked: Vec<Value> = app
        .observer
        .requests()
        .into_iter()
        .map(|mut request| {
            // A missing argument and a `null` one say the same.
            if let Some(args) = request["Speeds"].as_object_mut() {
                args.retain(|_, v| !v.is_null());
            }
            request
        })
        .collect();
    assert_eq!(
        asked,
        [
            json!({"Speeds": {"principal": "alice", "range": "5m"}}),
            json!({"Speeds": {"principal": "alice", "range": "5m",
                "config": CONFIG, "instance": "0f902a3d"}}),
        ]
    );
    assert_eq!(app.gateway.requests(), Vec::<Value>::new());
}

#[tokio::test]
async fn sh11e_the_new_fields_are_passed_and_nothing_else_crosses() {
    let entry = configuration(json!({"current": ["0f902a3d"], "use": "embedding"}));
    let body = answer_to(frame(vec![entry], json!({"unread": ["0f902a3e"]}))).await;
    assert!(!body.to_string().contains("secret"), "{body}");
    let point = |t: u64, rate: f64| json!({"t": t, "rate": rate, "context": null});
    assert_eq!(
        body,
        json!({"range": "5m", "step": 5, "start": START, "unread": ["0f902a3e"],
            "configurations": [{"config": CONFIG, "name": "Swift", "engine": "strata",
                "instances": ["0f902a3d", "0f902a3e"], "current": ["0f902a3d"],
                "use": "embedding", "untimed": 0, "average": null, "marks": [],
                "prefill": [point(START, 812.4), null],
                "generation": [null, point(START + 5, 44.0)]}]})
    );
}

#[tokio::test]
async fn sh11e_fields_missing_or_of_another_shape_read_as_none() {
    for (on_entry, on_frame) in [
        (json!({}), json!({})),
        (
            json!({"current": "0f902a3d", "use": 3}),
            json!({"unread": {"0f902a3d": true}}),
        ),
        (
            json!({"current": null, "use": "vision"}),
            json!({"unread": null}),
        ),
    ] {
        let reply = frame(vec![configuration(on_entry)], on_frame);
        let body = answer_to(reply.clone()).await;
        let entry = &body["configurations"][0];
        assert_eq!(entry.get("current"), Some(&json!([])), "{reply}: {body}");
        assert_eq!(entry.get("use"), Some(&Value::Null), "{reply}: {body}");
        assert_eq!(body.get("unread"), Some(&json!([])), "{reply}: {body}");
        assert_eq!(entry.get("average"), Some(&Value::Null), "{body}");
    }
}

#[tokio::test]
async fn sh11e_a_frame_of_another_shape_is_502() {
    for reply in [
        json!({"error": "other"}),
        json!({"error": "journal-unavailable"}),
        json!({"done": true}),
        json!({"step": 5, "start": "now", "configurations": [], "done": true}),
        json!({"step": 5, "start": START, "configurations": 3, "done": true}),
    ] {
        let app = app(Gateway::replying(Some(reply)));
        let cookie = app.sign_in().await;
        app.assert_error(SPEEDS, Some(&cookie), 502, "client-other")
            .await;
    }
}

#[tokio::test]
async fn sh11e_an_observer_that_does_not_answer_is_503_metrics_unavailable() {
    for observer in [Gateway::absent(), Gateway::replying(None)] {
        let app = app(observer);
        let cookie = app.sign_in().await;
        app.assert_error(SPEEDS, Some(&cookie), 503, "metrics-unavailable")
            .await;
        assert_eq!(app.gateway.requests(), Vec::<Value>::new());
    }
}

#[tokio::test]
async fn sh11e_a_user_out_of_pai_is_403_and_signed_out() {
    let app = app(Gateway::replying(Some(json!({"error": "not-authorized"}))));
    let cookie = app.sign_in().await;
    app.assert_error(SPEEDS, Some(&cookie), 403, "session-not-administrator")
        .await;
    app.assert_error(SPEEDS, Some(&cookie), 401, "session-required")
        .await;
}

#[tokio::test]
async fn sh11e_a_bad_query_or_no_session_asks_nobody() {
    let app = app(Gateway::replying(Some(frame(vec![], json!({})))));
    for cookie in [None, Some("pai_session=forged")] {
        for uri in [SPEEDS, "/api/gateway/speeds?range=5m&poll=1"] {
            app.assert_error(uri, cookie, 401, "session-required").await;
        }
    }
    let cookie = app.sign_in().await;
    for query in [
        "",
        "?range=",
        "?range=6m",
        "?range=5M",
        "?range=5m&range=5m",
    ] {
        let uri = format!("/api/gateway/speeds{query}");
        app.assert_error(&uri, Some(&cookie), 400, "metrics-bad-range")
            .await;
    }
    for query in [
        "?range=5m&config=swift",
        "?range=5m&config=4BE1C09D",
        "?range=5m&config=4be1c09",
        "?range=5m&instance=../x",
        "?range=5m&instance=",
        "?range=1h",
    ] {
        let uri = format!("/api/gateway/speeds{query}");
        app.assert_error(&uri, Some(&cookie), 400, "metrics-bad-series")
            .await;
    }
    assert_eq!(app.observer.requests(), Vec::<Value>::new());
    assert_eq!(app.gateway.requests(), Vec::<Value>::new());
}

#[tokio::test]
async fn sh11e_a_poll_leaves_the_idle_deadline_and_a_read_moves_it() {
    for (uri, then) in [("/api/gateway/speeds?range=5m&poll=1", 401), (SPEEDS, 200)] {
        let app = app(Gateway::replying(Some(frame(vec![], json!({})))));
        let cookie = app.sign_in().await;
        app.advance(29);
        let (status, body) = app.get(uri, Some(&cookie)).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        app.advance(2);
        let (status, _) = app.get(uri, Some(&cookie)).await;
        assert_eq!(status.as_u16(), then, "{uri}");
    }
}

/// Windows has no observer: `5m` answers as the other ranges do there. Text
/// alone on Linux; nothing here runs the Windows code.
#[test]
fn sh11e_the_route_knows_no_gateway_refusal_any_more() {
    let source = include_str!("../src/gateway_speeds.rs");
    for gone in [
        "gateway-not-installed",
        "gateway-unreachable",
        "gateway-traffic-unsupported",
    ] {
        assert!(!source.contains(gone), "{gone}");
    }
}
