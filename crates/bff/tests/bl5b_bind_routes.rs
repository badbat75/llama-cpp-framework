//! BL5b, what BL5's pins left open of the bff's bind routes (ARCHITECTURE.md
//! "Bind addresses as a choice, and a dynamic port", "bff routes" and "(4) What
//! the links and the gateway's backends use"), through
//! `pai_bff::router_with_session` with a fake manager that keeps the instance
//! record it writes, so a read-back is a real read-back, never the fake's
//! constant. Every test name starts with `bl5b_`.
//!
//! Pinned here:
//! - the instance address answer's read-back: 200 `{running, notConverged,
//!   bind, port}`, and a drawn port (dynamic) answered at once (red: the
//!   answer carries only `running` and `notConverged`);
//! - `GET /api/node/interfaces` when the manager does not answer: 503
//!   `client-unavailable`, the key the existing node reads answer (guard);
//! - `moved_url` for the `all` choice (the wildcard rule) and for a mixed
//!   `localhost, eno1` choice (a `Host` literal among the new addresses is kept,
//!   otherwise the first url, which is the loopback one) (guards).
//!
//! Not pinned here: the instance rows' `urls` (their content and their presence
//! belong to slice BL5u: `pai_core::bind::urls`, the manager's rows, then the
//! bff), a settings body that mixes
//! a string `value` with a bind object (the design states no status for it), and
//! the server document's `interfaces` (the design does not give its shape).
//!
//! Assumptions (named in the report): the instance address's answer carries
//! `bind` as the canonical text and `port` as a JSON number, the drawn port is
//! the one the fake's record holds after the write; the fake's record and the
//! rows are built from the same state, as the manager's are.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::bind::{NodeAddress, NodeInterface, Scope};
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
const CLIENT: &str = "127.0.0.1:51106";
const REVISION_KEY: [u8; 16] = [0; 16];
/// The port the fake's manager draws for a dynamic port.
const DRAWN: u64 = 8612;

/// The instance record of `default` as the fake keeps it: the bind text, the
/// port and the dynamic flag. Its `instances.ini` text is built from it.
#[derive(Clone)]
struct Record {
    bind: String,
    port: u64,
    dynamic: bool,
}

impl Record {
    fn text(&self) -> String {
        format!(
            "[default]\nBind = {}\nDynamicPort = {}\nPort = {}\n",
            self.bind, self.dynamic, self.port
        )
    }
}

#[derive(Default)]
struct Shared {
    calls: Mutex<Vec<String>>,
    connects: AtomicUsize,
    record: Mutex<Option<Record>>,
    interfaces_down: Mutex<Option<ClientError>>,
    /// Set by a test: the instance list fails once a bind write has landed.
    read_back_fails: Mutex<bool>,
    /// Set by `set_instance_bind` when it lands.
    bind_landed: Mutex<bool>,
}

struct FakeManager {
    shared: Arc<Shared>,
}

impl FakeManager {
    fn record(&self, call: String) {
        self.shared
            .calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
    }
    fn current(&self) -> Record {
        self.shared
            .record
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or(Record {
                bind: "localhost".into(),
                port: 8600,
                dynamic: true,
            })
    }
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec!["default".into(), "lan".into()])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Inactive)
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        let bind_landed = *self
            .shared
            .bind_landed
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let read_back_fails = *self
            .shared
            .read_back_fails
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if bind_landed && read_back_fails {
            return Err(ClientError::Unavailable);
        }
        let now = self.current();
        Ok(vec![
            row("default", &now.bind, now.port as u16, now.dynamic),
            row("lan", "eno1", 8602, false),
        ])
    }
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Ok((name == "instances.ini").then(|| ManagerFile {
            text: self.current().text(),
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
        if let Some(failure) = self
            .shared
            .interfaces_down
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            return Err(failure);
        }
        Ok(interfaces())
    }
    fn set_node_setting(&self, key: &str, value: &str, expected: &str) -> Result<(), ClientError> {
        self.record(format!("set_node_setting|{key}|{value}|{expected}"));
        Ok(())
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
        // The manager draws the port for a dynamic choice and keeps the typed
        // one otherwise, and the record it writes is the one read back.
        let port = if dynamic {
            DRAWN
        } else {
            port.parse().unwrap_or(0)
        };
        *self.shared.record.lock().unwrap_or_else(|e| e.into_inner()) = Some(Record {
            bind: bind.to_string(),
            port,
            dynamic,
        });
        *self
            .shared
            .bind_landed
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = true;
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

/// `eno1` with a private IPv4, a link-local IPv6 and a global IPv6; `wlan0` down
/// with no address.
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

fn row(id: &str, bind: &str, port: u16, dynamic: bool) -> InstanceInfo {
    InstanceInfo {
        urls: Vec::new(),
        id: id.into(),
        engine: "llama.cpp".into(),
        server_profile: Some("default".into()),
        port,
        profile_tags: vec![],
        instance_tags: vec![],
        label: None,
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: Some("default".into()),
        hostname: None,
        display: format!("llama.cpp :{port}"),
        bind: bind.into(),
        dynamic_port: dynamic,
        ..Default::default()
    }
}

struct App {
    router: Router,
    shared: Arc<Shared>,
}

fn app() -> App {
    let shared = Arc::new(Shared::default());
    let s = shared.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        s.connects.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeManager { shared: s.clone() }) as Client)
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

// ── the instance address's answer ─────────────────────────────────────────

/// A bind write answers 200 with the bind and the port the record holds after
/// the write, read back, beside `running` and `notConverged`.
#[tokio::test]
async fn bl5b_1_instance_address_answer_reads_back_bind_and_port() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app
        .put(
            "/api/instances/default/address",
            &cookie,
            None,
            r#"{"bind":"localhost","port":8601,"dynamicPort":false}"#,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let doc = r.json();
    assert_eq!(doc["bind"], json!("localhost"), "{doc}");
    assert_eq!(doc["port"], json!(8601), "{doc}");
}

/// A dynamic choice answers the port the manager drew, not the absent port the
/// body sent, so the page shows the drawn port at once.
#[tokio::test]
async fn bl5b_2_dynamic_address_answer_reads_back_the_drawn_port() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app
        .put(
            "/api/instances/default/address",
            &cookie,
            None,
            r#"{"bind":"localhost","port":null,"dynamicPort":true}"#,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert!(
        app.calls()
            .iter()
            .any(|c| c.starts_with("set_instance_bind|default|localhost|") && c.contains("|true|")),
        "the dynamic write was asked: {:?}",
        app.calls()
    );
    let doc = r.json();
    assert_eq!(doc["bind"], json!("localhost"), "{doc}");
    assert_eq!(doc["port"], json!(DRAWN), "{doc}");
}

