#![cfg(unix)]
//! M5: the node's metrics routes over the observer (`ARCHITECTURE.md`
//! "Always running, and the node's metrics", "The bff"), through
//! `pai_bff::router_with_observer` with a fake manager, a fake authenticator
//! and a FAKE OBSERVER (a `UnixListener` playing canned frames).
//!
//! The contract pinned here:
//! - `GET /api/node/metrics`: session `peeked` (a poll leaves the idle
//!   deadline where it was). Asks `{"Live": {"principal": <user>}}`. Answers
//!   `{readAt, gpus, ram, ramReason, cpu, cpuReason}` (see `live_sample`).
//! - `GET /api/node/metrics/history?range=<r>`: session `current`. `r` is one
//!   of `1h 4h 24h 7d 30d`, else 400 `metrics-bad-range` with the observer
//!   untouched. Asks `{"History": {"principal", "range"}}`. The frames join
//!   into `{range, step, series: [{name, points}]}`; a point is
//!   `{t, min, avg, max}` (`t` the bucket start in epoch seconds) or `null`
//!   for a bucket whose count is 0.
//! - Failures: no socket or no `done` within the bound is 503
//!   `metrics-unavailable`; `not-authorized` is 403
//!   `session-not-administrator` ending the session; any other error frame,
//!   an unreadable frame or a close with no `done` is 502 `client-other`.
//!
//! Assumed where the design leaves a choice: `gpus` is `[]` and `ram`/`cpu`
//! and their reasons are `null` when there is no sample; a present value has
//! a `null` reason; the bound is the router's `observer_timeout` for both
//! routes here (production's 2 s and 10 s split is not reachable from the
//! router's one argument).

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
use std::net::SocketAddr;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(200);
/// How long the bff waits for the fake observer in these tests.
const OBSERVER_TIMEOUT: Duration = Duration::from_millis(300);
const DEADLINE: Duration = Duration::from_secs(10);
const CLIENT: &str = "127.0.0.1:51004";
const SHORT: Duration = Duration::from_secs(30 * 60 - 60);

// ── The fake manager: one instance, `a1b2c3d4` ──────────────────────────

fn row(id: &str) -> InstanceInfo {
    InstanceInfo {
        id: id.to_string(),
        engine: "llama.cpp".into(),
        server_profile: None,
        port: 8080,
        profile_tags: vec![],
        instance_tags: vec![],
        label: None,
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: None,
        hostname: None,
        display: "llama.cpp :8080".into(),
        bind: String::new(),
        dynamic_port: false,
        urls: vec![],
        ..Default::default()
    }
}

struct FakeManager {
    refuse: bool,
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec!["a1b2c3d4".into()])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Active)
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        if self.refuse {
            return Err(ClientError::NotAuthorized);
        }
        Ok(vec![row("a1b2c3d4")])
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
    fn authenticate(&self, user: &str, password: &str) -> Result<Identity, AuthError> {
        if password == "correct horse" && (user == "alice" || user == "root") {
            Ok(Identity {
                user: user.to_string(),
            })
        } else {
            Err(AuthError::BadCredentials)
        }
    }
}

struct FakeClock(Arc<Mutex<Instant>>);

impl FakeClock {
    fn clock(&self) -> pai_bff::session::Clock {
        let now = self.0.clone();
        Arc::new(move || *now.lock().unwrap_or_else(|e| e.into_inner()))
    }
    fn advance(&self, by: Duration) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) += by;
    }
}

// ── The fake observer ───────────────────────────────────────────────────

/// What the fake observer does with a connection after reading its request.
#[derive(Clone)]
enum Play {
    /// Write these frames, then close.
    Frames(Vec<Value>),
    /// Read the request, answer nothing, keep the stream open this long.
    Hang(Duration),
    /// Read the request and close with no frame.
    Close,
    /// Write a frame whose body is no JSON, then close.
    Garbage,
    /// Write one frame every `interval`, never a `done`.
    Drip(Duration, Vec<Value>),
}

