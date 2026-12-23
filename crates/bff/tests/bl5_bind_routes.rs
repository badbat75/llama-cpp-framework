//! BL5, the bff's routes for the bind choice (ARCHITECTURE.md "Bind addresses as
//! a choice, and a dynamic port", "bff routes" and "(4) What the links and the
//! gateway's backends use"), through `pai_bff::router_with_session` with a fake
//! manager and a fake authenticator, never the bus, pipe or PAM.
//!
//! Pinned here:
//! - `GET /api/node/interfaces` answers the manager's `NodeInterfaces` list, to a
//!   signed-in user only;
//! - the bodies `PUT /api/settings/{web.listen|gateway.listen}` `{value: {bind,
//!   port}, expected}` and `PUT /api/instances/{id}/address` `{bind, port,
//!   dynamicPort}` reach their verbs (`set_node_setting` with the JSON object
//!   text, `set_instance_bind`);
//! - a mixed address body (the earlier `hostname`/`port` with `bind`) is 400
//!   `address-malformed` and the manager is not asked;
//! - `moved_url` on a `web.listen` move: a `Host` literal that is one of the new
//!   addresses is kept, otherwise the first url, and `localhost` keeps the
//!   loopback literal;
//! - the `bind-*` refusals are 422 `{key, args, field}`, the Settings route's
//!   `field` the setting's name and the instance route's `bind`;
//! - the instance rows carry `bind` and `dynamicPort`.
//!
//! Assumptions (not in the design, named in the report): the bff resolves the
//! bind choice against the manager's `NodeInterfaces` list, so the fake answers
//! it; `port` is a JSON number.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::bind::{NodeAddress, NodeInterface, Scope};
use pai_core::checks::Refusal;
use pai_core::client::{
    Affected, ClientError, GatewayUnit, InstanceInfo, InstanceState, ManagerClient, ManagerFile,
    NodeSettingsReply,
};
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(500);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:51105";
const REVISION_KEY: [u8; 16] = [0; 16];
const RECORD: &str = "[default]\nBind = localhost\nDynamicPort = true\nPort = 8600\n";

/// What the fakes share: the calls the manager was asked, the principal of each
/// connect, the connect count and one refusal every write answers when set.
#[derive(Default)]
struct Shared {
    calls: Mutex<Vec<String>>,
    principals: Mutex<Vec<Option<String>>>,
    connects: AtomicUsize,
    refuse: Mutex<Option<ClientError>>,
}

struct FakeManager {
    shared: Arc<Shared>,
    interfaces: Vec<NodeInterface>,
    rows: Vec<InstanceInfo>,
}

impl FakeManager {
    fn record(&self, call: String) {
        self.shared
            .calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
    }
    fn refused(&self) -> Result<(), ClientError> {
        match self
            .shared
            .refuse
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        self.record("list_instances".into());
        Ok(vec!["default".into()])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Inactive)
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        Ok(self.rows.clone())
    }
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        self.record(format!("read_file|{name}"));
        Ok((name == "instances.ini").then(|| ManagerFile {
            text: RECORD.into(),
            withheld: false,
        }))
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
    fn node_interfaces(&self) -> Result<Vec<NodeInterface>, ClientError> {
        self.record("node_interfaces".into());
        Ok(self.interfaces.clone())
    }
    fn set_node_setting(&self, key: &str, value: &str, expected: &str) -> Result<(), ClientError> {
        self.record(format!("set_node_setting|{key}|{value}|{expected}"));
        self.refused()
    }
    fn set_instance_bind(
        &self,
        instance: &str,
        bind: &str,
        port: &str,
        dynamic: bool,
        revision: &str,
    ) -> Result<Affected, ClientError> {
        self.record(format!(
            "set_instance_bind|{instance}|{bind}|{port}|{dynamic}|{revision}"
        ));
        self.refused()?;
        Ok(Affected::default())
    }
    fn set_instance_address(
        &self,
        instance: &str,
        host: &str,
        port: &str,
        revision: &str,
    ) -> Result<Affected, ClientError> {
        self.record(format!(
            "set_instance_address|{instance}|{host}|{port}|{revision}"
        ));
        self.refused()?;
        Ok(Affected::default())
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

/// The machine of the moved-url pins: `eno1` with a private IPv4, a link-local
/// IPv6 (never listed) and a global IPv6; `wlan0` with no address.
fn interfaces() -> Vec<NodeInterface> {
    vec![
        NodeInterface {
            name: "eno1".into(),
            up: true,
            loopback: false,
            addresses: vec![
                NodeAddress {
                    ip: IpAddr::V4(Ipv4Addr::new(192, 168, 50, 210)),
                    scope: Scope::Private,
                },
                NodeAddress {
                    ip: IpAddr::V6(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 7)),
                    scope: Scope::LinkLocal,
                },
                NodeAddress {
                    ip: IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 7)),
                    scope: Scope::Public,
                },
            ],
        },
        NodeInterface {
            name: "wlan0".into(),
            up: false,
            loopback: false,
            addresses: vec![],
        },
    ]
}

