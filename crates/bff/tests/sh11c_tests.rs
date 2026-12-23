#![cfg(unix)]
//! SH11c: the bff's answers carry the observer's `unread` (ARCHITECTURE.md
//! (11)(e) and (f)), past `5m` and on the list of configurations. The harness
//! is `sh4_speeds.rs`'s, cut down.
//!
//! Assumed where the design is silent: an `unread` that is no list is `[]`.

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
}

struct App {
    router: Router,
    /// Holds the folder of the socket.
    _observer: Gateway,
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
        _observer: observer,
    }
}

impl App {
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
}

/// The `unread` of both routes' answers when the observer's frame has `unread`,
/// or none.
async fn passed(unread: Option<Value>) -> Vec<Value> {
    let mut answers = Vec::new();
    for (uri, mut frame) in [
        (
            SPEEDS,
            json!({"range": "24h", "step": 120, "start": 0, "configurations": [], "done": true}),
        ),
        (LIST, json!({"configurations": [], "done": true})),
    ] {
        if let Some(unread) = &unread {
            frame["unread"] = unread.clone();
        }
        let app = app(Gateway::replying(Some(frame)));
        let cookie = app.sign_in().await;
        let (status, body) = app.get(uri, Some(&cookie)).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        answers.push(body["unread"].clone());
    }
    answers
}

#[tokio::test]
async fn sh11c_an_answer_without_unread_says_none() {
    assert_eq!(passed(None).await, [json!([]), json!([])]);
}

#[tokio::test]
async fn sh11c_an_unread_that_is_no_list_says_none() {
    assert_eq!(passed(Some(json!("secret"))).await, [json!([]), json!([])]);
}

#[tokio::test]
async fn sh11c_the_instances_not_being_read_are_passed_on() {
    let ids = json!(["0f902a3d", "11111111"]);
    assert_eq!(passed(Some(ids.clone())).await, [ids.clone(), ids]);
}
