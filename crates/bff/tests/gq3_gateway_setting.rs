//! GQ3 (ARCHITECTURE.md "Waiting for a place", the GQ3 slice): the bff's
//! `PUT /api/settings/gateway` and the `gateway` row of `GET /api/settings`,
//! through `pai_bff::router_with_session` with a fake manager and authenticator.
//!
//! The contract (the body is `{value: {<members>}, expected: <section revision>}`,
//! the members `bind`, `port`, `inFlight`, `queueLength`, `queueWait`, `bodySize`,
//! each optional, `null` removing):
//! - 401 `session-required` with no session, the manager not connected to;
//! - 204 with no body; the manager asked once, as the signed-in user, with the
//!   key `gateway`, the value as the JSON text of the object (member for member,
//!   nulls kept) and `expected`;
//! - the manager's `Invalid` is 422 `{key, args, field}`, `field` the JSON member
//!   the key belongs to: `gateway-in-flight-invalid` `inFlight`,
//!   `gateway-queue-length-invalid` `queueLength`, `gateway-queue-wait-invalid`
//!   `queueWait`, `gateway-body-size-invalid` `bodySize`, the `bind-*` keys `bind`,
//!   `node-listen-invalid` and `node-port-in-engine-range` `port` (assumed: the
//!   address keys split as the instance route splits them);
//! - `gateway-setting-invalid` is 422 with NO `field` (assumed: a value that is
//!   no object reaches the same answer, from the bff or the manager);
//! - `Changed` is 409 `node-setting-changed`, the session lives on;
//! - `NotAuthorized` is 403 `session-not-administrator` and the session ends;
//! - `gateway-not-installed` is 422 (the field is not pinned);
//! - `GET /api/settings` carries `settings.gateway` as `node_settings_json` writes it;
//! - `PUT /api/settings/gateway.listen` answers as before.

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
const CLIENT: &str = "127.0.0.1:51004";
const REVISION_KEY: [u8; 16] = [0; 16];

type Log = Arc<Mutex<Vec<String>>>;
type Principals = Arc<Mutex<Vec<Option<String>>>>;

/// The fake's answer to `set_node_setting`, one value for every call.
type Write = Arc<Mutex<Result<(), ClientError>>>;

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
            gateway_row: Some(pai_core::node_settings::GatewayFigures {
                in_flight: pai_core::node_settings::Figure {
                    value: Some("16".into()),
                    effective: 16,
                },
                queue_length: pai_core::node_settings::Figure {
                    value: None,
                    effective: 256,
                },
                queue_wait: pai_core::node_settings::Figure {
                    value: None,
                    effective: 30,
                },
                body_size: pai_core::node_settings::Figure {
                    value: Some("64".into()),
                    effective: 64,
                },
                affinity_ttl: pai_core::node_settings::Figure {
                    value: Some("7200".into()),
                    effective: 7200,
                },
                // GQ7b: the four keepalive members with lines no default
                // produces; the switch's `value` the line's boolean (its row
                // member is {value: bool | null, effective: bool}).
                keepalive: pai_core::node_settings::FlagFigure {
                    value: Some(false),
                    effective: false,
                },
                keepalive_idle: pai_core::node_settings::Figure {
                    value: Some("37".into()),
                    effective: 37,
                },
                keepalive_interval: pai_core::node_settings::Figure {
                    value: Some("7".into()),
                    effective: 7,
                },
                keepalive_count: pai_core::node_settings::Figure {
                    value: Some("5".into()),
                    effective: 5,
                },
                switch: pai_core::gateway_cfg::SWITCH_KEYS.map(|key| {
                    pai_core::node_settings::Figure {
                        value: None,
                        effective: key.default,
                    }
                }),
                revision: "rev-1".into(),
                reason: None,
            }),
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
}

