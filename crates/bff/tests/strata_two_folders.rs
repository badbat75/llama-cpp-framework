//! The node's engines read from the REAL layout of the packages (user,
//! 2026-12-17: "in the web UI I cannot create Strata profiles"): llama.cpp's
//! version files in llama.cpp's folder, Strata's in Strata's own, which under
//! the test redirect are `<root>/versions/llama.cpp` and `<root>/versions/strata`
//! (`pai_core::bff_cfg::versions_dir_of`). The router is the one the service
//! builds (`router_with_session`, which reads the folders of its install), so
//! no test hands a folder. The older fixtures put both engines' files in ONE
//! folder, which is how the defect stayed hidden. Red today: every reader asks
//! the one folder of llama.cpp (`bff_cfg::versions_dir`), which holds no Strata
//! file, and under the redirect it is not even there.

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
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(200);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:53009";
const REVISION_KEY: [u8; 16] = [0; 16];

const STRATA_SERVER: &str = "[Server]\nParallel = 2\nAnswerRoom = on\n";
const STRATA_MODELS: &str = "[gamma]\narch = hy4\npack = /models/g\n";

type Log = Arc<Mutex<Vec<String>>>;

/// The data root is process-wide: the tests of this file take turns.
static ROOT_TURN: Mutex<()> = Mutex::new(());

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

/// Serves the Strata files and records every write and create.
struct FakeManager {
    files: BTreeMap<String, String>,
    log: Log,
}

impl FakeManager {
    fn record(&self, line: String) {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(line);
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
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Ok(self.files.get(name).map(|text| ManagerFile {
            text: text.clone(),
            withheld: false,
        }))
    }
    fn write_file(&self, _name: &str, _contents: &str, _keep: bool) -> Result<(), ClientError> {
        Ok(())
    }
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
        self.record(format!("write {name}"));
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
        Ok(vec![InstanceProfileInfo {
            id: "p2".into(),
            server_profile: "beta".into(),
            entries: Vec::new(),
            revision: String::new(),
        }])
    }
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        if profile == "p" {
            return Ok(InstanceProfileInfo {
                id: "p".into(),
                server_profile: "beta".into(),
                entries: vec!["s1".into()],
                revision: "[p]\nserver = beta\n[p/s1]\nenabled = true\n".into(),
            });
        }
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
    fn set_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
        _values: &[(String, String)],
        _expected: &str,
    ) -> Result<Affected, ClientError> {
        self.record(format!("set {profile} {model}"));
        Ok(Affected::default())
    }
    fn create_model_profile_in_engine(
        &self,
        engine: &str,
        name: &str,
        _from: &str,
        _values: &[(String, String)],
    ) -> Result<String, ClientError> {
        self.record(format!("create-in {engine} {name}"));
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
    /// The data root of the test and the turn on it, kept while the app lives.
    _root: tempfile::TempDir,
    _turn: MutexGuard<'static, ()>,
}

/// An app on a node that installed llama.cpp with `llama_files` in llama.cpp's
/// folder and Strata with `strata_files` in Strata's own folder.
fn app(llama_files: &[(&str, &str)], strata_files: &[(&str, &str)]) -> App {
    let turn = ROOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().expect("tempdir");
    pai_core::paths::redirect_for_tests(root.path());
    for (package, files) in [("llama.cpp", llama_files), ("strata", strata_files)] {
        let dir = root.path().join("versions").join(package);
        std::fs::create_dir_all(&dir).expect("versions folder");
        for (name, text) in files {
            std::fs::write(dir.join(name), text).expect("version file");
        }
    }
    let mut files = BTreeMap::new();
    files.insert(
        "strata/server@beta.ini".to_string(),
        STRATA_SERVER.to_string(),
    );
    files.insert("strata/models.ini".to_string(), STRATA_MODELS.to_string());
    let log = Log::default();
    let (f, l) = (files, log.clone());
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager {
            files: f.clone(),
            log: l.clone(),
        }) as Client)
    });
    let clock = FakeClock(Arc::new(Mutex::new(Instant::now())));
    let router = pai_bff::router_with_session(
        connect,
        TIMEOUT,
        Arc::new(FakeAuth),
        clock.clock(),
        REVISION_KEY,
    );
    App {
        router,
        log,
        _root: root,
        _turn: turn,
    }
}

/// The real two-folder node with Strata's HIP backend.
fn real() -> App {
    app(
        &[("llama.cpp", "b5000")],
        &[("strata", "0.7.0"), ("strata-hip", "0.7.0")],
    )
}

