//! `POST /api/profiles/model` with `engine` (98.B2, `fe/briefs/98-strata-web-ui.md`):
//! absent, the create is llama.cpp's as today; `strata` is written by the
//! manager's engine-named create; an engine not listed is 422 `unknown-engine`.
//! Through `pai_bff::router_with_session_and_versions_dir` with a fake manager
//! that records each create, a fake authenticator and a versions directory.
//! The bff judges the engine by the versions directory (`GET /api/engines`).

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
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(200);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:53002";
const REVISION_KEY: [u8; 16] = [0; 16];

type Log = Arc<Mutex<Vec<String>>>;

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

/// A manager that records each model profile create it is asked for.
struct FakeManager {
    log: Log,
}

impl FakeManager {
    fn record(&self, call: String) {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
    }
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
    fn create_model_profile_named(
        &self,
        name: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<String, ClientError> {
        let values: Vec<String> = values.iter().map(|(k, v)| format!("{k}={v}")).collect();
        self.record(format!(
            "create-named {name} from={from} values={}",
            values.join(",")
        ));
        Ok("beta1".to_string())
    }
    fn create_model_profile_in_engine(
        &self,
        engine: &str,
        name: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<String, ClientError> {
        let values: Vec<String> = values.iter().map(|(k, v)| format!("{k}={v}")).collect();
        self.record(format!(
            "create-in {engine} {name} from={from} values={}",
            values.join(",")
        ));
        Ok("c0ffee01".to_string())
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

fn app_with(files: &[(&str, &str)]) -> App {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).expect("file");
    }
    let log = Log::default();
    let l = log.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager { log: l.clone() }) as Client)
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

impl App {
    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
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

    /// Signed in, `POST /api/profiles/model` with `body`: the status and the JSON.
    async fn create(&self, body: Value) -> (StatusCode, Value) {
        let cookie = self.sign_in().await;
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/api/profiles/model")
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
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
        (
            status,
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("not JSON ({e}): {text:?}")),
        )
    }
}

const WITH_STRATA: &[(&str, &str)] = &[
    ("llama.cpp", "b5000"),
    ("strata", "0.7.0"),
    ("strata-hip", "0.7.0"),
];

#[tokio::test]
async fn b2_a_strata_create_by_name_is_drawn_by_the_manager_in_strata() {
    let app = app_with(WITH_STRATA);
    let (status, body) = app
        .create(json!({ "engine": "strata", "name": "Mine" }))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body, json!({ "id": "c0ffee01" }));
    assert!(
        app.calls()
            .iter()
            .any(|c| c == "create-in strata Mine from= values="),
        "{:?}",
        app.calls()
    );
}

#[tokio::test]
async fn b2_a_strata_create_from_a_strata_profile_names_its_source() {
    let app = app_with(WITH_STRATA);
    let (status, body) = app
        .create(json!({ "engine": "strata", "name": "Mine", "from": "beta" }))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(
        app.calls()
            .iter()
            .any(|c| c == "create-in strata Mine from=beta values="),
        "{:?}",
        app.calls()
    );
}

#[tokio::test]
async fn b2_an_absent_engine_is_the_llama_cpp_create_as_today() {
    let app = app_with(WITH_STRATA);
    let (status, body) = app.create(json!({ "name": "Mine", "from": "beta" })).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body, json!({ "id": "beta1" }));
    assert_eq!(
        app.calls(),
        vec!["create-named Mine from=beta values=".to_string()]
    );
}

#[tokio::test]
async fn b2_an_engine_not_listed_is_422_unknown_engine_on_engine() {
    let app = app_with(WITH_STRATA);
    let (status, body) = app
        .create(json!({ "engine": "nope", "name": "Mine" }))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["key"], json!("unknown-engine"), "{body}");
    assert_eq!(body["field"], json!("engine"), "{body}");
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

#[tokio::test]
async fn b2_strata_not_installed_refuses_a_strata_create_as_unknown_engine() {
    let app = app_with(&[("llama.cpp", "b5000")]);
    let (status, body) = app
        .create(json!({ "engine": "strata", "name": "Mine" }))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["key"], json!("unknown-engine"), "{body}");
    assert_eq!(body["field"], json!("engine"), "{body}");
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

#[tokio::test]
async fn b2_a_strata_create_with_values_is_refused_before_the_manager() {
    // Assumption: an empty Strata profile is created without `values` ("no
    // `values`" in 98.B2's row), so a body that carries them is malformed.
    // The control first: the same create without `values` is accepted, so
    // the refusal below is the `values`, not a body the bff cannot read.
    let app = app_with(WITH_STRATA);
    let (control, body) = app
        .create(json!({ "engine": "strata", "name": "Mine" }))
        .await;
    assert_eq!(control, StatusCode::CREATED, "control: {body}");
    let before = app.calls().len();
    let (status, body) = app
        .create(json!({
            "engine": "strata",
            "name": "Mine",
            "values": { "model": "/m/x.gguf" }
        }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["key"], json!("model-profiles-malformed"), "{body}");
    assert_eq!(
        app.calls().len(),
        before,
        "the refused body reached the manager: {:?}",
        app.calls()
    );
}