fn row() -> InstanceInfo {
    InstanceInfo {
        urls: Vec::new(),
        id: "default".into(),
        engine: "llama.cpp".into(),
        server_profile: Some("default".into()),
        port: 8600,
        profile_tags: vec![],
        instance_tags: vec![],
        label: None,
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: Some("default".into()),
        hostname: None,
        display: "llama.cpp :8600".into(),
        bind: "localhost".into(),
        dynamic_port: true,
        ..Default::default()
    }
}

struct App {
    router: Router,
    shared: Arc<Shared>,
}

fn app() -> App {
    let shared = Arc::new(Shared::default());
    let (s, ifaces, rows) = (shared.clone(), interfaces(), vec![row()]);
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        s.connects.fetch_add(1, Ordering::SeqCst);
        s.principals
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(principal.map(str::to_string));
        Ok(Box::new(FakeManager {
            shared: s.clone(),
            interfaces: ifaces.clone(),
            rows: rows.clone(),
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
    fn principals(&self) -> Vec<Option<String>> {
        self.shared
            .principals
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn assert_asked_nothing(&self, what: &str) {
        assert_eq!(
            self.shared.connects.load(Ordering::SeqCst),
            0,
            "{what}: connected"
        );
        assert!(self.calls().is_empty(), "{what}: {:?}", self.calls());
    }
    fn refuse_with(&self, answer: ClientError) {
        *self.shared.refuse.lock().unwrap_or_else(|e| e.into_inner()) = Some(answer);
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
    async fn send(
        &self,
        method: Method,
        uri: &str,
        cookie: Option<&str>,
        host: Option<&str>,
        body: Option<&str>,
    ) -> Reply {
        let mut builder = Request::builder().method(method).uri(uri);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        if let Some(h) = host {
            builder = builder.header(header::HOST, h);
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
    async fn put(&self, uri: &str, cookie: &str, host: Option<&str>, body: &str) -> Reply {
        self.send(Method::PUT, uri, Some(cookie), host, Some(body))
            .await
    }
}

/// The value the manager was handed for `key`, parsed as JSON.
fn set_value(calls: &[String], key: &str) -> Value {
    let call = calls
        .iter()
        .find(|c| c.starts_with(&format!("set_node_setting|{key}|")))
        .unwrap_or_else(|| panic!("no set_node_setting for {key}: {calls:?}"));
    let value = call.split('|').nth(2).expect("value");
    serde_json::from_str(value).unwrap_or_else(|e| panic!("value {value:?} is not JSON: {e}"))
}

// ── GET /api/node/interfaces ──────────────────────────────────────────────

/// No session: 401 `session-required` and the manager is not connected to.
#[tokio::test]
async fn bl5_1_interfaces_needs_a_session() {
    let app = app();
    let r = app
        .send(Method::GET, "/api/node/interfaces", None, None, None)
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "session-required", "args": []}));
    app.assert_asked_nothing("interfaces with no session");
}

/// A signed-in read answers the manager's list, asked as the bff's own account
/// (`connect(None)`): each interface with its state, loopback flag and classed
/// addresses, in the order the manager gave.
#[tokio::test]
async fn bl5_1_interfaces_answers_the_managers_list() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app
        .send(
            Method::GET,
            "/api/node/interfaces",
            Some(&cookie),
            None,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let list = r.json();
    let list = list.as_array().expect("an array of interfaces");
    assert_eq!(list.len(), 2, "{list:?}");
    let eno1 = &list[0];
    assert_eq!(eno1["name"], json!("eno1"));
    assert_eq!(eno1["up"], json!(true));
    assert_eq!(eno1["loopback"], json!(false));
    let addresses = eno1["addresses"].as_array().expect("addresses");
    assert_eq!(
        addresses[0],
        json!({"ip": "192.168.50.210", "scope": "private"})
    );
    assert_eq!(list[1]["name"], json!("wlan0"));
    assert_eq!(app.principals(), vec![None], "the bff's own account");
}

// ── PUT bodies reach their verbs ──────────────────────────────────────────

/// `PUT /api/settings/web.listen` with `{value: {bind, port}, expected}`: the
/// manager is asked once with the value as a JSON object of exactly `bind` and
/// `port`, and the write is not refused as a malformed body.
#[tokio::test]
async fn bl5_2_web_listen_bind_body_reaches_the_verb() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":{"bind":"localhost","port":23611},"expected":"127.0.0.1:23601"}"#;
    let r = app
        .put("/api/settings/web.listen", &cookie, None, body)
        .await;
    assert_ne!(r.status, StatusCode::BAD_REQUEST, "{}", r.body);
    let calls = app.calls();
    let value = set_value(&calls, "web.listen");
    let keys: Vec<&str> = value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        {
            let mut k = keys.clone();
            k.sort();
            k
        },
        vec!["bind", "port"]
    );
    assert_eq!(value["bind"], json!("localhost"));
    assert_eq!(value["port"], json!(23611));
    let sent = calls
        .iter()
        .find(|c| c.starts_with("set_node_setting|web.listen|"))
        .expect("the write");
    assert!(
        sent.ends_with("|127.0.0.1:23601"),
        "the expected line is the one the body named: {sent}"
    );
}

/// `PUT /api/settings/gateway.listen` takes the same object: 204 and the manager
/// asked with the bind and the port.
#[tokio::test]
async fn bl5_2_gateway_listen_bind_body_reaches_the_verb() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":{"bind":"eno1","port":23612},"expected":"127.0.0.1:23600"}"#;
    let r = app
        .put("/api/settings/gateway.listen", &cookie, None, body)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    let value = set_value(&app.calls(), "gateway.listen");
    assert_eq!(value, json!({"bind": "eno1", "port": 23612}));
}

/// `PUT /api/instances/{id}/address` `{bind, port, dynamicPort: false}` reaches
/// `set_instance_bind` with the port as text, the flag and the record text read
/// as the revision; the old `set_instance_address` is not called.
#[tokio::test]
async fn bl5_2_instance_address_bind_body_reaches_set_instance_bind() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"bind":"localhost","port":8601,"dynamicPort":false}"#;
    let r = app
        .put("/api/instances/default/address", &cookie, None, body)
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let calls = app.calls();
    assert!(
        calls.contains(&format!(
            "set_instance_bind|default|localhost|8601|false|{RECORD}"
        )),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|c| c.starts_with("set_instance_address")),
        "the bind body is not the explicit address: {calls:?}"
    );
    let doc = r.json();
    assert!(
        doc["running"].is_array() && doc["notConverged"].is_array(),
        "{doc}"
    );
}

