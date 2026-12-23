#![cfg(unix)]
//! LV4: the log screen's tail and download routes (`ARCHITECTURE.md` "LV: the
//! log screen, read by a small observer service", "The bff: routes, follow,
//! download"), through `pai_bff::router_with_observer` with a fake manager, a
//! fake authenticator and a FAKE OBSERVER: a `UnixListener` in a temp dir that
//! plays canned frames in the manager pipe's framing. Never a journal.
//!
//! The contract pinned here:
//! - Both routes sit behind the session: none is 401 `session-required` and
//!   neither the manager nor the observer is asked. Both use `current` (the
//!   idle deadline moves).
//! - `{log}` is `instance/{id}`, `gateway`, `manager` or `web`. An instance id
//!   not in the manager's list (read as the signed-in user), or a log name that
//!   is none of these, is 404 `log-unknown` and the observer is not connected.
//! - The observer is asked `{"Tail": {"log", "principal", "lines"}}`, the log
//!   as the observer's enum (`{"instance": id}`, `"gateway"`, `"manager"`,
//!   `"web"`), the principal the session's user, `lines` 500 for the screen.
//! - Tail: 200 `{"lines": [{"text", ..}], "cursor"}` in the observer's order.
//! - Download: `text/plain; charset=utf-8`, `Content-Disposition: attachment;
//!   filename="..."`, `Cache-Control: no-store`, the lines one per line,
//!   asked as `lines: 10000`; at most 10 000 lines or 5 MiB, a last line
//!   saying so when cut.
//! - Failures: no socket or no answer within the bound is 503
//!   `log-unavailable`; the observer's `not-authorized` frame is 403
//!   `session-not-administrator` and the session ends; any other error frame,
//!   an unreadable frame or a close with no frame is 502 `client-other`.

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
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
        // A connect that was accepted counts even before its request is read.
        std::thread::sleep(Duration::from_millis(50));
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
        OBSERVER_TIMEOUT,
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
    headers: HeaderMap,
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
    fn header(&self, name: header::HeaderName) -> String {
        self.headers
            .get(name)
            .map(|v| v.to_str().unwrap().to_string())
            .unwrap_or_default()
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
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = tokio::time::timeout(DEADLINE, response.into_body().collect())
            .await
            .expect("body in time")
            .expect("body")
            .to_bytes();
        Reply {
            status,
            headers,
            body: String::from_utf8_lossy(&bytes).to_string(),
        }
    }

    async fn session_is_over(&self, cookie: &str) {
        self.get("/api/session", Some(cookie))
            .await
            .assert_error(StatusCode::UNAUTHORIZED, "session-required");
    }
}

fn tail_frame(texts: &[&str], cursor: &str) -> Value {
    json!({
        "lines": texts.iter().map(|t| json!({"text": t})).collect::<Vec<_>>(),
        "cursor": cursor,
        "truncated": false,
        "done": true,
    })
}

// ── The gate ────────────────────────────────────────────────────────────

#[tokio::test]
async fn lv4_tail_without_a_session_is_401_and_nothing_is_asked() {
    let app = app(Observer::listening(Play::Frames(vec![tail_frame(
        &["x"],
        "c1",
    )])));
    let rep = app.get("/api/logs/manager", None).await;
    rep.assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "manager asked");
    app.obs.assert_not_connected("no session");
}

#[tokio::test]
async fn lv4_download_without_a_session_is_401_and_nothing_is_asked() {
    let app = app(Observer::listening(Play::Frames(vec![tail_frame(
        &["x"],
        "c1",
    )])));
    let rep = app.get("/api/logs/manager/download", None).await;
    rep.assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "manager asked");
    app.obs.assert_not_connected("no session");
}

// ── Failure paths ───────────────────────────────────────────────────────

#[tokio::test]
async fn lv4_tail_with_no_observer_socket_is_503_log_unavailable() {
    let app = app(Observer::absent());
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    rep.assert_error(StatusCode::SERVICE_UNAVAILABLE, "log-unavailable");
}

#[tokio::test]
async fn lv4_download_with_no_observer_socket_is_503_log_unavailable() {
    let app = app(Observer::absent());
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/web/download", Some(&cookie)).await;
    rep.assert_error(StatusCode::SERVICE_UNAVAILABLE, "log-unavailable");
}

