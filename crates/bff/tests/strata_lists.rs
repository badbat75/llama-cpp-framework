//! The profile lists of a node with Strata (user, 2026-12-17: the Strata server
//! profile 2b01e0a2 opens but is not in the Server profiles list). Brief 98.10 and
//! 98.11: every list carries the Strata rows with `engine` and `engineAvailable`
//! (false when only its profiles remain, no Strata version file), the llama.cpp
//! rows unchanged. Built as `strata_two_folders.rs` does: the real two-folder
//! layout under the test redirect.

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::{
    ClientError, InstanceInfo, InstanceProfileInfo, InstanceState, ManagerClient, ManagerFile,
    ServerProfileInfo,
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

const STRATA_MODELS: &str = "[gamma]\narch = hy4\npack = /models/g\n";
const LLAMA_MODELS: &str = "[alpha]\nmodel = a.gguf\n";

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

/// Serves one llama.cpp and one Strata profile of each kind.
struct FakeManager {
    files: BTreeMap<String, String>,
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
        let row = |id: &str, engine: &str, port: u16| ServerProfileInfo {
            id: id.into(),
            engine: engine.into(),
            port,
            tags: Vec::new(),
            instance: None,
        };
        Ok(vec![
            row("alpha", "llama.cpp", 8080),
            row("beta", "strata", 8580),
        ])
    }
    fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        let row = |id: &str, server: &str| InstanceProfileInfo {
            id: id.into(),
            server_profile: server.into(),
            entries: Vec::new(),
            revision: format!("[{id}]\nserver = {server}\n"),
        };
        let mut rows = vec![row("p1", "alpha"), row("p2", "beta")];
        rows[1].revision = "[p2]\nserver = beta\n[p2/s1]\nenabled = true\n".into();
        Ok(rows)
    }
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        self.instance_profiles()?
            .into_iter()
            .find(|p| p.id == profile)
            .ok_or_else(|| ClientError::NoInstanceProfile(profile.to_string()))
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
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
    /// The data root of the test and the turn on it, kept while the app lives.
    _root: tempfile::TempDir,
    _turn: MutexGuard<'static, ()>,
}

/// An app on a node that installed llama.cpp with `llama_files` in llama.cpp's
/// folder and Strata with `strata_files` in Strata's own folder.
fn app(llama_files: &[(&str, &str)], strata_files: &[(&str, &str)]) -> App {
    app_serving(llama_files, strata_files, STRATA_MODELS)
}

/// [`app`] with `strata_models` as Strata's model pool.
fn app_serving(
    llama_files: &[(&str, &str)],
    strata_files: &[(&str, &str)],
    strata_models: &str,
) -> App {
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
    files.insert("models.ini".to_string(), LLAMA_MODELS.to_string());
    files.insert("strata/models.ini".to_string(), strata_models.to_string());
    files.insert(
        "strata/server@beta.ini".to_string(),
        "[Server]\nParallel = 2\n".to_string(),
    );
    let f = files;
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager { files: f.clone() }) as Client)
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

/// Strata installed.
fn installed() -> App {
    app(
        &[("llama.cpp", "b5000")],
        &[("strata", "0.7.0"), ("strata-hip", "0.7.0")],
    )
}

/// Only its profiles remain: no Strata version file in its folder.
fn profiles_only() -> App {
    app(&[("llama.cpp", "b5000")], &[])
}

fn row<'a>(body: &'a Value, id: &str) -> &'a Value {
    body.as_array()
        .or_else(|| body["rows"].as_array())
        .expect("rows")
        .iter()
        .find(|r| r["id"] == json!(id))
        .unwrap_or_else(|| panic!("no row {id} in {body}"))
}

fn not_unavailable(row: &Value) {
    assert_ne!(row["engineAvailable"], json!(false), "{row}");
}

