#![cfg(unix)]
//! LT3: `GET /api/gateway/traffic`, the gateway's live traffic as SSE
//! (`ARCHITECTURE.md`, "The live traffic of each path (LT)", (3)), through the
//! router with a fake manager, a fake authenticator, the FAKE session clock, a
//! scripted fake gateway and, for the shared session places, a fake observer.
//! No fixed sleeps: every wait is for an event, with a bound.
//!
//! Assumed where the design is silent: a row or speed of a gateway whose
//! `backend` is `null` has `engine` and `id` `null`; a value of the wrong type
//! in a known field does not reach the page.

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
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(500);
const DEADLINE: Duration = Duration::from_secs(10);
const CLIENT: &str = "127.0.0.1:51222";
const TRAFFIC: &str = "/api/gateway/traffic";
const LOG: &str = "/api/logs/manager/stream";

// ── The fakes ───────────────────────────────────────────────────────────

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

/// `alice` and `root` are members; `bob` has the right password and is not.
struct FakeAuth;

impl Authenticator for FakeAuth {
    fn authenticate(&self, user: &str, password: &str) -> Result<Identity, AuthError> {
        if password != "correct horse" {
            return Err(AuthError::BadCredentials);
        }
        match user {
            "alice" | "root" | "carol" => Ok(Identity {
                user: user.to_string(),
            }),
            "bob" => Err(AuthError::NotAdministrator),
            _ => Err(AuthError::BadCredentials),
        }
    }
}

struct FakeClock(Arc<Mutex<Instant>>);

impl FakeClock {
    fn advance(&self, by: Duration) {
        *self.0.lock().unwrap() += by;
    }
}

#[derive(Clone)]
enum Play {
    /// Writes each frame the test sends.
    Scripted(Arc<Mutex<Receiver<Option<Value>>>>),
    /// One frame, then quiet until the bff closes.
    Held,
    /// One frame, then the connection stays open whatever happens.
    Reply(Value),
    /// Reads the request and never answers.
    Silent,
    Garbage,
}

/// A fake of the gateway's admin socket (or, for the log streams, of the
/// observer's): one request per connection, in the manager pipe's framing.
struct Socket {
    _dir: tempfile::TempDir,
    path: PathBuf,
    requests: Arc<Mutex<Vec<Value>>>,
    accepted: Arc<AtomicUsize>,
    closed: Arc<AtomicUsize>,
    written: Arc<AtomicUsize>,
}

impl Socket {
    fn absent() -> Socket {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("admin.sock");
        Socket {
            _dir: dir,
            path,
            requests: Arc::default(),
            accepted: Arc::default(),
            closed: Arc::default(),
            written: Arc::default(),
        }
    }

    fn listening(play: Play) -> Socket {
        let s = Socket::absent();
        let listener = UnixListener::bind(&s.path).expect("bind");
        let (requests, accepted) = (s.requests.clone(), s.accepted.clone());
        let (closed, written) = (s.closed.clone(), s.written.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                accepted.fetch_add(1, Ordering::SeqCst);
                let (requests, play) = (requests.clone(), play.clone());
                let (closed, written) = (closed.clone(), written.clone());
                std::thread::spawn(move || {
                    let Ok(Some(body)) = read_frame(&mut stream) else {
                        return;
                    };
                    requests
                        .lock()
                        .unwrap()
                        .push(serde_json::from_slice(&body).expect("a JSON request"));
                    let put = |stream: &mut std::os::unix::net::UnixStream, v: &Value| {
                        let ok = write_frame(stream, v.to_string().as_bytes()).is_ok();
                        written.fetch_add(usize::from(ok), Ordering::SeqCst);
                        ok
                    };
                    let wait_close = |stream: &mut std::os::unix::net::UnixStream| {
                        while matches!(stream.read(&mut [0u8; 64]), Ok(n) if n > 0) {}
                    };
                    match play {
                        Play::Scripted(rx) => loop {
                            let next = rx.lock().unwrap().recv();
                            match next {
                                Ok(Some(frame)) => {
                                    if !put(&mut stream, &frame) {
                                        break;
                                    }
                                }
                                _ => break,
                            }
                        },
                        Play::Held => {
                            let first = if requests
                                .lock()
                                .unwrap()
                                .last()
                                .is_some_and(|r| r.get("Follow").is_some())
                            {
                                json!({"lines": [{"time": 1, "text": "x"}], "cursor": "c1"})
                            } else {
                                frame(1)
                            };
                            if put(&mut stream, &first) {
                                wait_close(&mut stream);
                            }
                        }
                        Play::Reply(v) => {
                            put(&mut stream, &v);
                            wait_close(&mut stream);
                        }
                        Play::Silent => wait_close(&mut stream),
                        Play::Garbage => {
                            let _ = write_frame(&mut stream, b"not json {");
                        }
                    }
                    closed.fetch_add(1, Ordering::SeqCst);
                });
            }
        });
        s
    }

    fn connections(&self) -> usize {
        self.accepted.load(Ordering::SeqCst)
    }
}