#[tokio::test]
async fn lv4_tail_with_an_observer_that_never_answers_is_503_within_the_bound() {
    let app = app(Observer::listening(Play::Hang(Duration::from_secs(3))));
    let cookie = app.sign_in().await;
    let started = Instant::now();
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    rep.assert_error(StatusCode::SERVICE_UNAVAILABLE, "log-unavailable");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the route waited {:?}, past its bound",
        started.elapsed()
    );
}

#[tokio::test]
async fn lv4_download_with_an_observer_that_never_answers_is_503_within_the_bound() {
    let app = app(Observer::listening(Play::Hang(Duration::from_secs(3))));
    let cookie = app.sign_in().await;
    let started = Instant::now();
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    rep.assert_error(StatusCode::SERVICE_UNAVAILABLE, "log-unavailable");
    assert!(started.elapsed() < Duration::from_secs(2), "past its bound");
}

/// The observer's `not-authorized` frame: the principal left `pai`. 403 and the
/// session ends, as every manager refusal; another session stays.
#[tokio::test]
async fn lv4_tail_refused_by_the_observer_is_403_and_ends_the_session() {
    let app = app(Observer::listening(Play::Frames(vec![
        json!({"error": "not-authorized"}),
    ])));
    let other = app.sign_in_as("root").await;
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    rep.assert_error(StatusCode::FORBIDDEN, "session-not-administrator");
    app.session_is_over(&cookie).await;
    assert_eq!(
        app.get("/api/session", Some(&other)).await.json(),
        json!({"user": "root"})
    );
}

#[tokio::test]
async fn lv4_download_refused_by_the_observer_is_403_and_ends_the_session() {
    let app = app(Observer::listening(Play::Frames(vec![
        json!({"error": "not-authorized"}),
    ])));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    rep.assert_error(StatusCode::FORBIDDEN, "session-not-administrator");
    app.session_is_over(&cookie).await;
}

/// The manager refusing the list read (the user left `pai`): 403, session ended,
/// the observer never asked.
#[tokio::test]
async fn lv4_instance_log_with_the_list_refused_is_403_and_the_observer_not_asked() {
    let app = app_with(
        Observer::listening(Play::Frames(vec![tail_frame(&["x"], "c")])),
        true,
    );
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/instance/a1b2c3d4", Some(&cookie)).await;
    rep.assert_error(StatusCode::FORBIDDEN, "session-not-administrator");
    app.session_is_over(&cookie).await;
    app.obs.assert_not_connected("list refused");
}

