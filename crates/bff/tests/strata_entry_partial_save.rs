//! A Strata entry save that changes one key must keep the entry's other keys
//! (node defect 2026-12-17: kv back to its default dropped gpu, max-context and
//! vision). The page sends a Strata entry's CHANGED rows alone
//! (`StrataEntryCards.tsx`), the manager writes an entry WHOLE from the values it
//! is handed (`set_instance_profile_model`), so the bff must merge the entry's
//! current keys under the sent ones (a null removes its key) before the call.
//! Through `pai_bff::router_with_session_and_versions_dir` with a fake manager
//! that records the values it is asked to write.

//! routes know no Strata keys.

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
const CLIENT: &str = "127.0.0.1:53005";
const REVISION_KEY: [u8; 16] = [0; 16];

type Log = Arc<Mutex<Vec<String>>>;

/// One configuration on, the new one (`s1`) switched off by the manager.
/// The pool: the entry holds its imported keys.
const HELD: &str = "[p]\nserver = beta\n[p/s1]\nsame-as = gamma\ndisplay-name = box\ngpu = 0,1\nmax-context = 262144\nvision = gpu\nkv = int8\n";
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
    /// The instances the manager answers as running after an entry save.
    running: Vec<String>,
    /// The pool once a save carrying `same-as` landed: that line moved, as the manager leaves it.
    landed: Arc<Mutex<Option<String>>>,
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
            revision: self
                .landed
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
                .unwrap_or_else(|| self.pool.into()),
        })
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
        values: &[(String, String)],
        _revision: &str,
    ) -> Result<Affected, ClientError> {
        let mut keys: Vec<String> = values.iter().map(|(k, v)| format!("{k}={v}")).collect();
        keys.sort();
        self.record(format!("set {profile} {model} {}", keys.join(";")));
        if let Some((_, id)) = values.iter().find(|(k, _)| k == "same-as") {
            let moved = self
                .pool
                .replace("same-as = gamma", &format!("same-as = {id}"));
            *self.landed.lock().unwrap_or_else(|e| e.into_inner()) = Some(moved);
        }
        Ok(Affected {
            running: self.running.clone(),
            not_converged: Vec::new(),
        })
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
    app_running(server, pool, &[])
}