struct Script(Sender<Option<Value>>);

impl Script {
    fn send(&self, frame: Value) {
        self.0.send(Some(frame)).expect("gateway thread");
    }
    fn close(&self) {
        self.0.send(None).expect("gateway thread");
    }
}

fn scripted() -> (Socket, Script) {
    let (tx, rx) = channel();
    (
        Socket::listening(Play::Scripted(Arc::new(Mutex::new(rx)))),
        Script(tx),
    )
}

/// One row, `sent` telling one frame from another.
fn frame(sent: u64) -> Value {
    json!({"traffic": [{
        "path": "/v1/chat/completions", "model": "Swift", "backend": "strata-0f902a3d",
        "queued": 0, "receiving": 0, "held": 0, "reading": 1, "working": 0, "answering": 2,
        "sent": sent, "answered": 40,
    }], "engines": []})
}

async fn until(what: &str, cond: impl Fn() -> bool) {
    let deadline = Instant::now() + DEADLINE;
    while !cond() {
        assert!(Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

// ── The app and the stream ──────────────────────────────────────────────

struct App {
    router: Router,
    clock: FakeClock,
    connects: Arc<AtomicUsize>,
    gw: Socket,
    obs: Socket,
}

fn router(connect: Connect, clock: pai_bff::session::Clock, gw: PathBuf, obs: PathBuf) -> Router {
    pai_bff::router_with_gateway_and_observer(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock,
        [0; 16],
        gw,
        obs,
    )
}

fn app(gw: Socket) -> App {
    let obs = Socket::listening(Play::Held);
    let connects = Arc::new(AtomicUsize::new(0));
    let c = connects.clone();
    let connect: Connect = Arc::new(move |_: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeManager) as Client)
    });
    let now = Arc::new(Mutex::new(Instant::now()));
    let read = now.clone();
    App {
        router: router(
            connect,
            Arc::new(move || *read.lock().unwrap()),
            gw.path.clone(),
            obs.path.clone(),
        ),
        clock: FakeClock(now),
        connects,
        gw,
        obs,
    }
}

struct Opened {
    status: StatusCode,
    headers: HeaderMap,
    body: Body,
}

impl Opened {
    async fn assert_error(self, status: StatusCode, key: &str) {
        assert_eq!(self.status, status, "want {key}");
        let bytes = tokio::time::timeout(DEADLINE, self.body.collect())
            .await
            .expect("body in time")
            .expect("body")
            .to_bytes();
        let v: Value =
            serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("not JSON ({e}): {bytes:?}"));
        assert_eq!(v, json!({ "key": key, "args": [] }));
    }

    fn events(self) -> Events {
        assert_eq!(self.status, StatusCode::OK, "stream status");
        Events {
            body: self.body,
            buf: String::new(),
        }
    }
}

struct Events {
    body: Body,
    buf: String,
}

impl Events {
    /// The next SSE block, `None` when the body ended; bounded.
    async fn block(&mut self) -> Option<String> {
        loop {
            if let Some(at) = self.buf.find("\n\n") {
                return Some(self.buf.drain(..at + 2).collect());
            }
            let next = tokio::time::timeout(DEADLINE, self.body.frame())
                .await
                .expect("a block or the end of the stream, in time");
            match next {
                Some(Ok(frame)) => {
                    if let Ok(data) = frame.into_data() {
                        self.buf.push_str(&String::from_utf8_lossy(&data));
                    }
                }
                _ => return None,
            }
        }
    }

