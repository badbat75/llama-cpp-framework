//! The Strata server and model profile documents (98b.B1 and 98c.B1,
//! `fe/briefs/98b-strata-server-profile.md` and `98c-strata-model-profile.md`):
//! `GET` serves the document with `engine: "strata"`, the save writes the
//! manager's `strata/` file, and a key outside the Strata set is refused by
//! the bff before the manager writes. Through
//! `pai_bff::router_with_session_and_versions_dir` with a fake manager that
//! serves the `strata/` files and records each write, a fake authenticator and
//! a versions directory holding the Strata backend. Red today: the bff reads
//! `server@<id>.ini` and `models.ini`, not the Strata files.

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
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(200);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:53004";
const REVISION_KEY: [u8; 16] = [0; 16];

const STRATA_SERVER: &str = "[Server]\nParallel = 2\nAnswerRoom = on\n";
const STRATA_MODELS: &str = "[gamma]\narch = hy4\npack = /models/g\n";

type Writes = Arc<Mutex<Vec<String>>>;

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

/// A manager that serves the Strata files named in `files` and records the
/// name of each revision-checked write.
struct FakeManager {
    files: BTreeMap<String, String>,
    writes: Writes,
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
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Ok(self.files.get(name).map(|text| ManagerFile {
            text: text.clone(),
            withheld: false,
        }))
    }
    fn write_file(&self, _name: &str, _contents: &str, _keep: bool) -> Result<(), ClientError> {
        Ok(())
    }
    /// The manager's compare and swap: the write lands only when `expected`
    /// is the file's current text, else it is `Changed` and nothing is logged.
    fn write_file_if(
        &self,
        name: &str,
        _contents: &str,
        expected: &str,
    ) -> Result<Affected, ClientError> {
        let current = self.files.get(name).map(String::as_str).unwrap_or("");
        if expected != current {
            return Err(ClientError::Changed);
        }
        self.writes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(name.to_string());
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
        Ok(vec![ServerProfileInfo {
            id: "beta".into(),
            engine: "strata".into(),
            port: 8580,
            tags: Vec::new(),
            instance: None,
        }])
    }
    fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        Ok(Vec::new())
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
    writes: Writes,
    /// Keeps the versions directory alive while the app lives.
    _versions: tempfile::TempDir,
}

fn app() -> App {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, text) in [
        ("llama.cpp", "b5000"),
        ("strata", "0.7.0"),
        ("strata-hip", "0.7.0"),
    ] {
        std::fs::write(dir.path().join(name), text).expect("file");
    }
    let mut files = BTreeMap::new();
    files.insert(
        "strata/server@beta.ini".to_string(),
        STRATA_SERVER.to_string(),
    );
    files.insert("strata/models.ini".to_string(), STRATA_MODELS.to_string());
    let writes = Writes::default();
    let (f, w) = (files.clone(), writes.clone());
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager {
            files: f.clone(),
            writes: w.clone(),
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
        writes,
        _versions: dir,
    }
}

impl App {
    fn writes(&self) -> Vec<String> {
        self.writes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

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

    /// Signed in, one request with an optional JSON body: the status and JSON.
    async fn call(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let cookie = self.sign_in().await;
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::COOKIE, cookie);
        let body = match body {
            Some(value) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let mut request = builder.body(body).expect("request");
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
        (
            status,
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("not JSON ({e}): {text:?}")),
        )
    }

    /// The revision of the document `uri` answers, for a save to send back.
    async fn revision_of(&self, uri: &str) -> String {
        let (status, doc) = self.call(Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::OK, "{doc}");
        doc["revision"].as_str().expect("a revision").to_string()
    }
}

