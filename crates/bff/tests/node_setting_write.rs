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
//!   session ends, as every `As` write does;
//! - the manager's `AddressInUse` is 422: `bff-port-in-use` when it names the
//!   bff's service, `gateway-port-in-use` when it names the gateway's service,
//!   else `address-in-use` with that holder as its only arg;
//! - the manager's `Service` is 502 `client-service-failed`, a failure no arm
//!   names is 502 `client-other`, and its `Unavailable` is 504 `client-timeout`
//!   once the write was sent, else 503 `client-unavailable`;
//! - a body over `origin::MAX_BODY` is 413 `payload-too-large`, the manager not
//!   asked.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::bff_cfg;
use pai_core::checks::Refusal;
use pai_core::client::{
    ClientError, GatewayUnit, InstanceInfo, InstanceState, ManagerClient, ManagerFile,
    NodeSettingsReply,
};
use pai_core::gateway_cfg;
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

/// The error the fake's `connect` answers with when set: the manager is not
/// reached, so the write is never asked (`refuse_with` cannot say this, it only
/// answers a write the connect already handed over).
type ConnectFails = Arc<Mutex<Option<ClientError>>>;

/// A call the test holds once: the fake waits on the receiver (bounded by
/// `DEADLINE`, released by dropping the sender) before it goes on.
type Hold = Arc<Mutex<Option<std::sync::mpsc::Receiver<()>>>>;

/// Takes the hold of `slot`, if one is set, and waits on it.
fn wait_on(slot: &Hold) {
    let held = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(rx) = held {
        let _ = rx.recv_timeout(DEADLINE);
    }
}

struct FakeManager {
    log: Log,
    write: Write,
    hold_write: Hold,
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
                open: "no".into(),
                installed: false,
                enabled: false,
                state: "inactive".into(),
            },
            gateway_source: "manager".into(),
            gateway_row: None,
        })
    }
    fn set_node_setting(&self, key: &str, value: &str, expected: &str) -> Result<(), ClientError> {
        self.record(format!("set_node_setting|{key}|{value}|{expected}"));
        wait_on(&self.hold_write);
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
    connect_fails: ConnectFails,
    hold_connect: Hold,
    hold_write: Hold,
}

fn app() -> App {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let principals: Principals = Arc::new(Mutex::new(Vec::new()));
    let write: Write = Arc::new(Mutex::new(Ok(())));
    let connect_fails: ConnectFails = Arc::new(Mutex::new(None));
    let hold_connect: Hold = Arc::new(Mutex::new(None));
    let hold_write: Hold = Arc::new(Mutex::new(None));
    let (l, c, p, w, cf, hc, hw) = (
        log.clone(),
        connects.clone(),
        principals.clone(),
        write.clone(),
        connect_fails.clone(),
        hold_connect.clone(),
        hold_write.clone(),
    );
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        p.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(principal.map(str::to_string));
        wait_on(&hc);
        if let Some(err) = cf.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Err(err);
        }
        Ok(Box::new(FakeManager {
            log: l.clone(),
            write: w.clone(),
            hold_write: hw.clone(),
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
    App {
        router,
        log,
        connects,
        principals,
        write,
        connect_fails,
        hold_connect,
        hold_write,
    }
}

/// A sender that holds the next call of `slot` (the connect or the write) until
/// it is dropped; the fake's own bound (`DEADLINE`) is the backstop.
fn hold(slot: &Hold) -> std::sync::mpsc::Sender<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(rx);
    tx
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
    /// The fake's `connect` answers `answer` instead of a manager: the write is
    /// never asked, so `state.sent()` stays false (the 503 side of the split).
    fn fail_connect_with(&self, answer: ClientError) {
        *self.connect_fails.lock().unwrap_or_else(|e| e.into_inner()) = Some(answer);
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
        self.put_as_host(setting, cookie, body, None).await
    }
    /// [`App::put`] with the request's `Host` header when `host` is given.
    async fn put_as_host(
        &self,
        setting: &str,
        cookie: Option<&str>,
        body: &str,
        host: Option<&str>,
    ) -> Reply {
        let mut builder = Request::builder()
            .method(Method::PUT)
            .uri(format!("/api/settings/{setting}"))
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        if let Some(h) = host {
            builder = builder.header(header::HOST, h);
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

// NS5c: `web.listen` through the same route. The 200 answers the url of the
// address the web UI moves to; the NS4b mappings hold for it too.

const WEB_BODY: &str = r#"{"value":"192.168.1.5:23611","expected":"127.0.0.1:23601"}"#;

/// A write that moves `web.listen` is 200 `{"url"}`: the url of the new address
/// (its IP literal and its port), and the manager is asked once with the value
/// and `expected`.
#[tokio::test]
async fn ns5c_web_listen_moved_answers_200_with_the_url_of_the_new_address() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app.put("web.listen", Some(&cookie), WEB_BODY).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.json(), json!({"url": "http://192.168.1.5:23611/"}));
    assert_eq!(
        app.calls(),
        vec!["set_node_setting|web.listen|192.168.1.5:23611|127.0.0.1:23601".to_string()]
    );
}

/// A wildcard value takes the request's `Host` name for the url, with the new
/// port: the same write under `Host: localhost:23601` links `localhost`.
#[tokio::test]
async fn ns5c_web_listen_wildcard_url_takes_the_request_host() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":"0.0.0.0:23611","expected":"127.0.0.1:23601"}"#;
    let r = app
        .put_as_host("web.listen", Some(&cookie), body, Some("localhost:23601"))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.json(), json!({"url": "http://localhost:23611/"}));
}

