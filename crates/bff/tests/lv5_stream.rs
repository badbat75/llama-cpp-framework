#![cfg(unix)]
//! LV5: the log screen's live stream (`ARCHITECTURE.md` "LV: the log screen,
//! read by a small observer service", "The bff: routes, follow, download"),
//! `GET /api/logs/{log}/stream` over SSE, through `pai_bff::router_with_stream`
//! with a fake manager, a fake authenticator, the FAKE session clock and a
//! scripted fake observer (a `UnixListener` that plays the frames the test
//! pushes, one at a time). Never a journal, never a sleep: the test waits for
//! an event with a bound, and moves time by the fake clock.
//!
//! The contract pinned here (the design, with the assumptions marked):
//! - The stream is opened with `peeked` (the idle deadline does not move) and
//!   `alive(id)` is asked before each batch goes out and at each observer
//!   `{"heartbeat": true}` frame (ASSUMED: the 15 s mark is the observer's,
//!   the bff checks and writes an SSE comment when that frame arrives).
//! - `text/event-stream`; `event: lines` with `id:` the batch's last cursor and
//!   `data:` `{"lines": [{"time", "text"}]}` (ASSUMED: the tail's line shape);
//!   `event: gap` ahead of the lines when a batch held more than the stream's
//!   buffer and the oldest were dropped (ASSUMED order).
//! - The observer is asked `{"Follow": {"log", "principal", "after"}}`, `after`
//!   the `Last-Event-ID` header or `null`; a cursor over 512 bytes or off
//!   `[A-Za-z0-9=;_-]` is 400 `log-bad-cursor` with the observer untouched
//!   (ASSUMED: the bff checks it itself), and the observer's own
//!   `log-bad-cursor` first frame is 400 too.
//! - 4 streams per session and 12 per bff, the next 429 `log-streams-full`
//!   (ASSUMED key for both caps), freed when the stream is dropped.
//! - A manager 403 (the instance list) or the observer's `not-authorized`
//!   (first frame or mid-stream) is 403 `session-not-administrator` / the end
//!   of the stream, and the session ends.
//! - A first frame is read before the 200 is sent (ASSUMED: so an error frame
//!   can be a status); tests queue a real first frame before opening.

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
mod hermetic;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect, StreamTuning};
use pai_core::client::pipe::{read_frame, write_frame};
use pai_core::client::{ClientError, InstanceInfo, InstanceState, ManagerClient, ManagerFile};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(200);
const OBSERVER_TIMEOUT: Duration = Duration::from_millis(300);
/// The bound every wait has; a test that reaches it is red, not slow.
const DEADLINE: Duration = Duration::from_secs(10);
const CLIENT: &str = "127.0.0.1:51005";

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
    gate: Option<Gate>,
}

/// Holds `instances` until the test releases it: `entered` says a call is in.
#[derive(Clone)]
struct Gate {
    entered: Sender<()>,
    release: Arc<Mutex<Receiver<()>>>,
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec!["a1b2c3d4".into()])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Active)
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        if let Some(gate) = &self.gate {
            let _ = gate.entered.send(());
            let _ = gate.release.lock().unwrap().recv_timeout(DEADLINE);
        }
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
enum Mode {
    /// Write each frame the test sends, close on `None`.
    Scripted(Arc<Mutex<Receiver<Option<Value>>>>),
    /// Write one lines frame, then hold until the bff closes.
    Held,
    /// One lines frame, then a heartbeat frame each 20 ms until the bff closes.
    Beating,
    /// Large lines frames without end; the flag says a write found no room.
    Flood(Arc<AtomicBool>),
}

/// Writes frames until the peer is gone, raising `stalled` once a write has
/// waited for room: nothing takes the stream's bytes any more.
fn flood(stream: &mut std::os::unix::net::UnixStream, stalled: &AtomicBool) {
    let text = "x".repeat(4096);
    let body = lines_frame(&[text.as_str(); 16], "f1").to_string();
    let mut wire = (body.len() as u32).to_le_bytes().to_vec();
    wire.extend_from_slice(body.as_bytes());
    let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
    loop {
        let mut at = 0;
        while at < wire.len() {
            match stream.write(&wire[at..]) {
                Ok(n) => at += n,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    stalled.store(true, Ordering::SeqCst)
                }
                Err(_) => return,
            }
        }
    }
}

struct Observer {
    _dir: tempfile::TempDir,
    path: PathBuf,
    requests: Arc<Mutex<Vec<Value>>>,
    /// Every connection accepted, a request read or not.
    accepted: Arc<AtomicUsize>,
    /// Connections the bff closed (a read that ends).
    closed: Arc<AtomicUsize>,
}

/// The test's end of a scripted observer: `send` plays a frame, `close` ends
/// the connection.
struct Script(Sender<Option<Value>>);

impl Script {
    fn send(&self, frame: Value) {
        self.0.send(Some(frame)).expect("observer thread");
    }
    /// Raw bytes on the wire, for a frame written in pieces.
    fn raw(&self, bytes: &[u8]) {
        self.send(json!({ "__raw": bytes }));
    }
    fn close(&self) {
        let _ = self.0.send(None);
    }
}

fn lines_frame(texts: &[&str], cursor: &str) -> Value {
    json!({
        "lines": texts.iter().map(|t| json!({"time": 1_700_000_000, "text": t})).collect::<Vec<_>>(),
        "cursor": cursor,
    })
}

impl Observer {
    fn absent() -> Observer {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("observer.sock");
        Observer {
            _dir: dir,
            path,
            requests: Arc::default(),
            accepted: Arc::default(),
            closed: Arc::default(),
        }
    }

