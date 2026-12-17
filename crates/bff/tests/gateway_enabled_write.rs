//! `PUT /api/gateway/enabled` (NS7b, brief 58 section 4): the gateway's on/off
//! switch written as the signed-in user, through `pai_bff::router_with_session`
//! with a fake manager and a fake authenticator, never the bus, pipe or PAM.
//!
//! The contract:
//! - a session is needed: with none, 401 `session-required` and the manager is
//!   not connected to;
//! - the body is `{"enabled": <bool>}`; any other body is 400 `settings-malformed`
//!   and the manager is not asked (assumed: the key is `enabled`, per brief 58 5 GS.3);
//! - success is 200 `{installed, enabled, state}`, the gateway as the manager holds
//!   it after the call (read back, so a start that failed answers `failed`), and
//!   the manager is asked once, as the signed-in user, with the boolean;
//! - the manager's `Invalid` refusal `gateway-not-installed` is 422 (assumed: the
//!   key and args; the field is not pinned here);
//! - the manager's `NotAuthorized` is 403 `session-not-administrator` and the
//!   session ends;
//! - the service manager's refusal is 502 `client-service-failed` with no detail;
//! - no manager reached before the write is 503 `client-unavailable`; a write the
//!   manager took and did not answer in time is 504 `client-timeout`, the session
//!   lives on.

mod hermetic;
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
const CLIENT: &str = "127.0.0.1:51011";
const REVISION_KEY: [u8; 16] = [0; 16];

type Log = Arc<Mutex<Vec<String>>>;
type Principals = Arc<Mutex<Vec<Option<String>>>>;
type Write = Arc<Mutex<Result<(), ClientError>>>;
type Gateway = Arc<Mutex<GatewayUnit>>;
/// The state the fake's gateway takes when it is switched on (a start that failed
/// is `failed`).
type StateAfterOn = Arc<Mutex<String>>;
type Hold = Arc<Mutex<Option<std::sync::mpsc::Receiver<()>>>>;

fn wait_on(slot: &Hold) {
    let held = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(rx) = held {
        let _ = rx.recv_timeout(DEADLINE);
    }
}

fn unit(installed: bool, enabled: bool, state: &str) -> GatewayUnit {
    GatewayUnit {
        open: "no".into(),
        installed,
        enabled,
        state: state.into(),
    }
}

struct FakeManager {
    log: Log,
    write: Write,
    hold_write: Hold,
    gateway: Gateway,
    state_after_on: StateAfterOn,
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
            gateway: self
                .gateway
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            gateway_source: "manager".into(),
            gateway_row: None,
        })
    }
    fn set_gateway_enabled(&self, on: bool) -> Result<(), ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("set_gateway_enabled|{on}"));
        wait_on(&self.hold_write);
        self.write
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()?;
        // The manager holds the new state once the verb answers: the read after
        // the call sees it.
        let state = if on {
            self.state_after_on
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        } else {
            "inactive".to_string()
        };
        let open = self
            .gateway
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .open
            .clone();
        *self.gateway.lock().unwrap_or_else(|e| e.into_inner()) = GatewayUnit {
            open,
            ..unit(true, on, &state)
        };
        Ok(())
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
    gateway: Gateway,
    state_after_on: StateAfterOn,
    hold_connect: Hold,
    hold_write: Hold,
}

fn app() -> App {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let principals: Principals = Arc::new(Mutex::new(Vec::new()));
    let write: Write = Arc::new(Mutex::new(Ok(())));
    let gateway: Gateway = Arc::new(Mutex::new(unit(true, false, "inactive")));
    let state_after_on: StateAfterOn = Arc::new(Mutex::new("active".to_string()));
    let hold_connect: Hold = Arc::new(Mutex::new(None));
    let hold_write: Hold = Arc::new(Mutex::new(None));
    let (l, c, p, w, g, s, hc, hw) = (
        log.clone(),
        connects.clone(),
        principals.clone(),
        write.clone(),
        gateway.clone(),
        state_after_on.clone(),
        hold_connect.clone(),
        hold_write.clone(),
    );
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        p.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(principal.map(str::to_string));
        wait_on(&hc);
        Ok(Box::new(FakeManager {
            log: l.clone(),
            write: w.clone(),
            hold_write: hw.clone(),
            gateway: g.clone(),
            state_after_on: s.clone(),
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
        gateway,
        state_after_on,
        hold_connect,
        hold_write,
    }
}

/// A sender that holds the next call of `slot` until it is dropped.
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
    fn seed_gateway(&self, enabled: bool, state: &str) {
        *self.gateway.lock().unwrap_or_else(|e| e.into_inner()) = unit(true, enabled, state);
    }
    fn start_fails(&self) {
        *self
            .state_after_on
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = "failed".to_string();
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
    /// `PUT /api/gateway/enabled` with `body`, the cookie when there is one.
    async fn put(&self, cookie: Option<&str>, body: &str) -> Reply {
        let mut builder = Request::builder()
            .method(Method::PUT)
            .uri("/api/gateway/enabled")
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

const ON: &str = r#"{"enabled":true}"#;
const OFF: &str = r#"{"enabled":false}"#;

// ── Failures first ──────────────────────────────────────────────────

/// No session: 401 `session-required`, and the manager is not connected to.
#[tokio::test]
async fn gateway_switch_needs_a_session() {
    let app = app();
    let r = app.put(None, ON).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "session-required", "args": []}));
    app.assert_asked_nothing("a switch with no session");
}

/// A body that is not `{"enabled": <bool>}` is 400 `settings-malformed`, and the
/// manager is not asked.
#[tokio::test]
async fn gateway_switch_of_a_body_that_is_no_boolean_is_400_and_the_manager_is_not_asked() {
    let app = app();
    let cookie = app.sign_in().await;
    let bodies = [
        "{}",
        r#"{"enabled":"true"}"#,
        r#"{"enabled":1}"#,
        r#"{"enabled":null}"#,
        r#"{"value":true}"#,
        "true",
        "not json",
    ];
    for body in bodies {
        let r = app.put(Some(&cookie), body).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body:?}: {}", r.body);
        assert_eq!(
            r.json()["key"],
            "settings-malformed",
            "{body:?}: {}",
            r.body
        );
    }
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

/// The manager's `gateway-not-installed` is 422 and the switch's state is not
/// answered as a success.
#[tokio::test]
async fn gateway_switch_on_a_gateway_that_is_not_installed_is_422() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "gateway-not-installed",
        values: vec![],
    }));
    let cookie = app.sign_in().await;
    let r = app.put(Some(&cookie), ON).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.body);
    assert_eq!(r.json()["key"], "gateway-not-installed", "{}", r.body);
}