    /// The data of the next `traffic` event, comments skipped.
    async fn traffic(&mut self) -> Option<Value> {
        while let Some(block) = self.block().await {
            if block.starts_with(':') {
                continue;
            }
            assert!(
                block.lines().any(|l| l == "event: traffic"),
                "not a traffic event: {block}"
            );
            let data: String = block
                .lines()
                .filter_map(|l| l.strip_prefix("data:"))
                .collect();
            return Some(serde_json::from_str(&data).expect("data is JSON"));
        }
        None
    }

    async fn ended(&mut self, why: &str) {
        let next = self.traffic().await;
        assert_eq!(next, None, "{why}: the stream goes on");
    }
}

impl App {
    async fn request(&self, method: Method, uri: &str, cookie: Option<&str>, body: Body) -> Opened {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let mut request = builder.body(body).expect("request");
        request
            .extensions_mut()
            .insert(ConnectInfo(CLIENT.parse::<SocketAddr>().expect("address")));
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .unwrap_or_else(|_| panic!("no answer to {uri}"))
            .expect("infallible");
        Opened {
            status: response.status(),
            headers: response.headers().clone(),
            body: response.into_body(),
        }
    }

    async fn get(&self, uri: &str, cookie: Option<&str>) -> Opened {
        self.request(Method::GET, uri, cookie, Body::empty()).await
    }

    async fn sign_in_as(&self, user: &str) -> Opened {
        let body = json!({ "username": user, "password": "correct horse" }).to_string();
        self.request(Method::POST, "/api/session", None, Body::from(body))
            .await
    }

    async fn sign_in_cookie(&self, user: &str) -> String {
        let opened = self.sign_in_as(user).await;
        assert_eq!(opened.status, StatusCode::OK);
        opened.headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string()
    }

    async fn sign_in(&self) -> String {
        self.sign_in_cookie("alice").await
    }
}

/// A signed-in stream whose first frame has been read.
async fn opened() -> (App, Script, String, Events) {
    let (gw, script) = scripted();
    let app = app(gw);
    let cookie = app.sign_in().await;
    script.send(frame(1));
    let mut events = app.get(TRAFFIC, Some(&cookie)).await.events();
    events.traffic().await.expect("the first frame");
    (app, script, cookie, events)
}

// ── Who may watch, and for how long ─────────────────────────────────────

#[tokio::test]
async fn lt3_no_session_is_401_and_the_gateway_is_not_connected() {
    let (gw, _script) = scripted();
    let app = app(gw);
    for cookie in [None, Some("pai_session=forged")] {
        app.get(TRAFFIC, cookie)
            .await
            .assert_error(StatusCode::UNAUTHORIZED, "session-required")
            .await;
    }
    assert_eq!(app.gw.connections(), 0);
}

#[tokio::test]
async fn lt3_a_user_outside_the_group_gets_no_session_and_no_stream() {
    let (gw, _script) = scripted();
    let app = app(gw);
    let refused = app.sign_in_as("bob").await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert!(!refused.headers.contains_key(header::SET_COOKIE));
    app.get(TRAFFIC, None)
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required")
        .await;
    assert_eq!(app.gw.connections(), 0);
}

#[tokio::test]
async fn lt3_a_sign_out_ends_the_stream_at_the_next_heartbeat() {
    let (app, script, cookie, mut events) = opened().await;
    app.request(Method::DELETE, "/api/session", Some(&cookie), Body::empty())
        .await;
    script.send(json!({"heartbeat": true}));
    let block = events.block().await;
    assert_eq!(block, None, "a signed-out stream still writes");
}

#[tokio::test]
async fn lt3_a_frame_after_the_sign_out_is_not_sent() {
    let (app, script, cookie, mut events) = opened().await;
    app.request(Method::DELETE, "/api/session", Some(&cookie), Body::empty())
        .await;
    script.send(frame(2));
    events.ended("signed out").await;
}

#[tokio::test]
async fn lt3_the_stream_never_renews_the_session_and_ends_at_the_idle_limit() {
    let (gw, script) = scripted();
    let app = app(gw);
    let cookie = app.sign_in().await;
    app.clock.advance(Duration::from_secs(29 * 60));
    script.send(frame(1));
    let mut events = app.get(TRAFFIC, Some(&cookie)).await.events();
    events.traffic().await.expect("the first frame");
    script.send(frame(2));
    events.traffic().await.expect("inside the window");
    // 31 minutes since the sign-in, 2 since the open and the frames.
    app.clock.advance(Duration::from_secs(2 * 60));
    script.send(frame(3));
    events.ended("31 minutes idle").await;
    app.get("/api/session", Some(&cookie))
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required")
        .await;
}

