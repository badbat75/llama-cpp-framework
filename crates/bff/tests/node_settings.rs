//! `GET /api/settings` (NS3, `fe/briefs/36-settings.md` section 2): the manager's
//! `NodeSettings` passed through, via `pai_bff::router_with_session` with a fake
//! manager and a fake authenticator, never the bus, pipe or PAM.
//!
//! The contract:
//! - A session is needed: with none, 401 `session-required` and the manager is
//!   not connected to at all.
//! - The read is a page read: `Sessions::current`, the idle deadline moves.
//! - The manager is asked as the bff itself (`connect(None)`, no `As` form),
//!   one call, `node_settings`.
//! - 200 is `pai_core::client::node_settings_json` of the reply, each row
//!   with the `default` the node uses (55 NS4c.1), as is.
//! - No manager (or past the bound) is 503 `client-unavailable`; any other
//!   failure 502 `client-other`, without the manager's words.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::{
    node_settings_json, ClientError, GatewayUnit, InstanceState, ManagerClient, ManagerFile,
    NodeSettingRow, NodeSettingsReply, Reason,
};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(200);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:51003";
const REVISION_KEY: [u8; 16] = [0; 16];
const SHORT: Duration = Duration::from_secs(30 * 60 - 60);

/// `node_settings_json` of the reply, each row carrying the `default` the bff
/// adds from pai-core's constants (55 NS4c.1).
fn with_defaults(mut doc: Value) -> Value {
    let defaults = [
        ("web.listen", "127.0.0.1:23601".to_string()),
        ("gateway.listen", "127.0.0.1:23600".to_string()),
        ("node.engine-ports", "23620-23699".to_string()),
        (
            "node.models-dir",
            pai_core::paths::default_models_dir().display().to_string(),
        ),
        ("web.session-idle", "30".to_string()),
    ];
    for (name, default) in defaults {
        doc["settings"][name]["default"] = json!(default);
    }
    // On Windows alone the row says so, for the page's own words on it.
    if cfg!(windows) {
        doc["settings"]["node.models-dir"]["windows"] = json!(true);
    }
    doc
}
const PAST: Duration = Duration::from_secs(30 * 60 + 1);

type Log = Arc<Mutex<Vec<String>>>;

/// Values no default produces, one refused row with a reason, a gateway that
/// is installed and failed: a document carrying them carries the fake's answer.
fn reply() -> NodeSettingsReply {
    let row = |name: &str, value: Option<&str>, effective: Option<&str>, reason| NodeSettingRow {
        name: name.into(),
        value: value.map(str::to_string),
        effective: effective.map(str::to_string),
        reason,
        bind: None,
        port: None,
        legacy: None,
        revision: None,
        urls: Vec::new(),
    };
    NodeSettingsReply {
        settings: vec![
            row(
                "web.listen",
                Some("0.0.0.0:24601"),
                Some("0.0.0.0:24601"),
                None,
            ),
            row("gateway.listen", None, Some("127.0.0.1:23600"), None),
            row(
                "node.engine-ports",
                Some("99-10"),
                None,
                Some(Reason {
                    key: "engine-ports-invalid".into(),
                    args: vec!["99-10".into()],
                }),
            ),
            row(
                "node.models-dir",
                Some("/srv/models"),
                Some("/srv/models"),
                None,
            ),
            row("web.session-idle", Some("45"), Some("45"), None),
        ],
        gateway: GatewayUnit {
            installed: true,
            enabled: true,
            state: "failed".into(),
            open: "network".into(),
        },
        gateway_source: "manager".into(),
        gateway_row: None,
    }
}