fn app() -> App {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let principals: Principals = Arc::new(Mutex::new(Vec::new()));
    let write: Write = Arc::new(Mutex::new(Ok(())));
    let hold_connect: Hold = Arc::new(Mutex::new(None));
    let hold_write: Hold = Arc::new(Mutex::new(None));
    let (l, c, p, w, hc, hw) = (
        log.clone(),
        connects.clone(),
        principals.clone(),
        write.clone(),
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
    /// `GET /api/settings` with `cookie`, the body.
    async fn get_settings_body(&self, cookie: &str) -> Value {
        let request = Request::builder()
            .method(Method::GET)
            .uri("/api/settings")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .expect("request");
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("answered in time")
            .expect("infallible");
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        serde_json::from_slice(&bytes).expect("json")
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

const BODY: &str = r#"{"value":{"inFlight":8,"queueWait":null},"expected":"rev-1"}"#;

/// `set_node_setting|gateway|<value>|<expected>` calls, the value parsed.
fn gateway_calls(app: &App) -> Vec<(String, Value, String)> {
    app.calls()
        .iter()
        .map(|c| {
            let parts: Vec<&str> = c.splitn(4, '|').collect();
            assert_eq!(parts[0], "set_node_setting", "{c}");
            let value = serde_json::from_str(parts[2]).unwrap_or(Value::String(parts[2].into()));
            (parts[1].to_string(), value, parts[3].to_string())
        })
        .collect()
}

/// GQ3.1: no session is 401 `session-required`, the manager not connected to.
#[tokio::test]
async fn gq3_a_gateway_write_needs_a_session() {
    let app = app();
    let r = app.put("gateway", None, BODY).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "session-required", "args": []}));
    app.assert_asked_nothing("a gateway write with no session");
}

/// GQ3.2: 204 with no body; the manager is asked once as the user with the key
/// `gateway`, the object's members as they came (a null kept) and `expected`.
#[tokio::test]
async fn gq3_a_gateway_write_is_204_and_reaches_the_manager_member_for_member() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app.put("gateway", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert!(r.body.is_empty(), "{:?}", r.body);
    assert_eq!(app.principals(), vec![Some("alice".to_string())]);
    assert_eq!(
        gateway_calls(&app),
        vec![(
            "gateway".to_string(),
            json!({"inFlight": 8, "queueWait": null}),
            "rev-1".to_string()
        )]
    );
}

/// GQ3.3: the address members travel with the figures in the one write.
#[tokio::test]
async fn gq3_the_address_and_the_figures_go_in_one_write() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":{"bind":"localhost","port":23605,"bodySize":64,"queueLength":0},"expected":"rev-1"}"#;
    let r = app.put("gateway", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert_eq!(
        gateway_calls(&app),
        vec![(
            "gateway".to_string(),
            json!({"bind": "localhost", "port": 23605, "bodySize": 64, "queueLength": 0}),
            "rev-1".to_string()
        )]
    );
}

/// GQ3.4: each refusal key marks the JSON member it belongs to.
#[tokio::test]
async fn gq3_each_refusal_names_its_field() {
    let cases: [(&'static str, &str); 10] = [
        ("gateway-in-flight-invalid", "inFlight"),
        ("gateway-queue-length-invalid", "queueLength"),
        ("gateway-queue-wait-invalid", "queueWait"),
        ("gateway-body-size-invalid", "bodySize"),
        ("bind-invalid", "bind"),
        ("bind-loopback-interface", "bind"),
        ("bind-interface-unknown", "bind"),
        ("bind-no-address", "bind"),
        ("node-listen-invalid", "port"),
        ("node-port-in-engine-range", "port"),
    ];
    for (key, field) in cases {
        let app = app();
        app.refuse_with(ClientError::Invalid(Refusal {
            key,
            values: vec!["0".into()],
        }));
        let cookie = app.sign_in().await;
        let r = app.put("gateway", Some(&cookie), BODY).await;
        assert_eq!(
            r.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{key}: {}",
            r.body
        );
        assert_eq!(
            r.json(),
            json!({"key": key, "args": ["0"], "field": field}),
            "{key}"
        );
    }
}

/// GQ3.5: a malformed value (the manager's `gateway-setting-invalid`, and a
/// value that is no object) is 422 with no `field`.
#[tokio::test]
async fn gq3_a_malformed_value_is_422_without_a_field() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "gateway-setting-invalid",
        values: vec!["{}".into()],
    }));
    let cookie = app.sign_in().await;
    for body in [
        r#"{"value":{"colour":1},"expected":"rev-1"}"#,
        r#"{"value":"fast","expected":"rev-1"}"#,
    ] {
        let r = app.put("gateway", Some(&cookie), body).await;
        assert_eq!(
            r.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{body}: {}",
            r.body
        );
        let doc = r.json();
        assert_eq!(doc["key"], "gateway-setting-invalid", "{doc}");
        assert!(doc.get("field").is_none(), "no field: {doc}");
    }
}

