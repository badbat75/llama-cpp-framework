//! `PUT /api/settings/{setting}` (NS4b, ARCHITECTURE.md step 13f): one of the
//! node's settings written as the signed-in user, through
//! `pai_bff::router_with_session` with a fake manager and a fake authenticator,
//! never the bus, pipe or PAM.
//!
//! The contract (the setting names are those `GET /api/settings` answers):
//! - a session is needed: with none, 401 `session-required` and the manager is
//!   not connected to;
//! - the body is `{value, expected}`, both strings; any other body is 400 and the
//!   manager is not asked;
//! - a setting outside the four `GET /api/settings` names is 404 and the manager
//!   is not asked (assumed: the route checks the name itself);
//! - success is 204, no body, the manager asked once, as the signed-in user
//!   (`connect(Some(user))`), with the setting's name, the value and `expected`;
//! - the manager's `Invalid` refusal is 422 `{key, args, field}`, `field` naming
//!   the setting (assumed: the setting's dotted name, as `GET` spells it);
//! - the manager's `Changed` is 409 `node-setting-changed`;
//! - the manager's `NotAuthorized` is 403 `session-not-administrator` and the
//!   session ends, as every `As` write does.

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::checks::Refusal;
use pai_core::client::{
    ClientError, GatewayUnit, InstanceInfo, InstanceState, ManagerClient, ManagerFile,
    NodeSettingsReply,
};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(200);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:51004";
const REVISION_KEY: [u8; 16] = [0; 16];
const BODY: &str = r#"{"value":"127.0.0.1:23605","expected":"127.0.0.1:23600"}"#;

type Log = Arc<Mutex<Vec<String>>>;
type Principals = Arc<Mutex<Vec<Option<String>>>>;

/// The fake's answer to `set_node_setting`, one value for every call.
type Write = Arc<Mutex<Result<(), ClientError>>>;

struct FakeManager {
    log: Log,
    write: Write,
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
        Err(ClientError::Unavailable)
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        Err(ClientError::Unavailable)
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
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn write_file(&self, _n: &str, _c: &str, _k: bool) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn set_boot_enabled(&self, _id: &str, _e: bool) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn authenticate(&self, _u: &str, _p: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
    fn node_settings(&self) -> Result<NodeSettingsReply, ClientError> {
        Ok(NodeSettingsReply {
            settings: vec![],
            gateway: GatewayUnit {
                installed: false,
                enabled: false,
                state: "inactive".into(),
            },
            gateway_source: "manager".into(),
        })
    }
    fn set_node_setting(&self, key: &str, value: &str, expected: &str) -> Result<(), ClientError> {
        self.record(format!("set_node_setting|{key}|{value}|{expected}"));
        self.write.lock().unwrap_or_else(|e| e.into_inner()).clone()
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

struct App {
    router: Router,
    log: Log,
    connects: Arc<AtomicUsize>,
    principals: Principals,
    write: Write,
}

fn app() -> App {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let principals: Principals = Arc::new(Mutex::new(Vec::new()));
    let write: Write = Arc::new(Mutex::new(Ok(())));
    let (l, c, p, w) = (
        log.clone(),
        connects.clone(),
        principals.clone(),
        write.clone(),
    );
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        p.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(principal.map(str::to_string));
        Ok(Box::new(FakeManager {
            log: l.clone(),
            write: w.clone(),
        }) as Client)
    });
    let start = Instant::now();
    let clock: pai_bff::session::Clock = Arc::new(move || start);
    let router =
        pai_bff::router_with_session(connect, TIMEOUT, Arc::new(FakeAuth), clock, REVISION_KEY);
    App {
        router,
        log,
        connects,
        principals,
        write,
    }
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
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn principals(&self) -> Vec<Option<String>> {
        self.principals
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn assert_asked_nothing(&self, what: &str) {
        assert_eq!(self.connects.load(Ordering::SeqCst), 0, "{what}: connected");
        assert!(self.calls().is_empty(), "{what}: {:?}", self.calls());
    }
    fn refuse_with(&self, answer: ClientError) {
        *self.write.lock().unwrap_or_else(|e| e.into_inner()) = Err(answer);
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
    /// `PUT /api/settings/{setting}` with `body`, the cookie when there is one.
    async fn put(&self, setting: &str, cookie: Option<&str>, body: &str) -> Reply {
        let mut builder = Request::builder()
            .method(Method::PUT)
            .uri(format!("/api/settings/{setting}"))
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let request = builder.body(Body::from(body.to_string())).expect("request");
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
    /// `GET /api/settings` with `cookie`, to see whether a session still lives.
    async fn get_settings(&self, cookie: &str) -> StatusCode {
        let request = Request::builder()
            .method(Method::GET)
            .uri("/api/settings")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .expect("request");
        tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("answered in time")
            .expect("infallible")
            .status()
    }
}

/// No session: 401 `session-required` and the manager is not connected to.
#[tokio::test]
async fn settings_write_needs_a_session() {
    let app = app();
    let r = app.put("gateway.listen", None, BODY).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "session-required", "args": []}));
    app.assert_asked_nothing("a write with no session");
}

/// A signed-in user's write is 204 with no body, and the manager is asked once,
/// as that user, with the setting's name, the value and `expected`.
#[tokio::test]
async fn settings_write_is_204_and_asks_the_manager_once_as_the_signed_in_user() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app.put("gateway.listen", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert!(r.body.is_empty(), "a 204 has no body: {:?}", r.body);
    assert_eq!(app.principals(), vec![Some("alice".to_string())]);
    assert_eq!(
        app.calls(),
        vec!["set_node_setting|gateway.listen|127.0.0.1:23605|127.0.0.1:23600".to_string()]
    );
}

/// The second setting of the write, `node.engine-ports`, goes through the same
/// route under its `GET /api/settings` name, with the range as its value.
#[tokio::test]
async fn settings_write_takes_the_engine_ports_under_its_get_name() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":"23700-23799","expected":"23620-23699"}"#;
    let r = app.put("node.engine-ports", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert_eq!(
        app.calls(),
        vec!["set_node_setting|node.engine-ports|23700-23799|23620-23699".to_string()]
    );
}

/// A refusal of the value is 422 `{key, args, field}`, `field` naming the setting.
#[tokio::test]
async fn settings_write_refused_by_the_manager_is_422_with_the_field() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "node-listen-invalid",
        values: vec!["localhost:23605".into()],
    }));
    let cookie = app.sign_in().await;
    let body = r#"{"value":"localhost:23605","expected":"127.0.0.1:23600"}"#;
    let r = app.put("gateway.listen", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({
            "key": "node-listen-invalid",
            "args": ["localhost:23605"],
            "field": "gateway.listen"
        })
    );
}

