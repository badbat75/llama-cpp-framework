//! The instance entry routes of a Strata profile (98d.B1,
//! `fe/briefs/98d-strata-configuration.md`): the add's answer carries
//! `enabled` (llama.cpp's always true; a Strata add reads its new entry back:
//! false when that entry carries `enabled = false`, else true), the entry's
//! `GET` carries `engine: "strata"` and its Strata keys, a key outside the
//! Shadow set is 422, and switching a Strata configuration on while another is
//! on is 409 `strata-one-model`. Through `pai_bff::router_with_session_and_versions_dir`
//! with a fake manager serving one instance profile `p` (its server profile
//! `alpha` llama.cpp or `beta` Strata) and its pool text, a fake authenticator
//! and a versions directory. Red today: the add answers no `enabled`, the entry
//! routes know no Strata keys.

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::checks::Refusal;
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
const CLIENT: &str = "127.0.0.1:53005";
const REVISION_KEY: [u8; 16] = [0; 16];

type Log = Arc<Mutex<Vec<String>>>;

/// One configuration on, the new one (`s1`) switched off by the manager.
const ONE_ON: &str = "[p]\nserver = beta\n[p/gamma]\nenabled = true\n[p/s1]\nenabled = false\n";
/// No configuration on: the new one (`s1`) has no `enabled` line.
const NONE_ON: &str = "[p]\nserver = beta\n[p/s1]\nreplicas = 2\n";
/// A llama.cpp profile: the pool text the add reads back (no `enabled` line).
const LLAMA: &str = "[p]\nserver = alpha\n[p/s1]\n";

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

/// One instance profile `p` on `server`, its pool `pool`; the add answers the
/// shadow `s1`; every call is logged.
struct FakeManager {
    server: &'static str,
    pool: &'static str,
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
    fn server_profiles(&self) -> Result<Vec<ServerProfileInfo>, ClientError> {
        let engine = if self.server == "beta" {
            "strata"
        } else {
            "llama.cpp"
        };
        Ok(vec![ServerProfileInfo {
            id: self.server.into(),
            engine: engine.into(),
            port: 8580,
            tags: Vec::new(),
            instance: None,
        }])
    }
    fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        Ok(vec![self.instance_profile("p")?])
    }
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        if profile != "p" {
            return Err(ClientError::Other(format!("no profile {profile}")));
        }
        Ok(InstanceProfileInfo {
            id: "p".into(),
            server_profile: self.server.into(),
            entries: vec!["s1".into()],
            revision: self.pool.into(),
        })
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        Ok(Vec::new())
    }
    fn used_by(&self, _model: &str) -> Result<Vec<String>, ClientError> {
        Ok(Vec::new())
    }
    fn add_instance_profile_shadow(
        &self,
        profile: &str,
        original: &str,
        name: &str,
        _from_profile: &str,
        _from_entry: &str,
    ) -> Result<(String, Affected), ClientError> {
        self.record(format!("add {profile} {original} {name}"));
        Ok(("s1".into(), Affected::default()))
    }
    fn set_instance_profile_shadow_enabled(
        &self,
        profile: &str,
        shadow: &str,
        enabled: bool,
    ) -> Result<Affected, ClientError> {
        self.record(format!("enabled {profile} {shadow} {enabled}"));
        Err(ClientError::Invalid(Refusal {
            key: "strata-one-model",
            values: Vec::new(),
        }))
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

fn app(server: &'static str, pool: &'static str) -> App {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, text) in [
        ("llama.cpp", "b5000"),
        ("strata", "0.7.0"),
        ("strata-hip", "0.7.0"),
    ] {
        std::fs::write(dir.path().join(name), text).expect("file");
    }
    let log = Log::default();
    let l = log.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager {
            server,
            pool,
            log: l.clone(),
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
}

fn add_body() -> Value {
    json!({ "model": "gamma", "name": "gamma_box" })
}

#[tokio::test]
async fn d98_1_a_llama_cpp_add_answers_enabled_true() {
    let app = app("alpha", LLAMA);
    let (status, body) = app
        .call(
            Method::POST,
            "/api/profiles/instance/p/models",
            Some(add_body()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["enabled"], json!(true), "{body}");
}

#[tokio::test]
async fn d98_1_a_strata_add_with_none_on_answers_enabled_true() {
    let app = app("beta", NONE_ON);
    let (status, body) = app
        .call(
            Method::POST,
            "/api/profiles/instance/p/models",
            Some(add_body()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["enabled"], json!(true), "{body}");
}

#[tokio::test]
async fn d98_1_a_strata_add_with_one_on_answers_enabled_false() {
    let app = app("beta", ONE_ON);
    let (status, body) = app
        .call(
            Method::POST,
            "/api/profiles/instance/p/models",
            Some(add_body()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["enabled"], json!(false), "{body}");
}

#[tokio::test]
async fn d98_1_the_entry_of_a_strata_profile_carries_engine_and_its_strata_values() {
    let app = app("beta", ONE_ON);
    let (status, body) = app
        .call(Method::GET, "/api/profiles/instance/p/models/s1", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["engine"], json!("strata"), "{body}");
    assert_eq!(body["engineAvailable"], json!(true), "{body}");
}

#[tokio::test]
async fn d98_1_an_entry_key_outside_the_shadow_set_is_422_before_the_manager_writes() {
    let app = app("beta", ONE_ON);
    let (read, doc) = app
        .call(Method::GET, "/api/profiles/instance/p/models/s1", None)
        .await;
    assert_eq!(read, StatusCode::OK, "the entry is read first: {doc}");
    let revision = doc["revision"].clone();
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/instance/p/models/s1",
            Some(json!({ "values": { "ctx-size": "4096" }, "revision": revision })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["key"], json!("model-profile-unknown-key"), "{body}");
    assert_eq!(body["field"], json!("ctx-size"), "{body}");
    assert!(
        app.calls().iter().all(|c| !c.starts_with("enabled ")),
        "{:?}",
        app.calls()
    );
}

#[tokio::test]
async fn d98_1_switching_a_second_strata_configuration_on_is_409_strata_one_model() {
    let app = app("beta", ONE_ON);
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/instance/p/models/s1/enabled",
            Some(json!({ "enabled": true })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        body,
        json!({ "key": "strata-one-model", "args": [] }),
        "{body}"
    );
}