/// A dynamic port is `{bind, dynamicPort: true}` with no port: the verb is
/// asked with the flag set.
#[tokio::test]
async fn bl5_2_instance_address_dynamic_body_reaches_set_instance_bind() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"bind":"localhost","port":null,"dynamicPort":true}"#;
    let r = app
        .put("/api/instances/default/address", &cookie, None, body)
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let calls = app.calls();
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("set_instance_bind|default|localhost|") && c.contains("|true|")),
        "{calls:?}"
    );
}

// ── failure paths: a mixed body is malformed ──────────────────────────────

/// A body that mixes the earlier `hostname`/`port` shape with `bind` is 400
/// `address-malformed`, and the manager is not connected to. Two mixes.
#[tokio::test]
async fn bl5_2_mixed_address_body_is_400_and_the_manager_is_not_asked() {
    for body in [r#"{"hostname":"","port":"8601","bind":"localhost","dynamicPort":false}"#] {
        let app = app();
        let cookie = app.sign_in().await;
        let r = app
            .put("/api/instances/default/address", &cookie, None, body)
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body}: {}", r.body);
        assert_eq!(r.json(), json!({"key": "address-malformed", "args": []}));
        assert!(
            !app.calls().iter().any(|c| c.starts_with("set_instance")),
            "{body}: {:?}",
            app.calls()
        );
    }
}