struct FakeManager {
    log: Log,
    answer: Arc<Mutex<Result<NodeSettingsReply, ClientError>>>,
    delay: Arc<Mutex<Duration>>,
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        self.record("list");
        Ok(vec![])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        self.record("status");
        Ok(InstanceState::Active)
    }
    fn instances(&self) -> Result<Vec<pai_core::client::InstanceInfo>, ClientError> {
        self.record("instances");
        Ok(vec![])
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        self.record("start");
        Ok(())
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        self.record("stop");
        Ok(())
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        self.record("restart");
        Ok(())
    }
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        self.record("read");
        Ok(None)
    }
    fn write_file(&self, _n: &str, _c: &str, _k: bool) -> Result<(), ClientError> {
        self.record("write");
        Ok(())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        self.record("boot_enabled");
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _e: bool) -> Result<(), ClientError> {
        self.record("set_boot_enabled");
        Ok(())
    }
    fn authenticate(&self, _u: &str, _p: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
    fn node_settings(&self) -> Result<NodeSettingsReply, ClientError> {
        self.record("node_settings");
        std::thread::sleep(*self.delay.lock().unwrap_or_else(|e| e.into_inner()));
        self.answer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl FakeManager {
    fn record(&self, call: &str) {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call.to_string());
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
    now: Arc<Mutex<Instant>>,
    log: Log,
    connects: Arc<AtomicUsize>,
    principals: Arc<Mutex<Vec<Option<String>>>>,
    answer: Arc<Mutex<Result<NodeSettingsReply, ClientError>>>,
    delay: Arc<Mutex<Duration>>,
}

fn app() -> App {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let principals = Arc::new(Mutex::new(Vec::new()));
    let answer = Arc::new(Mutex::new(Ok(reply())));
    let delay = Arc::new(Mutex::new(Duration::ZERO));
    let (l, c, p, a, d) = (
        log.clone(),
        connects.clone(),
        principals.clone(),
        answer.clone(),
        delay.clone(),
    );
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        p.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(principal.map(str::to_string));
        Ok(Box::new(FakeManager {
            log: l.clone(),
            answer: a.clone(),
            delay: d.clone(),
        }) as Client)
    });
    let now = Arc::new(Mutex::new(Instant::now()));
    let n = now.clone();
    let clock: pai_bff::session::Clock =
        Arc::new(move || *n.lock().unwrap_or_else(|e| e.into_inner()));
    let router = pai_bff::router_with_session(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock,
        REVISION_KEY,
    );
    App {
        router,
        now,
        log,
        connects,
        principals,
        answer,
        delay,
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
    fn assert_error(&self, status: StatusCode, key: &str) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(
            self.json(),
            json!({"key": key, "args": []}),
            "{}",
            self.body
        );
    }
}