fn app_running(server: &'static str, pool: &'static str, running: &[&str]) -> App {
    let running: Vec<String> = running.iter().map(|id| id.to_string()).collect();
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
    let landed = Arc::new(Mutex::new(None));
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager {
            server,
            pool,
            log: l.clone(),
            running: running.clone(),
            landed: landed.clone(),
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

/// The keys the one save handed the manager, sorted.
async fn saved(values: Value) -> (StatusCode, Vec<String>) {
    let app = app("beta", HELD);
    let (read, doc) = app
        .call(Method::GET, "/api/profiles/instance/p/models/s1", None)
        .await;
    assert_eq!(read, StatusCode::OK, "{doc}");
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/instance/p/models/s1",
            Some(json!({ "values": values, "revision": doc["revision"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let set = app
        .calls()
        .into_iter()
        .find(|c| c.starts_with("set p s1 "))
        .expect("the manager was asked to write the entry");
    let keys = set["set p s1 ".len()..]
        .split(';')
        .filter(|k| !k.is_empty())
        .map(str::to_string)
        .collect();
    (status, keys)
}

#[tokio::test]
async fn kv_back_to_default_keeps_gpu_max_context_and_vision() {
    let (_, keys) = saved(json!({ "kv": null })).await;
    assert_eq!(
        keys,
        vec!["gpu=0,1", "max-context=262144", "vision=gpu"],
        "kv removed, the untouched keys kept: {keys:?}"
    );
}

#[tokio::test]
async fn one_changed_key_keeps_the_others() {
    let (_, keys) = saved(json!({ "gpu": "0,2" })).await;
    assert_eq!(
        keys,
        vec!["gpu=0,2", "kv=int8", "max-context=262144", "vision=gpu"],
        "{keys:?}"
    );
}

#[tokio::test]
async fn a_key_outside_the_shadow_set_is_422_and_calls_no_write() {
    let app = app("beta", HELD);
    let (_, doc) = app
        .call(Method::GET, "/api/profiles/instance/p/models/s1", None)
        .await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/instance/p/models/s1",
            Some(json!({ "values": { "ctx-size": "4096" }, "revision": doc["revision"] })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(
        app.calls().iter().all(|c| !c.starts_with("set ")),
        "{:?}",
        app.calls()
    );
}

/// The JSON a Strata entry save answers when the manager names a running instance.
async fn answer_of(values: Value) -> Value {
    let app = app_running("beta", HELD, &["0f902a3d"]);
    let (_, doc) = app
        .call(Method::GET, "/api/profiles/instance/p/models/s1", None)
        .await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/instance/p/models/s1",
            Some(json!({ "values": values, "revision": doc["revision"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// Node defect 2026-12-17: a rename of a Strata entry offered no restart. The save's JSON
/// carries the running instance in `running`, the field the page reads.
#[tokio::test]
async fn a_strata_entry_rename_answers_the_running_instance() {
    let body = answer_of(json!({ "display-name": "Renamed" })).await;
    assert_eq!(body["running"], json!(["0f902a3d"]), "{body}");
}

/// The same for a save that changes another key.
#[tokio::test]
async fn a_strata_entry_key_save_answers_the_running_instance() {
    let body = answer_of(json!({ "gpu": "0,2" })).await;
    assert_eq!(body["running"], json!(["0f902a3d"]), "{body}");
}

/// CM2: a model change of a configuration on `server`: what the manager was handed, and the
/// original the read answers after it.
async fn model_change(server: &'static str) -> (Vec<String>, Value) {
    let app = app(server, HELD);
    let (_, doc) = app
        .call(Method::GET, "/api/profiles/instance/p/models/s1", None)
        .await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/instance/p/models/s1",
            Some(json!({ "values": { "same-as": "delta" }, "revision": doc["revision"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, after) = app
        .call(Method::GET, "/api/profiles/instance/p/models/s1", None)
        .await;
    (app.calls(), after["shadowOf"]["id"].clone())
}

/// CM2: the Strata pre-check lets `same-as` through, the entry's other keys go with it, and the
/// read answers the new model.
#[tokio::test]
async fn cm2_a_strata_model_change_reaches_the_manager_with_the_held_keys() {
    let (calls, original) = model_change("beta").await;
    assert_eq!(
        calls,
        ["set p s1 gpu=0,1;kv=int8;max-context=262144;same-as=delta;vision=gpu"]
    );
    assert_eq!(original, json!("delta"));
}

/// CM2 (guard): llama.cpp's save passes `same-as` on as it is sent.
#[tokio::test]
async fn cm2_a_llama_model_change_reaches_the_manager() {
    let (calls, original) = model_change("alpha").await;
    assert_eq!(calls, ["set p s1 same-as=delta"]);
    assert_eq!(original, json!("delta"));
}

/// A hand-edited key in another case, held twice: the reader of the file keeps it, so a
/// `null` for the key removes every line of it from what the manager is handed.
#[tokio::test]
async fn a_null_removes_a_hand_written_key_in_any_case_and_twice() {
    let app = app("beta", HAND_EDITED);
    let (_, doc) = app
        .call(Method::GET, "/api/profiles/instance/p/models/s1", None)
        .await;
    let (status, body) = app
        .call(
            Method::PUT,
            "/api/profiles/instance/p/models/s1",
            Some(json!({ "values": { "kv": null }, "revision": doc["revision"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(app.calls(), ["set p s1 gpu=0,1"]);
}

/// [`HELD`]'s shape with `kv` written by hand, once in another case and once again.
const HAND_EDITED: &str =
    "[p]\nserver = beta\n[p/s1]\nsame-as = gamma\ndisplay-name = box\nKv = int8\ngpu = 0,1\nKV = int8\n";