struct Observer {
    _dir: tempfile::TempDir,
    path: PathBuf,
    requests: Arc<Mutex<Vec<Value>>>,
    play: Arc<Mutex<Play>>,
    /// Every connection accepted, a request read or not.
    accepted: Arc<AtomicUsize>,
}

impl Observer {
    /// A directory with NO socket in it: the observer is absent.
    fn absent() -> Observer {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("observer.sock");
        Observer {
            _dir: dir,
            path,
            requests: Arc::default(),
            play: Arc::new(Mutex::new(Play::Close)),
            accepted: Arc::default(),
        }
    }

    fn listening(play: Play) -> Observer {
        let o = Observer::absent();
        let listener = UnixListener::bind(&o.path).expect("bind");
        *o.play.lock().unwrap() = play;
        let (requests, play, accepted) = (o.requests.clone(), o.play.clone(), o.accepted.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                accepted.fetch_add(1, Ordering::SeqCst);
                let (requests, play) = (requests.clone(), play.clone());
                std::thread::spawn(move || {
                    if let Ok(Some(body)) = read_frame(&mut stream) {
                        if let Ok(v) = serde_json::from_slice::<Value>(&body) {
                            requests.lock().unwrap().push(v);
                        }
                    }
                    let play = play.lock().unwrap().clone();
                    match play {
                        Play::Frames(frames) => {
                            for f in frames {
                                if write_frame(&mut stream, f.to_string().as_bytes()).is_err() {
                                    return;
                                }
                            }
                        }
                        Play::Hang(d) => std::thread::sleep(d),
                        Play::Close => {}
                        Play::Drip(interval, frames) => {
                            for f in frames {
                                if write_frame(&mut stream, f.to_string().as_bytes()).is_err() {
                                    return;
                                }
                                std::thread::sleep(interval);
                            }
                        }
                        Play::Garbage => {
                            let _ = write_frame(&mut stream, b"not json {");
                        }
                    }
                });
            }
        });
        o
    }

    fn requests(&self) -> Vec<Value> {
        self.requests.lock().unwrap().clone()
    }

    fn assert_not_connected(&self, what: &str) {
        // The route answered before this runs, so a connect it made is counted.
        assert_eq!(self.accepted.load(Ordering::SeqCst), 0, "{what}: connected");
        assert!(self.requests().is_empty(), "{what}: {:?}", self.requests());
    }
}

// ── The app ─────────────────────────────────────────────────────────────

struct App {
    router: Router,
    clock: FakeClock,
    connects: Arc<AtomicUsize>,
    obs: Observer,
}

fn app_with(obs: Observer, manager_refuses: bool) -> App {
    app_bounded(obs, manager_refuses, OBSERVER_TIMEOUT)
}

/// [`app_with`] with the observer bound given: an answer of megabytes passes
/// the short one under load.
fn app_bounded(obs: Observer, manager_refuses: bool, bound: Duration) -> App {
    let connects = Arc::new(AtomicUsize::new(0));
    let c = connects.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeManager {
            refuse: manager_refuses,
        }) as Client)
    });
    let clock = FakeClock(Arc::new(Mutex::new(Instant::now())));
    let router = pai_bff::router_with_observer(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock.clock(),
        [0; 16],
        obs.path.clone(),
        bound,
    );
    App {
        router,
        clock,
        connects,
        obs,
    }
}

fn app(obs: Observer) -> App {
    app_with(obs, false)
}

struct Reply {
    status: StatusCode,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): status {} {:?}", self.status, self.body))
    }
    fn assert_error(&self, status: StatusCode, key: &str) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(
            self.json(),
            json!({ "key": key, "args": [] }),
            "{}",
            self.body
        );
    }
}

