#![cfg(unix)]
//! GS111b1: `GET /api/gateway/routes`, the gateway's routing synopsis joined
//! with the manager's instances (`ARCHITECTURE.md` "The routing synopsis for
//! the web UI"), through `pai_bff::router_with_gateway` with a fake manager, a
//! fake authenticator and a FAKE GATEWAY (a `UnixListener` playing canned
//! frames in the manager pipe's framing).
//!
//! Pinned: session `peeked` (the idle deadline stays); 401 `session-required`
//! first with the socket and the manager untouched; the socket is asked
//! `{"read": "routes"}`; no socket, a hang past the bound or `not-ready` is
//! 503 `gateway-unreachable` with the manager untouched; any other error
//! frame, a frame of another shape or garbage is 502 `client-other`; then the
//! manager's `instances()` as the bff's own account (`connect(None)`): down
//! 503 `client-unavailable`, another failure 502 `client-other`; 200 with
//! `{paths: [{path, endpoints, models: [{name, available, instances: [{id,
//! engine, label, port, state, health, listed, routed}]}]}]}`.
//!
//! Assumed where the design leaves a choice: one path `/v1` whose `endpoints`
//! are the gateway's, copied; `label` is `null` when the manager's row has
//! none; an instance's `listed`/`routed` are the gateway's per (row, model);
//! the Windows 422 `gateway-not-installed` is type-checked only, not tested.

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

const TIMEOUT: Duration = Duration::from_millis(400);
const DEADLINE: Duration = Duration::from_secs(10);
const CLIENT: &str = "127.0.0.1:51111";
const SHORT: Duration = Duration::from_secs(30 * 60 - 60);
const ROUTES: &str = "/api/gateway/routes";

// ── The fake manager ────────────────────────────────────────────────────

fn row(id: &str, engine: &str, label: Option<&str>, port: u16) -> InstanceInfo {
    InstanceInfo {
        id: id.to_string(),
        engine: engine.into(),
        server_profile: None,
        port,
        profile_tags: vec![],
        instance_tags: vec![],
        label: label.map(str::to_string),
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: None,
        hostname: None,
        display: format!("{engine} :{port}"),
        bind: String::new(),
        dynamic_port: false,
        urls: vec![],
        ..Default::default()
    }
}

/// The manager's rows, in this order: a Strata row first, then two llama.cpp.
fn manager_rows() -> Vec<InstanceInfo> {
    vec![
        row("0f902a3d", "strata", None, 8580),
        row("b2b2b2b2", "llama.cpp", Some("Chat"), 8081),
        row("a1a1a1a1", "llama.cpp", None, 8080),
    ]
}

#[derive(Clone)]
enum Instances {
    Rows(Vec<InstanceInfo>),
    Fail(fn() -> ClientError),
    /// Answers the rows only after this long.
    Slow(Duration),
}

struct FakeManager(Instances);

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec![])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Active)
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        match &self.0 {
            Instances::Rows(rows) => Ok(rows.clone()),
            Instances::Fail(f) => Err(f()),
            Instances::Slow(d) => {
                std::thread::sleep(*d);
                Ok(manager_rows())
            }
        }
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
        if password == "correct horse" && user == "alice" {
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

// ── The fake gateway ────────────────────────────────────────────────────

#[derive(Clone)]
enum Play {
    Frames(Vec<Value>),
    Hang(Duration),
    Garbage,
}

struct Gateway {
    _dir: tempfile::TempDir,
    path: PathBuf,
    requests: Arc<Mutex<Vec<Value>>>,
    accepted: Arc<AtomicUsize>,
}

impl Gateway {
    /// A directory with NO socket in it.
    fn absent() -> Gateway {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("admin.sock");
        Gateway {
            _dir: dir,
            path,
            requests: Arc::default(),
            accepted: Arc::default(),
        }
    }

    fn listening(play: Play) -> Gateway {
        let g = Gateway::absent();
        let listener = UnixListener::bind(&g.path).expect("bind");
        let (requests, accepted) = (g.requests.clone(), g.accepted.clone());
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
                    match play {
                        Play::Frames(frames) => {
                            for f in frames {
                                if write_frame(&mut stream, f.to_string().as_bytes()).is_err() {
                                    return;
                                }
                            }
                        }
                        Play::Hang(d) => std::thread::sleep(d),
                        Play::Garbage => {
                            let _ = write_frame(&mut stream, b"not json {");
                        }
                    }
                });
            }
        });
        g
    }

    fn frame(frame: Value) -> Gateway {
        Gateway::listening(Play::Frames(vec![frame]))
    }

    fn requests_wait(&self, n: usize) -> Vec<Value> {
        let end = Instant::now() + Duration::from_secs(5);
        while self.requests.lock().unwrap().len() < n && Instant::now() < end {
            std::thread::yield_now();
        }
        self.requests.lock().unwrap().clone()
    }
}