// ── The places ──────────────────────────────────────────────────────────

#[tokio::test]
async fn lt3_two_logs_and_two_traffic_streams_fill_a_sessions_four() {
    let app = app(Socket::listening(Play::Held));
    let cookie = app.sign_in().await;
    let mut open = Vec::new();
    for uri in [LOG, LOG, TRAFFIC, TRAFFIC] {
        let opened = app.get(uri, Some(&cookie)).await;
        assert_eq!(opened.status, StatusCode::OK, "{uri} number {}", open.len());
        open.push(opened);
    }
    let asked = (app.gw.connections(), app.obs.connections());
    app.get(TRAFFIC, Some(&cookie))
        .await
        .assert_error(StatusCode::TOO_MANY_REQUESTS, "gateway-traffic-full")
        .await;
    app.get(LOG, Some(&cookie))
        .await
        .assert_error(StatusCode::TOO_MANY_REQUESTS, "log-streams-full")
        .await;
    assert_eq!(
        (app.gw.connections(), app.obs.connections()),
        asked,
        "a refused stream connected"
    );
    // A closed log window frees a place for traffic.
    drop(open.remove(0));
    until("the log's upstream closed", || {
        app.obs.closed.load(Ordering::SeqCst) >= 1
    })
    .await;
    let again = app.get(TRAFFIC, Some(&cookie)).await;
    assert_eq!(again.status, StatusCode::OK);
}

#[tokio::test]
async fn lt3_a_client_that_goes_away_frees_its_place_with_no_traffic() {
    let app = app(Socket::listening(Play::Held));
    let cookie = app.sign_in().await;
    let mut open = Vec::new();
    for _ in 0..4 {
        let opened = app.get(TRAFFIC, Some(&cookie)).await;
        assert_eq!(opened.status, StatusCode::OK);
        open.push(opened);
    }
    drop(open.pop());
    until("the gateway connection closed", || {
        app.gw.closed.load(Ordering::SeqCst) == 1
    })
    .await;
    let again = app.get(TRAFFIC, Some(&cookie)).await;
    assert_eq!(again.status, StatusCode::OK);
}

#[tokio::test]
async fn lt3_a_ninth_stream_of_the_bff_is_429() {
    let app = app(Socket::listening(Play::Held));
    let mut open = Vec::new();
    for user in ["alice", "root"] {
        let cookie = app.sign_in_cookie(user).await;
        for n in 0..4 {
            let opened = app.get(TRAFFIC, Some(&cookie)).await;
            assert_eq!(opened.status, StatusCode::OK, "{user} number {n}");
            open.push(opened);
        }
    }
    let cookie = app.sign_in_cookie("carol").await;
    let asked = app.gw.connections();
    app.get(TRAFFIC, Some(&cookie))
        .await
        .assert_error(StatusCode::TOO_MANY_REQUESTS, "gateway-traffic-full")
        .await;
    assert_eq!(app.gw.connections(), asked, "a refused stream connected");
}

// ── When the gateway is not there, older or wrong ───────────────────────

#[tokio::test]
async fn lt3_no_socket_is_503_gateway_unreachable() {
    let app = app(Socket::absent());
    let cookie = app.sign_in().await;
    app.get(TRAFFIC, Some(&cookie))
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "gateway-unreachable")
        .await;
}

#[tokio::test]
async fn lt3_no_first_frame_in_time_or_traffic_full_is_503() {
    for play in [
        Play::Silent,
        Play::Reply(json!({"error": "traffic-full", "done": true})),
    ] {
        let app = app(Socket::listening(play));
        let cookie = app.sign_in().await;
        app.get(TRAFFIC, Some(&cookie))
            .await
            .assert_error(StatusCode::SERVICE_UNAVAILABLE, "gateway-unreachable")
            .await;
    }
}