    fn listening(mode: Mode) -> Observer {
        let o = Observer::absent();
        let listener = UnixListener::bind(&o.path).expect("bind");
        let (requests, accepted, closed) =
            (o.requests.clone(), o.accepted.clone(), o.closed.clone());
        let mode = Arc::new(mode);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                accepted.fetch_add(1, Ordering::SeqCst);
                let (requests, closed, mode) = (requests.clone(), closed.clone(), mode.clone());
                std::thread::spawn(move || {
                    if let Ok(Some(body)) = read_frame(&mut stream) {
                        if let Ok(v) = serde_json::from_slice::<Value>(&body) {
                            requests.lock().unwrap().push(v);
                        }
                    }
                    // A tail is answered whole at once; the script is the
                    // follows' alone.
                    let tail = requests
                        .lock()
                        .unwrap()
                        .last()
                        .is_some_and(|r| r.get("Tail").is_some());
                    match &*mode {
                        Mode::Scripted(_) if tail => {
                            let done = json!({
                                "lines": [], "cursor": null, "truncated": false, "done": true
                            });
                            let _ = write_frame(&mut stream, done.to_string().as_bytes());
                        }
                        Mode::Scripted(rx) => loop {
                            let next = rx.lock().unwrap().recv();
                            match next {
                                Ok(Some(frame)) if frame.get("__raw").is_some() => {
                                    let bytes: Vec<u8> = frame["__raw"]
                                        .as_array()
                                        .unwrap()
                                        .iter()
                                        .map(|b| b.as_u64().unwrap() as u8)
                                        .collect();
                                    if stream
                                        .write_all(&bytes)
                                        .and_then(|_| stream.flush())
                                        .is_err()
                                    {
                                        break;
                                    }
                                }
                                Ok(Some(frame)) => {
                                    if write_frame(&mut stream, frame.to_string().as_bytes())
                                        .is_err()
                                    {
                                        break;
                                    }
                                }
                                _ => break,
                            }
                        },
                        Mode::Beating => {
                            let mut next = lines_frame(&["held"], "h1");
                            while write_frame(&mut stream, next.to_string().as_bytes()).is_ok() {
                                std::thread::sleep(Duration::from_millis(20));
                                next = json!({"heartbeat": true});
                            }
                        }
                        Mode::Flood(stalled) => flood(&mut stream, stalled),
                        Mode::Held => {
                            let first = lines_frame(&["held"], "h1");
                            if write_frame(&mut stream, first.to_string().as_bytes()).is_ok() {
                                // Blocks until the bff closes its end.
                                while let Ok(Some(_)) = read_frame(&mut stream) {}
                            }
                        }
                    }
                    closed.fetch_add(1, Ordering::SeqCst);
                });
            }
        });
        o
    }

    fn scripted() -> (Observer, Script) {
        let (tx, rx) = channel();
        (
            Observer::listening(Mode::Scripted(Arc::new(Mutex::new(rx)))),
            Script(tx),
        )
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

/// Waits, bounded, for `cond`; polls in short async naps (no fixed window).
async fn until(what: &str, cond: impl Fn() -> bool) {
    let deadline = Instant::now() + DEADLINE;
    while !cond() {
        assert!(Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

// ── The app ─────────────────────────────────────────────────────────────

struct App {
    router: Router,
    clock: FakeClock,
    connects: Arc<AtomicUsize>,
    obs: Observer,
}

fn app_with(obs: Observer, manager_refuses: bool, tuning: StreamTuning) -> App {
    let connects = Arc::new(AtomicUsize::new(0));
    let c = connects.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeManager {
            refuse: manager_refuses,
            gate: None,
        }) as Client)
    });
    let clock = FakeClock(Arc::new(Mutex::new(Instant::now())));
    let router = pai_bff::router_with_stream(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock.clock(),
        [0; 16],
        obs.path.clone(),
        OBSERVER_TIMEOUT,
        tuning,
    );
    App {
        router,
        clock,
        connects,
        obs,
    }
}

fn app(obs: Observer) -> App {
    app_with(obs, false, StreamTuning::production())
}

/// One opened stream request: the status and headers, the body to read.
struct Opened {
    status: StatusCode,
    headers: HeaderMap,
    body: Body,
}

impl Opened {
    /// The whole body of an error answer.
    async fn error_body(self) -> Value {
        let bytes = tokio::time::timeout(DEADLINE, self.body.collect())
            .await
            .expect("body in time")
            .expect("body")
            .to_bytes();
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {} {:?}", self.status, bytes))
    }
    async fn assert_error(self, status: StatusCode, key: &str) {
        assert_eq!(self.status, status);
        assert_eq!(self.error_body().await, json!({ "key": key, "args": [] }));
    }
    fn events(self) -> Events {
        assert_eq!(self.status, StatusCode::OK, "stream status");
        Events {
            body: self.body,
            buf: String::new(),
        }
    }
}

/// One SSE block: the event name (empty for a comment), the id, the data.
#[derive(Debug)]
struct Event {
    name: String,
    id: Option<String>,
    data: String,
    comment: bool,
    raw: String,
    has_data: bool,
}

impl Event {
    fn texts(&self) -> Vec<String> {
        let v: Value = serde_json::from_str(&self.data).expect("data is JSON");
        v["lines"]
            .as_array()
            .expect("data.lines")
            .iter()
            .map(|l| l["text"].as_str().expect("text").to_string())
            .collect()
    }
}

struct Events {
    body: Body,
    buf: String,
}

impl Events {
    /// The next block, `None` when the body ended; bounded.
    async fn next_block(&mut self) -> Option<Event> {
        loop {
            if let Some(at) = self.buf.find("\n\n") {
                let block: String = self.buf.drain(..at + 2).collect();
                let mut event = Event {
                    name: String::new(),
                    id: None,
                    data: String::new(),
                    comment: true,
                    raw: block.clone(),
                    has_data: false,
                };
                for line in block.lines() {
                    if let Some(v) = line.strip_prefix("event:") {
                        event.name = v.trim().to_string();
                        event.comment = false;
                    } else if let Some(v) = line.strip_prefix("id:") {
                        event.id = Some(v.trim().to_string());
                        event.comment = false;
                    } else if let Some(v) = line.strip_prefix("data:") {
                        event.data.push_str(v.strip_prefix(' ').unwrap_or(v));
                        event.has_data = true;
                        event.comment = false;
                    } else if !line.starts_with(':') && !line.is_empty() {
                        event.comment = false;
                    }
                }
                return Some(event);
            }
            let frame = tokio::time::timeout(DEADLINE, self.body.frame())
                .await
                .expect("an event or the end of the stream, in time");
            match frame {
                Some(Ok(frame)) => {
                    if let Ok(data) = frame.into_data() {
                        self.buf.push_str(&String::from_utf8_lossy(&data));
                    }
                }
                _ => return None,
            }
        }
    }

