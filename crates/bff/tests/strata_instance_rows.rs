//! `GET /api/profiles/instance` rows carry `engine` (98.B3,
//! `fe/briefs/98-strata-web-ui.md`): the engine of the row's server profile,
//! `llama.cpp` for a llama.cpp profile and `strata` for a Strata one. Through
//! `pai_bff::router_with_session_and_versions_dir` with a fake manager that
//! serves the two pools and a fake authenticator. Red today: the rows carry no
//! `engine` member.

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::{
    Affected, ClientError, InstanceInfo, InstanceProfileInfo, InstanceState, ManagerClient,
    ManagerFile, ServerProfileInfo,
};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(200);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:53003";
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

type Log = Arc<Mutex<Vec<String>>>;

/// A manager with one llama.cpp server profile (`alpha`) and one Strata
/// server profile (`beta`), each run by one instance profile. Every
/// `server_profiles` call is logged; with `servers_fail` the call fails with a
/// transport failure that is not "older manager".
struct FakeManager {
    log: Log,
    servers_fail: bool,
}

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
    fn server_profiles(&self) -> Result<Vec<ServerProfileInfo>, ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push("server-profiles".to_string());
        if self.servers_fail {
            return Err(ClientError::Io("the manager went away".into()));
        }
        Ok(vec![
            ServerProfileInfo {
                id: "alpha".into(),
                engine: "llama.cpp".into(),
                port: 8080,
                tags: Vec::new(),
                instance: None,
            },
            ServerProfileInfo {
                id: "beta".into(),
                engine: "strata".into(),
                port: 8580,
                tags: Vec::new(),
                instance: None,
            },
        ])
    }
    fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        Ok(vec![
            InstanceProfileInfo {
                id: "p1".into(),
                server_profile: "alpha".into(),
                entries: Vec::new(),
                revision: String::new(),
            },
            InstanceProfileInfo {
                id: "p2".into(),
                server_profile: "beta".into(),
                entries: Vec::new(),
                revision: String::new(),
            },
        ])
    }
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        self.instance_profiles()?
            .into_iter()
            .find(|p| p.id == profile)
            .ok_or_else(|| ClientError::Other(format!("no profile {profile}")))
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        Ok(Vec::new())
    }
    fn used_by(&self, _model: &str) -> Result<Vec<String>, ClientError> {
        Ok(Vec::new())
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
    log: Log,
    /// Keeps the versions directory alive while the app lives.
    _versions: tempfile::TempDir,
}

/// The app over a versions directory holding `files`; `servers_fail` makes the
/// manager's server profile list fail.
fn app_with(files: &[(&str, &str)], servers_fail: bool) -> App {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).expect("file");
    }
    let log = Log::default();
    let l = log.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager {
            log: l.clone(),
            servers_fail,
        }) as Client)
    });
    let clock = FakeClock(Arc::new(Mutex::new(Instant::now())));
    let router = pai_bff::router_with_session_and_versions_dir(
        connect,
        TIMEOUT,
        Arc::new(FakeAuth),
        clock.clock(),
        REVISION_KEY,
        Some(dir.path().to_path_buf()),
    );
    App {
        router,
        log,
        _versions: dir,
    }
}

/// The app of a node with llama.cpp and Strata installed.
fn app() -> App {
    app_with(
        &[
            ("llama.cpp", "b5000"),
            ("strata", "0.7.0"),
            ("strata-hip", "0.7.0"),
        ],
        false,
    )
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

    /// Signed in, `GET /api/profiles/instance`: the rows as JSON.
    async fn rows(&self) -> Vec<Value> {
        let cookie = self.sign_in().await;
        let mut request = Request::builder()
            .method(Method::GET)
            .uri("/api/profiles/instance")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .expect("request");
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
        let text = String::from_utf8_lossy(&bytes).into_owned();
        assert_eq!(status, StatusCode::OK, "{text}");
        let body: Value =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("not JSON ({e}): {text:?}"));
        body["rows"].as_array().expect("rows").clone()
    }
}

fn row<'a>(rows: &'a [Value], id: &str) -> &'a Value {
    rows.iter()
        .find(|r| r["id"] == json!(id))
        .unwrap_or_else(|| panic!("no row {id} in {rows:?}"))
}

#[tokio::test]
async fn b3_a_llama_cpp_row_says_llama_cpp() {
    let rows = app().rows().await;
    assert_eq!(row(&rows, "p1")["engine"], json!("llama.cpp"), "{rows:?}");
}

#[tokio::test]
async fn b3_a_row_of_a_strata_server_profile_says_strata() {
    let rows = app().rows().await;
    assert_eq!(row(&rows, "p2")["engine"], json!("strata"), "{rows:?}");
}

#[tokio::test]
async fn b3_a_llama_only_node_asks_the_manager_no_server_profile_list() {
    let app = app_with(&[("llama.cpp", "b5000")], false);
    let rows = app.rows().await;
    assert_eq!(row(&rows, "p1")["engine"], json!("llama.cpp"), "{rows:?}");
    let calls = app.log.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert!(
        !calls.iter().any(|c| c == "server-profiles"),
        "a llama.cpp-only node asked the server profile list: {calls:?}"
    );
}

#[tokio::test]
async fn b3_a_failed_server_profile_read_does_not_fail_a_llama_only_list() {
    let app = app_with(&[("llama.cpp", "b5000")], true);
    let rows = app.rows().await;
    assert_eq!(row(&rows, "p1")["engine"], json!("llama.cpp"), "{rows:?}");
}