#[tokio::test]
async fn lt3_an_older_gateway_is_422_unsupported() {
    let app = app(Socket::listening(Play::Reply(
        json!({"error": "unknown-read", "done": true}),
    )));
    let cookie = app.sign_in().await;
    app.get(TRAFFIC, Some(&cookie))
        .await
        .assert_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "gateway-traffic-unsupported",
        )
        .await;
}

#[tokio::test]
async fn lt3_a_first_frame_of_another_shape_is_502() {
    for play in [
        Play::Garbage,
        Play::Reply(json!({"hello": "world"})),
        Play::Reply(json!({"traffic": "all"})),
    ] {
        let app = app(Socket::listening(play));
        let cookie = app.sign_in().await;
        app.get(TRAFFIC, Some(&cookie))
            .await
            .assert_error(StatusCode::BAD_GATEWAY, "client-other")
            .await;
    }
}

#[tokio::test]
async fn lt3_a_lost_gateway_ends_the_stream() {
    let (_app, script, _cookie, mut events) = opened().await;
    script.close();
    events.ended("the gateway closed").await;
}

// ── The frames ──────────────────────────────────────────────────────────

#[tokio::test]
async fn lt3_the_stream_asks_for_traffic_only_and_sends_each_frame_within_a_second() {
    let (gw, script) = scripted();
    let app = app(gw);
    let cookie = app.sign_in().await;
    let asked = app.connects.load(Ordering::SeqCst);
    script.send(frame(1));
    let opened = app.get(TRAFFIC, Some(&cookie)).await;
    assert_eq!(opened.status, StatusCode::OK);
    let kind = opened.headers[header::CONTENT_TYPE].to_str().unwrap();
    assert!(kind.starts_with("text/event-stream"), "{kind}");
    let mut events = opened.events();
    events.traffic().await.expect("the first frame");
    let sent = Instant::now();
    script.send(frame(7));
    let next = events.traffic().await.expect("the second frame");
    assert!(sent.elapsed() < Duration::from_secs(1), "late frame");
    assert_eq!(next["traffic"][0]["sent"], json!(7));
    assert_eq!(
        *app.gw.requests.lock().unwrap(),
        [json!({"read": "traffic"})]
    );
    assert_eq!(app.connects.load(Ordering::SeqCst), asked, "manager asked");
}

#[tokio::test]
async fn lt3_a_heartbeat_is_an_sse_comment() {
    let (_app, script, _cookie, mut events) = opened().await;
    script.send(json!({"heartbeat": true}));
    let block = events.block().await.expect("a block");
    assert!(block.starts_with(':'), "{block}");
}

#[tokio::test]
async fn lt3_only_the_known_fields_pass_with_backend_as_engine_and_id() {
    let secret = "sk-SECRET";
    let row = |backend: Value| {
        json!({
            "path": "/v1/chat/completions", "model": "Swift", "backend": backend,
            "queued": 1, "receiving": 2, "held": 3, "reading": 4, "working": 5,
            "answering": 6, "sent": 7, "answered": 8,
            "key": secret, "client": secret,
        })
    };
    let (gw, script) = scripted();
    let app = app(gw);
    let cookie = app.sign_in().await;
    script.send(json!({
        "traffic": [
            row(json!("llama.cpp-a1a1a1a1")),
            row(Value::Null),
            row(json!("other-thing")),
            row(json!("strata-")),
        ],
        "engines": [
            {"backend": "strata-0f902a3d", "model": "Swift", "readingRate": null,
             "answeringRate": 41.5, "lastReadingRate": 0, "lastAnsweringRate": 44.0,
             "address": secret},
            {"backend": "nonsense", "model": "Swift", "answeringRate": 1.0},
        ],
        "prompt": secret,
    }));
    let mut events = app.get(TRAFFIC, Some(&cookie)).await.events();
    let got = events.traffic().await.expect("a frame");
    let out = |engine: Value, id: Value| {
        json!({
            "path": "/v1/chat/completions", "model": "Swift", "engine": engine, "id": id,
            "queued": 1, "receiving": 2, "held": 3, "reading": 4, "working": 5,
            "answering": 6, "sent": 7, "answered": 8,
        })
    };
    assert_eq!(
        got,
        json!({
            "traffic": [
                out(json!("llama.cpp"), json!("a1a1a1a1")),
                out(Value::Null, Value::Null),
            ],
            "engines": [{
                "engine": "strata", "id": "0f902a3d", "model": "Swift",
                "readingRate": null, "answeringRate": 41.5,
                "lastReadingRate": 0.0, "lastAnsweringRate": 44.0,
                "promptRead": null, "promptTotal": null, "written": null,
            }],
        })
    );
}