/// GQ3.6: a stale revision is 409 `node-setting-changed`, the session lives on.
#[tokio::test]
async fn gq3_a_stale_revision_is_409() {
    let app = app();
    app.refuse_with(ClientError::Changed);
    let cookie = app.sign_in().await;
    let r = app.put("gateway", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "node-setting-changed", "args": []}));
    assert_eq!(app.get_settings(&cookie).await, StatusCode::OK);
}

/// GQ3.7: a refused user is 403 `session-not-administrator` and the session ends.
#[tokio::test]
async fn gq3_a_refused_user_is_403_and_the_session_ends() {
    let app = app();
    app.refuse_with(ClientError::NotAuthorized);
    let cookie = app.sign_in().await;
    let r = app.put("gateway", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.body);
    assert_eq!(
        r.json(),
        json!({"key": "session-not-administrator", "args": []})
    );
    assert_eq!(app.get_settings(&cookie).await, StatusCode::UNAUTHORIZED);
}

/// GQ3.8: no gateway installed is a 422 `gateway-not-installed`.
#[tokio::test]
async fn gq3_a_gateway_not_installed_is_422() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "gateway-not-installed",
        values: vec![],
    }));
    let cookie = app.sign_in().await;
    let r = app.put("gateway", Some(&cookie), BODY).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.body);
    assert_eq!(r.json()["key"], "gateway-not-installed", "{}", r.body);
}

/// GQ3.9: `GET /api/settings` carries the `gateway` row beside the others
/// (a day-one guard: `node_settings_json` already writes it).
#[tokio::test]
async fn gq3_the_settings_read_carries_the_gateway_row() {
    let app = app();
    let cookie = app.sign_in().await;
    let doc = app.get_settings_body(&cookie).await;
    assert_eq!(
        doc["settings"]["gateway"]["inFlight"],
        json!({"value": "16", "effective": 16}),
        "{doc}"
    );
    assert_eq!(doc["settings"]["gateway"]["revision"], "rev-1", "{doc}");
    assert_eq!(doc["settings"]["gateway"]["reason"], Value::Null, "{doc}");
}

/// GQ3.10: `PUT /api/settings/gateway.listen` answers as before (a day-one guard).
#[tokio::test]
async fn gq3_the_listen_write_still_answers_as_before() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":"127.0.0.1:23605","expected":"127.0.0.1:23600"}"#;
    let r = app.put("gateway.listen", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert_eq!(
        app.calls(),
        vec!["set_node_setting|gateway.listen|127.0.0.1:23605|127.0.0.1:23600".to_string()]
    );
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "node-listen-invalid",
        values: vec!["x".into()],
    }));
    let r = app.put("gateway.listen", Some(&cookie), body).await;
    assert_eq!(r.json()["field"], "gateway.listen", "{}", r.body);
}

/// GQ3.11: a setting outside the closed list and the `gateway` name is the
/// route's own 404 `node-setting-unknown`, the manager not asked (a valid session).
#[tokio::test]
async fn gq3_an_unknown_setting_is_404_and_the_manager_is_not_asked() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":"127.0.0.1:23605","expected":"127.0.0.1:23600"}"#;
    for setting in ["gatewayx", "bogus"] {
        let r = app.put(setting, Some(&cookie), body).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{setting}: {}", r.body);
        assert_eq!(
            r.json(),
            json!({"key": "node-setting-unknown", "args": [setting]}),
            "{setting}"
        );
    }
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