#[tokio::test]
async fn l1_server_list_carries_the_strata_row_when_strata_is_installed() {
    let (status, body) = installed()
        .call(Method::GET, "/api/profiles/server", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(row(&body, "beta")["engine"], json!("strata"), "{body}");
    assert_eq!(row(&body, "beta")["engineAvailable"], json!(true), "{body}");
}

#[tokio::test]
async fn l2_server_list_marks_the_strata_row_unavailable_when_only_its_profiles_remain() {
    let (status, body) = profiles_only()
        .call(Method::GET, "/api/profiles/server", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(row(&body, "beta")["engine"], json!("strata"), "{body}");
    assert_eq!(
        row(&body, "beta")["engineAvailable"],
        json!(false),
        "{body}"
    );
}

#[tokio::test]
async fn l3_server_list_llama_rows_are_unchanged() {
    for make in [installed as fn() -> App, profiles_only] {
        let app = make();
        let (_, body) = app.call(Method::GET, "/api/profiles/server", None).await;
        let alpha = row(&body, "alpha");
        assert_eq!(alpha["engine"], json!("llama.cpp"), "{body}");
        assert_eq!(alpha["port"], json!(8080), "{body}");
        not_unavailable(alpha);
    }
}

#[tokio::test]
async fn l4_model_list_carries_the_strata_row_when_strata_is_installed() {
    let (status, body) = installed()
        .call(Method::GET, "/api/profiles/model", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        row(&body, "gamma")["engines"],
        json!([{"id": "strata", "available": true}]),
        "{body}"
    );
}

#[tokio::test]
async fn l5_model_list_marks_the_strata_row_unavailable_when_only_its_profiles_remain() {
    let (status, body) = profiles_only()
        .call(Method::GET, "/api/profiles/model", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        row(&body, "gamma")["engines"],
        json!([{"id": "strata", "available": false}]),
        "{body}"
    );
}

#[tokio::test]
async fn l6_model_list_llama_rows_are_unchanged() {
    for make in [installed as fn() -> App, profiles_only] {
        let app = make();
        let (_, body) = app.call(Method::GET, "/api/profiles/model", None).await;
        let alpha = row(&body, "alpha");
        assert_eq!(
            alpha["engines"],
            json!([{"id": "llama.cpp", "available": true}]),
            "{body}"
        );
        assert_eq!(alpha["model"], json!("a.gguf"), "{body}");
    }
}

#[tokio::test]
async fn l7_instance_list_marks_a_strata_row_by_its_engine_and_availability() {
    let (_, on) = installed()
        .call(Method::GET, "/api/profiles/instance", None)
        .await;
    assert_eq!(row(&on, "p2")["engine"], json!("strata"), "{on}");
    assert_eq!(row(&on, "p2")["engineAvailable"], json!(true), "{on}");
    let (_, off) = profiles_only()
        .call(Method::GET, "/api/profiles/instance", None)
        .await;
    assert_eq!(row(&off, "p2")["engine"], json!("strata"), "{off}");
    assert_eq!(row(&off, "p2")["engineAvailable"], json!(false), "{off}");
}

#[tokio::test]
async fn l8_instance_list_llama_row_is_unchanged() {
    for make in [installed as fn() -> App, profiles_only] {
        let app = make();
        let (_, body) = app.call(Method::GET, "/api/profiles/instance", None).await;
        assert_eq!(row(&body, "p1")["engine"], json!("llama.cpp"), "{body}");
        not_unavailable(row(&body, "p1"));
    }
}

#[tokio::test]
async fn d1_the_strata_server_profile_opens_with_its_engine_unavailable() {
    let (status, doc) = profiles_only()
        .call(Method::GET, "/api/profiles/server/beta", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert_eq!(doc["engine"], json!("strata"), "{doc}");
    assert_eq!(doc["engineAvailable"], json!(false), "{doc}");
}

#[tokio::test]
async fn d2_the_strata_model_profile_opens_with_its_engine_unavailable() {
    let (status, doc) = profiles_only()
        .call(Method::GET, "/api/profiles/model/gamma/document", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert_eq!(doc["forms"]["strata"]["available"], json!(false), "{doc}");
}

#[tokio::test]
async fn d3_the_strata_entry_page_opens_with_its_engine_unavailable() {
    let (status, doc) = profiles_only()
        .call(Method::GET, "/api/profiles/instance/p2/models/s1", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert_eq!(doc["engine"], json!("strata"), "{doc}");
    assert_eq!(doc["engineAvailable"], json!(false), "{doc}");
}

#[tokio::test]
async fn d4_the_documents_are_available_when_strata_is_installed() {
    let app = installed();
    for uri in [
        "/api/profiles/server/beta",
        "/api/profiles/instance/p2/models/s1",
    ] {
        let (status, doc) = app.call(Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {doc}");
        assert_eq!(doc["engine"], json!("strata"), "{uri}: {doc}");
        assert_eq!(doc["engineAvailable"], json!(true), "{uri}: {doc}");
    }
    let (status, doc) = app
        .call(Method::GET, "/api/profiles/model/gamma/document", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert_eq!(doc["forms"]["strata"]["available"], json!(true), "{doc}");
}

/// NM126.3: a Strata row's `model` is `native`, else `pack`, else empty.
#[tokio::test]
async fn nm126_3_a_strata_row_names_native_else_pack() {
    let app = app_serving(
        &[],
        &[],
        "[both]\nnative = /models/n.gguf\npack = /models/p\n\n\
         [packed]\npack = /models/x.strata\n\n[bare]\nshape = hy4\n",
    );
    let (status, body) = app.call(Method::GET, "/api/profiles/model", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for (id, model) in [
        ("both", "/models/n.gguf"),
        ("packed", "/models/x.strata"),
        ("bare", ""),
    ] {
        assert_eq!(row(&body, id)["model"], json!(model), "{id}: {body}");
    }
}