#[tokio::test]
async fn lt3_a_rate_that_is_not_a_number_of_zero_or_more_is_null() {
    let (gw, script) = scripted();
    let app = app(gw);
    let cookie = app.sign_in().await;
    script.send(json!({"traffic": [], "engines": [{
        "backend": "strata-0f902a3d", "model": "Swift", "readingRate": -1,
        "answeringRate": "sk-SECRET", "lastReadingRate": {"a": 1}, "lastAnsweringRate": 3.5,
    }]}));
    let mut events = app.get(TRAFFIC, Some(&cookie)).await.events();
    let got = events.traffic().await.expect("a frame");
    assert_eq!(
        got["engines"][0],
        json!({
            "engine": "strata", "id": "0f902a3d", "model": "Swift", "readingRate": null,
            "answeringRate": null, "lastReadingRate": null, "lastAnsweringRate": 3.5,
            "promptRead": null, "promptTotal": null, "written": null,
        })
    );
}

/// LT6a: the three counts pass as whole numbers only; anything else, or no
/// field at all (an older gateway), is `null`.
#[tokio::test]
async fn lt6a_the_counts_pass_as_whole_numbers_and_nothing_else() {
    let (gw, script) = scripted();
    let app = app(gw);
    let cookie = app.sign_in().await;
    let item = |model: &str, counts: Value| {
        let mut item = json!({"backend": "strata-0f902a3d", "model": model});
        for (key, value) in counts.as_object().expect("an object") {
            item[key] = value.clone();
        }
        item
    };
    script.send(json!({"traffic": [], "engines": [
        item("good", json!({"promptRead": 0, "promptTotal": 9000, "written": 41})),
        item("bad", json!({"promptRead": "sk-SECRET", "promptTotal": -1, "written": 1.5})),
        item("older", json!({})),
    ]}));
    let mut events = app.get(TRAFFIC, Some(&cookie)).await.events();
    let got = events.traffic().await.expect("a frame");
    let counts: Vec<Value> = got["engines"]
        .as_array()
        .expect("engines")
        .iter()
        .map(|e| {
            let e = e.as_object().expect("an entry");
            // `get`, so a field left out is not taken for a `null` one.
            json!([e.get("promptRead"), e.get("promptTotal"), e.get("written")])
        })
        .collect();
    assert_eq!(
        counts,
        [
            json!([0, 9000, 41]),
            json!([null, null, null]),
            json!([null, null, null])
        ],
        "{got}"
    );
    assert!(!got.to_string().contains("SECRET"), "{got}");
}

#[tokio::test]
async fn lt3_a_value_of_the_wrong_type_in_a_known_field_does_not_pass() {
    let (gw, script) = scripted();
    let app = app(gw);
    let cookie = app.sign_in().await;
    let mut first = frame(1);
    first["traffic"][0]["queued"] = json!("sk-SECRET");
    first["traffic"][0]["model"] = json!({"prompt": "sk-SECRET"});
    script.send(first);
    let mut events = app.get(TRAFFIC, Some(&cookie)).await.events();
    let got = events.traffic().await.expect("a frame").to_string();
    assert!(!got.contains("SECRET"), "{got}");
}

#[tokio::test]
async fn lt3_an_item_that_is_not_an_object_is_dropped() {
    let (gw, script) = scripted();
    let app = app(gw);
    let cookie = app.sign_in().await;
    let mut first = frame(1);
    let good = first["traffic"][0].clone();
    first["traffic"] = json!([0, "x", null, [], good]);
    first["engines"] = json!([0, null, {
        "backend": "strata-0f902a3d", "model": "Swift", "answeringRate": 1.5,
    }]);
    script.send(first);
    let mut events = app.get(TRAFFIC, Some(&cookie)).await.events();
    let got = events.traffic().await.expect("a frame");
    assert_eq!(got["traffic"].as_array().unwrap().len(), 1, "{got}");
    assert_eq!(got["traffic"][0]["model"], json!("Swift"));
    assert_eq!(got["engines"].as_array().unwrap().len(), 1, "{got}");
    assert_eq!(got["engines"][0]["answeringRate"], json!(1.5));
}

