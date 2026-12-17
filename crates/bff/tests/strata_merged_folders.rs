//! Pins on the node's installed-engines merge (`node::merged_installed`), read through
//! the router the service builds under the data-root redirect, one folder per package
//! (`<root>/versions/llama.cpp`, `<root>/versions/strata`). Both are GUARDS: they pass
//! today, and keep the merge from changing under the two-folder layout.
//!   - a Strata file with a backend in BOTH folders gives ONE Strata row, from the
//!     first folder (llama.cpp's);
//!   - a node with Strata's files and no llama.cpp lists Strata alone, and the Strata
//!     server profile document still reads.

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
        _root: root,
        _turn: turn,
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

#[tokio::test]
async fn m1_a_strata_with_a_backend_in_both_folders_is_one_row_from_the_first_folder() {
    let app = app(
        &[("strata", "0.1.0"), ("strata-hip", "0.1.0")],
        &[("strata", "0.7.0"), ("strata-hip", "0.7.0")],
    );
    let (status, body) = app.call(Method::GET, "/api/engines", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let rows = body.as_array().expect("rows");
    assert_eq!(rows.len(), 1, "one Strata row, not two: {body}");
    assert_eq!(rows[0]["id"], json!("strata"), "{body}");
    assert_eq!(
        rows[0]["version"],
        json!("0.1.0"),
        "the first folder wins: {body}"
    );
}

#[tokio::test]
async fn m2_a_node_with_strata_alone_lists_strata_and_reads_its_server_profile() {
    let app = app(&[], &[("strata", "0.7.0"), ("strata-hip", "0.7.0")]);
    let (status, body) = app.call(Method::GET, "/api/engines", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ids: Vec<&str> = body
        .as_array()
        .expect("rows")
        .iter()
        .map(|row| row["id"].as_str().expect("id"))
        .collect();
    assert_eq!(ids, vec!["strata"], "{body}");
    let (status, doc) = app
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
