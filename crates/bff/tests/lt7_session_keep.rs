#![cfg(unix)]
//! LT7: an open traffic window keeps the session (`ARCHITECTURE.md`, "The live
//! traffic of each path (LT)", (3b)). The window reads `GET /api/logs/gateway`
//! every 5 minutes beside its stream; these pin what the routes already do
//! with that pair, through the router with a fake manager, a fake
//! authenticator, the FAKE session clock, a scripted fake gateway and a fake
//! observer. No fixed sleeps: every wait is for an event, with a bound.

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
use std::io::Read;
use std::net::SocketAddr;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(500);
const DEADLINE: Duration = Duration::from_secs(10);
const TRAFFIC: &str = "/api/gateway/traffic";
const RENEWAL: &str = "/api/logs/gateway";
/// The window's cadence.
const EVERY: Duration = Duration::from_secs(5 * 60);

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

struct FakeAuth;

impl Authenticator for FakeAuth {
    fn authenticate(&self, user: &str, _password: &str) -> Result<Identity, AuthError> {
        Ok(Identity {
            user: user.to_string(),
        })
    }
}

/// A Unix socket whose every connection gets `serve`, with the request read.
fn listen(
    serve: impl Fn(Value, &mut std::os::unix::net::UnixStream) + Send + Sync + 'static,
) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("fake.sock");
    let listener = UnixListener::bind(&path).expect("bind");
    let serve = Arc::new(serve);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let serve = serve.clone();
            std::thread::spawn(move || {
                if let Ok(Some(body)) = read_frame(&mut stream) {
                    let request = serde_json::from_slice(&body).expect("a JSON request");
                    serve(request, &mut stream);
                }
            });
        }
    });
    (dir, path)
}

struct App {
    router: Router,
    now: Arc<Mutex<Instant>>,
    /// Writes one frame on the gateway's stream.
    frames: Sender<Value>,
    /// What the observer answers, and what it was asked.
    observer: Arc<Mutex<Value>>,
    asked: Arc<Mutex<Vec<Value>>>,
    _dirs: [tempfile::TempDir; 2],
}

fn app() -> App {
    let (frames, rx) = channel::<Value>();
    let rx = Mutex::new(rx);
    let (gw_dir, gw) = listen(move |_, stream| {
        while let Ok(frame) = rx.lock().unwrap().recv() {
            if write_frame(stream, frame.to_string().as_bytes()).is_err() {
                break;
            }
        }
        let _ = stream.read(&mut [0u8; 1]);
    });
    let observer = Arc::new(Mutex::new(json!({
        "lines": [{"text": "a line"}], "cursor": "c1", "truncated": false, "done": true,
    })));
    let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
    let (answer, log) = (observer.clone(), asked.clone());
    let (obs_dir, obs) = listen(move |request, stream| {
        log.lock().unwrap().push(request);
        let answer = answer.lock().unwrap().to_string();
        let _ = write_frame(stream, answer.as_bytes());
    });
    let connect: Connect = Arc::new(|_: Option<&str>| Ok(Box::new(FakeManager) as Client));
    let now = Arc::new(Mutex::new(Instant::now()));
    let read = now.clone();
    let router = pai_bff::router_with_gateway_and_observer(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        Arc::new(move || *read.lock().unwrap()),
        [0; 16],
        gw,
        obs,
    );
    App {
        router,
        now,
        frames,
        observer,
        asked,
        _dirs: [gw_dir, obs_dir],
    }
}

/// One row, `sent` telling one frame from another.
fn frame(sent: u64) -> Value {
    json!({"traffic": [{
        "path": "/v1/chat/completions", "model": "Swift", "backend": "strata-0f902a3d",
        "queued": 0, "receiving": 0, "held": 0, "reading": 1, "working": 0, "answering": 0,
        "sent": sent, "answered": 0,
    }], "engines": []})
}

struct Opened {
    status: StatusCode,
    headers: HeaderMap,
    body: Body,
}

