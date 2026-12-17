//! BL5s of "Bind addresses as a choice, and a dynamic port" (ARCHITECTURE.md,
//! step 13f; brief `fe/briefs/66-bind-choice.md` section 0, P1): the bff's
//! `GET /api/settings` carries the listen rows' choice (`bind`, `port`,
//! `legacy`, `revision`, `urls`) from the manager's `NodeSettings`, and a
//! `PUT /api/settings/web.listen` whose `expected` is the row's `revision`
//! sends that revision on to the manager unchanged (no 409 from the bff).
//!
//! Through `pai_bff::router_with_session` with a fake manager and a fake
//! authenticator, never the bus, pipe or PAM. This file has its own fake.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::bind::NodeInterface;
use pai_core::client::{
    Affected, ClientError, GatewayUnit, InstanceInfo, InstanceState, ManagerClient, ManagerFile,
    NodeSettingRow, NodeSettingsReply,
};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(500);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:51205";
const REVISION_KEY: [u8; 16] = [0; 16];

/// The calls the manager was asked, and the connect count.
#[derive(Default)]
struct Shared {
    calls: Mutex<Vec<String>>,
    connects: AtomicUsize,
}

struct FakeManager {
    shared: Arc<Shared>,
    settings: Vec<NodeSettingRow>,
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec![])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Inactive)
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        Ok(vec![])
    }
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Ok(None)
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn write_file(&self, _name: &str, _content: &str, _keep: bool) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
    fn node_settings(&self) -> Result<NodeSettingsReply, ClientError> {
        self.shared
            .calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push("node_settings".into());
        Ok(NodeSettingsReply {
            settings: self.settings.clone(),
            gateway: GatewayUnit {
                open: "no".into(),
                installed: false,
                enabled: false,
                state: "inactive".into(),
            },
            gateway_source: "manager".into(),
            gateway_row: None,
        })
    }
    fn node_interfaces(&self) -> Result<Vec<NodeInterface>, ClientError> {
        Ok(vec![])
    }
    fn set_node_setting(&self, key: &str, value: &str, expected: &str) -> Result<(), ClientError> {
        self.shared
            .calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("set_node_setting|{key}|{value}|{expected}"));
        Ok(())
    }
    fn set_instance_bind(
        &self,
        _instance: &str,
        _bind: &str,
        _port: &str,
        _dynamic: bool,
        _revision: &str,
    ) -> Result<Affected, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn set_instance_address(
        &self,
        _instance: &str,
        _host: &str,
        _port: &str,
        _revision: &str,
    ) -> Result<Affected, ClientError> {
        Err(ClientError::Unavailable)
    }
}

struct FakeAuth;

impl Authenticator for FakeAuth {
    fn authenticate(&self, user: &str, password: &str) -> Result<Identity, AuthError> {
        if password == "correct horse" && user == "alice" {
            Ok(Identity {
                user: user.to_string(),
            })
        } else {
            Err(AuthError::BadCredentials)
        }
    }
}

/// A listen row as the manager answers it, the fields BL5s adds set.
fn listen_row(name: &str, bind: Option<&str>, port: Option<u16>) -> NodeSettingRow {
    NodeSettingRow {
        name: name.into(),
        value: None,
        effective: None,
        reason: None,
        bind: bind.map(str::to_string),
        port,
        legacy: None,
        revision: Some("rev-1".into()),
        urls: Vec::new(),
    }
}

/// The four rows the manager answers: `web.listen` holds `web`, the other three
/// are the defaults a node with no files answers.
fn settings(web: NodeSettingRow) -> Vec<NodeSettingRow> {
    vec![
        web,
        listen_row("gateway.listen", None, None),
        listen_row("node.engine-ports", None, None),
        listen_row("node.models-dir", None, None),
    ]
}

struct App {
    router: Router,
    shared: Arc<Shared>,
}

fn app(web: NodeSettingRow) -> App {
    let shared = Arc::new(Shared::default());
    let s = shared.clone();
    let rows = settings(web);
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        s.connects.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeManager {
            shared: s.clone(),
            settings: rows.clone(),
        }) as Client)
    });
    let start = Instant::now();
    let clock: pai_bff::session::Clock = Arc::new(move || start);
    let router = pai_bff::router_with_session(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock,
        REVISION_KEY,
    );
    App { router, shared }
}

struct Reply {
    status: StatusCode,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {:?}", self.body))
    }
}