/// An empty value is the default: the url is the install's 127.0.0.1:23601.
#[tokio::test]
async fn ns5c_web_listen_empty_value_answers_the_23601_url() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":"","expected":"0.0.0.0:23611"}"#;
    let r = app.put("web.listen", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.json(), json!({"url": "http://127.0.0.1:23601/"}));
    assert_eq!(
        app.calls(),
        vec!["set_node_setting|web.listen||0.0.0.0:23611".to_string()]
    );
}

/// A value equal to `expected` is 204 with no body and no url. Green on the
/// NS4b route already: a day-one guard of the 200/204 split.
#[tokio::test]
async fn ns5c_web_listen_equal_value_answers_204_with_no_body() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":"127.0.0.1:23601","expected":"127.0.0.1:23601"}"#;
    let r = app.put("web.listen", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert!(r.body.is_empty(), "a 204 has no body: {:?}", r.body);
}

/// No session: 401 `session-required` for `web.listen`, the manager not asked.
#[tokio::test]
async fn ns5c_web_listen_needs_a_session() {
    let app = app();
    let r = app.put("web.listen", None, WEB_BODY).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "session-required", "args": []}));
    app.assert_asked_nothing("a web.listen write with no session");
}

/// A refused value is 422 `{key, args, field}` with `field` `web.listen`.
#[tokio::test]
async fn ns5c_web_listen_refused_value_is_422_with_the_field() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "node-listen-invalid",
        values: vec!["localhost:23611".into()],
    }));
    let cookie = app.sign_in().await;
    let body = r#"{"value":"localhost:23611","expected":"127.0.0.1:23601"}"#;
    let r = app.put("web.listen", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({
            "key": "node-listen-invalid",
            "args": ["localhost:23611"],
            "field": "web.listen"
        })
    );
}

/// A stale `expected` is 409 `node-setting-changed`, and the session lives on.
#[tokio::test]
async fn ns5c_web_listen_changed_file_is_409_and_the_session_lives() {
    let app = app();
    app.refuse_with(ClientError::Changed);
    let cookie = app.sign_in().await;
    let r = app.put("web.listen", Some(&cookie), WEB_BODY).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "node-setting-changed", "args": []}));
    assert_eq!(app.get_settings(&cookie).await, StatusCode::OK);
}

/// A manager refusing the user is 403 `session-not-administrator`, the session ends.
#[tokio::test]
async fn ns5c_web_listen_not_administrator_is_403_and_ends_the_session() {
    let app = app();
    app.refuse_with(ClientError::NotAuthorized);
    let cookie = app.sign_in().await;
    let r = app.put("web.listen", Some(&cookie), WEB_BODY).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "session-not-administrator", "args": []})
    );
    assert_eq!(app.get_settings(&cookie).await, StatusCode::UNAUTHORIZED);
}