impl Opened {
    async fn json(self) -> Value {
        let bytes = tokio::time::timeout(DEADLINE, self.body.collect())
            .await
            .expect("body in time")
            .expect("body")
            .to_bytes();
        serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("not JSON ({e}): {bytes:?}"))
    }
}

/// The next SSE block that is no comment, `None` when the stream ended.
async fn event(body: &mut Body) -> Option<String> {
    loop {
        let next = tokio::time::timeout(DEADLINE, body.frame())
            .await
            .expect("an event or the end of the stream, in time");
        let data = next?.ok()?.into_data().ok()?;
        let text = String::from_utf8_lossy(&data).into_owned();
        if !text.starts_with(':') {
            return Some(text);
        }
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
        request.extensions_mut().insert(ConnectInfo(
            "127.0.0.1:51222".parse::<SocketAddr>().expect("address"),
        ));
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

    async fn get(&self, uri: &str, cookie: &str) -> Opened {
        self.request(Method::GET, uri, Some(cookie), Body::empty())
            .await
    }

    async fn sign_in(&self) -> String {
        let body = json!({"username": "alice", "password": "x"}).to_string();
        let opened = self
            .request(Method::POST, "/api/session", None, Body::from(body))
            .await;
        assert_eq!(opened.status, StatusCode::OK);
        opened.headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string()
    }

    /// The window as it arrives: signed in, its stream open, the first frame
    /// read.
    async fn window(&self) -> (String, Body) {
        let cookie = self.sign_in().await;
        self.frames.send(frame(0)).expect("gateway thread");
        let opened = self.get(TRAFFIC, &cookie).await;
        assert_eq!(opened.status, StatusCode::OK);
        let mut stream = opened.body;
        assert!(event(&mut stream).await.is_some(), "the first frame");
        (cookie, stream)
    }

    fn advance(&self, by: Duration) {
        *self.now.lock().unwrap() += by;
    }
}

// ── The window keeps the session ────────────────────────────────────────

#[tokio::test]
async fn lt7_the_log_read_every_5_minutes_keeps_the_session_and_the_stream_past_the_idle_limit() {
    let app = app();
    let (cookie, mut stream) = app.window().await;
    // An hour, twice the idle limit a bff has by default.
    for turn in 1..=12 {
        app.advance(EVERY);
        let read = app.get(RENEWAL, &cookie).await;
        assert_eq!(read.status, StatusCode::OK, "renewal {turn}");
        app.frames.send(frame(turn)).expect("gateway thread");
        assert!(
            event(&mut stream).await.is_some(),
            "the stream ended at renewal {turn}"
        );
    }
    assert_eq!(
        app.get("/api/session", &cookie).await.status,
        StatusCode::OK
    );
    let asked = app.asked.lock().unwrap();
    assert_eq!(asked.len(), 12);
    assert_eq!(asked[0]["Tail"]["log"], json!("gateway"));
    assert_eq!(asked[0]["Tail"]["principal"], json!("alice"));
}

#[tokio::test]
async fn lt7_a_renewal_the_observer_refuses_ends_the_session_and_the_stream_at_its_next_heartbeat()
{
    let app = app();
    let (cookie, mut stream) = app.window().await;
    app.advance(EVERY);
    assert_eq!(app.get(RENEWAL, &cookie).await.status, StatusCode::OK);
    // The user left `pai`.
    *app.observer.lock().unwrap() = json!({"error": "not-authorized"});
    app.advance(EVERY);
    let read = app.get(RENEWAL, &cookie).await;
    assert_eq!(read.status, StatusCode::FORBIDDEN);
    assert_eq!(read.json().await["key"], json!("session-not-administrator"));
    app.frames
        .send(json!({"heartbeat": true}))
        .expect("gateway thread");
    assert_eq!(event(&mut stream).await, None, "the stream goes on");
    let after = app.get("/api/session", &cookie).await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED);
}