/// GQ3.12: a malformed-looking value of the `gateway` setting travels to the
/// manager as sent (the manager judges it), `null` included.
#[tokio::test]
async fn gq3_a_malformed_value_reaches_the_manager_as_sent() {
    let app = app();
    let cookie = app.sign_in().await;
    let cases = [
        (
            r#"{"value":{"colour":1},"expected":"rev-1"}"#,
            json!({"colour": 1}),
        ),
        (r#"{"value":"fast","expected":"rev-1"}"#, json!("fast")),
        (r#"{"value":null,"expected":"rev-1"}"#, Value::Null),
    ];
    for (body, _) in &cases {
        let r = app.put("gateway", Some(&cookie), body).await;
        assert_eq!(r.status, StatusCode::NO_CONTENT, "{body}: {}", r.body);
    }
    assert_eq!(
        gateway_calls(&app),
        cases
            .iter()
            .map(|(_, sent)| ("gateway".to_string(), sent.clone(), "rev-1".to_string()))
            .collect::<Vec<_>>()
    );
}

/// GQ3.13: a body missing `value` or `expected` is 400 `settings-malformed`,
/// the manager not asked.
#[tokio::test]
async fn gq3_a_body_missing_value_or_expected_is_400_and_the_manager_is_not_asked() {
    let app = app();
    let cookie = app.sign_in().await;
    for body in [
        r#"{"expected":"rev-1"}"#,
        r#"{"value":{"inFlight":8}}"#,
        r#"{}"#,
    ] {
        let r = app.put("gateway", Some(&cookie), body).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body}: {}", r.body);
        assert_eq!(
            r.json(),
            json!({"key": "settings-malformed", "args": []}),
            "{body}"
        );
    }
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

/// GW5c: `GET /api/settings` carries the fifth figure beside the four, as
/// `{value, effective}` (the fake's line is 7200, no default).
#[tokio::test]
async fn gw5c_the_settings_read_carries_the_affinity_ttl() {
    let app = app();
    let cookie = app.sign_in().await;
    let doc = app.get_settings_body(&cookie).await;
    assert_eq!(
        doc["settings"]["gateway"]["affinityTtl"],
        json!({"value": "7200", "effective": 7200}),
        "{doc}"
    );
}

/// GW5c: a save with `affinityTtl` reaches the manager as the key `gateway`,
/// the member kept in the JSON text (a day-one guard: the route passes the
/// object on as it is).
#[tokio::test]
async fn gw5c_a_save_passes_the_affinity_ttl_to_the_manager() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":{"affinityTtl":86400},"expected":"rev-1"}"#;
    let r = app.put("gateway", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert_eq!(
        gateway_calls(&app),
        vec![(
            "gateway".to_string(),
            json!({"affinityTtl": 86400}),
            "rev-1".to_string()
        )]
    );
}

/// GW5c: the manager's refusal of the TTL is 422 with its key and the field
/// `affinityTtl`.
#[tokio::test]
async fn gw5c_a_refused_affinity_ttl_names_its_field() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "gateway-affinity-ttl-invalid",
        values: vec!["59".into()],
    }));
    let cookie = app.sign_in().await;
    let body = r#"{"value":{"affinityTtl":59},"expected":"rev-1"}"#;
    let r = app.put("gateway", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.body);
    assert_eq!(
        r.json()["key"],
        "gateway-affinity-ttl-invalid",
        "{}",
        r.body
    );
    assert_eq!(r.json()["field"], "affinityTtl", "{}", r.body);
}

/// GQ7b: `GET /api/settings` carries the four keepalive members beside the
/// figures, each `{value, effective}`, the switch's `value` and `effective`
/// JSON booleans (its member is `{value: bool | null, effective: bool}`; the
/// fake's lines are 37, 7 and 5, the switch off: no default).
#[tokio::test]
async fn gq7b_the_settings_read_carries_the_four_keepalive_rows() {
    let app = app();
    let cookie = app.sign_in().await;
    let doc = app.get_settings_body(&cookie).await;
    let row = &doc["settings"]["gateway"];
    assert_eq!(
        row["keepalive"],
        json!({"value": false, "effective": false}),
        "GQ7b: the switch's row: {doc}"
    );
    assert_eq!(
        row["keepaliveIdle"],
        json!({"value": "37", "effective": 37}),
        "GQ7b: the idle time's row: {doc}"
    );
    assert_eq!(
        row["keepaliveInterval"],
        json!({"value": "7", "effective": 7}),
        "GQ7b: the interval's row: {doc}"
    );
    assert_eq!(
        row["keepaliveCount"],
        json!({"value": "5", "effective": 5}),
        "GQ7b: the count's row: {doc}"
    );
}