impl App {
    fn calls(&self) -> Vec<String> {
        self.shared
            .calls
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
                json!({"username": "alice", "password": "correct horse"}).to_string(),
            ))
            .expect("request");
        request
            .extensions_mut()
            .insert(ConnectInfo(CLIENT.parse::<SocketAddr>().expect("address")));
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("sign-in in time")
            .expect("infallible");
        assert_eq!(response.status(), StatusCode::OK);
        response
            .headers()
            .get(header::SET_COOKIE)
            .expect("cookie")
            .to_str()
            .expect("ascii")
            .split(';')
            .next()
            .expect("name=value")
            .trim()
            .to_string()
    }
    async fn send(&self, method: Method, uri: &str, cookie: &str, body: Option<&str>) -> Reply {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::COOKIE, cookie);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        let request = builder
            .body(Body::from(body.unwrap_or("").to_string()))
            .expect("request");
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
        Reply {
            status,
            body: String::from_utf8_lossy(&bytes).to_string(),
        }
    }
}

/// The `web.listen` row a node with a saved bind choice answers.
fn saved_web_row() -> NodeSettingRow {
    NodeSettingRow {
        effective: Some("127.0.0.1:23611".into()),
        urls: vec![
            "http://127.0.0.1:23611/".into(),
            "http://192.168.1.5:23611/".into(),
        ],
        ..listen_row("web.listen", Some("localhost"), Some(23611))
    }
}

/// bl5s 1a: `GET /api/settings` carries the saved choice on `web.listen`: the
/// canonical `bind`, the `port` as a number, the `revision` the page sends back.
#[tokio::test]
async fn bl5s_1a_the_settings_read_carries_the_saved_bind_and_port() {
    let app = app(saved_web_row());
    let cookie = app.sign_in().await;
    let r = app.send(Method::GET, "/api/settings", &cookie, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let web = &r.json()["settings"]["web.listen"];
    assert_eq!(web["bind"], "localhost", "bl5s 1a: bind, got {web}");
    assert_eq!(web["port"], 23611, "bl5s 1a: port, got {web}");
    assert_eq!(web["revision"], "rev-1", "bl5s 1a: revision, got {web}");
}

/// bl5s 1b: the `urls` the manager gives reach the page unchanged, in order.
#[tokio::test]
async fn bl5s_1b_the_settings_read_carries_the_urls() {
    let app = app(saved_web_row());
    let cookie = app.sign_in().await;
    let r = app.send(Method::GET, "/api/settings", &cookie, None).await;
    assert_eq!(
        r.json()["settings"]["web.listen"]["urls"],
        json!(["http://127.0.0.1:23611/", "http://192.168.1.5:23611/"]),
        "bl5s 1b: urls"
    );
}

/// bl5s 1c: an earlier single address reads as `bind` null with its literal as
/// `legacy`; the page shows the earlier address until a choice is saved.
#[tokio::test]
async fn bl5s_1c_an_earlier_listen_reads_as_legacy_with_bind_null() {
    let legacy = NodeSettingRow {
        value: Some("127.0.0.1:23601".into()),
        effective: Some("127.0.0.1:23601".into()),
        legacy: Some("127.0.0.1:23601".into()),
        ..listen_row("web.listen", None, None)
    };
    let app = app(legacy);
    let cookie = app.sign_in().await;
    let r = app.send(Method::GET, "/api/settings", &cookie, None).await;
    let web = &r.json()["settings"]["web.listen"];
    assert!(web["bind"].is_null(), "bl5s 1c: bind null, got {web}");
    assert_eq!(
        web["legacy"], "127.0.0.1:23601",
        "bl5s 1c: legacy, got {web}"
    );
}

/// bl5s 2: a save whose `expected` is the row's `revision` reaches the manager
/// with that revision, unchanged, and is not refused by the bff.
#[tokio::test]
async fn bl5s_2_a_save_with_the_rows_revision_reaches_the_manager_unchanged() {
    let app = app(saved_web_row());
    let cookie = app.sign_in().await;
    let read = app.send(Method::GET, "/api/settings", &cookie, None).await;
    let revision = read.json()["settings"]["web.listen"]["revision"]
        .as_str()
        .expect("bl5s 2: the row carries its revision")
        .to_string();
    let body = json!({"value": {"bind": "eno1", "port": 23611}, "expected": revision}).to_string();
    let r = app
        .send(
            Method::PUT,
            "/api/settings/web.listen",
            &cookie,
            Some(&body),
        )
        .await;
    assert_ne!(
        r.status,
        StatusCode::CONFLICT,
        "bl5s 2: not Changed: {}",
        r.body
    );
    let sent = app
        .calls()
        .into_iter()
        .find(|c| c.starts_with("set_node_setting|web.listen|"))
        .expect("bl5s 2: the write reaches the manager");
    assert!(
        sent.ends_with("|rev-1"),
        "bl5s 2: the manager is sent the row's revision, got {sent}"
    );
}