/// The service manager's refusal (the bind failed under a restart) is 502
/// `client-service-failed` with no detail in the body.
#[tokio::test]
async fn ns5c_web_listen_service_failure_is_502_without_its_detail() {
    let app = app();
    app.refuse_with(ClientError::Service(
        "Failed to bind 192.168.1.5:23611".into(),
    ));
    let cookie = app.sign_in().await;
    let r = app.put("web.listen", Some(&cookie), WEB_BODY).await;
    assert_eq!(r.status, StatusCode::BAD_GATEWAY, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "client-service-failed", "args": []})
    );
    assert!(!r.body.contains("Failed to bind"), "{}", r.body);
}

/// No manager reached before the write was handed over (the connect hangs past
/// the limit): 503 `client-unavailable`, and the write is never asked.
#[tokio::test]
async fn ns5c_web_listen_connect_past_the_limit_is_503_and_the_manager_is_not_asked() {
    let app = app();
    let cookie = app.sign_in().await;
    let release = hold(&app.hold_connect);
    let r = app.put("web.listen", Some(&cookie), WEB_BODY).await;
    drop(release);
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "client-unavailable", "args": []}));
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

/// The manager takes the write and does not answer within the limit: 504
/// `client-timeout` (its outcome unknown), the session lives on.
#[tokio::test]
async fn ns5c_web_listen_write_past_the_limit_is_504_and_the_session_lives() {
    let app = app();
    let cookie = app.sign_in().await;
    let release = hold(&app.hold_write);
    let r = app.put("web.listen", Some(&cookie), WEB_BODY).await;
    drop(release);
    assert_eq!(r.status, StatusCode::GATEWAY_TIMEOUT, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "client-timeout", "args": []}));
    assert_eq!(
        app.calls(),
        vec!["set_node_setting|web.listen|192.168.1.5:23611|127.0.0.1:23601".to_string()],
        "the manager received the write"
    );
    assert_eq!(app.get_settings(&cookie).await, StatusCode::OK);
}

/// NS5c (architect review): an empty `web.listen` value is the install's
/// 127.0.0.1:23601. With that line already in place nothing moved: the answer is
/// 204 with no body, not the 200 `{url}` of a move.
#[tokio::test]
async fn ns5c_web_listen_empty_value_on_the_install_line_answers_204_with_no_body() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":"","expected":"127.0.0.1:23601"}"#;
    let r = app.put("web.listen", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert!(r.body.is_empty(), "a 204 has no body: {:?}", r.body);
}

// ── NS6b: `node.models-dir` through the same route. The manager's NS6a refusals
// map as the other settings do, except `node-models-dir-busy`, the one 409.

const MODELS_BODY: &str = r#"{"value":"/srv/new-models","expected":"/srv/models"}"#;

/// NS6b: a folder the manager accepts is 204 with no body, and the manager is
/// asked once, with the dotted name, the value and the line the page read.
#[tokio::test]
async fn ns6b_models_dir_write_is_204_with_the_dotted_name_and_the_expected_line() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app.put("node.models-dir", Some(&cookie), MODELS_BODY).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert!(r.body.is_empty(), "a 204 has no body: {:?}", r.body);
    assert_eq!(
        app.calls(),
        vec!["set_node_setting|node.models-dir|/srv/new-models|/srv/models".to_string()]
    );
}

/// NS6b: an empty value (Default) reaches the manager as the empty text, which
/// removes the line.
#[tokio::test]
async fn ns6b_models_dir_empty_value_reaches_the_manager_as_the_removal() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":"","expected":"/srv/models"}"#;
    let r = app.put("node.models-dir", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert_eq!(
        app.calls(),
        vec!["set_node_setting|node.models-dir||/srv/models".to_string()]
    );
}