/// GQ7b: each keepalive refusal is 422 with its key and the field it
/// belongs to: `keepalive`, `keepaliveIdle`, `keepaliveInterval` or
/// `keepaliveCount`.
#[tokio::test]
async fn gq7b_each_keepalive_refusal_names_its_field() {
    let cases: [(&'static str, &str, &str); 4] = [
        (
            "gateway-keepalive-invalid",
            "keepalive",
            r#"{"value":{"keepalive":"maybe"},"expected":"rev-1"}"#,
        ),
        (
            "gateway-keepalive-idle-invalid",
            "keepaliveIdle",
            r#"{"value":{"keepaliveIdle":9},"expected":"rev-1"}"#,
        ),
        (
            "gateway-keepalive-interval-invalid",
            "keepaliveInterval",
            r#"{"value":{"keepaliveInterval":301},"expected":"rev-1"}"#,
        ),
        (
            "gateway-keepalive-count-invalid",
            "keepaliveCount",
            r#"{"value":{"keepaliveCount":128},"expected":"rev-1"}"#,
        ),
    ];
    for (key, field, body) in cases {
        let app = app();
        app.refuse_with(ClientError::Invalid(Refusal {
            key,
            values: vec!["x".into()],
        }));
        let cookie = app.sign_in().await;
        let r = app.put("gateway", Some(&cookie), body).await;
        assert_eq!(
            r.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{key}: {}",
            r.body
        );
        assert_eq!(r.json()["key"], key, "{}", r.body);
        assert_eq!(r.json()["field"], field, "GQ7b: {key}: {}", r.body);
    }
}

/// GQ7b: a save with the four keepalive members reaches the manager as the
/// key `gateway`, the members kept in the JSON text, the boolean as a
/// boolean (a day-one guard: the route passes the object on as it is).
#[tokio::test]
async fn gq7b_a_save_passes_the_keepalive_members_to_the_manager() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":{"keepalive":false,"keepaliveIdle":37,"keepaliveInterval":7,"keepaliveCount":5},"expected":"rev-1"}"#;
    let r = app.put("gateway", Some(&cookie), body).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert_eq!(
        gateway_calls(&app),
        vec![(
            "gateway".to_string(),
            json!({"keepalive": false, "keepaliveIdle": 37, "keepaliveInterval": 7, "keepaliveCount": 5}),
            "rev-1".to_string()
        )]
    );
}

/// SW1: the one switching refusal is 422, its `field` the member its first
/// value names.
#[tokio::test]
async fn sw1_a_switch_refusal_names_its_field() {
    for member in [
        "switchStay",
        "switchIdle",
        "switchCooling",
        "switchStop",
        "switchStart",
        "switchWait",
        "switchHeld",
        "switchClose",
        "switchRetryAfter",
    ] {
        let app = app();
        let args = [member, "1", "2", "3"].map(String::from).to_vec();
        app.refuse_with(ClientError::Invalid(Refusal {
            key: "gateway-switch-invalid",
            values: args.clone(),
        }));
        let cookie = app.sign_in().await;
        let body = format!(r#"{{"value":{{"{member}":3}},"expected":"rev-1"}}"#);
        let r = app.put("gateway", Some(&cookie), &body).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.body);
        assert_eq!(r.json()["key"], "gateway-switch-invalid", "{}", r.body);
        assert_eq!(r.json()["args"], json!(args), "{}", r.body);
        assert_eq!(r.json()["field"], member, "SW1: {}", r.body);
    }
}