/// Any other error frame, an unreadable frame, a close with no frame: 502
/// `client-other`, the observer's detail never in the body.
#[tokio::test]
async fn lv4_tail_with_another_error_frame_is_502_client_other() {
    let app = app(Observer::listening(Play::Frames(vec![
        json!({"error": "log-bad-request"}),
    ])));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    rep.assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

#[tokio::test]
async fn lv4_tail_with_an_unreadable_frame_is_502_client_other() {
    let app = app(Observer::listening(Play::Garbage));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    rep.assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

#[tokio::test]
async fn lv4_tail_with_a_close_and_no_frame_is_502_client_other() {
    let app = app(Observer::listening(Play::Close));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    rep.assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

#[tokio::test]
async fn lv4_download_with_an_error_frame_is_502_client_other() {
    let app = app(Observer::listening(Play::Frames(vec![
        json!({"error": "log-bad-request"}),
    ])));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    rep.assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

// ── The 404 ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn lv4_an_instance_not_in_the_list_is_404_log_unknown_and_the_observer_not_asked() {
    let app = app(Observer::listening(Play::Frames(vec![tail_frame(
        &["x"],
        "c",
    )])));
    let cookie = app.sign_in().await;
    for uri in [
        "/api/logs/instance/ffffffff",
        "/api/logs/instance/ffffffff/download",
        "/api/logs/instance/..",
        "/api/logs/instance/a1b2c3d4*",
    ] {
        app.get(uri, Some(&cookie))
            .await
            .assert_error(StatusCode::NOT_FOUND, "log-unknown");
    }
    app.obs.assert_not_connected("unknown instance");
}

#[tokio::test]
async fn lv4_a_log_name_that_is_none_of_the_four_is_404_log_unknown() {
    let app = app(Observer::listening(Play::Frames(vec![tail_frame(
        &["x"],
        "c",
    )])));
    let cookie = app.sign_in().await;
    for uri in [
        "/api/logs/syslog",
        "/api/logs/instance",
        "/api/logs/syslog/download",
    ] {
        app.get(uri, Some(&cookie))
            .await
            .assert_error(StatusCode::NOT_FOUND, "log-unknown");
    }
    app.obs.assert_not_connected("unknown log");
}

// ── Tail ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn lv4_tail_answers_the_observers_lines_in_order_with_its_cursor() {
    let app = app(Observer::listening(Play::Frames(vec![tail_frame(
        &["first", "second", "third"],
        "s=abc;i=9",
    )])));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let doc = rep.json();
    let texts: Vec<&str> = doc["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|l| l["text"].as_str().expect("text"))
        .collect();
    assert_eq!(texts, ["first", "second", "third"]);
    assert_eq!(doc["cursor"], "s=abc;i=9");
}

/// A node whose log is empty: no lines, a null cursor, never an error.
#[tokio::test]
async fn lv4_tail_of_an_empty_log_is_200_with_no_lines() {
    let app = app(Observer::listening(Play::Frames(vec![json!({
        "lines": [], "cursor": null, "truncated": false, "done": true
    })])));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/web", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(rep.json()["lines"], json!([]));
    assert_eq!(rep.json()["cursor"], Value::Null);
}

/// The observer is asked for the last 500 lines of the right log, for the
/// signed-in user, in the observer's own enum.
#[tokio::test]
async fn lv4_tail_asks_the_observer_for_500_lines_of_the_log_as_the_user() {
    let cases: [(&str, Value); 4] = [
        ("/api/logs/manager", json!("manager")),
        ("/api/logs/web", json!("web")),
        ("/api/logs/gateway", json!("gateway")),
        (
            "/api/logs/instance/a1b2c3d4",
            json!({"instance": "a1b2c3d4"}),
        ),
    ];
    for (uri, log) in cases {
        let app = app(Observer::listening(Play::Frames(vec![tail_frame(
            &["x"],
            "c",
        )])));
        let cookie = app.sign_in().await;
        let rep = app.get(uri, Some(&cookie)).await;
        assert_eq!(rep.status, StatusCode::OK, "{uri}: {}", rep.body);
        assert_eq!(
            app.obs.requests(),
            vec![json!({"Tail": {"log": log, "principal": "alice", "lines": 500}})],
            "{uri}"
        );
    }
}

/// An instance id is checked against the list read as the signed-in user.
#[tokio::test]
async fn lv4_an_instance_log_reads_the_list_as_the_signed_in_user() {
    let app = app(Observer::listening(Play::Frames(vec![tail_frame(
        &["x"],
        "c",
    )])));
    let cookie = app.sign_in().await;
    let before = app.connects.load(Ordering::SeqCst);
    app.get("/api/logs/instance/a1b2c3d4", Some(&cookie)).await;
    assert!(
        app.connects.load(Ordering::SeqCst) > before,
        "the instance list was not read"
    );
}

/// `current`: the tail is the user's act, so it moves the idle deadline; two
/// steps just under the timeout stay inside when the tail is read between them.
#[tokio::test]
async fn lv4_tail_moves_the_idle_deadline() {
    let app = app(Observer::listening(Play::Frames(vec![tail_frame(
        &["x"],
        "c",
    )])));
    let cookie = app.sign_in().await;
    app.clock.advance(SHORT);
    assert_eq!(
        app.get("/api/logs/manager", Some(&cookie)).await.status,
        StatusCode::OK
    );
    app.clock.advance(SHORT);
    assert_eq!(
        app.get("/api/logs/manager", Some(&cookie)).await.status,
        StatusCode::OK,
        "the first tail did not move the deadline"
    );
}

#[tokio::test]
async fn lv4_download_moves_the_idle_deadline() {
    let app = app(Observer::listening(Play::Frames(vec![
        json!({"lines": [{"text": "x"}], "cursor": "c", "done": true}),
    ])));
    let cookie = app.sign_in().await;
    app.clock.advance(SHORT);
    assert_eq!(
        app.get("/api/logs/manager/download", Some(&cookie))
            .await
            .status,
        StatusCode::OK
    );
    app.clock.advance(SHORT);
    assert_eq!(
        app.get("/api/logs/manager/download", Some(&cookie))
            .await
            .status,
        StatusCode::OK,
        "the first download did not move the deadline"
    );
}

// ── Download ────────────────────────────────────────────────────────────

fn download_frames(lines: &[String], per_frame: usize) -> Vec<Value> {
    let chunks: Vec<&[String]> = lines.chunks(per_frame).collect();
    let n = chunks.len();
    chunks
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut f = json!({
                "lines": c.iter().map(|t| json!({"text": t})).collect::<Vec<_>>(),
                "cursor": format!("c{i}"),
            });
            if i + 1 == n {
                f["done"] = json!(true);
            }
            f
        })
        .collect()
}

#[tokio::test]
async fn lv4_download_is_plain_text_attachment_no_store_one_line_per_line() {
    let lines: Vec<String> = ["alpha", "beta", "gamma"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let app = app(Observer::listening(Play::Frames(download_frames(
        &lines, 2,
    ))));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(
        rep.header(header::CONTENT_TYPE),
        "text/plain; charset=utf-8"
    );
    let disposition = rep.header(header::CONTENT_DISPOSITION);
    assert!(
        disposition.starts_with("attachment; filename=\"manager-")
            && disposition.ends_with(".log\""),
        "{disposition}"
    );
    assert_eq!(rep.header(header::CACHE_CONTROL), "no-store");
    assert_eq!(rep.body.trim_end_matches('\n'), "alpha\nbeta\ngamma");
}

#[tokio::test]
async fn lv4_download_asks_the_observer_for_10000_lines_as_the_user() {
    let app = app(Observer::listening(Play::Frames(download_frames(
        &["x".to_string()],
        1,
    ))));
    let cookie = app.sign_in().await;
    let rep = app
        .get("/api/logs/instance/a1b2c3d4/download", Some(&cookie))
        .await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(
        app.obs.requests(),
        vec![
            json!({"Tail": {"log": {"instance": "a1b2c3d4"}, "principal": "alice", "lines": 10000}})
        ]
    );
}

/// More than 10 000 lines: the first 10 000 stay, then one last line says the
/// file was cut (its words are the strings file's, not pinned here).
#[tokio::test]
async fn lv4_download_is_cut_at_10000_lines_with_a_last_line_saying_so() {
    let lines: Vec<String> = (0..10_050).map(|i| format!("line {i}")).collect();
    let app = app(Observer::listening(Play::Frames(download_frames(
        &lines, 700,
    ))));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let got: Vec<&str> = rep.body.lines().collect();
    assert_eq!(got.len(), 10_001, "10000 lines and a notice");
    assert_eq!(got[0], "line 50", "the newest lines stay (LV4b)");
    assert_eq!(got[9_999], "line 10049");
    assert!(!got[10_000].starts_with("line "), "{:?}", got[10_000]);
    assert!(!got[10_000].trim().is_empty());
}

/// Past 5 MiB the download is cut too, whichever cap comes first.
#[tokio::test]
async fn lv4_download_is_cut_at_5_mib_with_a_last_line_saying_so() {
    let big = "y".repeat(2_000);
    let lines: Vec<String> = (0..3_000).map(|_| big.clone()).collect(); // 6 MB
    let app = app_with_bound(
        Observer::listening(Play::Frames(download_frames(&lines, 200))),
        LV4C_BOUND,
    );
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK);
    assert!(
        rep.body.len() <= 5 * 1024 * 1024 + 4096,
        "{} bytes",
        rep.body.len()
    );
    let last = rep.body.lines().last().expect("a last line");
    assert!(!last.starts_with("yyyy"), "no notice: {last:?}");
}

// ── Amended (ARCHITECTURE.md, "Amended after the built observer met LV4's tests") ──

const T: u64 = 1_795_166_043;
const T_TEXT: &str = "2026-11-20T09:14:03Z";

/// A line with a time: the bff's tail line carries the UTC text of it, and a
/// line with none carries null.
#[tokio::test]
async fn lv4_tail_formats_a_lines_time_as_utc_text_and_null_stays_null() {
    let app = app(Observer::listening(Play::Frames(vec![json!({
        "lines": [{"text": "timed", "time": T}, {"text": "bare", "time": null}],
        "cursor": "c", "truncated": false, "done": true
    })])));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let doc = rep.json();
    assert_eq!(doc["lines"][0]["time"], T_TEXT);
    assert_eq!(doc["lines"][0]["text"], "timed");
    assert_eq!(doc["lines"][1]["time"], Value::Null);
    assert_eq!(doc["truncated"], false);
}

/// A download line is `<UTC time> <text>`, or the text alone with no time.
#[tokio::test]
async fn lv4_download_prefixes_a_lines_utc_time_and_leaves_a_timeless_line_alone() {
    let app = app(Observer::listening(Play::Frames(vec![json!({
        "lines": [{"text": "timed", "time": T}, {"text": "bare", "time": null}],
        "cursor": "c", "done": true
    })])));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(
        rep.body.trim_end_matches('\n'),
        format!("{T_TEXT} timed\nbare")
    );
}

/// A stream that closes after its first frame, with no `done`, is incomplete:
/// 502 `client-other`, never a short file served as whole.
#[tokio::test]
async fn lv4_download_that_closes_before_done_is_502_client_other() {
    let lines: Vec<String> = (0..400).map(|i| format!("line {i}")).collect();
    let mut frames = download_frames(&lines, 200);
    frames.truncate(1);
    frames[0].as_object_mut().unwrap().remove("done");
    let app = app(Observer::listening(Play::Frames(frames)));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    rep.assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

#[tokio::test]
async fn lv4_tail_that_closes_before_done_is_502_client_other() {
    let mut frame = tail_frame(&["x"], "c");
    frame.as_object_mut().unwrap().remove("done");
    let app = app(Observer::listening(Play::Frames(vec![frame])));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    rep.assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

// ── LV4b ────────────────────────────────────────────────────────────────

/// An instance log's download is named for the instance.
#[tokio::test]
async fn lv4b_an_instance_download_is_named_instance_id() {
    let app = app(Observer::listening(Play::Frames(download_frames(
        &["x".to_string()],
        1,
    ))));
    let cookie = app.sign_in().await;
    let rep = app
        .get("/api/logs/instance/a1b2c3d4/download", Some(&cookie))
        .await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let d = rep.header(header::CONTENT_DISPOSITION);
    assert!(
        d.starts_with("attachment; filename=\"instance-a1b2c3d4-") && d.ends_with(".log\""),
        "{d}"
    );
}

/// Past the byte cap the NEWEST lines stay, the oldest go, and the notice is
/// the last line.
#[tokio::test]
async fn lv4b_the_5_mib_cut_keeps_the_newest_lines_and_ends_with_the_notice() {
    let lines: Vec<String> = (0..3_000)
        .map(|i| format!("{i:05}{}", "y".repeat(1_995)))
        .collect();
    let app = app_with_bound(
        Observer::listening(Play::Frames(download_frames(&lines, 200))),
        LV4C_BOUND,
    );
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK);
    let got: Vec<&str> = rep.body.lines().collect();
    let notice = got[got.len() - 1];
    assert!(
        !notice.starts_with(|c: char| c.is_ascii_digit()),
        "{notice:?}"
    );
    assert!(
        got[got.len() - 2].starts_with("02999"),
        "the newest line was dropped: {:?}",
        &got[got.len() - 2][..5]
    );
    assert!(!got[0].starts_with("00000"), "the oldest line was kept");
}

/// The notice's placeholders carry the caps, so the text cannot drift from
/// `DOWNLOAD_LINES` and `DOWNLOAD_MAX_BYTES`: the strings file holds `{0}` and
/// `{1}` in it, and the served notice has none left over and names the caps.
#[tokio::test]
async fn lv4b_the_cut_notice_is_filled_from_the_caps() {
    let toml = include_str!("../../core/strings/cli.toml");
    let entry = toml
        .lines()
        .find(|l| l.starts_with("log-download-cut"))
        .expect("the key");
    assert!(entry.contains("{0}") && entry.contains("{1}"), "{entry}");
    let lines: Vec<String> = (0..10_050).map(|i| format!("line {i}")).collect();
    let app = app(Observer::listening(Play::Frames(download_frames(
        &lines, 700,
    ))));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    let notice = rep.body.lines().last().expect("a last line");
    assert!(!notice.contains('{'), "{notice:?}");
    assert!(
        notice.contains("10000") || notice.contains("10 000"),
        "{notice:?}"
    );
    assert!(notice.contains("5 MiB"), "{notice:?}");
}

/// The bound covers connect to `done`: an observer that keeps writing a frame
/// every 300 ms never lets the download finish, and the route gives up at its
/// 1 s bound, not when the stream ends. (Green on day one if the coder's
/// whole-call timeout already does this.)
#[tokio::test]
async fn lv4b_a_dripping_observer_is_503_within_about_twice_the_bound() {
    let mut frames = Vec::new();
    for i in 0..20 {
        frames.push(json!({"lines": [{"text": format!("l{i}")}], "cursor": "c"}));
    }
    let obs = Observer::listening(Play::Drip(Duration::from_millis(300), frames));
    let connects = Arc::new(AtomicUsize::new(0));
    let c = connects.clone();
    let connect: Connect = Arc::new(move |_p: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeManager { refuse: false }) as Client)
    });
    let clock = FakeClock(Arc::new(Mutex::new(Instant::now())));
    let router = pai_bff::router_with_observer(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock.clock(),
        [0; 16],
        obs.path.clone(),
        Duration::from_secs(1),
    );
    let app = App {
        router,
        clock,
        connects,
        obs,
    };
    let cookie = app.sign_in().await;
    let started = Instant::now();
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    rep.assert_error(StatusCode::SERVICE_UNAVAILABLE, "log-unavailable");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
}