/// NS6b: the manager's refusals of the folder are 422 `{key, args, field}` with
/// `field` `node.models-dir` and the args the manager gave (the folder, and the
/// account for `no-access`).
#[tokio::test]
async fn ns6b_models_dir_refusals_are_422_with_the_field() {
    let cases: [(&str, Vec<String>); 4] = [
        ("node-models-dir-refused", vec!["relative".into()]),
        ("node-models-dir-missing", vec!["/srv/gone".into()]),
        (
            "node-models-dir-no-access",
            vec!["/srv/locked".into(), "private-ai".into()],
        ),
        ("not-on-this-os", vec![]),
    ];
    for (key, values) in cases {
        let app = app();
        app.refuse_with(ClientError::Invalid(Refusal {
            key,
            values: values.clone(),
        }));
        let cookie = app.sign_in().await;
        let r = app.put("node.models-dir", Some(&cookie), MODELS_BODY).await;
        assert_eq!(
            r.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{key}: {}",
            r.body
        );
        assert_eq!(
            r.json(),
            json!({"key": key, "args": values, "field": "node.models-dir"}),
            "{key}"
        );
    }
}

/// NS6b: `node-models-dir-busy` (a download running) is 409 with no args.
#[tokio::test]
async fn ns6b_models_dir_busy_is_409() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "node-models-dir-busy",
        values: vec![],
    }));
    let cookie = app.sign_in().await;
    let r = app.put("node.models-dir", Some(&cookie), MODELS_BODY).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "node-models-dir-busy", "args": []}));
}

// NS4b review leftovers: the mappings NS4b left unpinned, pinned as they now
// stand (they pin current behaviour, green from the start): the three
// `AddressInUse` arms, the catch-all 502, the extractor's 413 over the body
// limit, and the 503/504 split of `manager_failure` (the write sent, or not).

/// The manager names the bff's own service as the holder of the address: 422
/// `bff-port-in-use` with no args (`settings_failure`'s `bff_cfg::SERVICE_NAME`
/// arm).
#[tokio::test]
async fn settings_write_address_in_use_on_the_bff_service_is_422_bff_port_in_use() {
    let app = app();
    app.refuse_with(ClientError::AddressInUse(bff_cfg::SERVICE_NAME.to_string()));
    let cookie = app.sign_in().await;
    let r = app.put("gateway.listen", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "bff-port-in-use", "args": []}),
        "{}",
        r.body
    );
}

/// The manager names the gateway's service as the holder: 422
/// `gateway-port-in-use` with no args (`settings_failure`'s
/// `gateway_cfg::SERVICE_NAME` arm).
#[tokio::test]
async fn settings_write_address_in_use_on_the_gateway_service_is_422_gateway_port_in_use() {
    let app = app();
    app.refuse_with(ClientError::AddressInUse(
        gateway_cfg::SERVICE_NAME.to_string(),
    ));
    let cookie = app.sign_in().await;
    let r = app.put("gateway.listen", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "gateway-port-in-use", "args": []}),
        "{}",
        r.body
    );
}

/// The manager names an instance as the holder: 422 `address-in-use` with the
/// instance as its only arg (`settings_failure`'s catch-all `AddressInUse` arm).
#[tokio::test]
async fn settings_write_address_in_use_on_an_instance_is_422_address_in_use_with_the_instance() {
    let app = app();
    app.refuse_with(ClientError::AddressInUse("a1b2c3d4".to_string()));
    let cookie = app.sign_in().await;
    let r = app.put("gateway.listen", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "address-in-use", "args": ["a1b2c3d4"]}),
        "{}",
        r.body
    );
}

/// A failure no arm of `settings_failure` names (here the manager's `Other`) is
/// the catch-all: 502 `client-other` (`manager_failure`'s `_` arm), the manager's
/// detail out of the body.
#[tokio::test]
async fn settings_write_of_an_unmapped_manager_failure_is_502_client_other() {
    let app = app();
    app.refuse_with(ClientError::Other(
        "the manager failed in no named way".into(),
    ));
    let cookie = app.sign_in().await;
    let r = app.put("gateway.listen", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::BAD_GATEWAY, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "client-other", "args": []}),
        "{}",
        r.body
    );
    assert!(!r.body.contains("no named way"), "{}", r.body);
}