    /// The next real event, comments skipped; `None` when the body ended.
    async fn next_event(&mut self) -> Option<Event> {
        loop {
            match self.next_block().await {
                // The HTML standard: an event whose data buffer is empty is
                // not dispatched, so EventSource never fires it.
                Some(e) if e.comment || !e.has_data => continue,
                other => return other,
            }
        }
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
        request.extensions_mut().insert(axum::extract::ConnectInfo(
            CLIENT.parse::<SocketAddr>().expect("address"),
        ));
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

    async fn open(&self, uri: &str, cookie: Option<&str>, last_event_id: Option<&str>) -> Opened {
        let mut builder = Request::builder()
            .method(Method::GET)
            .uri(uri)
            .header(header::ACCEPT, "text/event-stream");
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        if let Some(id) = last_event_id {
            builder = builder.header("Last-Event-ID", id);
        }
        let request = builder.body(Body::empty()).expect("request");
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

    async fn stream(&self, cookie: &str) -> Opened {
        self.open("/api/logs/manager/stream", Some(cookie), None)
            .await
    }

    async fn session_is_over(&self, cookie: &str) {
        let response = self
            .router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/session")
                    .header(header::COOKIE, cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .expect("infallible");
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
}

/// A signed-in app whose observer plays `first` already and is open at the
/// manager's log: the stream is up and `first`'s event has been read.
async fn opened_with(first: Value, tuning: StreamTuning) -> (App, Script, String, Events) {
    let (obs, script) = Observer::scripted();
    let app = app_with(obs, false, tuning);
    let cookie = app.sign_in().await;
    script.send(first);
    let mut events = app.stream(&cookie).await.events();
    let e = events.next_event().await.expect("first event");
    assert_eq!(e.name, "lines");
    (app, script, cookie, events)
}

// ── The gate and the request ────────────────────────────────────────────

#[tokio::test]
async fn lv5_stream_without_a_session_is_401_and_nothing_is_asked() {
    let (obs, _script) = Observer::scripted();
    let app = app(obs);
    app.open("/api/logs/manager/stream", None, None)
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required")
        .await;
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "manager asked");
    app.obs.assert_not_connected("no session");
}

#[tokio::test]
async fn lv5_stream_is_event_stream_and_asks_follow_with_after_null() {
    let (obs, script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    script.send(lines_frame(&["one"], "c1"));
    let opened = app.stream(&cookie).await;
    assert_eq!(opened.status, StatusCode::OK);
    let ctype = opened.headers.get(header::CONTENT_TYPE).expect("type");
    assert!(
        ctype.to_str().unwrap().starts_with("text/event-stream"),
        "{ctype:?}"
    );
    until("the follow request", || !app.obs.requests().is_empty()).await;
    assert_eq!(
        app.obs.requests(),
        vec![json!({"Follow": {"log": "manager", "principal": "alice", "after": null}})]
    );
}

#[tokio::test]
async fn lv5_stream_of_an_instance_asks_the_observer_for_its_enum() {
    let (obs, script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    script.send(lines_frame(&["one"], "c1"));
    let opened = app
        .open("/api/logs/instance/a1b2c3d4/stream", Some(&cookie), None)
        .await;
    assert_eq!(opened.status, StatusCode::OK);
    until("the follow request", || !app.obs.requests().is_empty()).await;
    assert_eq!(
        app.obs.requests(),
        vec![
            json!({"Follow": {"log": {"instance": "a1b2c3d4"}, "principal": "alice", "after": null}})
        ]
    );
}

#[tokio::test]
async fn lv5_stream_of_an_unknown_log_is_404_and_the_observer_untouched() {
    let (obs, _script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    app.open("/api/logs/nope/stream", Some(&cookie), None)
        .await
        .assert_error(StatusCode::NOT_FOUND, "log-unknown")
        .await;
    app.open("/api/logs/instance/ffffffff/stream", Some(&cookie), None)
        .await
        .assert_error(StatusCode::NOT_FOUND, "log-unknown")
        .await;
    app.obs.assert_not_connected("unknown log");
}

#[tokio::test]
async fn lv5_stream_with_no_observer_socket_is_503_log_unavailable() {
    let app = app(Observer::absent());
    let cookie = app.sign_in().await;
    app.stream(&cookie)
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "log-unavailable")
        .await;
}

// ── Last-Event-ID and the cursor ────────────────────────────────────────

#[tokio::test]
async fn lv5_last_event_id_is_the_follow_after() {
    let (obs, script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    script.send(lines_frame(&["x"], "c9"));
    let opened = app
        .open(
            "/api/logs/manager/stream",
            Some(&cookie),
            Some("s=ab;i=1;b=2_-"),
        )
        .await;
    assert_eq!(opened.status, StatusCode::OK);
    until("the follow request", || !app.obs.requests().is_empty()).await;
    assert_eq!(
        app.obs.requests(),
        vec![
            json!({"Follow": {"log": "manager", "principal": "alice", "after": "s=ab;i=1;b=2_-"}})
        ]
    );
}

#[tokio::test]
async fn lv5_a_bad_last_event_id_is_400_log_bad_cursor_and_the_observer_untouched() {
    let (obs, _script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    for bad in [
        "has space",
        "semi;colon;ok;but/slash",
        "--evil=1",
        &"a".repeat(513),
    ] {
        app.open("/api/logs/manager/stream", Some(&cookie), Some(bad))
            .await
            .assert_error(StatusCode::BAD_REQUEST, "log-bad-cursor")
            .await;
    }
    app.obs.assert_not_connected("bad cursor");
}

#[tokio::test]
async fn lv5_a_cursor_of_512_bytes_is_accepted() {
    let (obs, script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    script.send(lines_frame(&["x"], "c1"));
    let long = "a".repeat(512);
    let opened = app
        .open("/api/logs/manager/stream", Some(&cookie), Some(&long))
        .await;
    assert_eq!(opened.status, StatusCode::OK);
}

#[tokio::test]
async fn lv5_the_observers_bad_cursor_frame_is_400_log_bad_cursor() {
    let (obs, script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    script.send(json!({"error": "log-bad-cursor"}));
    app.open("/api/logs/manager/stream", Some(&cookie), Some("c1"))
        .await
        .assert_error(StatusCode::BAD_REQUEST, "log-bad-cursor")
        .await;
}

// ── Events: ids, batching, gap ──────────────────────────────────────────

#[tokio::test]
async fn lv5_a_lines_event_has_the_batchs_last_cursor_as_id_and_the_tails_line_shape() {
    let (_app, _script, _cookie, _events) = {
        let (obs, script) = Observer::scripted();
        let app = app(obs);
        let cookie = app.sign_in().await;
        script.send(lines_frame(&["first", "second"], "c2"));
        let mut events = app.stream(&cookie).await.events();
        let e = events.next_event().await.expect("event");
        assert_eq!(e.name, "lines");
        assert_eq!(e.id.as_deref(), Some("c2"));
        let v: Value = serde_json::from_str(&e.data).unwrap();
        assert_eq!(
            v["lines"],
            json!([
                {"time": "2023-11-14T22:13:20Z", "text": "first"},
                {"time": "2023-11-14T22:13:20Z", "text": "second"},
            ])
        );
        (app, script, cookie, events)
    };
}

#[tokio::test]
async fn lv5_frames_inside_the_window_are_one_event_and_the_next_batch_is_another() {
    let (obs, script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    // Three frames at once: inside one 250 ms window.
    script.send(lines_frame(&["a", "b"], "c1"));
    script.send(lines_frame(&["c"], "c2"));
    script.send(lines_frame(&["d"], "c3"));
    let mut events = app.stream(&cookie).await.events();
    let first = events.next_event().await.expect("first batch");
    assert_eq!(first.name, "lines");
    assert_eq!(first.texts(), ["a", "b", "c", "d"]);
    assert_eq!(first.id.as_deref(), Some("c3"));
    // A frame after the batch went out is a batch of its own.
    script.send(lines_frame(&["e"], "c4"));
    let second = events.next_event().await.expect("second batch");
    assert_eq!(second.texts(), ["e"]);
    assert_eq!(second.id.as_deref(), Some("c4"));
}

#[tokio::test]
async fn lv5_a_batch_past_the_buffer_keeps_the_newest_and_says_gap_first() {
    let tuning = StreamTuning {
        buffer_lines: 3,
        ..StreamTuning::production()
    };
    let (obs, script) = Observer::scripted();
    let app = app_with(obs, false, tuning);
    let cookie = app.sign_in().await;
    script.send(lines_frame(&["1", "2", "3", "4", "5"], "c5"));
    let mut events = app.stream(&cookie).await.events();
    let gap = events.next_event().await.expect("gap dispatched");
    assert_eq!(gap.name, "gap");
    assert!(
        gap.raw.lines().any(|l| l == "data: {}"),
        "gap carries data: {{}}: {:?}",
        gap.raw
    );
    let lines = events.next_event().await.expect("lines");
    assert_eq!(lines.name, "lines");
    assert_eq!(lines.texts(), ["3", "4", "5"]);
    assert_eq!(lines.id.as_deref(), Some("c5"));
}

#[tokio::test]
async fn lv5_a_batch_that_fits_the_buffer_says_no_gap() {
    let tuning = StreamTuning {
        buffer_lines: 3,
        ..StreamTuning::production()
    };
    let (obs, script) = Observer::scripted();
    let app = app_with(obs, false, tuning);
    let cookie = app.sign_in().await;
    script.send(lines_frame(&["1", "2", "3"], "c3"));
    let mut events = app.stream(&cookie).await.events();
    let first = events.next_event().await.expect("event");
    assert_eq!(first.name, "lines");
    assert_eq!(first.texts(), ["1", "2", "3"]);
}

// ── Peeked, alive, the heartbeat ────────────────────────────────────────

#[tokio::test]
async fn lv5c_a_heartbeat_as_the_observers_first_frame_opens_the_stream_with_a_comment() {
    let (obs, script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    script.send(json!({"heartbeat": true}));
    let opened = app.stream(&cookie).await;
    assert_eq!(opened.status, StatusCode::OK);
    let ctype = opened.headers.get(header::CONTENT_TYPE).expect("type");
    assert!(
        ctype.to_str().unwrap().starts_with("text/event-stream"),
        "{ctype:?}"
    );
    let mut events = opened.events();
    let block = events.next_block().await.expect("a block");
    assert!(block.comment, "{block:?}");
}

#[tokio::test]
async fn lv5_a_heartbeat_frame_is_an_sse_comment() {
    let (_app, script, _cookie, mut events) =
        opened_with(lines_frame(&["x"], "c1"), StreamTuning::production()).await;
    script.send(json!({"heartbeat": true}));
    let block = events.next_block().await.expect("a block");
    assert!(block.comment, "{block:?}");
}

#[tokio::test]
async fn lv5_a_heartbeat_after_the_idle_end_ends_the_stream() {
    let (app, script, cookie, mut events) =
        opened_with(lines_frame(&["x"], "c1"), StreamTuning::production()).await;
    app.clock.advance(Duration::from_secs(31 * 60));
    script.send(json!({"heartbeat": true}));
    assert!(events.next_event().await.is_none(), "stream still open");
    app.session_is_over(&cookie).await;
}

#[tokio::test]
async fn lv5_a_batch_after_the_idle_end_is_not_sent_and_ends_the_stream() {
    let (app, script, _cookie, mut events) =
        opened_with(lines_frame(&["x"], "c1"), StreamTuning::production()).await;
    app.clock.advance(Duration::from_secs(31 * 60));
    script.send(lines_frame(&["late"], "c2"));
    assert!(events.next_event().await.is_none(), "late batch delivered");
}

#[tokio::test]
async fn lv5_a_batch_inside_the_idle_window_is_sent() {
    let (app, script, _cookie, mut events) =
        opened_with(lines_frame(&["x"], "c1"), StreamTuning::production()).await;
    app.clock.advance(Duration::from_secs(10 * 60));
    script.send(lines_frame(&["fine"], "c2"));
    let e = events.next_event().await.expect("event");
    assert_eq!(e.texts(), ["fine"]);
}

#[tokio::test]
async fn lv5_opening_the_stream_does_not_move_the_idle_deadline() {
    let (obs, script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    // 29 minutes idle, then the stream is opened: only a `current` would
    // move the deadline.
    app.clock.advance(Duration::from_secs(29 * 60));
    script.send(lines_frame(&["x"], "c1"));
    let mut events = app.stream(&cookie).await.events();
    events.next_event().await.expect("first event");
    // Two minutes on: 31 since the sign-in, 2 since the open.
    app.clock.advance(Duration::from_secs(2 * 60));
    script.send(json!({"heartbeat": true}));
    assert!(events.next_event().await.is_none(), "deadline was moved");
    app.session_is_over(&cookie).await;
}

// ── The caps ────────────────────────────────────────────────────────────

#[tokio::test]
async fn lv5_a_fifth_stream_of_a_session_is_429_and_a_closed_one_frees_a_slot() {
    let app = app(Observer::listening(Mode::Held));
    let cookie = app.sign_in().await;
    let mut open = Vec::new();
    for n in 1..=4 {
        let opened = app.stream(&cookie).await;
        assert_eq!(opened.status, StatusCode::OK, "stream {n}");
        open.push(opened);
    }
    let accepted = app.obs.accepted.load(Ordering::SeqCst);
    app.stream(&cookie)
        .await
        .assert_error(StatusCode::TOO_MANY_REQUESTS, "log-streams-full")
        .await;
    assert_eq!(
        app.obs.accepted.load(Ordering::SeqCst),
        accepted,
        "the refused stream connected upstream"
    );
    // Dropping a stream closes its upstream and frees the slot.
    drop(open.pop());
    until("the upstream closed", || {
        app.obs.closed.load(Ordering::SeqCst) >= 1
    })
    .await;
    let again = app.stream(&cookie).await;
    assert_eq!(again.status, StatusCode::OK);
}

#[tokio::test]
async fn lv5_a_thirteenth_stream_of_the_bff_is_429_whoever_asks() {
    let app = app(Observer::listening(Mode::Held));
    let mut open = Vec::new();
    for session in 0..3 {
        let cookie = app.sign_in().await;
        for n in 1..=4 {
            let opened = app.stream(&cookie).await;
            assert_eq!(
                opened.status,
                StatusCode::OK,
                "session {session} stream {n}"
            );
            open.push(opened);
        }
    }
    let fourth = app.sign_in_as("root").await;
    let accepted = app.obs.accepted.load(Ordering::SeqCst);
    app.stream(&fourth)
        .await
        .assert_error(StatusCode::TOO_MANY_REQUESTS, "log-streams-full")
        .await;
    assert_eq!(
        app.obs.accepted.load(Ordering::SeqCst),
        accepted,
        "the refused stream connected upstream"
    );
}

// ── LW-S: a followed window's tail reads keep the session ───────────────

impl App {
    async fn status_of(&self, method: Method, uri: &str, cookie: &str) -> StatusCode {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .expect("request");
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .unwrap_or_else(|_| panic!("no answer to {uri}"))
            .expect("infallible");
        response.status()
    }
}

#[tokio::test]
async fn lws_e_a_tail_every_five_minutes_keeps_a_followed_stream_past_two_hours() {
    let (app, script, cookie, mut events) =
        opened_with(lines_frame(&["x"], "c0"), StreamTuning::production()).await;
    for step in 1..=25 {
        app.clock.advance(Duration::from_secs(5 * 60));
        assert_eq!(
            app.status_of(Method::GET, "/api/logs/manager", &cookie)
                .await,
            StatusCode::OK,
            "tail at step {step}"
        );
        assert_eq!(
            app.status_of(Method::GET, "/api/instances", &cookie).await,
            StatusCode::OK,
            "polled read at step {step}"
        );
        let text = format!("line {step}");
        script.send(lines_frame(&[&text], &format!("c{step}")));
        let e = events.next_event().await.expect("still delivering");
        assert_eq!(e.texts(), [text]);
    }
}

#[tokio::test]
async fn lws_f_a_sign_out_ends_the_stream_at_the_next_heartbeat_and_refuses_the_next_tail() {
    let (app, script, cookie, mut events) =
        opened_with(lines_frame(&["x"], "c1"), StreamTuning::production()).await;
    assert_eq!(
        app.status_of(Method::GET, "/api/logs/manager", &cookie)
            .await,
        StatusCode::OK
    );
    assert_eq!(
        app.status_of(Method::DELETE, "/api/session", &cookie).await,
        StatusCode::NO_CONTENT
    );
    script.send(json!({"heartbeat": true}));
    assert!(events.next_event().await.is_none(), "stream still open");
    assert_eq!(
        app.status_of(Method::GET, "/api/logs/manager", &cookie)
            .await,
        StatusCode::UNAUTHORIZED
    );
}

// ── LW-S: a stop ends the open streams ──────────────────────────────────

/// How long after its stop a serve loop may take to end its streams and return.
const STOP_BOUND: Duration = Duration::from_secs(5);

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .expect("a loopback port")
        .local_addr()
        .expect("an address")
        .port()
}

/// A router over fakes and a held observer, served over TCP until `stop`.
struct Served {
    /// The address the requests go to.
    ip: &'static str,
    port: u16,
    thread: std::thread::JoinHandle<Result<(), pai_bff::serve::ServeError>>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    _obs: Observer,
}

fn fake_router(observer: PathBuf, gate: Option<Gate>, tuning: StreamTuning) -> Router {
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager {
            refuse: false,
            gate: gate.clone(),
        }) as Client)
    });
    pai_bff::router_with_stream(
        hermetic::wrap(connect),
        DEADLINE,
        Arc::new(FakeAuth),
        Arc::new(Instant::now),
        [0; 16],
        observer,
        OBSERVER_TIMEOUT,
        tuning,
    )
}

/// A grace no test of the stop flag reaches: only the flag can end a stream
/// within [`STOP_BOUND`].
const LONG_GRACE: Duration = Duration::from_secs(20);

/// `set` serves through `serve_set`, else through `serve`.
fn serve_fakes(set: bool, gate: Option<Gate>) -> Served {
    let obs = Observer::listening(Mode::Held);
    let net = set.then(|| {
        let (_ticks, ticks) = tokio::sync::mpsc::unbounded_channel();
        let bind = pai_core::bind::Bind::Members(vec![pai_core::bind::Member::Localhost]);
        let net = pai_bff::serve::Net {
            interfaces: Box::new(Vec::new),
            ticks,
        };
        (bind, net)
    });
    serve_over(obs, net, gate, StreamTuning::production(), LONG_GRACE)
}

fn serve_over(
    obs: Observer,
    net: Option<(pai_core::bind::Bind, pai_bff::serve::Net)>,
    gate: Option<Gate>,
    tuning: StreamTuning,
    grace: Duration,
) -> Served {
    let observer = obs.path.clone();
    let port = free_port();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let thread = std::thread::spawn(move || {
        let stopped = async {
            let _ = stopped.await;
        };
        match net {
            Some((bind, net)) => {
                pai_bff::serve::serve_set_with(&bind, port, net, stopped, grace, |_| {
                    Ok(fake_router(observer, gate, tuning))
                })
            }
            None => {
                let addr = SocketAddr::from(([127, 0, 0, 1], port));
                pai_bff::serve::serve_with(addr, stopped, grace, || {
                    Ok(fake_router(observer, gate, tuning))
                })
            }
        }
    });
    Served {
        ip: "127.0.0.1",
        port,
        thread,
        stop: Some(stop),
        _obs: obs,
    }
}

impl Served {
    /// A connection of its own, waiting for the listener.
    fn connect(&self) -> TcpStream {
        let deadline = Instant::now() + DEADLINE;
        loop {
            match TcpStream::connect((self.ip, self.port)) {
                Ok(stream) => return stream,
                Err(e) => assert!(Instant::now() < deadline, "nothing listens: {e}"),
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn sign_in(&self) -> String {
        let json = json!({ "username": "alice", "password": "correct horse" }).to_string();
        let mut stream = self.connect();
        write!(
            stream,
            "POST /api/session HTTP/1.1\r\nHost: localhost:{}\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{json}",
            self.port,
            json.len()
        )
        .expect("the request is written");
        let answer = read_until(&mut stream, Instant::now() + DEADLINE, |_| false, "sign-in");
        answer
            .lines()
            .find_map(|l| l.strip_prefix("set-cookie: "))
            .and_then(|c| c.split(';').next())
            .unwrap_or_else(|| panic!("no cookie: {answer}"))
            .to_string()
    }

    fn get(&self, uri: &str, cookie: &str, close: bool) -> TcpStream {
        let close = if close { "Connection: close\r\n" } else { "" };
        let mut stream = self.connect();
        write!(
            stream,
            "GET {uri} HTTP/1.1\r\nHost: localhost:{}\r\nCookie: {cookie}\r\n{close}\r\n",
            self.port
        )
        .expect("the request is written");
        stream
    }

    /// The followed stream, its first line already read.
    fn follow(&self, cookie: &str) -> TcpStream {
        let mut stream = self.get("/api/logs/manager/stream", cookie, false);
        let head = read_until(
            &mut stream,
            Instant::now() + DEADLINE,
            |text| text.contains("held"),
            "the stream's first batch",
        );
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        stream
    }

    /// Sends the stop; the deadline everything it ends must meet.
    fn stop(&mut self) -> Instant {
        let deadline = Instant::now() + STOP_BOUND;
        self.stop
            .take()
            .expect("stopped once")
            .send(())
            .expect("serving");
        deadline
    }

    fn returns_by(self, deadline: Instant) {
        while !self.thread.is_finished() {
            assert!(
                Instant::now() < deadline,
                "still serving past its bound after the stop"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        self.thread
            .join()
            .expect("the serve thread")
            .expect("a clean stop");
    }
}

/// Reads until `done` or the peer closes, never past `deadline`.
fn read_until(
    stream: &mut TcpStream,
    deadline: Instant,
    done: impl Fn(&str) -> bool,
    what: &str,
) -> String {
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "{what}: not in time, got {}",
            String::from_utf8_lossy(&out)
        );
        stream.set_read_timeout(Some(left)).expect("a read bound");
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

/// The stream's body ends, with its last chunk, by `deadline`.
fn ends_by(stream: &mut TcpStream, deadline: Instant) {
    let rest = read_until(
        stream,
        deadline,
        |text| text.ends_with("0\r\n\r\n"),
        "the stream's end after the stop",
    );
    assert!(rest.ends_with("0\r\n\r\n"), "the body was cut: {rest:?}");
}

/// No batch and no heartbeat follows the held first line: only the stop can end
/// the stream.
fn a_stop_ends_the_stream(set: bool) {
    let mut served = serve_fakes(set, None);
    let cookie = served.sign_in();
    let mut stream = served.follow(&cookie);
    let deadline = served.stop();
    ends_by(&mut stream, deadline);
    served.returns_by(deadline);
}

#[test]
fn lws_c_a_stop_ends_an_open_stream_and_serve_set_returns() {
    a_stop_ends_the_stream(true);
}

#[test]
fn lws_c_a_stop_ends_an_open_stream_and_serve_returns() {
    a_stop_ends_the_stream(false);
}

#[test]
fn lws_d_a_slower_request_still_gets_its_whole_answer_at_the_stop() {
    let (entered, is_in) = channel();
    let (release, released) = channel();
    let gate = Gate {
        entered,
        release: Arc::new(Mutex::new(released)),
    };
    let mut served = serve_fakes(true, Some(gate));
    let cookie = served.sign_in();
    let mut stream = served.follow(&cookie);
    let mut slow = served.get("/api/instances", &cookie, true);
    is_in
        .recv_timeout(DEADLINE)
        .expect("the slow request reached the manager");
    let deadline = served.stop();
    // The stream's end shows the stop arrived while the request was held.
    ends_by(&mut stream, deadline);
    release.send(()).expect("the manager call waits");
    drop(release);
    let answer = read_until(&mut slow, deadline, |_| false, "the slow answer");
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(
        answer.contains("a1b2c3d4") && answer.trim_end().ends_with(['}', ']', '0']),
        "{answer}"
    );
    served.returns_by(deadline);
}

/// A client that reads nothing: hyper stops polling the body once its write
/// buffer is full, so the stop flag is never seen and only the grace ends it.
fn a_stop_returns_with_a_follower_that_never_reads(set: bool) {
    let stalled = Arc::new(AtomicBool::new(false));
    let obs = Observer::listening(Mode::Flood(stalled.clone()));
    let net = set.then(|| {
        let (_ticks, ticks) = tokio::sync::mpsc::unbounded_channel();
        let bind = pai_core::bind::Bind::Members(vec![pai_core::bind::Member::Localhost]);
        let net = pai_bff::serve::Net {
            interfaces: Box::new(Vec::new),
            ticks,
        };
        (bind, net)
    });
    let tuning = StreamTuning {
        batch: Duration::from_millis(10),
        ..StreamTuning::production()
    };
    let mut served = serve_over(obs, net, None, tuning, Duration::from_millis(200));
    let cookie = served.sign_in();
    let _unread = served.get("/api/logs/manager/stream", &cookie, false);
    let full = Instant::now() + DEADLINE;
    while !stalled.load(Ordering::SeqCst) {
        assert!(Instant::now() < full, "the socket never filled");
        std::thread::sleep(Duration::from_millis(5));
    }
    served.stop();
    served.returns_by(Instant::now() + Duration::from_millis(1500));
}

#[test]
fn lws_c_a_follower_that_never_reads_does_not_hold_serve_set_past_its_grace() {
    a_stop_returns_with_a_follower_that_never_reads(true);
}

#[test]
fn lws_c_a_follower_that_never_reads_does_not_hold_serve_past_its_grace() {
    a_stop_returns_with_a_follower_that_never_reads(false);
}

/// Only the closed address's streams end: each socket has its own flag.
#[test]
fn lws_c_closing_one_address_ends_its_stream_and_not_the_others() {
    let list = Arc::new(Mutex::new(vec![interface(&[2, 3])]));
    let read = list.clone();
    let (ticks, rx) = tokio::sync::mpsc::unbounded_channel();
    let net = pai_bff::serve::Net {
        interfaces: Box::new(move || read.lock().unwrap().clone()),
        ticks: rx,
    };
    let bind =
        pai_core::bind::Bind::Members(vec![pai_core::bind::Member::Interface("wlan-test".into())]);
    let mut served = serve_over(
        Observer::listening(Mode::Beating),
        Some((bind, net)),
        None,
        StreamTuning::production(),
        LONG_GRACE,
    );
    served.ip = "127.0.0.2";
    let cookie = served.sign_in();
    let mut closing = served.follow(&cookie);
    served.ip = "127.0.0.3";
    let mut staying = served.follow(&cookie);

    *list.lock().unwrap() = vec![interface(&[3])];
    ticks.send(()).expect("the service takes ticks");
    ends_by(&mut closing, Instant::now() + STOP_BOUND);

    // What was already buffered drains at once; bytes arriving well after
    // the close show the other stream still live.
    let closed = Instant::now();
    let fresh = closed + Duration::from_millis(200);
    let got = read_until(
        &mut staying,
        closed + STOP_BOUND,
        |_| Instant::now() >= fresh,
        "a heartbeat on the other address",
    );
    assert!(
        Instant::now() >= fresh && !got.ends_with("0\r\n\r\n"),
        "the other stream ended too: {got:?}"
    );
    let deadline = served.stop();
    ends_by(&mut staying, deadline);
    served.returns_by(deadline);
}

/// `wlan-test` holding `127.0.0.x` for each `x`.
fn interface(last: &[u8]) -> pai_core::bind::Interface {
    pai_core::bind::Interface {
        name: "wlan-test".into(),
        addrs: last
            .iter()
            .map(|x| std::net::IpAddr::from([127, 0, 0, *x]))
            .collect(),
    }
}

// ── A refusal ends the session ──────────────────────────────────────────

#[tokio::test]
async fn lv5_a_manager_refusal_of_the_instance_list_is_403_and_ends_the_session() {
    let (obs, _script) = Observer::scripted();
    let app = app_with(obs, true, StreamTuning::production());
    let cookie = app.sign_in().await;
    app.open("/api/logs/instance/a1b2c3d4/stream", Some(&cookie), None)
        .await
        .assert_error(StatusCode::FORBIDDEN, "session-not-administrator")
        .await;
    app.session_is_over(&cookie).await;
    app.obs.assert_not_connected("manager refused");
}

#[tokio::test]
async fn lv5_the_observers_not_authorized_first_frame_is_403_and_ends_the_session() {
    let (obs, script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    script.send(json!({"error": "not-authorized"}));
    app.stream(&cookie)
        .await
        .assert_error(StatusCode::FORBIDDEN, "session-not-administrator")
        .await;
    app.session_is_over(&cookie).await;
}

#[tokio::test]
async fn lv5_the_observers_not_authorized_mid_stream_ends_the_stream_and_the_session() {
    let (app, script, cookie, mut events) =
        opened_with(lines_frame(&["x"], "c1"), StreamTuning::production()).await;
    script.send(json!({"error": "not-authorized"}));
    assert!(events.next_event().await.is_none(), "stream still open");
    app.session_is_over(&cookie).await;
}

#[tokio::test]
async fn lv5_another_observer_error_mid_stream_ends_the_stream_and_keeps_the_session() {
    let (app, script, cookie, mut events) =
        opened_with(lines_frame(&["x"], "c1"), StreamTuning::production()).await;
    script.send(json!({"error": "log-bad-request"}));
    assert!(events.next_event().await.is_none(), "stream still open");
    // The session is still signed in.
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/session")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("infallible");
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn lv5_the_observer_closing_ends_the_stream() {
    let (_app, script, _cookie, mut events) =
        opened_with(lines_frame(&["x"], "c1"), StreamTuning::production()).await;
    script.close();
    assert!(events.next_event().await.is_none(), "stream still open");
}

// ── LV5b: the review's defects ──────────────────────────────────────────

#[tokio::test]
async fn lv5b_a_frame_split_across_the_readers_poll_arrives_intact() {
    let (app, script, _cookie, mut events) =
        opened_with(lines_frame(&["x"], "c1"), StreamTuning::production()).await;
    let body = lines_frame(&["split one", "split two"], "c2").to_string();
    let mut wire = (body.len() as u32).to_le_bytes().to_vec();
    wire.extend_from_slice(body.as_bytes());
    // Half of the length prefix, then a pause longer than the reader's 50 ms
    // poll (the one unavoidable sleep: the bff must time out mid-frame), then
    // the rest.
    script.raw(&wire[..2]);
    tokio::time::sleep(Duration::from_millis(250)).await;
    script.raw(&wire[2..]);
    let e = events.next_event().await.expect("the split batch");
    assert_eq!(e.texts(), ["split one", "split two"]);
    assert_eq!(e.id.as_deref(), Some("c2"));
    // The stream is still in step: the next frame is read whole.
    script.send(lines_frame(&["after"], "c3"));
    let next = events.next_event().await.expect("the next batch");
    assert_eq!(next.texts(), ["after"]);
    drop(app);
}

#[tokio::test]
async fn lv5b_a_frame_split_inside_its_body_arrives_intact() {
    let (_app, script, _cookie, mut events) =
        opened_with(lines_frame(&["x"], "c1"), StreamTuning::production()).await;
    let body = lines_frame(&["whole"], "c2").to_string();
    let mut wire = (body.len() as u32).to_le_bytes().to_vec();
    wire.extend_from_slice(body.as_bytes());
    script.raw(&wire[..10]);
    tokio::time::sleep(Duration::from_millis(250)).await;
    script.raw(&wire[10..]);
    let e = events.next_event().await.expect("the split batch");
    assert_eq!(e.texts(), ["whole"]);
}

#[tokio::test]
async fn lv5b_dropping_the_real_response_closes_the_upstream_and_frees_the_slot() {
    let app = app(Observer::listening(Mode::Held));
    let cookie = app.sign_in().await;
    let mut a = app.stream(&cookie).await.events();
    a.next_event().await.expect("first event");
    let mut others = Vec::new();
    for _ in 0..3 {
        let b = app.stream(&cookie).await;
        assert_eq!(b.status, StatusCode::OK);
        others.push(b);
    }
    // Four are open: a fifth is refused.
    app.stream(&cookie)
        .await
        .assert_error(StatusCode::TOO_MANY_REQUESTS, "log-streams-full")
        .await;
    drop(a);
    until("the upstream closed", || {
        app.obs.closed.load(Ordering::SeqCst) >= 1
    })
    .await;
    let c = app.stream(&cookie).await;
    assert_eq!(c.status, StatusCode::OK, "slot not freed");
}

#[tokio::test]
async fn lv5b_a_log_line_cannot_add_an_sse_field_or_event() {
    let (obs, script) = Observer::scripted();
    let app = app(obs);
    let cookie = app.sign_in().await;
    let nasty = "a\nb\rc\r\nevent: x\nid: y\n\nevent: lines\ndata: {}";
    script.send(lines_frame(&[nasty], "c1"));
    script.send(json!({"heartbeat": true}));
    let mut events = app.stream(&cookie).await.events();
    let e = events.next_event().await.expect("event");
    assert_eq!(e.name, "lines");
    assert_eq!(e.id.as_deref(), Some("c1"));
    assert_eq!(e.texts(), [nasty]);
    // The block is exactly three fields, no bare CR, one data line.
    assert!(!e.raw.contains('\r'), "{:?}", e.raw);
    let fields: Vec<&str> = e.raw.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(fields.len(), 3, "{:?}", e.raw);
    assert!(fields[0].starts_with("event:") || fields[1].starts_with("event:"));
    assert_eq!(fields.iter().filter(|l| l.starts_with("data:")).count(), 1);
    assert_eq!(fields.iter().filter(|l| l.starts_with("id:")).count(), 1);
    assert_eq!(fields.iter().filter(|l| l.starts_with("event:")).count(), 1);
    // The next block is the heartbeat comment, not a smuggled event.
    let next = events.next_block().await.expect("heartbeat");
    assert!(next.comment, "{next:?}");
}