/// A path in the instance name never reaches the observer.
#[tokio::test]
async fn lv4b_a_path_in_an_instance_name_is_404_log_unknown_and_not_asked() {
    let app = app(Observer::listening(Play::Frames(vec![tail_frame(
        &["x"],
        "c",
    )])));
    let cookie = app.sign_in().await;
    for uri in [
        "/api/logs/instance/../x",
        "/api/logs/instance/a/b",
        "/api/logs/instance/a1b2c3d4/../manager",
        "/api/logs/instance/a/b/download",
    ] {
        let rep = app.get(uri, Some(&cookie)).await;
        assert_eq!(rep.status, StatusCode::NOT_FOUND, "{uri}: {}", rep.body);
        if !rep.body.is_empty() {
            assert_eq!(rep.json()["key"], "log-unknown", "{uri}");
        }
    }
    app.obs.assert_not_connected("a path in the name");
}

// ── LV4c ────────────────────────────────────────────────────────────────

/// The bound of the LV4c download: generous, so a slow debug build is not
/// taken for the route's own limit.
const LV4C_BOUND: Duration = Duration::from_secs(5);

/// The app with the observer bound given, for the tests whose answer is megabytes:
/// the router's short bound is passed under load.
fn app_with_bound(obs: Observer, bound: Duration) -> App {
    let connects = Arc::new(AtomicUsize::new(0));
    let c = connects.clone();
    let connect: Connect = Arc::new(move |_p: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeManager { refuse: false }) as Client)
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