/// A body over `origin::MAX_BODY` (64 KiB) is the extractor's 413
/// `payload-too-large`, answered before the manager is connected to.
#[tokio::test]
async fn settings_write_of_a_body_over_the_limit_is_413_and_the_manager_is_not_asked() {
    const MAX_BODY: usize = 64 * 1024; // origin::MAX_BODY, the extractor's limit
    let app = app();
    let cookie = app.sign_in().await;
    let body = format!(
        r#"{{"value":"{}","expected":"127.0.0.1:23600"}}"#,
        "x".repeat(MAX_BODY)
    );
    assert!(body.len() > MAX_BODY, "the body must be over the limit");
    let r = app.put("gateway.listen", Some(&cookie), &body).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "payload-too-large", "args": []}),
        "{}",
        r.body
    );
    app.assert_asked_nothing("a body over the limit");
}

/// The manager is gone after the write was sent (its `Unavailable`): the outcome
/// is unknown, 504 `client-timeout` (`manager_failure`'s `write_asked` arm).
#[tokio::test]
async fn settings_write_unavailable_after_the_write_was_sent_is_504_client_timeout() {
    let app = app();
    app.refuse_with(ClientError::Unavailable);
    let cookie = app.sign_in().await;
    let r = app.put("gateway.listen", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::GATEWAY_TIMEOUT, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "client-timeout", "args": []}),
        "{}",
        r.body
    );
    assert!(
        !app.calls().is_empty(),
        "the write was sent: {:?}",
        app.calls()
    );
}

/// The manager is gone before the write was sent (the connect's `Unavailable`):
/// 503 `client-unavailable` (`manager_failure`'s no-`write_asked` arm), and the
/// write is never asked.
#[tokio::test]
async fn settings_write_unavailable_before_the_write_was_sent_is_503_client_unavailable() {
    let app = app();
    app.fail_connect_with(ClientError::Unavailable);
    let cookie = app.sign_in().await;
    let r = app.put("gateway.listen", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "client-unavailable", "args": []}),
        "{}",
        r.body
    );
    assert!(
        app.calls().is_empty(),
        "the write is not asked: {:?}",
        app.calls()
    );
}

/// BL5: a `value` object that is no `{bind: string, port: number}` is 400
/// `settings-malformed`, the manager not asked.
#[tokio::test]
async fn bl5_a_value_object_of_another_shape_is_400_and_the_manager_is_not_asked() {
    for value in [
        r#"{"bind":"localhost"}"#,
        r#"{"port":23611}"#,
        r#"{"bind":"localhost","port":"23611"}"#,
        r#"{"bind":["localhost"],"port":23611}"#,
        r#"{"hostname":"localhost","port":23611}"#,
    ] {
        let app = app();
        let cookie = app.sign_in().await;
        let body = format!(r#"{{"value":{value},"expected":"127.0.0.1:23601"}}"#);
        let r = app.put("web.listen", Some(&cookie), &body).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{value}: {}", r.body);
        assert!(r.body.contains("settings-malformed"), "{value}: {}", r.body);
        assert!(app.calls().is_empty(), "{value}: {:?}", app.calls());
    }
}

/// ST2: `web.session-idle` is written under its GET name, the value as sent
/// (an empty one, the default, too).
#[tokio::test]
async fn st2_settings_write_takes_the_session_idle() {
    let app = app();
    let cookie = app.sign_in().await;
    for body in [
        r#"{"value":"60","expected":"45"}"#,
        r#"{"value":"","expected":"60"}"#,
    ] {
        let r = app.put("web.session-idle", Some(&cookie), body).await;
        assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    }
    assert_eq!(
        app.calls(),
        vec![
            "set_node_setting|web.session-idle|60|45".to_string(),
            "set_node_setting|web.session-idle||60".to_string(),
        ]
    );
}

/// ST2: the manager's refusal is 422 with the key, its values and the field.
#[tokio::test]
async fn st2_settings_write_of_a_refused_session_idle_is_422_with_the_field() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "session-idle-invalid",
        values: vec!["14".into(), "15".into(), "1440".into()],
    }));
    let cookie = app.sign_in().await;
    let body = r#"{"value":"14","expected":""}"#;
    let r = app.put("web.session-idle", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({
            "key": "session-idle-invalid",
            "args": ["14", "15", "1440"],
            "field": "web.session-idle"
        })
    );
}
