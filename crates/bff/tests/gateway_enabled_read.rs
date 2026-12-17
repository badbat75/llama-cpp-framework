//! `GET /api/gateway/enabled` (GL1, the read the Settings > Gateway page polls
//! every 5 s): the gateway's installed, enabled and state as the manager holds
//! them, read through the manager's node settings, via
//! `pai_bff::router_with_session` with a fake manager and a fake authenticator,
//! never the bus, pipe or PAM.
//!
//! The contract:
//! - a session is needed: with none, 401 `session-required` and the manager is
//!   not connected to;
//! - success is 200 `{installed, enabled, state}`, the gateway as the manager
//!   reports it, and nothing is written; the client is bound to the signed-in
//!   user (`connect(Some(user))`), but the read has no `As` form: the manager
//!   checks no signed-in user for it, exactly as for `GET /api/settings`, the
//!   session check the only gate;
//! - a gateway the manager says is not installed is 200 with its state passed
//!   through unchanged (`installed: false`);
//! - a manager refusal is 403 `session-not-administrator`, ending the session:
//!   the reads' shared mapping, defensive here, the manager checking no user
//!   for this read;
//! - the service manager's refusal is 502 `client-other` with no detail, as
//!   `GET /api/settings` answers it;
//! - no manager reached is 503 `client-unavailable`; a manager that does not
//!   answer within the read's bound is 503 `client-unavailable` too (assumed:
//!   brief GL1 names 504 `client-timeout`, but the reads answer 503 past their
//!   bound, `GET /api/settings` included; 504 is the write's answer);
//! - the read never moves the session's idle deadline, so a page that only polls
//!   this route signs itself out on time.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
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
const IDLE: Duration = Duration::from_secs(30 * 60);
const SHORT: Duration = Duration::from_secs(60);
const CLIENT: &str = "127.0.0.1:51012";
const REVISION_KEY: [u8; 16] = [0; 16];

type Log = Arc<Mutex<Vec<String>>>;
type Principals = Arc<Mutex<Vec<Option<String>>>>;
type Read = Arc<Mutex<Result<(), ClientError>>>;
type Gateway = Arc<Mutex<GatewayUnit>>;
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

/// The clock the session reads, which the test moves (the idle-deadline rule).
#[derive(Clone)]
struct FakeClock(Arc<Mutex<Instant>>);

impl FakeClock {
    fn new() -> FakeClock {
        FakeClock(Arc::new(Mutex::new(Instant::now())))
    }
    fn clock(&self) -> pai_bff::session::Clock {
        let now = self.0.clone();
        Arc::new(move || *now.lock().unwrap_or_else(|e| e.into_inner()))
    }
    fn advance(&self, by: Duration) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) += by;
    }
}

struct FakeManager {
    log: Log,
    read: Read,
    hold_read: Hold,
    gateway: Gateway,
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
    fn node_settings(&self) -> Result<pai_core::client::NodeSettingsReply, ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push("node_settings".to_string());
        wait_on(&self.hold_read);
        self.read
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()?;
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
    /// Overridden so a write the read route made is recorded, not lost in the
    /// trait's default refusal: the pins compare the whole call log.
    fn set_gateway_enabled(&self, on: bool) -> Result<(), ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("set_gateway_enabled|{on}"));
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
    read: Read,
    gateway: Gateway,
    reachable: Arc<Mutex<bool>>,
    hold_read: Hold,
    clock: FakeClock,
}

