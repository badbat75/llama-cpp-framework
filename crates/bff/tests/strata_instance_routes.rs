//! Brief 102 (`fe/briefs/102-strata-instances.md`), criteria 102.B1 and 102.B2,
//! ARCHITECTURE.md "S6d decisions" 1 and 5. The manager answers the bus's
//! `Instances` rows with every engine, while `ListInstances` names llama.cpp's
//! ids only (decision 2). Through `pai_bff::router_with_session_and_versions_dir`
//! with a fake manager that answers so, and a fake authenticator; never the
//! real bus, pipe or PAM.
//!
//! Each request is one `tower::ServiceExt::oneshot` under a deadline, so a bff
//! that waits on the manager fails instead of hanging.

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::{
    Affected, ClientError, InstanceInfo, InstanceProfileInfo, InstanceState, ManagerClient,
    ManagerFile,
};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(200);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:53004";
const REVISION_KEY: [u8; 16] = [0; 16];
const LLAMA_ID: &str = "0a1b2c3d";
const STRATA_ID: &str = "0f902a3d";
/// The record each engine keeps (`instances.ini` of llama.cpp, `strata/instances.ini` of Strata):
/// the revision an address or bind write of an instance of that engine carries.
const LLAMA_RECORD: &str = "[0a1b2c3d]\nPort = 8080\n";
const STRATA_RECORD: &str = "[0f902a3d]\nPort = 8580\nEngine = strata\n";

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

/// A manager of a node with one llama.cpp instance (`llama`) and the rows its
/// `Instances` answer gives (`rows`, `Err` for a manager with no such verb).
/// `list_instances` names llama.cpp's ids only, as the bus does in S6d1. The
/// per-instance verbs answer for an id the fake knows, in its list or in its
/// rows, and `NoInstance` for any other, as the manager does.
struct FakeManager {
    rows: Result<Vec<InstanceInfo>, ClientError>,
    log: Log,
}

impl FakeManager {
    fn known(&self, id: &str) -> bool {
        id == LLAMA_ID
            || self
                .rows
                .as_ref()
                .is_ok_and(|rows| rows.iter().any(|row| row.id == id))
    }

    fn verb(&self, id: &str, verb: &str) -> Result<(), ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("{verb} {id}"));
        if self.known(id) {
            Ok(())
        } else {
            Err(ClientError::NoInstance)
        }
    }
}

impl FakeManager {
    /// The record of `id`'s engine, as the manager's compare reads it: Strata's
    /// row takes `strata/instances.ini`, every other id llama.cpp's `instances.ini`.
    fn record_of(&self, id: &str) -> &'static str {
        let strata = self.rows.as_ref().is_ok_and(|rows| {
            rows.iter()
                .any(|row| row.id == id && row.engine == "strata")
        });
        if strata {
            STRATA_RECORD
        } else {
            LLAMA_RECORD
        }
    }

    /// An address or bind write: `NoInstance` for an unknown id, `Changed` when the
    /// revision is not the record of the id's engine (the manager's compare), else done.
    fn write_instance(&self, id: &str, revision: &str) -> Result<Affected, ClientError> {
        if !self.known(id) {
            return Err(ClientError::NoInstance);
        }
        if revision != self.record_of(id) {
            return Err(ClientError::Changed);
        }
        Ok(Affected::default())
    }
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec![LLAMA_ID.to_string()])
    }
    fn status(&self, id: &str) -> Result<InstanceState, ClientError> {
        if self.known(id) {
            Ok(InstanceState::Active)
        } else {
            Err(ClientError::NoInstance)
        }
    }
    fn start(&self, id: &str) -> Result<(), ClientError> {
        self.verb(id, "start")
    }
    fn stop(&self, id: &str) -> Result<(), ClientError> {
        self.verb(id, "stop")
    }
    fn restart(&self, id: &str) -> Result<(), ClientError> {
        self.verb(id, "restart")
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        self.rows.clone()
    }
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("instance_profile {profile}"));
        Ok(InstanceProfileInfo {
            id: profile.to_string(),
            server_profile: "beta".to_string(),
            entries: Vec::new(),
            revision: "r7".to_string(),
        })
    }
    fn set_instance_profile(
        &self,
        instance: &str,
        profile: &str,
        revision: &str,
    ) -> Result<Affected, ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!(
                "set_instance_profile {instance} {profile} {revision}"
            ));
        if self.known(instance) {
            Ok(Affected::default())
        } else {
            Err(ClientError::NoInstance)
        }
    }
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("read {name}"));
        Ok(Some(ManagerFile {
            text: match name {
                "instances.ini" => LLAMA_RECORD,
                "strata/instances.ini" => STRATA_RECORD,
                _ => "[Server]\n",
            }
            .to_string(),
            withheld: false,
        }))
    }
    fn write_file(&self, name: &str, _contents: &str, _keep: bool) -> Result<(), ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("write {name}"));
        Ok(())
    }
    fn write_file_if(
        &self,
        name: &str,
        _contents: &str,
        _expected: &str,
    ) -> Result<Affected, ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("write {name}"));
        Ok(Affected::default())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn set_instance_address(
        &self,
        instance: &str,
        host: &str,
        port: &str,
        revision: &str,
    ) -> Result<Affected, ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!(
                "set_instance_address {instance} {host} {port} {revision}"
            ));
        self.write_instance(instance, revision)
    }
    fn set_instance_bind(
        &self,
        instance: &str,
        bind: &str,
        port: &str,
        dynamic: bool,
        revision: &str,
    ) -> Result<Affected, ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!(
                "set_instance_bind {instance} {bind} {port} {dynamic} {revision}"
            ));
        self.write_instance(instance, revision)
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
    log: Log,
    /// Keeps the versions directory alive while the app lives.
    _versions: tempfile::TempDir,
}