// ── the interface list's failure ──────────────────────────────────────────

/// A manager that does not answer the interface list is 503 `client-unavailable`,
/// the key the node's other reads answer with (not a key of its own).
#[tokio::test]
async fn bl5b_4_interfaces_with_the_manager_down_is_503_client_unavailable() {
    let app = app();
    let cookie = app.sign_in().await;
    *app.shared
        .interfaces_down
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(ClientError::Unavailable);
    let r = app
        .send(
            Method::GET,
            "/api/node/interfaces",
            Some(&cookie),
            None,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "client-unavailable", "args": []}));
}

/// A manager that answers the list with any other failure is 502
/// `client-other`, its detail out of the body.
#[tokio::test]
async fn bl5b_4_interfaces_with_a_failing_manager_is_502_client_other() {
    let app = app();
    let cookie = app.sign_in().await;
    *app.shared
        .interfaces_down
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(ClientError::Other("secret detail".into()));
    let r = app
        .send(
            Method::GET,
            "/api/node/interfaces",
            Some(&cookie),
            None,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_GATEWAY, "{}", r.body);
    assert_eq!(r.json(), json!({"key": "client-other", "args": []}));
}

// ── moved_url for the all and mixed choices ───────────────────────────────

/// `all` moves the link to the page's own host name with the new port: the
/// wildcard rule (`moved_url`), not the loopback one.
#[tokio::test]
async fn bl5b_5_moved_url_all_is_the_page_host_with_the_new_port() {
    let app = app();
    let cookie = app.sign_in().await;
    let body = r#"{"value":{"bind":"all","port":23611},"expected":"127.0.0.1:23601"}"#;
    let r = app
        .put(
            "/api/settings/web.listen",
            &cookie,
            Some("192.168.50.210:23601"),
            body,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.json(), json!({"url": "http://192.168.50.210:23611/"}));
}

/// `localhost, eno1` gives the loopback literal first: a `Host` that is not one
/// of the new addresses gets `http://127.0.0.1:<port>/`; a `Host` that is one of
/// them (the LAN address) keeps it with the new port.
#[tokio::test]
async fn bl5b_6_moved_url_of_localhost_with_an_interface_is_loopback_or_the_host_literal() {
    for (host, want) in [
        ("10.9.9.9:23601", "http://127.0.0.1:23611/"),
        ("192.168.50.210:23601", "http://192.168.50.210:23611/"),
    ] {
        let app = app();
        let cookie = app.sign_in().await;
        let body =
            r#"{"value":{"bind":"localhost, eno1","port":23611},"expected":"127.0.0.1:23601"}"#;
        let r = app
            .put("/api/settings/web.listen", &cookie, Some(host), body)
            .await;
        assert_eq!(r.status, StatusCode::OK, "{host}: {}", r.body);
        assert_eq!(r.json(), json!({"url": want}), "Host {host}");
    }
}

// ── the read-back after a landed write ────────────────────────────────────

/// A bind write that lands is answered 200 even when the read-back of the row
/// fails afterwards: the write is not undone, so the answer is the affected
/// answer without `bind` and `port`, and the session stays valid (a failed read
/// is not a failed write, and it does not end the session).
#[tokio::test]
async fn bl5b_7_a_failed_read_back_still_answers_200() {
    let app = app();
    let cookie = app.sign_in().await;
    *app.shared
        .read_back_fails
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = true;
    let r = app
        .put(
            "/api/instances/default/address",
            &cookie,
            None,
            r#"{"bind":"localhost","port":8601,"dynamicPort":false}"#,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let doc = r.json();
    assert!(doc.get("running").is_some(), "{doc}");
    assert!(doc.get("notConverged").is_some(), "{doc}");
    assert!(doc.get("bind").is_none(), "no read-back, no bind: {doc}");
    assert!(doc.get("port").is_none(), "no read-back, no port: {doc}");
    assert!(
        app.calls()
            .iter()
            .any(|c| c.starts_with("set_instance_bind|default|localhost|")),
        "the write landed: {:?}",
        app.calls()
    );
    let after = app
        .send(Method::GET, "/api/instances", Some(&cookie), None, None)
        .await;
    assert_ne!(after.status, StatusCode::UNAUTHORIZED, "{}", after.body);
}
