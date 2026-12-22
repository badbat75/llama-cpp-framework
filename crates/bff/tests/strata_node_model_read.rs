//! The node's Strata model profile `5e1a6831` (2026-12-17 defect: the page said "The model
//! profile could not be read"): `GET /api/profiles/model/5e1a6831` through the shipped router
//! with a fake manager holding the node's real `strata/models.ini` section answers 200 with a
//! document the page accepts: strings only in `values`, `projectUrl` null for engine strata.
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
const STRATA_MODELS: &str = "[5e1a6831]
arch = qwen4exp_q4_lite
display-name = swift-qwen4-35b-a3b-Q8_K_XL
expert-profile = /var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/expert-profile-40x256.bin
min-p = 0.0
mmproj = /var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/mmproj-BF16.gguf
mtp = /var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/mtp-rt
native = /var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/trunk40.gguf
native-dense-gguf = /var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/trunk40.gguf
pack = /var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/pack
ple-gguf = /var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/Swift-Qwen4-35B-A3B-Q8_K_XL-00002-of-00002.gguf
presence-penalty = 0.0
reasoning-effort = xhigh
repetition-penalty = 1.0
shape = q4_lite
spec = 3
spec-min-p = 0.5
temperature = 1.0
tokenizer = /var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/pack/tokenizer
top-k = 20
top-p = 0.95
";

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
    let (f, w) = (files.clone(), writes);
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
        _versions: dir,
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
#[tokio::test]
async fn nd1_the_read_of_the_nodes_strata_model_profile_answers_a_document_the_page_accepts() {
    let app = app();
    let (status, doc) = app
        .call(Method::GET, "/api/profiles/model/5e1a6831/document", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert_eq!(doc["forms"]["llama.cpp"], Value::Null, "{doc}");
    let strata = &doc["forms"]["strata"];
    assert_eq!(strata["available"], true, "{doc}");
    assert_eq!(doc["id"], "5e1a6831");
    assert!(
        doc["id"].is_string(),
        "the page's guard needs a string id: {doc}"
    );
    assert!(doc["revision"].is_string(), "{doc}");
    let neutral = doc["values"].as_object().expect("values object");
    let form = strata["values"].as_object().expect("form values object");
    // Every line of the section but its name, which is no value.
    assert_eq!(neutral.len() + form.len(), 19, "{doc}");
    assert!(!form.contains_key("display-name"), "{doc}");
    assert!(
        neutral.values().chain(form.values()).all(Value::is_string),
        "{doc}"
    );
}

#[tokio::test]
async fn nd2_an_upper_case_id_reads_the_same_document_with_the_sections_spelling() {
    let app = app();
    let (status, doc) = app
        .call(Method::GET, "/api/profiles/model/5E1A6831/document", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert_eq!(doc["id"], "5e1a6831", "{doc}");
}
