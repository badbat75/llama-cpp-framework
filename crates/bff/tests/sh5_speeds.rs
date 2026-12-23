#![cfg(unix)]
//! SH5: `GET /api/gateway/speeds?range=5m` (ARCHITECTURE.md, "The history of the
//! engines' speeds, and the live charts", (7) and (8)), through the router with
//! a fake manager, a fake authenticator, the FAKE session clock and a fake
//! gateway on a unix socket. The other ranges are SH4's: only their queries
//! judged with nobody asked are pinned here.
//!
//! Assumed where the design is silent: the gateway answers {"read": "speeds"}
//! with {"start": s, "series": [{"backend", "config", "name", "prefill": [60],
//! "generation": [60]}], "done": true}, a place `null` or {"tokens", "seconds"};
//! a missing `range` is a bad one; `not-ready` is `gateway-unreachable`; a frame
//! of another shape is 502 `client-other`.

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
const LLAMA: &str = "llama.cpp-0000000a";
const STRATA: &str = "strata-0f902a3d";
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

/// The gateway's admin socket: one reply to each request, or silence.
struct Gateway {
    _dir: tempfile::TempDir,
    path: PathBuf,
    requests: Arc<Mutex<Vec<Value>>>,
}

impl Gateway {
    fn absent() -> Gateway {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("admin.sock");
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
    gateway: Gateway,
}

fn app(gateway: Gateway) -> App {
    let connect: Connect = Arc::new(|_: Option<&str>| Ok(Box::new(FakeManager) as Client));
    let now = Arc::new(Mutex::new(Instant::now()));
    let read = now.clone();
    let observer = gateway.path.with_file_name("observer.sock");
    App {
        router: pai_bff::router_with_gateway_and_observer(
            hermetic::wrap(connect),
            TIMEOUT,
            Arc::new(FakeAuth),
            Arc::new(move || *read.lock().unwrap()),
            [0; 16],
            gateway.path.clone(),
            observer,
        ),
        now,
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

/// 60 places, those of `at` filled with tokens and seconds.
fn places(at: &[(usize, f64, f64)]) -> Vec<Value> {
    let mut out = vec![Value::Null; 60];
    for (i, tokens, seconds) in at {
        out[*i] = json!({"tokens": tokens, "seconds": seconds});
    }
    out
}

fn series(backend: &str, config: &str, prefill: Vec<Value>, generation: Vec<Value>) -> Value {
    json!({"backend": backend, "config": config, "name": "Swift",
        "prefill": prefill, "generation": generation})
}

fn frame(series: Vec<Value>) -> Value {
    json!({"start": START, "series": series, "done": true})
}

async fn answer_to(reply: Value, uri: &str) -> Value {
    let app = app(Gateway::replying(Some(reply)));
    let cookie = app.sign_in().await;
    let (status, body) = app.get(uri, Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// The places of `chart` that are not `null`, by their index.
fn held(answer: &Value, chart: &str) -> Vec<(usize, Value)> {
    let places = answer["configurations"][0][chart].as_array().expect(chart);
    assert_eq!(places.len(), 60, "{chart}");
    places
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.is_null())
        .map(|(i, p)| (i, p.clone()))
        .collect()
}

fn point(at: u64, rate: f64) -> (usize, Value) {
    (
        at as usize,
        json!({"t": START + 5 * at, "rate": rate, "context": null}),
    )
}

#[tokio::test]
async fn sh5_the_answer_has_the_shape_of_the_route() {
    let mut one = series(
        LLAMA,
        CONFIG,
        places(&[(59, 800.0, 1.0)]),
        places(&[(0, 80.0, 2.0), (59, 20.0, 0.5)]),
    );
    one["secret"] = json!("no");
    one["prefill"][59]["secret"] = json!("no");
    let mut reply = frame(vec![one]);
    reply["secret"] = json!("no");
    let app = app(Gateway::replying(Some(reply)));
    let cookie = app.sign_in().await;
    let (status, body) = app.get(SPEEDS, Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(app.gateway.requests(), [json!({"read": "speeds"})]);
    assert!(!body.to_string().contains("secret"), "{body}");
    assert_eq!(held(&body, "prefill"), [point(59, 800.0)]);
    assert_eq!(held(&body, "generation"), [point(0, 40.0), point(59, 40.0)]);
    let mut rest = body.clone();
    let configuration = rest["configurations"][0]
        .as_object_mut()
        .expect("a configuration");
    configuration.remove("prefill");
    configuration.remove("generation");
    assert_eq!(
        rest,
        json!({"range": "5m", "step": 5, "start": START, "configurations": [{
            "config": CONFIG, "name": "Swift", "engine": "llama.cpp",
            "instances": ["0000000a"], "untimed": 0, "average": null, "marks": []}]})
    );
}

#[tokio::test]
async fn sh5_values_that_are_nonsense_do_not_reach_the_page() {
    let mut odd = places(&[
        (1, 10.0, 0.0),
        (2, -5.0, 1.0),
        (3, 10.0, -1.0),
        (5, 40.0, 1.0),
    ]);
    odd[4] = json!({"tokens": "many", "seconds": 1.0});
    let good = series(LLAMA, CONFIG, places(&[]), odd);
    let one = places(&[(0, 1.0, 1.0)]);
    let bad_name = series("nothing", "0badc0de", places(&[]), one.clone());
    let bad_config = series(LLAMA, "not-an-id", places(&[]), one.clone());
    let silent = series(LLAMA, "00000001", places(&[]), places(&[]));
    let body = answer_to(frame(vec![bad_name, bad_config, silent, good]), SPEEDS).await;
    let configurations = body["configurations"].as_array().expect("configurations");
    let ids: Vec<&Value> = configurations.iter().map(|c| &c["config"]).collect();
    assert_eq!(ids, [CONFIG], "{body}");
    assert_eq!(held(&body, "generation"), [point(5, 40.0)]);
}

/// 100 tokens in 1 s on one instance and 100 in 4 s on the other are 40 t/s.
#[tokio::test]
async fn sh5_one_configuration_on_two_instances_is_one_series() {
    let reply = || {
        frame(vec![
            series(LLAMA, CONFIG, places(&[]), places(&[(7, 100.0, 1.0)])),
            series(
                "llama.cpp-0000000b",
                CONFIG,
                places(&[]),
                places(&[(7, 100.0, 4.0)]),
            ),
        ])
    };
    let body = answer_to(reply(), SPEEDS).await;
    assert_eq!(body["configurations"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        body["configurations"][0]["instances"],
        json!(["0000000a", "0000000b"])
    );
    assert_eq!(held(&body, "generation"), [point(7, 40.0)]);
    let one = answer_to(reply(), &format!("{SPEEDS}&instance=0000000b")).await;
    assert_eq!(held(&one, "generation"), [point(7, 25.0)]);
    assert_eq!(
        one["configurations"][0]["instances"],
        json!(["0000000a", "0000000b"]),
        "all of the configuration's"
    );
}

#[tokio::test]
async fn sh5_config_gives_that_one_and_an_id_nobody_knows_an_empty_list() {
    let reply = || {
        let one = places(&[(0, 1.0, 1.0)]);
        frame(vec![
            series(LLAMA, CONFIG, places(&[]), one.clone()),
            series(STRATA, "00000001", places(&[]), one),
        ])
    };
    let body = answer_to(reply(), &format!("{SPEEDS}&config=00000001")).await;
    assert_eq!(body["configurations"].as_array().map(Vec::len), Some(1));
    assert_eq!(body["configurations"][0]["config"], "00000001");
    assert_eq!(body["configurations"][0]["engine"], "strata");
    let none = answer_to(reply(), &format!("{SPEEDS}&config=deadbeef")).await;
    assert_eq!(none["configurations"], json!([]));
}

#[tokio::test]
async fn sh5_a_bad_query_is_refused_with_nobody_asked() {
    let app = app(Gateway::replying(Some(frame(vec![]))));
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
    assert_eq!(app.gateway.requests(), Vec::<Value>::new());
}

#[tokio::test]
async fn sh5_no_session_is_401_and_the_gateway_is_not_asked() {
    let app = app(Gateway::replying(Some(frame(vec![]))));
    for cookie in [None, Some("pai_session=forged")] {
        for uri in [SPEEDS, "/api/gateway/speeds?range=5m&poll=1"] {
            app.assert_error(uri, cookie, 401, "session-required").await;
        }
    }
    assert_eq!(app.gateway.requests(), Vec::<Value>::new());
}

#[tokio::test]
async fn sh5_a_poll_leaves_the_idle_deadline_and_a_read_moves_it() {
    for (uri, then) in [("/api/gateway/speeds?range=5m&poll=1", 401), (SPEEDS, 200)] {
        let app = app(Gateway::replying(Some(frame(vec![]))));
        let cookie = app.sign_in().await;
        app.advance(29);
        let (status, body) = app.get(uri, Some(&cookie)).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        app.advance(2);
        let (status, _) = app.get(uri, Some(&cookie)).await;
        assert_eq!(status.as_u16(), then, "{uri}");
    }
}

#[tokio::test]
async fn sh5_the_gateway_down_is_503() {
    let not_ready = json!({"error": "not-ready", "done": true});
    for gateway in [
        Gateway::absent(),
        Gateway::replying(None),
        Gateway::replying(Some(not_ready)),
    ] {
        let app = app(gateway);
        let cookie = app.sign_in().await;
        app.assert_error(SPEEDS, Some(&cookie), 503, "gateway-unreachable")
            .await;
    }
}

#[tokio::test]
async fn sh5_an_older_gateway_is_422_and_another_shape_502() {
    let older = json!({"error": "unknown-read", "done": true});
    for (reply, status, key) in [
        (older, 422, "gateway-traffic-unsupported"),
        (json!({"error": "other", "done": true}), 502, "client-other"),
        (json!({"done": true}), 502, "client-other"),
        (
            json!({"start": "now", "series": [], "done": true}),
            502,
            "client-other",
        ),
        (
            json!({"start": START, "series": 3, "done": true}),
            502,
            "client-other",
        ),
    ] {
        let app = app(Gateway::replying(Some(reply)));
        let cookie = app.sign_in().await;
        app.assert_error(SPEEDS, Some(&cookie), status, key).await;
    }
}

/// `instances` names every instance of the configuration, a silent one too, and
/// a configuration with no point at all is not in the answer.
#[tokio::test]
async fn sh5_a_silent_instance_is_named_and_a_silent_configuration_left_out() {
    let none = || places(&[]);
    let reply = frame(vec![
        series(LLAMA, CONFIG, none(), places(&[(7, 100.0, 1.0)])),
        series("llama.cpp-0000000b", CONFIG, none(), none()),
        series(STRATA, "00000001", none(), none()),
    ]);
    let body = answer_to(reply, SPEEDS).await;
    let configurations = body["configurations"].as_array().expect("configurations");
    assert_eq!(configurations.len(), 1, "{body}");
    assert_eq!(configurations[0]["config"], CONFIG);
    assert_eq!(
        configurations[0]["instances"],
        json!(["0000000a", "0000000b"])
    );
    assert_eq!(held(&body, "generation"), [point(7, 100.0)]);
}