#[tokio::test]
async fn b98b1_the_server_document_of_a_strata_profile_carries_its_engine_and_values() {
    let app = app();
    let (status, doc) = app
        .call(Method::GET, "/api/profiles/server/beta", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert_eq!(doc["engine"], json!("strata"), "{doc}");
    assert_eq!(doc["engineAvailable"], json!(true), "{doc}");
    assert_eq!(
        doc["values"],
        json!({ "Parallel": "2", "AnswerRoom": "on" }),
        "{doc}"
    );
    assert_eq!(
        doc["defaults"],
        json!({ "ShutdownTimeout": "30", "AnswerRoom": "on", "ReasoningCloseRetry": "off" }),
        "{doc}"
    );
    assert_eq!(doc["backends"], json!(["hip"]), "{doc}");
}

#[tokio::test]
async fn b98b1_a_server_key_outside_the_eight_is_422_before_the_manager_writes() {
    let app = app();
    let revision = app.revision_of("/api/profiles/server/beta").await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/server/beta",
            Some(json!({ "values": { "Bogus": "1" }, "revision": revision })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["key"], json!("server-unknown-key"), "{body}");
    assert_eq!(body["field"], json!("Bogus"), "{body}");
    assert!(app.writes().is_empty(), "{:?}", app.writes());
}

#[tokio::test]
async fn b98b1_a_valid_save_of_a_strata_profile_writes_its_strata_file() {
    let app = app();
    let revision = app.revision_of("/api/profiles/server/beta").await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/server/beta",
            Some(json!({ "values": { "Parallel": "4" }, "revision": revision })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(app.writes(), vec!["strata/server@beta.ini".to_string()]);
}

#[tokio::test]
async fn b98c1_the_model_document_of_a_strata_profile_carries_its_engine_and_values() {
    let app = app();
    let (status, doc) = app
        .call(Method::GET, "/api/profiles/model/gamma", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert_eq!(doc["engine"], json!("strata"), "{doc}");
    assert_eq!(doc["engineAvailable"], json!(true), "{doc}");
    assert_eq!(
        doc["values"],
        json!({ "arch": "hy4", "pack": "/models/g" }),
        "{doc}"
    );
}

#[tokio::test]
async fn b98c1_a_model_key_outside_the_strata_set_is_422_before_the_manager_writes() {
    let app = app();
    let revision = app.revision_of("/api/profiles/model/gamma").await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/model/gamma",
            Some(json!({ "values": { "bogus-key": "1" }, "revision": revision })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["key"], json!("model-profile-unknown-key"), "{body}");
    assert_eq!(body["field"], json!("bogus-key"), "{body}");
    assert!(app.writes().is_empty(), "{:?}", app.writes());
}

#[tokio::test]
async fn b98c1_a_valid_save_of_a_strata_model_profile_writes_strata_models_ini() {
    let app = app();
    let revision = app.revision_of("/api/profiles/model/gamma").await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/model/gamma",
            Some(json!({ "values": { "arch": "inkling2" }, "revision": revision })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(app.writes(), vec!["strata/models.ini".to_string()]);
}

#[tokio::test]
async fn b98c1_a_no_op_save_of_a_strata_model_profile_writes_nothing() {
    // The stored value is `hy4`: saving it again changes no byte, so no write
    // (llama.cpp's save behaves the same way).
    let app = app();
    let revision = app.revision_of("/api/profiles/model/gamma").await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/model/gamma",
            Some(json!({ "values": { "arch": "hy4" }, "revision": revision })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(app.writes().is_empty(), "{:?}", app.writes());
}

#[tokio::test]
async fn b98b1_a_stale_revision_on_a_strata_save_is_409_and_writes_nothing() {
    let app = app();
    let stale = "0".repeat(64);
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/server/beta",
            Some(json!({ "values": { "Parallel": "4" }, "revision": stale })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["key"], json!("server-changed-elsewhere"), "{body}");
    assert!(app.writes().is_empty(), "{:?}", app.writes());
}

#[tokio::test]
async fn s7m5_a_stale_revision_on_a_strata_model_save_is_409_and_writes_nothing() {
    let app = app();
    let stale = "0".repeat(64);
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/model/gamma",
            Some(json!({ "values": { "arch": "inkling2" }, "revision": stale })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        body["key"],
        json!("model-profile-changed-elsewhere"),
        "{body}"
    );
    assert!(app.writes().is_empty(), "{:?}", app.writes());
}