/// The observer sends 800 lines though the screen asks 500: the tail answers
/// the newest 500, in the observer's order.
#[tokio::test]
async fn lv4c_tail_keeps_the_newest_500_of_800_lines_the_observer_sends() {
    let lines: Vec<String> = (0..800).map(|i| format!("line {i}")).collect();
    let app = app(Observer::listening(Play::Frames(download_frames(
        &lines, 200,
    ))));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let texts: Vec<String> = rep.json()["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|l| l["text"].as_str().expect("text").to_string())
        .collect();
    assert_eq!(texts.len(), 500, "the tail holds the screen's 500 lines");
    let want: Vec<String> = (300..800).map(|i| format!("line {i}")).collect();
    assert_eq!(texts, want, "the newest 500, in order");
}

/// The observer sends 30 000 short lines over many frames: the download keeps
/// the newest 10 000 and its last line is the cut notice, answered within the
/// bound. Nothing observable here tells a cap while gathering from a cap after
/// gathering all: only the answer and the time are pinned.
#[tokio::test]
async fn lv4c_download_keeps_the_newest_10000_of_30000_lines_with_the_notice_last() {
    let lines: Vec<String> = (0..30_000).map(|i| format!("{i}")).collect();
    let app = app_with_bound(
        Observer::listening(Play::Frames(download_frames(&lines, 2_000))),
        LV4C_BOUND,
    );
    let cookie = app.sign_in().await;
    let started = Instant::now();
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert!(
        started.elapsed() < LV4C_BOUND,
        "the download took {:?}, past its bound",
        started.elapsed()
    );
    let got: Vec<&str> = rep.body.lines().collect();
    assert_eq!(got.len(), 10_001, "10000 lines and the notice");
    assert_eq!(got[0], "20000", "the oldest kept line is the 20 000th");
    assert_eq!(got[9_999], "29999", "the newest line stays");
    assert!(
        !got[10_000].starts_with(|c: char| c.is_ascii_digit()),
        "the last line is not a data line: {:?}",
        got[10_000]
    );
}

// ── LV8a: one reply holds at most 16 frames and 8 MiB ───────────────────

/// `n` frames of one short line each, the last carrying `done`.
fn n_frames(n: usize) -> Vec<Value> {
    let lines: Vec<String> = (0..n).map(|i| format!("l{i}")).collect();
    download_frames(&lines, 1)
}

/// `n` frames of one ~950 kB line each (under the pipe's 1 MiB frame), the
/// last carrying `done`: 9 of them are past 8 MiB in total.
fn n_big_frames(n: usize) -> Vec<Value> {
    let big = "z".repeat(950_000);
    let lines: Vec<String> = (0..n).map(|_| big.clone()).collect();
    download_frames(&lines, 1)
}

#[tokio::test]
async fn lv8a_tail_with_17_frames_is_502_client_other() {
    let app = app(Observer::listening(Play::Frames(n_frames(17))));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    rep.assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

#[tokio::test]
async fn lv8a_tail_with_frames_past_8_mib_is_502_client_other() {
    let app = app_with_bound(
        Observer::listening(Play::Frames(n_big_frames(9))),
        LV4C_BOUND,
    );
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    rep.assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

/// Guard: exactly 16 small frames still answer, every line kept.
#[tokio::test]
async fn lv8a_tail_with_exactly_16_frames_is_200_with_every_line() {
    let app = app(Observer::listening(Play::Frames(n_frames(16))));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let doc = rep.json();
    let texts: Vec<String> = doc["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|l| l["text"].as_str().expect("text").to_string())
        .collect();
    let want: Vec<String> = (0..16).map(|i| format!("l{i}")).collect();
    assert_eq!(texts, want);
}

#[tokio::test]
async fn lv8a_download_with_17_frames_is_502_client_other() {
    let app = app(Observer::listening(Play::Frames(n_frames(17))));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    rep.assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

#[tokio::test]
async fn lv8a_download_with_frames_past_8_mib_is_502_client_other() {
    let app = app_with_bound(
        Observer::listening(Play::Frames(n_big_frames(9))),
        LV4C_BOUND,
    );
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    rep.assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

/// Guard: exactly 16 small frames still download, every line kept.
#[tokio::test]
async fn lv8a_download_with_exactly_16_frames_is_200_with_every_line() {
    let app = app(Observer::listening(Play::Frames(n_frames(16))));
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let want: Vec<String> = (0..16).map(|i| format!("l{i}")).collect();
    assert_eq!(rep.body.lines().collect::<Vec<_>>(), want);
}

/// Nine frames whose bytes total just under the 8 MiB one reply may gather.
fn frames_just_under_8_mib() -> Vec<Value> {
    let line = "z".repeat(931_000);
    let lines: Vec<String> = (0..9).map(|_| line.clone()).collect();
    let frames = download_frames(&lines, 1);
    let total: usize = frames.iter().map(|f| f.to_string().len()).sum();
    let cap = 8 * 1024 * 1024;
    assert!(total <= cap && total > cap - 16 * 1024, "{total}");
    frames
}

#[tokio::test]
async fn lv8a_tail_with_frames_just_under_8_mib_is_200_with_every_line() {
    let app = app_with_bound(
        Observer::listening(Play::Frames(frames_just_under_8_mib())),
        LV4C_BOUND,
    );
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK);
    assert_eq!(rep.json()["lines"].as_array().expect("lines").len(), 9);
}

#[tokio::test]
async fn lv8a_download_with_frames_just_under_8_mib_is_200_cut_to_the_file_cap() {
    let app = app_with_bound(
        Observer::listening(Play::Frames(frames_just_under_8_mib())),
        LV4C_BOUND,
    );
    let cookie = app.sign_in().await;
    let rep = app.get("/api/logs/manager/download", Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK);
    // Five of the nine lines fit the 5 MiB file, and the notice says so.
    let got: Vec<&str> = rep.body.lines().collect();
    assert_eq!(got.len(), 6, "five lines and the notice");
    assert!(got[..5]
        .iter()
        .all(|l| l.len() == 931_000 && l.starts_with('z')));
    let notice = got[5];
    assert!(!notice.starts_with('z'), "{notice:?}");
    assert!(notice.contains("5 MiB"), "{notice:?}");
}