#[tokio::test]
async fn lt3_a_gateway_that_gives_no_speeds_is_engines_null() {
    let (gw, script) = scripted();
    let app = app(gw);
    let cookie = app.sign_in().await;
    script.send(json!({"traffic": []}));
    let mut events = app.get(TRAFFIC, Some(&cookie)).await.events();
    let got = events.traffic().await.expect("a frame");
    assert_eq!(got, json!({"traffic": [], "engines": null}));
}

#[tokio::test]
async fn lt3_a_slow_reader_gets_the_newest_frame_not_a_backlog() {
    let (app, script, _cookie, mut events) = opened().await;
    // Large frames: the fake cannot write them all unless the bff keeps reading
    // while nobody reads the body.
    let pad = "x".repeat(64 * 1024);
    for sent in 2..=101 {
        let mut next = frame(sent);
        next["pad"] = json!(pad);
        script.send(next);
    }
    until("the bff read the frames", || {
        app.gw.written.load(Ordering::SeqCst) == 101
    })
    .await;
    let mut seen = 0;
    loop {
        seen += 1;
        let got = events.traffic().await.expect("the newest frame");
        if got["traffic"][0]["sent"] == json!(101) {
            break;
        }
    }
    // The newest, after at most the frames still in the socket's buffer.
    assert!(seen <= 8, "{seen} events: a backlog was kept");
}

// ── A stop ends it ──────────────────────────────────────────────────────

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn read_until(stream: &mut TcpStream, done: impl Fn(&str) -> bool, what: &str) -> String {
    let deadline = Instant::now() + DEADLINE;
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "{what}: not in time, got {}",
            String::from_utf8_lossy(&out)
        );
        stream.set_read_timeout(Some(left)).unwrap();
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&chunk[..n]),
            Err(e) => assert!(
                matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ),
                "{what}: {e}"
            ),
        }
        if done(&String::from_utf8_lossy(&out)) {
            break;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn connect_to(port: u16) -> TcpStream {
    let deadline = Instant::now() + DEADLINE;
    loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(stream) => return stream,
            Err(e) => assert!(Instant::now() < deadline, "nothing listens: {e}"),
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn lt3_a_stop_ends_an_open_stream_at_once() {
    let gw = Socket::listening(Play::Held);
    let (path, port) = (gw.path.clone(), free_port());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let serving = std::thread::spawn(move || {
        let stopped = async {
            let _ = stopped.await;
        };
        // A grace longer than the test's bound: only the stop can end it.
        pai_bff::serve::serve_with(
            SocketAddr::from(([127, 0, 0, 1], port)),
            stopped,
            DEADLINE * 3,
            || {
                let connect: Connect =
                    Arc::new(|_: Option<&str>| Ok(Box::new(FakeManager) as Client));
                Ok(router(
                    connect,
                    Arc::new(Instant::now),
                    path.clone(),
                    path.clone(),
                ))
            },
        )
    });
    let json = json!({ "username": "alice", "password": "correct horse" }).to_string();
    let mut sign_in = connect_to(port);
    write!(
        sign_in,
        "POST /api/session HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{json}",
        json.len()
    )
    .unwrap();
    let answer = read_until(&mut sign_in, |_| false, "sign-in");
    let cookie = answer
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .and_then(|c| c.split(';').next())
        .expect("a cookie");
    let mut stream = connect_to(port);
    write!(
        stream,
        "GET {TRAFFIC} HTTP/1.1\r\nHost: localhost:{port}\r\nCookie: {cookie}\r\n\r\n"
    )
    .unwrap();
    let head = read_until(
        &mut stream,
        |t| t.contains("event: traffic"),
        "the first frame",
    );
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    stop.send(()).expect("serving");
    let rest = read_until(&mut stream, |t| t.ends_with("0\r\n\r\n"), "the body's end");
    assert!(rest.ends_with("0\r\n\r\n"), "the body was cut: {rest:?}");
    let deadline = Instant::now() + DEADLINE;
    while !serving.is_finished() {
        assert!(Instant::now() < deadline, "still serving after the stop");
        std::thread::sleep(Duration::from_millis(5));
    }
    serving.join().unwrap().expect("a clean stop");
}
