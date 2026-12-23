#![cfg(unix)]
//! SH4: `GET /api/gateway/speeds` past `5m` and `GET
//! /api/gateway/speeds/configurations` (ARCHITECTURE.md, "The history of the
//! engines' speeds, and the live charts", (7) and (8)), through the router with
//! a fake observer on a unix socket. The queries' refusals are `sh11e_speeds.rs`'s.
//!
//! Assumed where the design is silent: the observer is asked
//! `{"Speeds": {"principal", "range", "config", "instance"?}}` or
//! `{"SpeedsList": {"principal"}}` and answers one frame of the route's shape
//! with `done: true`; a frame of another shape is 502 `client-other`.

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
const SPEEDS: &str = "/api/gateway/speeds?range=24h&config=4be1c09d";
const LIST: &str = "/api/gateway/speeds/configurations";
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
}

/// The router over `observer`, its gateway down.
fn app(observer: Gateway) -> App {
    let connect: Connect = Arc::new(|_: Option<&str>| Ok(Box::new(FakeManager) as Client));
    let now = Arc::new(Mutex::new(Instant::now()));
    let read = now.clone();
    let gateway = observer.path.with_file_name("admin.sock");
    App {
        router: pai_bff::router_with_gateway_and_observer(
            hermetic::wrap(connect),
            TIMEOUT,
            Arc::new(FakeAuth),
            Arc::new(move || *read.lock().unwrap()),
            [0; 16],
            gateway,
            observer.path.clone(),
        ),
        now,
        observer,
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

fn answered() -> Value {
    let point = json!({"t": 120, "rate": 812.4, "context": 41200, "secret": "no"});
    json!({"range": "24h", "step": 120, "start": 0, "secret": "no", "done": true,
    "configurations": [{"config": CONFIG, "name": "Swift", "engine": "strata",
        "instances": ["0f902a3d"], "untimed": 2, "secret": "no",
        "average": {"prefill": {"rate": 790.2, "context": 40100, "secret": "no"},
            "generation": null},
        "prefill": [point, null], "generation": [null, null],
        "marks": [{"t": 121, "instance": "0f902a3d", "kind": "version",
                "version": "0.1.92", "secret": "no"},
            {"t": 100, "instance": "0f902a3d", "kind": "settings", "version": null}]}]})
}

#[tokio::test]
async fn sh4_the_history_is_asked_as_the_user_and_rebuilt_field_by_field() {
    let app = app(Gateway::replying(Some(answered())));
    let cookie = app.sign_in().await;
    let (status, body) = app.get(SPEEDS, Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        app.observer.requests(),
        [json!({"Speeds": {"principal": "alice", "range": "24h", "config": CONFIG}})]
    );
    assert_eq!(
        body,
        json!({"range": "24h", "step": 120, "start": 0, "unread": [],
        "configurations": [{"config": CONFIG, "name": "Swift", "engine": "strata",
            "instances": ["0f902a3d"], "untimed": 2,
            "average": {"prefill": {"rate": 790.2, "context": 40100}, "generation": null},
            "prefill": [{"t": 120, "rate": 812.4, "context": 41200}, null],
            "generation": [null, null],
            "marks": [{"t": 121, "instance": "0f902a3d", "kind": "version", "version": "0.1.92",
                    "before": null, "after": null},
                {"t": 100, "instance": "0f902a3d", "kind": "settings", "version": null,
                    "before": null, "after": null}]}]})
    );
}

/// The marks of the answer to `SPEEDS` when the observer's one mark has these
/// sides.
async fn passed(before: Value, after: Value) -> (Value, Value) {
    let mut reply = answered();
    reply["configurations"][0]["marks"] = json!([{"t": 100, "instance": "0f902a3d",
        "kind": "settings", "version": null, "before": before, "after": after}]);
    let app = app(Gateway::replying(Some(reply)));
    let cookie = app.sign_in().await;
    let (status, body) = app.get(SPEEDS, Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mark = &body["configurations"][0]["marks"][0];
    (mark["before"].clone(), mark["after"].clone())
}

#[tokio::test]
async fn sh10_both_sides_of_a_mark_are_passed_field_by_field() {
    let before = json!({"answers": 412, "secret": "no",
        "prefill": {"rate": 790.2, "context": 40100, "secret": "no"},
        "generation": {"rate": 43.1, "context": 39000}});
    let after = json!({"answers": 7, "prefill": null, "generation": null});
    assert_eq!(
        passed(before, after.clone()).await,
        (
            json!({"answers": 412, "prefill": {"rate": 790.2, "context": 40100},
                "generation": {"rate": 43.1, "context": 39000}}),
            after
        )
    );
}

#[tokio::test]
async fn sh10_a_side_or_phase_that_is_no_object_is_null() {
    let odd = json!({"answers": 30, "prefill": "secret", "generation": [1]});
    let (before, after) = passed(odd, json!("secret")).await;
    assert_eq!(
        before,
        json!({"answers": 30, "prefill": null, "generation": null})
    );
    assert_eq!(after, Value::Null);
}

#[tokio::test]
async fn sh4_one_instance_and_every_longer_range_are_asked_for_by_name() {
    for range in ["1h", "4h", "24h", "7d", "30d", "1y"] {
        let app = app(Gateway::replying(Some(answered())));
        let cookie = app.sign_in().await;
        let uri = format!("/api/gateway/speeds?range={range}&config={CONFIG}&instance=0f902a3d");
        let (status, body) = app.get(&uri, Some(&cookie)).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        assert_eq!(
            app.observer.requests(),
            [
                json!({"Speeds": {"principal": "alice", "range": range, "config": CONFIG,
                "instance": "0f902a3d"}})
            ]
        );
    }
}

#[tokio::test]
async fn sh4_the_list_of_configurations_is_rebuilt_field_by_field() {
    let entry = json!({"config": CONFIG, "name": "Swift", "engine": "strata",
        "instances": ["0f902a3d"], "first": 10, "last": 20});
    let mut reply = json!({"configurations": [entry.clone()], "done": true, "secret": "no"});
    reply["configurations"][0]["secret"] = json!("no");
    let app = app(Gateway::replying(Some(reply)));
    let cookie = app.sign_in().await;
    let (status, body) = app.get(LIST, Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({"configurations": [entry], "unread": []}));
    assert_eq!(
        app.observer.requests(),
        [json!({"SpeedsList": {"principal": "alice"}})]
    );
}

#[tokio::test]
async fn sh4_an_observer_that_does_not_answer_is_503() {
    for uri in [SPEEDS, LIST] {
        for observer in [Gateway::absent(), Gateway::replying(None)] {
            let app = app(observer);
            let cookie = app.sign_in().await;
            app.assert_error(uri, Some(&cookie), 503, "metrics-unavailable")
                .await;
        }
    }
}

#[tokio::test]
async fn sh4_a_frame_of_another_shape_is_502() {
    for uri in [SPEEDS, LIST] {
        for reply in [
            json!({"error": "other"}),
            json!({"done": true}),
            json!({"configurations": 3, "done": true}),
        ] {
            let app = app(Gateway::replying(Some(reply)));
            let cookie = app.sign_in().await;
            app.assert_error(uri, Some(&cookie), 502, "client-other")
                .await;
        }
    }
}

#[tokio::test]
async fn sh4_a_user_out_of_pai_is_403_and_signed_out() {
    for uri in [SPEEDS, LIST] {
        let app = app(Gateway::replying(Some(json!({"error": "not-authorized"}))));
        let cookie = app.sign_in().await;
        app.assert_error(uri, Some(&cookie), 403, "session-not-administrator")
            .await;
        app.assert_error(uri, Some(&cookie), 401, "session-required")
            .await;
    }
}

#[tokio::test]
async fn sh4_no_session_is_401_and_the_observer_is_not_asked() {
    let app = app(Gateway::replying(Some(answered())));
    for cookie in [None, Some("pai_session=forged")] {
        for uri in [SPEEDS, LIST] {
            app.assert_error(uri, cookie, 401, "session-required").await;
        }
    }
    assert_eq!(app.observer.requests(), Vec::<Value>::new());
}

#[tokio::test]
async fn sh4_a_poll_leaves_the_idle_deadline_and_a_read_moves_it() {
    let poll = format!("{SPEEDS}&poll=1");
    for (uri, reply, then) in [
        (poll.as_str(), answered(), 401),
        (SPEEDS, answered(), 200),
        (LIST, json!({"configurations": [], "done": true}), 200),
    ] {
        let app = app(Gateway::replying(Some(reply)));
        let cookie = app.sign_in().await;
        app.advance(29);
        let (status, body) = app.get(uri, Some(&cookie)).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        app.advance(2);
        let (status, _) = app.get(uri, Some(&cookie)).await;
        assert_eq!(status.as_u16(), then, "{uri}");
    }
}