/// BL5c: a `dynamicPort` that is not a boolean (the string "true", the number
/// 1) is 400 `address-malformed`, and the manager is not asked. The port is a
/// number, so only the flag is wrong.
#[tokio::test]
async fn bl5_2c_dynamic_port_of_the_wrong_type_is_400_and_the_manager_is_not_asked() {
    for body in [
        r#"{"bind":"localhost","port":8601,"dynamicPort":"true"}"#,
        r#"{"bind":"localhost","port":8601,"dynamicPort":1}"#,
    ] {
        let app = app();
        let cookie = app.sign_in().await;
        let r = app
            .put("/api/instances/default/address", &cookie, None, body)
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body}: {}", r.body);
        assert_eq!(r.json(), json!({"key": "address-malformed", "args": []}));
        assert!(
            !app.calls().iter().any(|c| c.starts_with("set_instance")),
            "{body}: {:?}",
            app.calls()
        );
    }
}

// ── the bind-* refusals ───────────────────────────────────────────────────

/// A `bind-*` refusal of a settings write is 422 `{key, args, field}`, the
/// field the setting's name, for each of the four keys of the grammar.
#[tokio::test]
async fn bl5_4_settings_bind_refusals_are_422_with_key_args_and_field() {
    let cases: [(&'static str, Vec<String>); 4] = [
        ("bind-invalid", vec![]),
        ("bind-loopback-interface", vec![]),
        ("bind-interface-unknown", vec!["wlan9".into()]),
        ("bind-no-address", vec![]),
    ];
    for (key, values) in cases {
        let app = app();
        app.refuse_with(ClientError::Invalid(Refusal {
            key,
            values: values.clone(),
        }));
        let cookie = app.sign_in().await;
        let body = r#"{"value":{"bind":"wlan9","port":23611},"expected":"127.0.0.1:23601"}"#;
        let r = app
            .put("/api/settings/web.listen", &cookie, None, body)
            .await;
        assert_eq!(
            r.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{key}: {}",
            r.body
        );
        assert_eq!(
            r.json(),
            json!({"key": key, "args": values, "field": "web.listen"}),
            "{key}"
        );
    }
}

/// A `bind-*` refusal of the instance's address write is 422 `{key, args,
/// field}`, the field `bind` for each of the four keys of the grammar, as the
/// contract names it (`crates/bff/README.md`, `PUT /api/instances/{id}/address`).
#[tokio::test]
async fn bl5_4_instance_bind_refusal_is_422_with_key_args_and_field() {
    let cases: [(&'static str, Vec<String>); 4] = [
        ("bind-invalid", vec![]),
        ("bind-loopback-interface", vec![]),
        ("bind-interface-unknown", vec!["wlan9".into()]),
        ("bind-no-address", vec![]),
    ];
    for (key, values) in cases {
        let app = app();
        app.refuse_with(ClientError::Invalid(Refusal {
            key,
            values: values.clone(),
        }));
        let cookie = app.sign_in().await;
        let body = r#"{"bind":"wlan9","port":8601,"dynamicPort":false}"#;
        let r = app
            .put("/api/instances/default/address", &cookie, None, body)
            .await;
        assert_eq!(
            r.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{key}: {}",
            r.body
        );
        assert_eq!(
            r.json(),
            json!({"key": key, "args": values, "field": "bind"}),
            "{key}"
        );
    }
}

// ── moved_url on a web.listen move ────────────────────────────────────────

/// A `Host` literal that is one of the new addresses is kept: the url gives
/// that address with the new port (IPv4, and an IPv6 one in brackets).
#[tokio::test]
async fn bl5_3_moved_url_keeps_a_host_literal_among_the_new_addresses() {
    for (host, want) in [
        ("192.168.50.210:23601", "http://192.168.50.210:23611/"),
        ("[2001:db8::7]:23601", "http://[2001:db8::7]:23611/"),
    ] {
        let app = app();
        let cookie = app.sign_in().await;
        let body = r#"{"value":{"bind":"eno1","port":23611},"expected":"127.0.0.1:23601"}"#;
        let r = app
            .put("/api/settings/web.listen", &cookie, Some(host), body)
            .await;
        assert_eq!(r.status, StatusCode::OK, "{host}: {}", r.body);
        assert_eq!(r.json(), json!({"url": want}), "Host {host}");
    }
}

/// A `Host` that is not one of the new addresses (a name, or a literal the
/// choice does not hold) gives the first url: the IPv4 of the first interface,
/// the new port.
#[tokio::test]
async fn bl5_3_moved_url_otherwise_gives_the_first_url() {
    for host in ["localhost:23601", "127.0.0.1:23601"] {
        let app = app();
        let cookie = app.sign_in().await;
        let body = r#"{"value":{"bind":"eno1","port":23611},"expected":"127.0.0.1:23601"}"#;
        let r = app
            .put("/api/settings/web.listen", &cookie, Some(host), body)
            .await;
        assert_eq!(r.status, StatusCode::OK, "{host}: {}", r.body);
        assert_eq!(
            r.json(),
            json!({"url": "http://192.168.50.210:23611/"}),
            "Host {host}"
        );
    }
}

/// `localhost` keeps today's loopback rule: the loopback literal with the new
/// port, whatever the `Host` names.
#[tokio::test]
async fn bl5_3_moved_url_localhost_gives_the_loopback_literal() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":{"bind":"localhost","port":23611},"expected":"127.0.0.1:23601"}"#;
    let r = app
        .put(
            "/api/settings/web.listen",
            &cookie,
            Some("localhost:23601"),
            body,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.json(), json!({"url": "http://127.0.0.1:23611/"}));
}

// ── the instance rows ─────────────────────────────────────────────────────

/// `GET /api/instances` rows carry `bind` (the canonical choice) and
/// `dynamicPort` (the section's flag), beside the fields they already carry.
#[tokio::test]
async fn bl5_5_instance_rows_carry_bind_and_dynamic_port() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app
        .send(Method::GET, "/api/instances", Some(&cookie), None, None)
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let rows = r.json();
    let first = &rows[0];
    assert_eq!(first["id"], json!("default"), "{first}");
    assert_eq!(first["bind"], json!("localhost"), "{first}");
    assert_eq!(first["dynamicPort"], json!(true), "{first}");
}