impl App {
    async fn sign_in_as(&self, user: &str) -> String {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/api/session")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "username": user, "password": "correct horse" }).to_string(),
            ))
            .expect("request");
        request
            .extensions_mut()
            .insert(ConnectInfo(CLIENT.parse::<SocketAddr>().expect("address")));
        let response = self
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("infallible");
        assert_eq!(response.status(), StatusCode::OK);
        response
            .headers()
            .get(header::SET_COOKIE)
            .expect("cookie")
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .trim()
            .to_string()
    }

    async fn sign_in(&self) -> String {
        self.sign_in_as("alice").await
    }

    async fn get(&self, uri: &str, cookie: Option<&str>) -> Reply {
        let mut builder = Request::builder().method(Method::GET).uri(uri);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let request = builder.body(Body::empty()).expect("request");
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .unwrap_or_else(|_| panic!("no answer to {uri}"))
            .expect("infallible");
        let status = response.status();
        let bytes = tokio::time::timeout(DEADLINE, response.into_body().collect())
            .await
            .expect("body in time")
            .expect("body")
            .to_bytes();
        Reply {
            status,
            body: String::from_utf8_lossy(&bytes).to_string(),
        }
    }

    async fn session_is_over(&self, cookie: &str) {
        self.get("/api/session", Some(cookie))
            .await
            .assert_error(StatusCode::UNAUTHORIZED, "session-required");
    }
}

impl Observer {
    /// The requests once `n` have arrived (the fake reads them on its own
    /// thread), waiting for them under a bound and no fixed sleep.
    fn requests_wait(&self, n: usize) -> Vec<Value> {
        let end = Instant::now() + Duration::from_secs(5);
        while self.requests().len() < n && Instant::now() < end {
            std::thread::yield_now();
        }
        self.requests()
    }
}

fn live_frame(sample: Value) -> Value {
    json!({ "sample": sample, "done": true })
}

fn full_sample() -> Value {
    json!({
        "time": 1_700_000_000u64,
        "gpus": [
            {
                "pci": "0000:03:00.0", "total_mib": 32768, "used_mib": 1024,
                "busy": { "permille": 870 },
                "temp": { "celsius": 61 },
                "vram_temp": { "reason": "temperature-no-source" },
            },
            {
                "pci": "0000:0b:00.0", "reason": "memory-no-source",
                "busy": { "reason": "busy-no-source" },
                "temp": { "reason": "card-idle" },
                "vram_temp": { "celsius": 40 },
            },
        ],
        "ram": { "total_mib": 65536, "used_mib": 4096 },
        "cpu": { "busy_permille": 250 },
        "cpu_temp": { "celsius": 55 },
        "ram_temp": { "reason": "sensor-pending" },
    })
}

fn history_frame(step: u64, names: &[&str], done: bool) -> Value {
    let series: Vec<Value> = names
        .iter()
        .map(|n| {
            json!({ "name": n, "buckets": [
                [1_700_000_000u64, 1, 1.5, 2, 3],
                [1_700_000_005u64, 0, 0.0, 0, 0],
            ]})
        })
        .collect();
    let mut f = json!({ "step": step, "series": series });
    if done {
        f["done"] = json!(true);
    }
    f
}

const LIVE: &str = "/api/node/metrics";

fn hist(range: &str) -> String {
    format!("/api/node/metrics/history?range={range}")
}

// ── The gate ────────────────────────────────────────────────────────────

#[tokio::test]
async fn m5_live_without_a_session_is_401_and_nothing_is_asked() {
    let app = app(Observer::listening(Play::Frames(vec![live_frame(
        Value::Null,
    )])));
    app.get(LIVE, None)
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "manager asked");
    app.obs.assert_not_connected("no session");
}

#[tokio::test]
async fn m5_history_without_a_session_is_401_and_nothing_is_asked() {
    let app = app(Observer::listening(Play::Frames(vec![history_frame(
        5,
        &["ram"],
        true,
    )])));
    app.get(&hist("1h"), None)
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required");
    // A bad range with no session is still the session's 401.
    app.get(&hist("2h"), None)
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "manager asked");
    app.obs.assert_not_connected("no session");
}