/// A stale `expected` (the manager's `Changed`) is 409, and the session lives on.
#[tokio::test]
async fn settings_write_on_a_changed_file_is_409() {
    let app = app();
    app.refuse_with(ClientError::Changed);
    let cookie = app.sign_in().await;
    let r = app.put("gateway.listen", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "node-setting-changed", "args": []}),
        "{}",
        r.body
    );
    assert_eq!(
        app.get_settings(&cookie).await,
        StatusCode::OK,
        "the session lives on"
    );
}

/// A setting outside the four names `GET /api/settings` answers is 404, and the
/// manager is not asked.
#[tokio::test]
async fn settings_write_of_an_unknown_setting_is_404_and_the_manager_is_not_asked() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app.put("no.such.setting", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.body);
    // The route's own answer, not the router's `unknown-route` for a path nothing serves.
    assert_ne!(r.json()["key"], "unknown-route", "{}", r.body);
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

/// A manager that refuses the user (not a `pai` member) is 403
/// `session-not-administrator`, and the session ends.
#[tokio::test]
async fn settings_write_refused_as_not_administrator_ends_the_session() {
    let app = app();
    app.refuse_with(ClientError::NotAuthorized);
    let cookie = app.sign_in().await;
    let r = app.put("gateway.listen", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "session-not-administrator", "args": []})
    );
    assert_eq!(app.get_settings(&cookie).await, StatusCode::UNAUTHORIZED);
}

/// A body that is not the pair of strings is 400 and the manager is not asked.
#[tokio::test]
async fn settings_write_of_a_body_that_is_no_pair_is_400_and_the_manager_is_not_asked() {
    let app = app();
    let cookie = app.sign_in().await;
    let bodies = [
        "{}",
        r#"{"value":"127.0.0.1:23605"}"#,
        r#"{"expected":"127.0.0.1:23600"}"#,
        r#"{"value":5,"expected":"127.0.0.1:23600"}"#,
        r#"{"value":"127.0.0.1:23605","expected":null}"#,
        "not json",
    ];
    for body in bodies {
        let r = app.put("gateway.listen", Some(&cookie), body).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body:?}: {}", r.body);
    }
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}