fn llama_row() -> InstanceInfo {
    InstanceInfo {
        id: LLAMA_ID.to_string(),
        engine: "llama.cpp".to_string(),
        server_profile: Some("alpha".to_string()),
        port: 8080,
        profile_tags: Vec::new(),
        instance_tags: Vec::new(),
        label: None,
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: None,
        hostname: None,
        display: String::new(),
        bind: String::new(),
        dynamic_port: false,
        urls: Vec::new(),
        ..Default::default()
    }
}

fn strata_row() -> InstanceInfo {
    InstanceInfo {
        id: STRATA_ID.to_string(),
        engine: "strata".to_string(),
        server_profile: Some("beta".to_string()),
        port: 8580,
        profile_tags: Vec::new(),
        instance_tags: Vec::new(),
        label: None,
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: None,
        hostname: None,
        display: String::new(),
        bind: String::new(),
        dynamic_port: false,
        urls: Vec::new(),
        ..Default::default()
    }
}

/// The app of a node whose manager answers `rows` for `Instances`.
fn app_with(rows: Result<Vec<InstanceInfo>, ClientError>) -> App {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = Log::default();
    let l = log.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager {
            rows: rows.clone(),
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

/// The app of a node with a llama.cpp instance and a Strata instance.
fn app() -> App {
    app_with(Ok(vec![llama_row(), strata_row()]))
}

impl App {
    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Sign `alice` in and return the cookie the browser sends back.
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

    /// One request under the session `cookie`: its status and its JSON body
    /// (`Null` for an empty or non-JSON body).
    async fn ask(
        &self,
        method: Method,
        uri: &str,
        cookie: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::COOKIE, cookie);
        let body = match body {
            Some(json) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(json.to_string())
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
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
}

/// 102.B1: `GET /api/instances` lists the Strata row after llama.cpp's, with
/// its own `engine` and the fields of the manager's row.
#[tokio::test]
async fn b1_list_names_the_strata_row_with_its_engine() {
    let app = app();
    let cookie = app.sign_in().await;
    let (status, body) = app.ask(Method::GET, "/api/instances", &cookie, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let rows = body.as_array().expect("a list of rows");
    let ids: Vec<&str> = rows
        .iter()
        .map(|row| row["id"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(ids, [LLAMA_ID, STRATA_ID], "{body}");
    assert_eq!(rows[0]["engine"], "llama.cpp", "{body}");
    let strata = &rows[1];
    assert_eq!(strata["engine"], "strata", "{body}");
    assert_eq!(strata["port"], 8580, "{body}");
    assert_eq!(strata["serverProfile"], "beta", "{body}");
    assert_eq!(strata["converged"], true, "{body}");
    assert_eq!(strata["reason"], Value::Null, "{body}");
    assert_eq!(strata["pendingRestart"], false, "{body}");
}

/// 102.B1 (failure path): a manager whose `Instances` answer fails still
/// answers the list with llama.cpp's rows and no Strata row.
#[tokio::test]
async fn b1_list_answers_llama_rows_when_instances_fails() {
    let app = app_with(Err(ClientError::Other("no Instances verb".into())));
    let cookie = app.sign_in().await;
    let (status, body) = app.ask(Method::GET, "/api/instances", &cookie, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let rows = body.as_array().expect("a list of rows");
    assert_eq!(rows.len(), 1, "{body}");
    assert_eq!(rows[0]["id"], LLAMA_ID, "{body}");
    assert_eq!(rows[0]["engine"], "llama.cpp", "{body}");
}

/// 102.B2: `PUT /api/instances/<strata id>/profile` reaches the manager for a
/// Strata id the list shows.
#[tokio::test]
async fn b2_profile_write_accepts_a_strata_id() {
    let app = app();
    let cookie = app.sign_in().await;
    let (status, body) = app
        .ask(
            Method::PUT,
            &format!("/api/instances/{STRATA_ID}/profile"),
            &cookie,
            Some(json!({ "instanceProfile": "p-strata" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        app.calls()
            .iter()
            .any(|call| call == &format!("set_instance_profile {STRATA_ID} p-strata r7")),
        "{:?}",
        app.calls()
    );
}

/// 102.B2: `PUT /api/instances/<strata id>/address` reaches the manager for a
/// Strata id the list shows.
#[tokio::test]
async fn b2_address_write_accepts_a_strata_id() {
    let app = app();
    let cookie = app.sign_in().await;
    let (status, body) = app
        .ask(
            Method::PUT,
            &format!("/api/instances/{STRATA_ID}/address"),
            &cookie,
            Some(json!({ "hostname": "127.0.0.1", "port": "8580" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        app.calls().iter().any(|call| {
            call.starts_with(&format!("set_instance_address {STRATA_ID} 127.0.0.1 8580"))
        }),
        "{:?}",
        app.calls()
    );
}

/// 102.B2: `POST /api/instances/<strata id>/start` is answered by the manager,
/// 204, for a Strata id the list shows: the run verbs pass the id on, and the
/// fake refuses only an id it does not know.
#[tokio::test]
async fn b2_start_verb_reaches_the_manager_for_a_strata_id() {
    let app = app();
    let cookie = app.sign_in().await;
    let (status, body) = app
        .ask(
            Method::POST,
            &format!("/api/instances/{STRATA_ID}/start"),
            &cookie,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert!(
        app.calls().contains(&format!("start {STRATA_ID}")),
        "{:?}",
        app.calls()
    );
}

/// 102.B2 (negative control): an id in neither record stays
/// `client-no-instance`, and nothing is written for it. This is the control of
/// the profile and address pins above.
#[tokio::test]
async fn b2_profile_write_of_an_id_in_neither_record_is_no_instance() {
    let app = app();
    let cookie = app.sign_in().await;
    let (status, body) = app
        .ask(
            Method::PUT,
            "/api/instances/ffffffff/profile",
            &cookie,
            Some(json!({ "instanceProfile": "p-strata" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["key"], "client-no-instance", "{body}");
    assert!(
        !app.calls()
            .iter()
            .any(|call| call.starts_with("set_instance_profile")),
        "{:?}",
        app.calls()
    );
}

/// 102.B1: an id both records hold is one row, llama.cpp's: the instance is in
/// `ListInstances` and in the rows, and the list names it once.
#[tokio::test]
async fn b1_an_id_in_both_records_is_one_llama_row() {
    let app = app();
    let cookie = app.sign_in().await;
    let (status, body) = app.ask(Method::GET, "/api/instances", &cookie, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let rows = body.as_array().expect("a list of rows");
    let named: Vec<&Value> = rows.iter().filter(|row| row["id"] == LLAMA_ID).collect();
    assert_eq!(named.len(), 1, "{body}");
    assert_eq!(named[0]["engine"], "llama.cpp", "{body}");
}

/// 102.B2 (failure path): a llama.cpp id's profile write still lands when the
/// manager's `Instances` answer fails: the write reads the ids, not the rows.
#[tokio::test]
async fn b2_profile_write_of_a_llama_id_lands_when_instances_fails() {
    let app = app_with(Err(ClientError::Other("no Instances verb".into())));
    let cookie = app.sign_in().await;
    let (status, body) = app
        .ask(
            Method::PUT,
            &format!("/api/instances/{LLAMA_ID}/profile"),
            &cookie,
            Some(json!({ "instanceProfile": "p-strata" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        app.calls()
            .contains(&format!("set_instance_profile {LLAMA_ID} p-strata r7")),
        "{:?}",
        app.calls()
    );
}

/// 102.B2: `GET /api/instances/<strata id>/server` answers 404
/// `client-no-instance` and reads no file: a Strata instance's server profile
/// is not llama.cpp's `server@<profile>.ini` (ARCHITECTURE.md S6d decision 5).
#[tokio::test]
async fn b2_server_read_of_a_strata_id_is_no_instance_and_reads_no_file() {
    let app = app();
    let cookie = app.sign_in().await;
    let (status, body) = app
        .ask(
            Method::GET,
            &format!("/api/instances/{STRATA_ID}/server"),
            &cookie,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["key"], "client-no-instance", "{body}");
    assert!(
        !app.calls()
            .iter()
            .any(|call| call.starts_with("read ") || call.starts_with("write ")),
        "{:?}",
        app.calls()
    );
}

/// 102.B2: `PUT /api/instances/<strata id>/server` answers 404
/// `client-no-instance` and writes no file (ARCHITECTURE.md S6d decision 5).
#[tokio::test]
async fn b2_server_write_of_a_strata_id_is_no_instance_and_writes_no_file() {
    let app = app();
    let cookie = app.sign_in().await;
    // A save body the bff accepts: the document the llama.cpp instance reads.
    let (status, document) = app
        .ask(
            Method::GET,
            &format!("/api/instances/{LLAMA_ID}/server"),
            &cookie,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{document}");
    let body = json!({ "revision": document["revision"], "values": document["values"] });
    let before = app.calls().len();
    let (status, answer) = app
        .ask(
            Method::PUT,
            &format!("/api/instances/{STRATA_ID}/server"),
            &cookie,
            Some(body),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
    assert_eq!(answer["key"], "client-no-instance", "{answer}");
    assert!(
        !app.calls()[before..]
            .iter()
            .any(|call| call.starts_with("read ") || call.starts_with("write ")),
        "{:?}",
        app.calls()
    );
}

/// 102.B2 (S6d2): the address write of a Strata id sends Strata's record text as the revision
/// (`strata/instances.ini`), the manager's compare covers the file it changes, and it succeeds.
#[tokio::test]
async fn b3_address_write_of_a_strata_id_sends_its_record_as_revision() {
    let app = app();
    let cookie = app.sign_in().await;
    let (status, body) = app
        .ask(
            Method::PUT,
            &format!("/api/instances/{STRATA_ID}/address"),
            &cookie,
            Some(json!({ "hostname": "127.0.0.1", "port": "8580" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let want = format!("set_instance_address {STRATA_ID} 127.0.0.1 8580 {STRATA_RECORD}");
    assert!(app.calls().contains(&want), "{:?}", app.calls());
}

/// 102.B2 (S6d2): the bind write of a Strata id sends Strata's record text as the revision and
/// succeeds (the manager refuses a stale revision as 409 `stale-revision`).
#[tokio::test]
async fn b3_bind_write_of_a_strata_id_sends_its_record_as_revision() {
    let app = app();
    let cookie = app.sign_in().await;
    let (status, body) = app
        .ask(
            Method::PUT,
            &format!("/api/instances/{STRATA_ID}/address"),
            &cookie,
            Some(json!({ "bind": "localhost", "port": 8580, "dynamicPort": false })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let want = format!("set_instance_bind {STRATA_ID} localhost 8580 false {STRATA_RECORD}");
    assert!(app.calls().contains(&want), "{:?}", app.calls());
}

/// 102.B2 (S6d2) control: the address write of a llama.cpp id still sends llama.cpp's
/// `instances.ini` text as the revision.
#[tokio::test]
async fn b3_address_write_of_a_llama_id_sends_its_record_as_revision() {
    let app = app();
    let cookie = app.sign_in().await;
    let (status, body) = app
        .ask(
            Method::PUT,
            &format!("/api/instances/{LLAMA_ID}/address"),
            &cookie,
            Some(json!({ "hostname": "127.0.0.1", "port": "8081" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let want = format!("set_instance_address {LLAMA_ID} 127.0.0.1 8081 {LLAMA_RECORD}");
    assert!(app.calls().contains(&want), "{:?}", app.calls());
}

/// 102.B2 (S6d2) control: the bind write of a llama.cpp id still sends llama.cpp's record.
#[tokio::test]
async fn b3_bind_write_of_a_llama_id_sends_its_record_as_revision() {
    let app = app();
    let cookie = app.sign_in().await;
    let (status, body) = app
        .ask(
            Method::PUT,
            &format!("/api/instances/{LLAMA_ID}/address"),
            &cookie,
            Some(json!({ "bind": "localhost", "port": 8081, "dynamicPort": false })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let want = format!("set_instance_bind {LLAMA_ID} localhost 8081 false {LLAMA_RECORD}");
    assert!(app.calls().contains(&want), "{:?}", app.calls());
}