impl App {
    fn log(&self) -> Vec<String> {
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

    async fn revision_of(&self, uri: &str) -> String {
        let (status, doc) = self.call(Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::OK, "{doc}");
        doc["revision"].as_str().expect("a revision").to_string()
    }
}

#[tokio::test]
async fn t1_engines_lists_llama_cpp_from_its_folder_and_strata_from_its_own() {
    let (status, body) = real().call(Method::GET, "/api/engines", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ids: Vec<&str> = body
        .as_array()
        .expect("rows")
        .iter()
        .map(|row| row["id"].as_str().expect("id"))
        .collect();
    assert_eq!(ids, vec!["llama.cpp", "strata"], "{body}");
    assert_eq!(body[1]["version"], json!("0.7.0"), "{body}");
    assert_eq!(
        body[1]["backends"],
        json!([{ "name": "hip", "version": "0.7.0" }]),
        "{body}"
    );
}

#[tokio::test]
async fn t2_strata_with_no_backend_in_its_folder_is_still_not_listed() {
    // The rule of `versions::installed` stands per folder: Strata's own file alone serves nothing.
    let app = app(&[("llama.cpp", "b5000")], &[("strata", "0.7.0")]);
    let (_, body) = app.call(Method::GET, "/api/engines", None).await;
    assert_eq!(
        body.as_array().expect("rows").len(),
        1,
        "only llama.cpp: {body}"
    );
}

#[tokio::test]
async fn t3_a_strata_create_is_accepted_by_the_engine_check() {
    let app = real();
    let (status, body) = app
        .call(
            Method::POST,
            "/api/profiles/model",
            Some(json!({ "engine": "strata", "name": "Mine" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body, json!({ "id": "c0ffee01" }));
    assert_eq!(app.log(), vec!["create-in strata Mine".to_string()]);
}

#[tokio::test]
async fn t4_the_about_place_lists_both_engines() {
    let (status, body) = real().call(Method::GET, "/api/node", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let engines: Vec<&str> = body["engines"]
        .as_array()
        .expect("engines")
        .iter()
        .map(|row| row["engine"].as_str().or(row["id"].as_str()).expect("name"))
        .collect();
    assert_eq!(engines, vec!["llama.cpp", "strata"], "{body}");
}

#[tokio::test]
async fn t5_the_server_document_of_the_strata_profile_is_strata_s() {
    let (status, doc) = real()
        .call(Method::GET, "/api/profiles/server/beta", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert_eq!(doc["engine"], json!("strata"), "{doc}");
    assert_eq!(
        doc["values"],
        json!({ "Parallel": "2", "AnswerRoom": "on" }),
        "{doc}"
    );
}

#[tokio::test]
async fn t6_a_server_save_of_the_strata_profile_goes_to_strata_s_file() {
    let app = real();
    let revision = app.revision_of("/api/profiles/server/beta").await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/server/beta",
            Some(json!({ "values": { "Parallel": "4" }, "revision": revision })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(app.log(), vec!["write strata/server@beta.ini".to_string()]);
}

#[tokio::test]
async fn t7_the_model_document_of_a_strata_profile_is_strata_s() {
    let (status, doc) = real()
        .call(Method::GET, "/api/profiles/model/gamma", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert_eq!(doc["engine"], json!("strata"), "{doc}");
    assert_eq!(
        doc["values"],
        json!({ "arch": "hy4", "pack": "/models/g" }),
        "{doc}"
    );
}

#[tokio::test]
async fn t8_a_model_save_of_a_strata_profile_goes_to_strata_models_ini() {
    let app = real();
    let revision = app.revision_of("/api/profiles/model/gamma").await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/model/gamma",
            Some(json!({ "values": { "arch": "inkling2" }, "revision": revision })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(app.log(), vec!["write strata/models.ini".to_string()]);
}

#[tokio::test]
async fn t9_the_instance_profile_list_says_strata_for_a_strata_server_profile() {
    let (status, body) = real()
        .call(Method::GET, "/api/profiles/instance", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["rows"][0]["engine"], json!("strata"), "{body}");
}

#[tokio::test]
async fn t10_the_instance_profile_entry_of_a_strata_profile_carries_engine_strata() {
    let (status, doc) = real()
        .call(Method::GET, "/api/profiles/instance/p/models/s1", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert_eq!(doc["engine"], json!("strata"), "{doc}");
    assert_eq!(doc["engineAvailable"], json!(true), "{doc}");
}

#[tokio::test]
async fn t11_an_entry_save_of_a_strata_profile_is_judged_by_strata_s_keys() {
    let app = real();
    let revision = app.revision_of("/api/profiles/instance/p/models/s1").await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/instance/p/models/s1",
            Some(json!({ "values": { "ctx-size": "4096" }, "revision": revision })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["key"], json!("model-profile-unknown-key"), "{body}");
    assert!(app.log().is_empty(), "{:?}", app.log());
}