const ENDPOINTS: [&str; 6] = [
    "/v1/chat/completions",
    "/v1/completions",
    "/v1/responses",
    "/v1/embeddings",
    "/v1/rerank",
    "/v1/models",
];

fn synopsis(available: &[&str], backends: Value) -> Value {
    json!({
        "done": true,
        "paths": [{ "path": "/v1", "endpoints": ENDPOINTS }],
        "available": available,
        "backends": backends,
    })
}

fn backend(name: &str, state: &str, health: &str, models: &[(&str, bool, bool)]) -> Value {
    let models: Vec<Value> = models
        .iter()
        .map(|(n, l, r)| json!({ "name": n, "listed": l, "routed": r }))
        .collect();
    json!({ "name": name, "state": state, "health": health, "models": models })
}

// ── The app ─────────────────────────────────────────────────────────────

struct App {
    router: Router,
    clock: FakeClock,
    connects: Arc<AtomicUsize>,
    asked_as: Arc<Mutex<Vec<Option<String>>>>,
    gw: Gateway,
}

fn app_with(gw: Gateway, manager: Instances) -> App {
    let connects = Arc::new(AtomicUsize::new(0));
    let asked_as: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
    let (c, a) = (connects.clone(), asked_as.clone());
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        a.lock().unwrap().push(principal.map(str::to_string));
        Ok(Box::new(FakeManager(manager.clone())) as Client)
    });
    let clock = FakeClock(Arc::new(Mutex::new(Instant::now())));
    let router = pai_bff::router_with_gateway(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock.clock(),
        [0; 16],
        gw.path.clone(),
    );
    App {
        router,
        clock,
        connects,
        asked_as,
        gw,
    }
}