/// A manager that refuses the user (not a `pai` member) is 403
/// `session-not-administrator`, and the session ends.
#[tokio::test]
async fn gateway_switch_refused_as_not_administrator_ends_the_session() {
    let app = app();
    app.refuse_with(ClientError::NotAuthorized);
    let cookie = app.sign_in().await;
    let r = app.put(Some(&cookie), ON).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "session-not-administrator", "args": []})
    );
    assert_eq!(app.get_settings(&cookie).await, StatusCode::UNAUTHORIZED);
}

/// The service manager's refusal (systemd refused the job) is 502
/// `client-service-failed`, its message kept out of the body.
#[tokio::test]
async fn gateway_switch_service_failure_is_502_without_its_detail() {
    let app = app();
    app.refuse_with(ClientError::Service(
        "Unit private-ai-gateway.service not found".into(),
    ));
    let cookie = app.sign_in().await;
    let r = app.put(Some(&cookie), ON).await;
    assert_eq!(r.status, StatusCode::BAD_GATEWAY, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "client-service-failed", "args": []})
    );
    assert!(!r.body.contains("not found"), "{}", r.body);
}

/// No manager reached before the switch was handed over (the connect hangs past
/// the limit): 503 `client-unavailable`, and the switch is never asked.
#[tokio::test]
async fn gateway_switch_connect_past_the_limit_is_503_and_the_manager_is_not_asked() {
    let app = app();
    let cookie = app.sign_in().await;
    let release = hold(&app.hold_connect);
    let r = app.put(Some(&cookie), ON).await;
    drop(release);
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "client-unavailable", "args": []}));
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

/// The manager takes the switch and does not answer within the limit: 504
/// `client-timeout` (its outcome unknown), and the session lives on.
#[tokio::test]
async fn gateway_switch_write_past_the_limit_is_504_and_the_session_lives() {
    let app = app();
    let cookie = app.sign_in().await;
    let release = hold(&app.hold_write);
    let r = app.put(Some(&cookie), ON).await;
    drop(release);
    assert_eq!(r.status, StatusCode::GATEWAY_TIMEOUT, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "client-timeout", "args": []}));
    assert_eq!(app.calls(), vec!["set_gateway_enabled|true".to_string()]);
    assert_eq!(app.get_settings(&cookie).await, StatusCode::OK);
}

// ── The answers ─────────────────────────────────────────────────────

/// Switched on: 200 `{installed, enabled, state}` with the state the manager holds
/// after the call, and the manager is asked once, as the signed-in user.
#[tokio::test]
async fn gateway_switch_on_answers_200_with_the_state_read_back() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app.put(Some(&cookie), ON).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"installed": true, "enabled": true, "state": "active", "open": "no"})
    );
    assert_eq!(app.principals(), vec![Some("alice".to_string())]);
    assert_eq!(app.calls(), vec!["set_gateway_enabled|true".to_string()]);
}

/// NK2: the switch's 200 relays the gateway's `open` word beside the three
/// fields, as the manager holds it after the call (the page need not read
/// `/api/settings`, which renews the session).
#[tokio::test]
async fn nk2_gateway_switch_answer_relays_the_open_word() {
    let app = app();
    app.seed_gateway(false, "inactive");
    app.gateway.lock().unwrap_or_else(|e| e.into_inner()).open = "network".into();
    let cookie = app.sign_in().await;
    let r = app.put(Some(&cookie), ON).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(
        r.json()["open"],
        "network",
        "NK2: the 200 carries the open word"
    );
}

/// A start that failed answers 200 with `state` `failed`, not an error: the state
/// is the manager's read after the call.
#[tokio::test]
async fn gateway_switch_on_a_failed_start_answers_200_with_failed() {
    let app = app();
    app.start_fails();
    let cookie = app.sign_in().await;
    let r = app.put(Some(&cookie), ON).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"installed": true, "enabled": true, "state": "failed", "open": "no"})
    );
}

/// Switched off from a running gateway: 200 with `enabled` false and the state the
/// manager holds after the stop.
#[tokio::test]
async fn gateway_switch_off_answers_200_with_the_state_read_back() {
    let app = app();
    app.seed_gateway(true, "active");
    let cookie = app.sign_in().await;
    let r = app.put(Some(&cookie), OFF).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"installed": true, "enabled": false, "state": "inactive", "open": "no"})
    );
    assert_eq!(app.calls(), vec!["set_gateway_enabled|false".to_string()]);
}