fn app() -> App {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let principals: Principals = Arc::new(Mutex::new(Vec::new()));
    let read: Read = Arc::new(Mutex::new(Ok(())));
    let gateway: Gateway = Arc::new(Mutex::new(unit(true, false, "inactive")));
    let reachable = Arc::new(Mutex::new(true));
    let hold_read: Hold = Arc::new(Mutex::new(None));
    let clock = FakeClock::new();
    let (l, c, p, r, g, up, hr) = (
        log.clone(),
        connects.clone(),
        principals.clone(),
        read.clone(),
        gateway.clone(),
        reachable.clone(),
        hold_read.clone(),
    );
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        p.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(principal.map(str::to_string));
        if !*up.lock().unwrap_or_else(|e| e.into_inner()) {
            return Err(ClientError::Unavailable);
        }
        Ok(Box::new(FakeManager {
            log: l.clone(),
            read: r.clone(),
            hold_read: hr.clone(),
            gateway: g.clone(),
        }) as Client)
    });
    let router = pai_bff::router_with_session(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock.clock(),
        REVISION_KEY,
    );
    App {
        router,
        log,
        connects,
        principals,
        read,
        gateway,
        reachable,
        hold_read,
        clock,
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
        *self.read.lock().unwrap_or_else(|e| e.into_inner()) = Err(answer);
    }
    fn seed_gateway(&self, installed: bool, enabled: bool, state: &str) {
        *self.gateway.lock().unwrap_or_else(|e| e.into_inner()) = unit(installed, enabled, state);
    }
    fn manager_down(&self) {
        *self.reachable.lock().unwrap_or_else(|e| e.into_inner()) = false;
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
    /// `GET <path>` with `cookie` when there is one.
    async fn get(&self, path: &str, cookie: Option<&str>) -> Reply {
        let mut builder = Request::builder().method(Method::GET).uri(path);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let request = builder.body(Body::empty()).expect("request");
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
    /// `GET /api/gateway/enabled` with `cookie` when there is one.
    async fn read_gateway(&self, cookie: Option<&str>) -> Reply {
        self.get("/api/gateway/enabled", cookie).await
    }
    /// `GET /api/session` for `cookie`: the status of a session that is still
    /// signed in, or of one that ended. The route asks no manager.
    async fn session_status(&self, cookie: &str) -> StatusCode {
        self.get("/api/session", Some(cookie)).await.status
    }
}

// ── Failures first ──────────────────────────────────────────────────

/// No session: 401 `session-required`, and the manager is not connected to.
#[tokio::test]
async fn gateway_read_needs_a_session() {
    let app = app();
    let r = app.read_gateway(None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "session-required", "args": []}));
    app.assert_asked_nothing("a read with no session");
}

/// A manager refusal is 403 `session-not-administrator`, ending the session:
/// the reads' shared mapping, defensive here, the manager checking no user for
/// this read.
#[tokio::test]
async fn gateway_read_refused_as_not_administrator_ends_the_session() {
    let app = app();
    app.refuse_with(ClientError::NotAuthorized);
    let cookie = app.sign_in().await;
    let r = app.read_gateway(Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "session-not-administrator", "args": []})
    );
    assert_eq!(app.session_status(&cookie).await, StatusCode::UNAUTHORIZED);
}

/// The service manager's refusal is 502 `client-other`, as `GET /api/settings`
/// answers it, its message kept out of the body.
#[tokio::test]
async fn gateway_read_service_failure_is_502_without_its_detail() {
    let app = app();
    app.refuse_with(ClientError::Service(
        "Unit private-ai-gateway.service not found".into(),
    ));
    let cookie = app.sign_in().await;
    let r = app.read_gateway(Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::BAD_GATEWAY, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "client-other", "args": []}));
    assert!(!r.body.contains("not found"), "{}", r.body);
}

/// No manager reached (the connect itself fails): 503 `client-unavailable`.
#[tokio::test]
async fn gateway_read_with_no_manager_is_503() {
    let app = app();
    let cookie = app.sign_in().await;
    app.manager_down();
    let r = app.read_gateway(Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "client-unavailable", "args": []}));
}

/// A manager that does not answer the read within the bound: 503
/// `client-unavailable`, and the session lives on.
#[tokio::test]
async fn gateway_read_past_the_bound_is_503_and_the_session_lives() {
    let app = app();
    let cookie = app.sign_in().await;
    let release = hold(&app.hold_read);
    let r = app.read_gateway(Some(&cookie)).await;
    drop(release);
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "client-unavailable", "args": []}));
    assert_eq!(app.session_status(&cookie).await, StatusCode::OK);
}