fn app(gw: Gateway) -> App {
    app_with(gw, Instances::Rows(manager_rows()))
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
    async fn sign_in(&self) -> String {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/api/session")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "username": "alice", "password": "correct horse" }).to_string(),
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

    async fn get(&self, cookie: Option<&str>) -> Reply {
        let mut builder = Request::builder().method(Method::GET).uri(ROUTES);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let request = builder.body(Body::empty()).expect("request");
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("an answer")
            .expect("infallible");
        let status = response.status();
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        Reply {
            status,
            body: String::from_utf8_lossy(&bytes).to_string(),
        }
    }

    /// Sign in, then read; the sign-in's own connects are counted out.
    async fn read(&self) -> Reply {
        let cookie = self.sign_in().await;
        self.connects.store(0, Ordering::SeqCst);
        self.asked_as.lock().unwrap().clear();
        self.get(Some(&cookie)).await
    }
}

/// The frame of the join test: the Strata row up and routing M1; llama.cpp
/// `b2b2b2b2` stopped (unknown) with M1 and M2 named; `a1a1a1a1` failed and
/// down; a row the manager no longer lists (`gone`) naming M3; a name that
/// parses as no row. `available` names M1 only.
fn join_frame() -> Value {
    synopsis(
        &["M1"],
        json!([
            backend("strata-0f902a3d", "running", "up", &[("M1", true, true)]),
            backend(
                "llama.cpp-b2b2b2b2",
                "stopped",
                "unknown",
                &[("M1", false, false), ("M2", false, false)]
            ),
            backend(
                "llama.cpp-a1a1a1a1",
                "failed",
                "down",
                &[("M1", false, false)]
            ),
            backend("llama.cpp-gone0000", "running", "up", &[("M3", true, true)]),
            backend("weird-row", "running", "up", &[("M4", true, true)]),
        ]),
    )
}

/// A stopped instance marked Start on request, beside a marked running member of its group.
/// The manager refuses its request when that member serves no model profile (no switch may
/// stop it), so the row says it is not startable; a member serving one can be stopped.
#[tokio::test]
async fn a_marked_running_member_that_serves_no_model_blocks_the_start() {
    for (running_models, startable) in [(&[][..], false), (&[("M2", true, true)][..], true)] {
        let mut rows = vec![
            row("b2b2b2b2", "llama.cpp", None, 8081),
            row("a1a1a1a1", "llama.cpp", None, 8080),
        ];
        for one in &mut rows {
            one.group = Some("g1".to_string());
            one.gateway_start = Some(true);
        }
        let mut stopped = backend(
            "llama.cpp-b2b2b2b2",
            "stopped",
            "unknown",
            &[("M1", false, false)],
        );
        stopped["startable"] = json!(true);
        let frame = synopsis(
            &["M1"],
            json!([
                stopped,
                backend("llama.cpp-a1a1a1a1", "running", "up", running_models),
            ]),
        );
        let app = app_with(Gateway::frame(frame), Instances::Rows(rows));
        let rep = app.read().await;
        assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
        let models = rep.json()["paths"][0]["models"].clone();
        let m1 = models
            .as_array()
            .and_then(|all| all.iter().find(|m| m["name"] == "M1"))
            .unwrap_or_else(|| panic!("no M1: {}", rep.body));
        assert_eq!(
            m1["instances"][0]["startable"],
            json!(startable),
            "running member models {running_models:?}: {}",
            rep.body
        );
    }
}

// ── The session ─────────────────────────────────────────────────────────

#[tokio::test]
async fn gs111b1_without_a_session_401_and_nothing_asked() {
    let app = app(Gateway::frame(join_frame()));
    app.get(None)
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "the manager");
    assert_eq!(app.gw.accepted.load(Ordering::SeqCst), 0, "the socket");
}

#[tokio::test]
async fn gs111b1_a_read_does_not_move_the_idle_deadline() {
    let app = app(Gateway::frame(join_frame()));
    let cookie = app.sign_in().await;
    app.clock.advance(SHORT);
    assert_eq!(app.get(Some(&cookie)).await.status, StatusCode::OK);
    app.clock.advance(SHORT);
    app.get(Some(&cookie))
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required");
}

// ── The gateway's failures ──────────────────────────────────────────────

#[tokio::test]
async fn gs111b1_no_socket_is_503_gateway_unreachable_manager_untouched() {
    let app = app(Gateway::absent());
    let rep = app.read().await;
    rep.assert_error(StatusCode::SERVICE_UNAVAILABLE, "gateway-unreachable");
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "the manager");
}

#[tokio::test]
async fn gs111b1_a_hang_past_the_bound_is_503_gateway_unreachable() {
    let app = app(Gateway::listening(Play::Hang(Duration::from_secs(3))));
    let started = Instant::now();
    let rep = app.read().await;
    rep.assert_error(StatusCode::SERVICE_UNAVAILABLE, "gateway-unreachable");
    assert!(started.elapsed() < Duration::from_secs(2), "the bound held");
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "the manager");
}

#[tokio::test]
async fn gs111b1_not_ready_is_503_gateway_unreachable() {
    let app = app(Gateway::frame(
        json!({ "error": "not-ready", "done": true }),
    ));
    let rep = app.read().await;
    rep.assert_error(StatusCode::SERVICE_UNAVAILABLE, "gateway-unreachable");
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "the manager");
}