#[tokio::test]
async fn m5_a_bad_range_is_400_metrics_bad_range_and_the_observer_is_untouched() {
    let app = app(Observer::listening(Play::Frames(vec![history_frame(
        5,
        &["ram"],
        true,
    )])));
    let cookie = app.sign_in().await;
    for uri in [
        "/api/node/metrics/history",
        "/api/node/metrics/history?range=",
        "/api/node/metrics/history?range=2h",
        "/api/node/metrics/history?range=1H",
        "/api/node/metrics/history?range=1h%20",
        "/api/node/metrics/history?range=1h&range=4h",
        "/api/node/metrics/history?range=999999d",
    ] {
        app.get(uri, Some(&cookie))
            .await
            .assert_error(StatusCode::BAD_REQUEST, "metrics-bad-range");
    }
    app.obs.assert_not_connected("bad range");
}

// ── Failure paths, both routes ──────────────────────────────────────────

/// Both routes with the same failure, so one table pins both.
const ROUTES: [&str; 2] = [LIVE, "/api/node/metrics/history?range=1h"];

#[tokio::test]
async fn m5_no_observer_socket_is_503_metrics_unavailable() {
    let app = app(Observer::absent());
    let cookie = app.sign_in().await;
    for uri in ROUTES {
        app.get(uri, Some(&cookie))
            .await
            .assert_error(StatusCode::SERVICE_UNAVAILABLE, "metrics-unavailable");
    }
    // An unavailable observer is no refusal: the session stays.
    assert_eq!(
        app.get("/api/session", Some(&cookie)).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn m5_not_authorized_is_403_and_ends_the_session() {
    for uri in ROUTES {
        let app = app(Observer::listening(Play::Frames(vec![
            json!({ "error": "not-authorized" }),
        ])));
        let cookie = app.sign_in().await;
        app.get(uri, Some(&cookie))
            .await
            .assert_error(StatusCode::FORBIDDEN, "session-not-administrator");
        app.session_is_over(&cookie).await;
    }
}

#[tokio::test]
async fn m5_another_error_frame_is_502_client_other_and_the_session_stays() {
    for key in ["metrics-bad-request", "log-bad-request", "anything-else"] {
        for uri in ROUTES {
            let app = app(Observer::listening(Play::Frames(vec![
                json!({ "error": key }),
            ])));
            let cookie = app.sign_in().await;
            app.get(uri, Some(&cookie))
                .await
                .assert_error(StatusCode::BAD_GATEWAY, "client-other");
            assert_eq!(
                app.get("/api/session", Some(&cookie)).await.status,
                StatusCode::OK,
                "{key} ended the session"
            );
        }
    }
}

#[tokio::test]
async fn m5_an_unreadable_frame_or_a_close_with_no_frame_is_502() {
    for play in [Play::Garbage, Play::Close] {
        for uri in ROUTES {
            let app = app(Observer::listening(play.clone()));
            let cookie = app.sign_in().await;
            app.get(uri, Some(&cookie))
                .await
                .assert_error(StatusCode::BAD_GATEWAY, "client-other");
        }
    }
}

#[tokio::test]
async fn m5_a_frame_of_the_wrong_shape_is_502() {
    for (uri, frame) in [
        (LIVE, json!({ "done": true })),
        (LIVE, json!({ "sample": "x", "done": true })),
        (ROUTES[1], json!({ "step": 5, "done": true })),
        (ROUTES[1], json!({ "series": [], "done": true })),
        (
            ROUTES[1],
            json!({ "step": 5, "series": [{ "name": "a" }], "done": true }),
        ),
    ] {
        let app = app(Observer::listening(Play::Frames(vec![frame.clone()])));
        let cookie = app.sign_in().await;
        app.get(uri, Some(&cookie))
            .await
            .assert_error(StatusCode::BAD_GATEWAY, "client-other");
    }
}

#[tokio::test]
async fn m5_history_closed_before_its_done_frame_is_502_never_a_partial_answer() {
    let app = app(Observer::listening(Play::Frames(vec![history_frame(
        5,
        &["ram"],
        false,
    )])));
    let cookie = app.sign_in().await;
    app.get(&hist("1h"), Some(&cookie))
        .await
        .assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

#[tokio::test]
async fn m5_history_error_after_a_good_frame_is_the_error() {
    let app = app(Observer::listening(Play::Frames(vec![
        history_frame(5, &["ram"], false),
        json!({ "error": "not-authorized" }),
    ])));
    let cookie = app.sign_in().await;
    app.get(&hist("1h"), Some(&cookie))
        .await
        .assert_error(StatusCode::FORBIDDEN, "session-not-administrator");
}

// ── The bound ───────────────────────────────────────────────────────────

#[tokio::test]
async fn m5_an_observer_that_never_answers_is_503_within_the_bound() {
    let app = app(Observer::listening(Play::Hang(Duration::from_secs(5))));
    let cookie = app.sign_in().await;
    for uri in ROUTES {
        let started = Instant::now();
        app.get(uri, Some(&cookie))
            .await
            .assert_error(StatusCode::SERVICE_UNAVAILABLE, "metrics-unavailable");
        assert!(
            started.elapsed() < Duration::from_millis(2500),
            "{uri}: waited {:?}",
            started.elapsed()
        );
    }
}

/// The bound covers the whole answer: frames that keep coming with no `done`
/// do not extend it.
#[tokio::test]
async fn m5_history_frames_with_no_done_hit_the_whole_answer_bound() {
    let frames = vec![history_frame(5, &["ram"], false); 40];
    let app = app(Observer::listening(Play::Drip(
        Duration::from_millis(100),
        frames,
    )));
    let cookie = app.sign_in().await;
    let started = Instant::now();
    app.get(&hist("1h"), Some(&cookie))
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "metrics-unavailable");
    assert!(
        started.elapsed() < Duration::from_millis(2500),
        "waited {:?}",
        started.elapsed()
    );
}

// ── Live ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn m5_live_asks_the_observer_as_the_signed_in_user() {
    let app = app(Observer::listening(Play::Frames(vec![live_frame(
        Value::Null,
    )])));
    let cookie = app.sign_in_as("root").await;
    app.get(LIVE, Some(&cookie)).await;
    assert_eq!(
        app.obs.requests_wait(1),
        vec![json!({ "Live": { "principal": "root" } })]
    );
}

#[tokio::test]
async fn m5_live_passes_the_newest_sample_through() {
    let app = app(Observer::listening(Play::Frames(vec![live_frame(
        full_sample(),
    )])));
    let cookie = app.sign_in().await;
    let rep = app.get(LIVE, Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(
        rep.json(),
        json!({
            "readAt": "2023-11-14T22:13:20Z",
            "gpus": [
                {
                    "pci": "0000:03:00.0", "totalMib": 32768, "usedMib": 1024,
                    "busyPermille": 870, "busyReason": null,
                    "tempC": 61, "tempReason": null,
                    "vramTempC": null, "vramTempReason": "temperature-no-source",
                },
                {
                    "pci": "0000:0b:00.0", "reason": "memory-no-source",
                    "busyPermille": null, "busyReason": "busy-no-source",
                    "tempC": null, "tempReason": "card-idle",
                    "vramTempC": 40, "vramTempReason": null,
                },
            ],
            "ram": { "totalMib": 65536, "usedMib": 4096 },
            "ramReason": null,
            "cpu": { "busyPermille": 250 },
            "cpuReason": null,
            "cpuTempC": 55, "cpuTempReason": null,
            "ramTempC": null, "ramTempReason": "sensor-pending",
        })
    );
}

#[tokio::test]
async fn m5_live_before_the_first_sample_answers_null_readat() {
    let app = app(Observer::listening(Play::Frames(vec![live_frame(
        Value::Null,
    )])));
    let cookie = app.sign_in().await;
    let rep = app.get(LIVE, Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(
        rep.json(),
        json!({
            "readAt": null, "gpus": [],
            "ram": null, "ramReason": null,
            "cpu": null, "cpuReason": null,
            "cpuTempC": null, "cpuTempReason": null,
            "ramTempC": null, "ramTempReason": null,
        })
    );
}

#[tokio::test]
async fn m5_live_a_failed_ram_or_cpu_read_is_a_null_value_and_its_reason() {
    let sample = json!({
        "time": 1_700_000_000u64,
        "gpus": [],
        "ram": { "reason": "ram-read-failed" },
        "cpu": { "reason": "cpu-no-baseline" },
    });
    let app = app(Observer::listening(Play::Frames(vec![live_frame(sample)])));
    let cookie = app.sign_in().await;
    let rep = app.get(LIVE, Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let v = rep.json();
    assert_eq!(v["ram"], Value::Null);
    assert_eq!(v["ramReason"], "ram-read-failed");
    assert_eq!(v["cpu"], Value::Null);
    assert_eq!(v["cpuReason"], "cpu-no-baseline");
}

// ── History ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn m5_history_asks_the_observer_with_the_range_and_the_user() {
    for range in ["1h", "4h", "24h", "7d", "30d"] {
        let app = app(Observer::listening(Play::Frames(vec![history_frame(
            5,
            &["ram"],
            true,
        )])));
        let cookie = app.sign_in().await;
        let rep = app.get(&hist(range), Some(&cookie)).await;
        assert_eq!(rep.status, StatusCode::OK, "{range}: {}", rep.body);
        assert_eq!(rep.json()["range"], range);
        assert_eq!(
            app.obs.requests_wait(1),
            vec![json!({ "History": { "principal": "alice", "range": range } })]
        );
    }
}

#[tokio::test]
async fn m5_history_frames_join_into_one_answer() {
    let app = app(Observer::listening(Play::Frames(vec![
        history_frame(5, &["cpu", "ram"], false),
        history_frame(5, &["vram:0000:03:00.0"], true),
    ])));
    let cookie = app.sign_in().await;
    let rep = app.get(&hist("1h"), Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let points = json!([
        { "t": 1_700_000_000u64, "min": 1, "avg": 1.5, "max": 2 },
        null,
    ]);
    assert_eq!(
        rep.json(),
        json!({
            "range": "1h",
            "step": 5,
            "series": [
                { "name": "cpu", "points": points },
                { "name": "ram", "points": points },
                { "name": "vram:0000:03:00.0", "points": points },
            ],
        })
    );
}

#[tokio::test]
async fn m5_history_with_no_series_is_an_empty_list() {
    let app = app(Observer::listening(Play::Frames(vec![json!(
        { "step": 60, "series": [], "done": true }
    )])));
    let cookie = app.sign_in().await;
    let rep = app.get(&hist("24h"), Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(
        rep.json(),
        json!({ "range": "24h", "step": 60, "series": [] })
    );
}

// ── The idle deadline ───────────────────────────────────────────────────

/// `peeked`: the poll leaves the deadline, so two steps just under the
/// timeout end the session even with a poll between them.
#[tokio::test]
async fn m5_a_live_poll_does_not_move_the_idle_deadline() {
    let app = app(Observer::listening(Play::Frames(vec![live_frame(
        Value::Null,
    )])));
    let cookie = app.sign_in().await;
    app.clock.advance(SHORT);
    assert_eq!(app.get(LIVE, Some(&cookie)).await.status, StatusCode::OK);
    app.clock.advance(SHORT);
    app.get(LIVE, Some(&cookie))
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required");
}

/// `current`: choosing a range is the user's act.
#[tokio::test]
async fn m5_history_moves_the_idle_deadline() {
    let app = app(Observer::listening(Play::Frames(vec![history_frame(
        5,
        &["ram"],
        true,
    )])));
    let cookie = app.sign_in().await;
    app.clock.advance(SHORT);
    assert_eq!(
        app.get(&hist("1h"), Some(&cookie)).await.status,
        StatusCode::OK
    );
    app.clock.advance(SHORT);
    assert_eq!(
        app.get(&hist("1h"), Some(&cookie)).await.status,
        StatusCode::OK,
        "the first history did not move the deadline"
    );
}

// ── M5b: the frame caps, the production bounds, the range's reading ─────

/// A history frame of about `bytes` bytes (one series named by padding), under
/// the wire's 1 MiB frame limit.
fn big_history_frame(bytes: usize, done: bool) -> Value {
    let mut f = history_frame(5, &["x"], done);
    f["series"][0]["name"] = json!("n".repeat(bytes));
    f
}

/// At most 16 frames and 8 MiB gather; frames that come at once, `done` on
/// the last, are refused past either cap (ARCHITECTURE.md, M5).
#[tokio::test]
async fn m5b_history_of_16_frames_is_whole() {
    let mut frames = vec![history_frame(5, &["ram"], false); 15];
    frames.push(history_frame(5, &["ram"], true));
    let app = app(Observer::listening(Play::Frames(frames)));
    let cookie = app.sign_in().await;
    let rep = app.get(&hist("1h"), Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
}

#[tokio::test]
async fn m5b_history_of_17_frames_is_502() {
    let mut frames = vec![history_frame(5, &["ram"], false); 16];
    frames.push(history_frame(5, &["ram"], true));
    let app = app(Observer::listening(Play::Frames(frames)));
    let cookie = app.sign_in().await;
    app.get(&hist("1h"), Some(&cookie))
        .await
        .assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

#[tokio::test]
async fn m5b_history_of_over_8_mib_in_9_frames_is_502() {
    let mut frames = vec![big_history_frame(1_000_000, false); 8];
    frames.push(big_history_frame(1_000_000, true));
    let app = app_bounded(
        Observer::listening(Play::Frames(frames)),
        false,
        Duration::from_secs(8),
    );
    let cookie = app.sign_in().await;
    app.get(&hist("1h"), Some(&cookie))
        .await
        .assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

/// Live is exactly one frame: a second one, the first with no `done`, is 502.
#[tokio::test]
async fn m5b_live_second_frame_is_502() {
    let app = app(Observer::listening(Play::Frames(vec![
        json!({ "sample": null }),
        live_frame(Value::Null),
    ])));
    let cookie = app.sign_in().await;
    app.get(LIVE, Some(&cookie))
        .await
        .assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

/// The production bounds, 2 s for Live and 10 s for History, whichever is
/// shorter with the router's own.
#[test]
fn m5b_bounds_are_the_shorter_of_the_router_and_the_design() {
    assert_eq!(
        pai_bff::metrics::bounds(Duration::from_secs(30)),
        (Duration::from_secs(2), Duration::from_secs(10))
    );
    assert_eq!(
        pai_bff::metrics::bounds(Duration::from_secs(1)),
        (Duration::from_secs(1), Duration::from_secs(1))
    );
}

#[tokio::test]
async fn m5b_range_is_found_among_other_parameters() {
    let app = app(Observer::listening(Play::Frames(vec![history_frame(
        5,
        &["ram"],
        true,
    )])));
    let cookie = app.sign_in().await;
    let rep = app
        .get("/api/node/metrics/history?x=1&range=1h", Some(&cookie))
        .await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(rep.json()["range"], "1h");
}

/// The range is matched on the raw text: a percent-encoded `1h` is no range.
#[tokio::test]
async fn m5b_a_percent_encoded_range_is_400() {
    let app = app(Observer::listening(Play::Frames(vec![history_frame(
        5,
        &["ram"],
        true,
    )])));
    let cookie = app.sign_in().await;
    app.get("/api/node/metrics/history?range=%31h", Some(&cookie))
        .await
        .assert_error(StatusCode::BAD_REQUEST, "metrics-bad-range");
    app.obs.assert_not_connected("encoded range");
}

// ── GM3: the 5 minutes, one series, the refresh that is no user's act ────

#[tokio::test]
async fn gm3_5m_is_asked_of_the_observer_and_answered() {
    let app = app(Observer::listening(Play::Frames(vec![history_frame(
        5,
        &["ram"],
        true,
    )])));
    let cookie = app.sign_in().await;
    let rep = app.get(&hist("5m"), Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(rep.json()["range"], "5m");
    assert_eq!(rep.json()["step"], 5);
    assert_eq!(
        app.obs.requests_wait(1),
        vec![json!({ "History": { "principal": "alice", "range": "5m" } })]
    );
}

#[tokio::test]
async fn gm3_a_series_is_asked_of_the_observer_with_the_colon_read_back() {
    let pci = "0000:03:00.0";
    let mut cases: Vec<(String, String)> = ["cpu", "ram", "cpu-temp", "ram-temp"]
        .iter()
        .map(|name| (name.to_string(), name.to_string()))
        .collect();
    for kind in ["vram", "gpu", "gpu-temp", "vram-temp"] {
        let name = format!("{kind}:{pci}");
        cases.push((name.clone(), name.clone()));
        cases.push((name.replace(':', "%3A"), name));
    }
    for (written, name) in cases {
        let app = app(Observer::listening(Play::Frames(vec![history_frame(
            5,
            &[name.as_str()],
            true,
        )])));
        let cookie = app.sign_in().await;
        let uri = format!("{}&series={written}&poll=1", hist("1h"));
        let rep = app.get(&uri, Some(&cookie)).await;
        assert_eq!(rep.status, StatusCode::OK, "{written}: {}", rep.body);
        assert_eq!(
            app.obs.requests_wait(1),
            vec![json!({ "History": {
                "principal": "alice", "range": "1h", "series": name,
            } })],
            "{written}"
        );
    }
}

#[tokio::test]
async fn gm3_a_bad_series_is_400_metrics_bad_series_and_the_observer_is_untouched() {
    let app = app(Observer::listening(Play::Frames(vec![history_frame(
        5,
        &["ram"],
        true,
    )])));
    let cookie = app.sign_in().await;
    for series in [
        "series=",
        "series=disk",
        "series=CPU",
        "series=cpu%20",
        "series=gpu",
        "series=gpu:",
        "series=vram:03:00.0",
        "series=vram:0000:03:00.0x",
        "series=vram%253A0000%253A03%253A00.0",
        "series=cpu-temp:0000:03:00.0",
        "series=cpu&series=ram",
        "series=cpu&series=cpu",
    ] {
        app.get(&format!("{}&{series}", hist("1h")), Some(&cookie))
            .await
            .assert_error(StatusCode::BAD_REQUEST, "metrics-bad-series");
    }
    app.obs.assert_not_connected("bad series");
}

/// `poll=1`: a page that refreshes by itself keeps no session alive.
#[tokio::test]
async fn gm3_a_history_refresh_with_poll_1_does_not_move_the_idle_deadline() {
    let app = app(Observer::listening(Play::Frames(vec![history_frame(
        5,
        &["ram"],
        true,
    )])));
    let cookie = app.sign_in().await;
    let uri = format!("{}&poll=1", hist("1h"));
    app.clock.advance(SHORT);
    assert_eq!(app.get(&uri, Some(&cookie)).await.status, StatusCode::OK);
    app.clock.advance(SHORT);
    app.get(&uri, Some(&cookie))
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required");
}

#[tokio::test]
async fn gm3_only_exactly_poll_1_is_a_refresh() {
    for poll in ["poll=0", "poll=11", "poll=true"] {
        let app = app(Observer::listening(Play::Frames(vec![history_frame(
            5,
            &["ram"],
            true,
        )])));
        let cookie = app.sign_in().await;
        let uri = format!("{}&{poll}", hist("1h"));
        for _ in 0..2 {
            app.clock.advance(SHORT);
            assert_eq!(
                app.get(&uri, Some(&cookie)).await.status,
                StatusCode::OK,
                "{poll}"
            );
        }
    }
}