// ── The answers ─────────────────────────────────────────────────────

/// Installed and running: 200 `{installed, enabled, state}` as the manager
/// reports them, and nothing is written; the client is bound to the signed-in
/// user, but the read has no `As` form and the manager checks no user for it.
#[tokio::test]
async fn gateway_read_answers_200_with_the_manager_state_as_the_user() {
    let app = app();
    app.seed_gateway(true, true, "active");
    let cookie = app.sign_in().await;
    let r = app.read_gateway(Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"installed": true, "enabled": true, "state": "active", "open": "no"})
    );
    assert_eq!(app.principals(), vec![Some("alice".to_string())]);
    assert_eq!(app.calls(), vec!["node_settings".to_string()]);
}

/// NK2: the read relays the gateway's `open` word beside the three fields, so
/// the page can tell an open node without reading `/api/settings` (which renews
/// the session).
#[tokio::test]
async fn nk2_gateway_read_relays_the_open_word() {
    let app = app();
    app.seed_gateway(true, true, "active");
    app.gateway.lock().unwrap_or_else(|e| e.into_inner()).open = "network".into();
    let cookie = app.sign_in().await;
    let r = app.read_gateway(Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(
        r.json()["open"],
        "network",
        "NK2: the read carries the open word"
    );
}

/// A gateway the manager says is not installed: 200 with `installed: false`,
/// not an error.
#[tokio::test]
async fn gateway_read_of_a_gateway_that_is_not_installed_answers_200_installed_false() {
    let app = app();
    app.seed_gateway(false, false, "");
    let cookie = app.sign_in().await;
    let r = app.read_gateway(Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.json()["installed"], json!(false), "{}", r.body);
    assert_eq!(r.json()["enabled"], json!(false), "{}", r.body);
}

// ── The session ─────────────────────────────────────────────────────

/// The read is a poll: it never moves the session's idle deadline, which stays
/// the sign-in's, to the second.
#[tokio::test]
async fn gateway_read_does_not_move_the_idle_deadline() {
    let alive = app();
    let cookie = alive.sign_in().await;
    alive.clock.advance(SHORT);
    let r = alive.read_gateway(Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK, "the poll is answered: {}", r.body);
    alive.clock.advance(IDLE - SHORT);
    assert_eq!(alive.session_status(&cookie).await, StatusCode::OK);

    // One second past that same deadline: the poll, in the middle, moved nothing.
    let gone = app();
    let cookie = gone.sign_in().await;
    gone.clock.advance(SHORT);
    gone.read_gateway(Some(&cookie)).await;
    gone.clock.advance(IDLE - SHORT + Duration::from_secs(1));
    assert_eq!(
        gone.session_status(&cookie).await,
        StatusCode::UNAUTHORIZED,
        "the session ends at its idle deadline although it was polled"
    );
}

/// The session expires on its idle deadline even when the gateway read is called
/// in between: polled shortly before the deadline, the read answers, then past
/// the deadline it is 401 `session-required` and the manager is not asked again.
#[tokio::test]
async fn gateway_read_polled_in_between_does_not_keep_the_session_past_its_idle_deadline() {
    let app = app();
    let cookie = app.sign_in().await;
    app.clock.advance(IDLE - SHORT);
    let polled = app.read_gateway(Some(&cookie)).await;
    assert_eq!(polled.status, StatusCode::OK, "{}", polled.body);
    assert_eq!(app.calls().len(), 1, "{:?}", app.calls());

    app.clock.advance(SHORT + Duration::from_secs(1));
    let r = app.read_gateway(Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "session-required", "args": []}));
    assert_eq!(
        app.calls().len(),
        1,
        "the expired session asks the manager nothing: {:?}",
        app.calls()
    );
}