#[tokio::test]
async fn gs111b1_another_error_frame_is_502_client_other() {
    let app = app(Gateway::frame(
        json!({ "error": "unknown-read", "done": true }),
    ));
    app.read()
        .await
        .assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

#[tokio::test]
async fn gs111b1_garbage_is_502_client_other() {
    let app = app(Gateway::listening(Play::Garbage));
    app.read()
        .await
        .assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

#[tokio::test]
async fn gs111b1_a_frame_of_another_shape_is_502_client_other() {
    let app = app(Gateway::frame(json!({ "done": true, "paths": "x" })));
    app.read()
        .await
        .assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

// ── The manager's failures (after a good gateway answer) ────────────────

#[tokio::test]
async fn gs111b1_the_manager_down_is_503_client_unavailable() {
    let app = app_with(
        Gateway::frame(join_frame()),
        Instances::Fail(|| ClientError::Unavailable),
    );
    app.read()
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable");
}

#[tokio::test]
async fn gs111b1_another_manager_failure_is_502_client_other() {
    let app = app_with(
        Gateway::frame(join_frame()),
        Instances::Fail(|| ClientError::Other("boom".into())),
    );
    app.read()
        .await
        .assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

// ── The answer ──────────────────────────────────────────────────────────

#[tokio::test]
async fn gs111b1_asks_the_routes_read_and_the_manager_as_its_own_account() {
    let app = app(Gateway::frame(join_frame()));
    let rep = app.read().await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(app.gw.requests_wait(1), vec![json!({ "read": "routes" })]);
    let asked = app.asked_as.lock().unwrap().clone();
    assert!(
        !asked.is_empty() && asked.iter().all(Option::is_none),
        "{asked:?}"
    );
}

#[tokio::test]
async fn gs111b1_the_join_of_the_gateways_rows_and_the_managers() {
    let app = app(Gateway::frame(join_frame()));
    let rep = app.read().await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let m1_instances = json!([
        { "id": "b2b2b2b2", "engine": "llama.cpp", "endpoints": null, "service": "llama.cpp@b2b2b2b2", "label": "Chat", "port": 8081,
          "state": "inactive", "health": "unknown", "listed": false, "routed": false, "startable": false, "switching": null },
        { "id": "a1a1a1a1", "engine": "llama.cpp", "endpoints": null, "service": "llama.cpp@a1a1a1a1", "label": null, "port": 8080,
          "state": "failed", "health": "down", "listed": false, "routed": false, "startable": false, "switching": null },
        { "id": "0f902a3d", "engine": "strata", "endpoints": null, "service": "strata@0f902a3d", "label": null, "port": 8580,
          "state": "active", "health": "up", "listed": true, "routed": true, "startable": false, "switching": null },
    ]);
    let m2_instances = json!([
        { "id": "b2b2b2b2", "engine": "llama.cpp", "endpoints": null, "service": "llama.cpp@b2b2b2b2", "label": "Chat", "port": 8081,
          "state": "inactive", "health": "unknown", "listed": false, "routed": false, "startable": false, "switching": null },
    ]);
    // M3 is named only by a row the manager no longer lists, M4 only by a
    // name that parses as no row: both are left out.
    assert_eq!(
        rep.json(),
        json!({ "paths": [{
            "path": "/v1",
            "endpoints": ENDPOINTS,
            "answeredByGateway": ["/v1/models"],
            "models": [
                { "name": "M1", "available": true, "instances": m1_instances },
                { "name": "M2", "available": false, "instances": m2_instances },
            ],
        }] }),
        "{}",
        rep.body
    );
}

/// Every state word of the gateway in the instance list's words.
#[tokio::test]
async fn gs111b1_the_states_are_mapped_to_the_instance_lists_words() {
    let rows = vec![
        row("a0000001", "llama.cpp", None, 8001),
        row("a0000002", "llama.cpp", None, 8002),
        row("a0000003", "llama.cpp", None, 8003),
        row("a0000004", "llama.cpp", None, 8004),
        row("a0000005", "llama.cpp", None, 8005),
    ];
    let words = ["running", "stopped", "starting", "stopping", "failed"];
    let backends: Vec<Value> = words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            backend(
                &format!("llama.cpp-a000000{}", i + 1),
                w,
                "unknown",
                &[("M", false, false)],
            )
        })
        .collect();
    let app = app_with(
        Gateway::frame(synopsis(&[], json!(backends))),
        Instances::Rows(rows),
    );
    let rep = app.read().await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let body = rep.json();
    let got: Vec<String> = body["paths"][0]["models"][0]["instances"]
        .as_array()
        .expect("instances")
        .iter()
        .map(|i| i["state"].as_str().unwrap_or("?").to_string())
        .collect();
    assert_eq!(
        got,
        ["active", "inactive", "activating", "deactivating", "failed"]
    );
}

/// A gateway with no row left after the join answers an empty model list,
/// not an error.
#[tokio::test]
async fn gs111b1_no_kept_row_is_200_with_no_models() {
    let app = app(Gateway::frame(synopsis(&[], json!([]))));
    let rep = app.read().await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(
        rep.json(),
        json!({ "paths": [{
            "path": "/v1",
            "endpoints": ENDPOINTS,
            "answeredByGateway": ["/v1/models"],
            "models": [],
        }] }),
        "{}",
        rep.body
    );
}

// ── Review hardening (coordinator's decisions) ──────────────────────────

/// The manager refusing the bff's own account is the instances route's
/// 502 `client-not-authorized`.
#[tokio::test]
async fn gs111b1_the_manager_refusing_is_502_client_not_authorized() {
    let app = app_with(
        Gateway::frame(join_frame()),
        Instances::Fail(|| ClientError::NotAuthorized),
    );
    app.read()
        .await
        .assert_error(StatusCode::BAD_GATEWAY, "client-not-authorized");
}

/// A manager that hangs past the one bound is what the instances route
/// answers for it, 503 `client-unavailable`, within the bound.
#[tokio::test]
async fn gs111b1_a_manager_that_hangs_is_503_client_unavailable_within_the_bound() {
    let app = app_with(
        Gateway::frame(join_frame()),
        Instances::Slow(Duration::from_secs(3)),
    );
    let started = Instant::now();
    let rep = app.read().await;
    rep.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable");
    assert!(started.elapsed() < Duration::from_secs(2), "the bound held");
}

/// A health word outside up, down and unknown is answered `unknown`.
#[tokio::test]
async fn gs111b1_a_health_word_outside_the_three_is_unknown() {
    let app = app(Gateway::frame(synopsis(
        &["M1"],
        json!([
            backend("llama.cpp-a1a1a1a1", "running", "up", &[("M1", true, true)]),
            backend(
                "llama.cpp-b2b2b2b2",
                "running",
                "down",
                &[("M1", false, false)]
            ),
            backend("strata-0f902a3d", "running", "bogus", &[("M1", true, true)]),
        ]),
    )));
    let rep = app.read().await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let body = rep.json();
    let health: Vec<(String, String)> = body["paths"][0]["models"][0]["instances"]
        .as_array()
        .expect("instances")
        .iter()
        .map(|i| {
            (
                i["id"].as_str().unwrap_or("?").to_string(),
                i["health"].as_str().unwrap_or("?").to_string(),
            )
        })
        .collect();
    let want = [
        ("b2b2b2b2", "down"),
        ("a1a1a1a1", "up"),
        ("0f902a3d", "unknown"),
    ];
    let want: Vec<(String, String)> = want
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    assert_eq!(health, want, "{}", rep.body);
}

/// A row whose state word is none of the five is left out, with the models
/// only it names.
#[tokio::test]
async fn gs111b1_a_row_with_an_unknown_state_word_is_left_out_with_its_models() {
    let app = app(Gateway::frame(synopsis(
        &["M1", "M2"],
        json!([
            backend("llama.cpp-a1a1a1a1", "running", "up", &[("M1", true, true)]),
            backend(
                "llama.cpp-b2b2b2b2",
                "rebooting",
                "up",
                &[("M1", true, true), ("M2", true, true)]
            ),
        ]),
    )));
    let rep = app.read().await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let body = rep.json();
    let models = body["paths"][0]["models"].as_array().expect("models");
    let names: Vec<&str> = models.iter().filter_map(|m| m["name"].as_str()).collect();
    assert_eq!(names, ["M1"], "{}", rep.body);
    let ids: Vec<&str> = models[0]["instances"]
        .as_array()
        .expect("instances")
        .iter()
        .filter_map(|i| i["id"].as_str())
        .collect();
    assert_eq!(ids, ["a1a1a1a1"], "{}", rep.body);
}

/// LT2: each instance says its own paths and its service; one name on two engines has two
/// lists.
#[tokio::test]
async fn lt2_each_instance_says_its_paths_and_its_service() {
    let llama = json!(["/v1/chat/completions", "/v1/completions", "/v1/responses"]);
    let strata = json!(["/v1/chat/completions", "/v1/responses"]);
    let mut a = backend("llama.cpp-a1a1a1a1", "running", "up", &[("M", true, true)]);
    a["models"][0]["endpoints"] = llama.clone();
    let mut b = backend("strata-0f902a3d", "running", "up", &[("M", true, true)]);
    b["models"][0]["endpoints"] = strata.clone();
    let app = app(Gateway::frame(synopsis(&["M"], json!([a, b]))));
    let rep = app.read().await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let body = rep.json();
    let instances = &body["paths"][0]["models"][0]["instances"];
    assert_eq!(instances[0]["endpoints"], llama, "{body}");
    assert_eq!(instances[0]["service"], "llama.cpp@a1a1a1a1", "{body}");
    assert_eq!(instances[1]["endpoints"], strata, "{body}");
    assert_eq!(instances[1]["service"], "strata@0f902a3d", "{body}");
}

/// LT2: an older gateway sends no `endpoints`, and a value that is no list of texts is no
/// list: the instance says `null`, never all the paths or none.
#[tokio::test]
async fn lt2_a_gateway_that_does_not_say_the_paths_gives_null() {
    let older = backend("llama.cpp-a1a1a1a1", "running", "up", &[("M", true, true)]);
    let mut nonsense = backend("llama.cpp-b2b2b2b2", "running", "up", &[("M", true, true)]);
    nonsense["models"][0]["endpoints"] = json!("/v1/rerank");
    let app = app(Gateway::frame(synopsis(&["M"], json!([older, nonsense]))));
    let rep = app.read().await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let body = rep.json();
    let instances = body["paths"][0]["models"][0]["instances"]
        .as_array()
        .expect("instances");
    assert_eq!(instances.len(), 2, "{body}");
    for instance in instances {
        assert_eq!(instance.get("endpoints"), Some(&Value::Null), "{body}");
    }
}

/// SH2: each instance of a model says its configuration's id as the gateway does; one the
/// gateway does not name, or names with no text, has none.
#[tokio::test]
async fn sh2_each_instance_of_a_model_says_its_config() {
    let mut strata = backend("strata-0f902a3d", "running", "up", &[("M1", true, true)]);
    strata["models"][0]["config"] = json!("d4e5f6a7");
    let mut chat = backend("llama.cpp-b2b2b2b2", "running", "up", &[("M1", true, true)]);
    chat["models"][0]["config"] = json!(5);
    let plain = backend("llama.cpp-a1a1a1a1", "running", "up", &[("M1", true, true)]);
    let app = app(Gateway::frame(synopsis(
        &["M1"],
        json!([strata, chat, plain]),
    )));
    let rep = app.read().await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let body = rep.json();
    let got: Vec<(&str, &Value)> = body["paths"][0]["models"][0]["instances"]
        .as_array()
        .expect("instances")
        .iter()
        .map(|i| (i["id"].as_str().expect("id"), &i["config"]))
        .collect();
    assert_eq!(
        got,
        vec![
            ("b2b2b2b2", &Value::Null),
            ("a1a1a1a1", &Value::Null),
            ("0f902a3d", &json!("d4e5f6a7")),
        ],
        "{}",
        rep.body
    );
}