impl App {
    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn advance(&self, by: Duration) {
        *self.now.lock().unwrap_or_else(|e| e.into_inner()) += by;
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
    /// `GET /api/settings`, the route under test.
    async fn settings(&self, cookie: Option<&str>) -> Reply {
        let mut builder = Request::builder().method(Method::GET).uri("/api/settings");
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let response = tokio::time::timeout(
            DEADLINE,
            self.router
                .clone()
                .oneshot(builder.body(Body::empty()).expect("request")),
        )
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

/// No session: 401 `session-required`, and the manager is not connected to.
#[tokio::test]
async fn settings_without_a_session_is_401_and_the_manager_is_not_asked() {
    let app = app();
    app.settings(None)
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "connected");
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

/// The manager's answer goes through as `node_settings_json` writes it, asked
/// as the bff itself (no principal), in one call.
#[tokio::test]
async fn settings_passes_the_managers_answer_through_as_the_bff() {
    let app = app();
    let cookie = app.sign_in().await;
    let rep = app.settings(Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(rep.json(), with_defaults(node_settings_json(&reply())));
    // The fixture is not vacuous: values no default produces came through.
    assert_eq!(
        rep.json()["settings"]["node.engine-ports"]["reason"]["key"],
        "engine-ports-invalid"
    );
    assert_eq!(rep.json()["gateway"]["state"], "failed");
    assert_eq!(app.calls(), vec!["node_settings".to_string()]);
    assert_eq!(
        *app.principals.lock().unwrap_or_else(|e| e.into_inner()),
        vec![None::<String>],
        "asked as the bff's own account, not as the user"
    );
}

/// NK2: `GET /api/settings` relays the gateway's `open` word as the manager
/// answered it (the fixture's `network`), with no word of the bff's own.
#[tokio::test]
async fn nk2_settings_relays_the_gateway_open_word() {
    let app = app();
    let cookie = app.sign_in().await;
    let rep = app.settings(Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(
        rep.json()["gateway"]["open"],
        "network",
        "NK2: the manager's word, relayed"
    );
}

/// NS4c.1 (brief 55): each of the four rows carries `default`, the text of the
/// default the node uses, from pai-core: a row the file leaves unset still
/// shows what the node will use.
#[tokio::test]
async fn settings_rows_carry_the_default_the_node_uses() {
    let app = app();
    let cookie = app.sign_in().await;
    let rep = app.settings(Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let settings = &rep.json()["settings"];
    assert_eq!(settings["gateway.listen"]["default"], "127.0.0.1:23600");
    assert_eq!(settings["node.engine-ports"]["default"], "23620-23699");
    // NS5c: the install's address, not the bff's own default (8590): the web UI
    // is on 23601 when the file says nothing.
    assert_eq!(settings["web.listen"]["default"], "127.0.0.1:23601");
    assert_eq!(
        settings["node.models-dir"]["default"],
        pai_core::paths::default_models_dir().display().to_string()
    );
}

#[tokio::test]
async fn settings_with_no_manager_is_503() {
    let app = app();
    *app.answer.lock().unwrap_or_else(|e| e.into_inner()) = Err(ClientError::Unavailable);
    let cookie = app.sign_in().await;
    app.settings(Some(&cookie))
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable");
}

/// A manager that answers past the bff's bound is the same 503.
#[tokio::test]
async fn settings_answered_past_the_bound_is_503() {
    let app = app();
    *app.delay.lock().unwrap_or_else(|e| e.into_inner()) = TIMEOUT + Duration::from_millis(800);
    let cookie = app.sign_in().await;
    app.settings(Some(&cookie))
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable");
}

#[tokio::test]
async fn settings_of_a_manager_that_failed_is_502_without_its_detail() {
    let app = app();
    *app.answer.lock().unwrap_or_else(|e| e.into_inner()) = Err(ClientError::Other(
        "NodeSettings: cannot read /etc/secret".into(),
    ));
    let cookie = app.sign_in().await;
    let rep = app.settings(Some(&cookie)).await;
    rep.assert_error(StatusCode::BAD_GATEWAY, "client-other");
    assert!(!rep.body.contains("secret"), "{}", rep.body);
}

/// `current`, not `peek`: two SHORT steps are past the sign-in's deadline and
/// inside the one the first read moved; one PAST after the last read ends it.
#[tokio::test]
async fn settings_moves_the_sessions_idle_deadline() {
    let app = app();
    let cookie = app.sign_in().await;
    app.advance(SHORT);
    assert_eq!(app.settings(Some(&cookie)).await.status, StatusCode::OK);
    app.advance(SHORT);
    let rep = app.settings(Some(&cookie)).await;
    assert_eq!(
        rep.status,
        StatusCode::OK,
        "deadline not moved: {}",
        rep.body
    );
    app.advance(PAST);
    app.settings(Some(&cookie))
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert_eq!(app.calls().len(), 2, "the ended session asks nothing");
}

/// NS6b: the read serves `node.models-dir`'s value and its effective folder as
/// the manager answers them.
#[tokio::test]
async fn ns6b_settings_read_serves_the_models_dir_value() {
    let app = app();
    let cookie = app.sign_in().await;
    let rep = app.settings(Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    assert_eq!(
        rep.json()["settings"]["node.models-dir"]["value"],
        "/srv/models"
    );
    assert_eq!(
        rep.json()["settings"]["node.models-dir"]["effective"],
        "/srv/models"
    );
}

/// MW125.1 (brief 125): off Windows the read adds neither `windows` nor
/// `readOnly` to any row.
#[cfg(not(windows))]
#[tokio::test]
async fn ns6c_settings_read_has_no_windows_member_off_windows() {
    let app = app();
    let cookie = app.sign_in().await;
    let rep = app.settings(Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let settings = &rep.json()["settings"];
    // Not vacuous: the models-dir row is there to carry (or not) the member.
    assert_eq!(settings["node.models-dir"]["value"], "/srv/models");
    for name in [
        "web.listen",
        "gateway.listen",
        "node.engine-ports",
        "node.models-dir",
    ] {
        for member in ["windows", "readOnly"] {
            assert!(
                settings[name].get(member).is_none(),
                "{name} carries {member} off Windows: {}",
                rep.body
            );
        }
    }
}

/// MW125.1 (brief 125): on Windows the read marks the models-dir row
/// `windows: true`. Type-checked here only (`cargo check --target
/// x86_64-pc-windows-gnu`); it runs on a Windows build.
#[cfg(windows)]
#[tokio::test]
async fn ns6c_settings_read_marks_models_dir_as_windows_on_windows() {
    let app = app();
    let cookie = app.sign_in().await;
    let rep = app.settings(Some(&cookie)).await;
    assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    let settings = &rep.json()["settings"];
    assert_eq!(settings["node.models-dir"]["value"], "/srv/models");
    assert_eq!(settings["node.models-dir"]["windows"], true, "{}", rep.body);
    assert!(
        settings["node.models-dir"].get("readOnly").is_none(),
        "{}",
        rep.body
    );
}

/// ST2: the idle limit's row carries `default` "30"; an older manager's reply
/// has no such row and the read is still 200, without it.
#[tokio::test]
async fn st2_the_session_idle_row_carries_its_default_and_is_optional() {
    let app = app();
    let cookie = app.sign_in().await;
    let doc = app.settings(Some(&cookie)).await.json();
    assert_eq!(
        doc["settings"]["web.session-idle"]["default"], "30",
        "{doc}"
    );
    assert_eq!(doc["settings"]["web.session-idle"]["value"], "45", "{doc}");
    let mut old = reply();
    old.settings.retain(|r| r.name != "web.session-idle");
    *app.answer.lock().unwrap_or_else(|e| e.into_inner()) = Ok(old);
    let r = app.settings(Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert!(
        r.json()["settings"].get("web.session-idle").is_none(),
        "{}",
        r.body
    );
}
