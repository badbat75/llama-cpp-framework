//! `GET /api/engines` (98.B1, `fe/briefs/98-strata-web-ui.md`): the node's
//! installed engines with a display name, llama.cpp first, Strata listed only
//! with at least one backend package. Through `pai_bff::router_with_session_and_versions_dir`
//! with a fake manager that is never asked, a fake authenticator and a
//! versions directory of the test. Red today: the route is not served yet.

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::{Affected, ClientError, InstanceState, ManagerClient, ManagerFile};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(200);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:53001";
const REVISION_KEY: [u8; 16] = [0; 16];

struct FakeAuth;

impl Authenticator for FakeAuth {
    fn authenticate(&self, user: &str, password: &str) -> Result<Identity, AuthError> {
        if password == "correct horse" {
            Ok(Identity {
                user: user.to_string(),
            })
        } else {
            Err(AuthError::BadCredentials)
        }
    }
}

/// A manager that is never asked for anything this route reads: the engines
/// come from the versions directory. Every call it gets is a failure.
struct FakeManager;

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(Vec::new())
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Inactive)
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
    fn write_file(&self, _name: &str, _contents: &str, _keep: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn write_file_if(
        &self,
        _name: &str,
        _contents: &str,
        _expected: &str,
    ) -> Result<Affected, ClientError> {
        Ok(Affected::default())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
}

struct FakeClock(Arc<Mutex<Instant>>);

impl FakeClock {
    fn clock(&self) -> pai_bff::session::Clock {
        let now = self.0.clone();
        Arc::new(move || *now.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

struct App {
    router: Router,
    connects: Arc<AtomicUsize>,
    /// Keeps the versions directory alive while the app lives.
    _versions: Option<tempfile::TempDir>,
}

/// A versions directory holding `files`, each name with its text.
fn versions_with(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).expect("file");
    }
    dir
}

fn app_with(files: Option<&[(&str, &str)]>) -> App {
    let connects = Arc::new(AtomicUsize::new(0));
    let c = connects.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeManager) as Client)
    });
    let clock = FakeClock(Arc::new(Mutex::new(Instant::now())));
    let versions = files.map(versions_with);
    let versions_dir = versions.as_ref().map(|d| d.path().to_path_buf());
    let router = pai_bff::router_with_session_and_versions_dir(
        connect,
        TIMEOUT,
        Arc::new(FakeAuth),
        clock.clock(),
        REVISION_KEY,
        versions_dir,
    );
    App {
        router,
        connects,
        _versions: versions,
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
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("sign-in answered in time")
            .expect("infallible");
        assert_eq!(response.status(), StatusCode::OK, "signed in");
        response
            .headers()
            .get(header::SET_COOKIE)
            .expect("a session cookie")
            .to_str()
            .expect("ascii cookie")
            .split(';')
            .next()
            .expect("name=value")
            .trim()
            .to_string()
    }

    /// `GET /api/engines` with the cookie (or none): the status and the body.
    async fn engines(&self, cookie: Option<&str>) -> (StatusCode, String) {
        let mut builder = Request::builder().method(Method::GET).uri("/api/engines");
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let mut request = builder.body(Body::empty()).expect("request");
        request
            .extensions_mut()
            .insert(ConnectInfo(CLIENT.parse::<SocketAddr>().expect("address")));
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("answered in time")
            .expect("infallible");
        let status = response.status();
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Signed in, the engines of the node as JSON.
    async fn engines_json(&self) -> Value {
        let cookie = self.sign_in().await;
        let (status, body) = self.engines(Some(&cookie)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        serde_json::from_str(&body).unwrap_or_else(|e| panic!("not JSON ({e}): {body:?}"))
    }
}

#[tokio::test]
async fn b1_engines_without_a_session_is_401_and_the_manager_is_not_asked() {
    let app = app_with(Some(&[("llama.cpp", "b5000")]));
    let (status, body) = app.engines(None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).expect("JSON"),
        json!({ "key": "session-required", "args": [] }),
    );
    assert_eq!(
        app.connects.load(Ordering::SeqCst),
        0,
        "the manager was asked"
    );
}

#[tokio::test]
async fn b1_a_node_with_only_the_llama_cpp_package_lists_one_row() {
    let app = app_with(Some(&[("llama.cpp", "b5000")]));
    let engines = app.engines_json().await;
    assert_eq!(
        engines,
        json!([{ "id": "llama.cpp", "name": "llama.cpp", "version": "b5000", "backends": [] }]),
    );
}

#[tokio::test]
async fn b1_strata_with_a_backend_package_is_listed_after_llama_cpp() {
    let app = app_with(Some(&[
        ("llama.cpp", "b5000"),
        ("strata", "0.7.0"),
        ("strata-hip", "0.7.0"),
    ]));
    let engines = app.engines_json().await;
    assert_eq!(
        engines,
        json!([
            { "id": "llama.cpp", "name": "llama.cpp", "version": "b5000", "backends": [] },
            {
                "id": "strata",
                "name": "strata",
                "version": "0.7.0",
                "backends": [{ "name": "hip", "version": "0.7.0" }]
            }
        ]),
    );
}

#[tokio::test]
async fn b1_strata_with_no_backend_package_is_not_listed() {
    let app = app_with(Some(&[("llama.cpp", "b5000"), ("strata", "0.7.0")]));
    let engines = app.engines_json().await;
    assert_eq!(
        engines,
        json!([{ "id": "llama.cpp", "name": "llama.cpp", "version": "b5000", "backends": [] }]),
    );
}

#[tokio::test]
async fn b1_no_engine_installed_answers_an_empty_list() {
    let app = app_with(Some(&[]));
    assert_eq!(app.engines_json().await, json!([]));
}
