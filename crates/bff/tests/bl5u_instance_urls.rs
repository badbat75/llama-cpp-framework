//! BL5u of "Bind addresses as a choice, and a dynamic port" (ARCHITECTURE.md,
//! step 13f; brief `fe/briefs/66-bind-choice.md` section 0, P2): `GET
//! /api/instances` carries each row's `urls`, the list the manager's row gives
//! (the bff passes it through, it computes none of its own).
//!
//! Through `pai_bff::router_with_session` with a fake manager client and a
//! fake authenticator, never the real bus, pipe or PAM. The one request is
//! handed to the router under a deadline. The fake is this file's own.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::{ClientError, InstanceInfo, InstanceState, ManagerClient, ManagerFile};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(500);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:51107";
const REVISION_KEY: [u8; 16] = [0; 16];

struct FakeManager;

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec!["default".into(), "lan".into()])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Inactive)
    }
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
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
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        Ok(vec![
            row(
                "default",
                vec!["http://127.0.0.1:8600/", "http://192.168.50.210:8600/"],
            ),
            row("lan", vec![]),
        ])
    }
}

fn row(id: &str, urls: Vec<&str>) -> InstanceInfo {
    InstanceInfo {
        id: id.into(),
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
        urls: urls.into_iter().map(str::to_string).collect(),
        ..Default::default()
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

fn router() -> Router {
    let connect: Connect =
        Arc::new(move |_principal: Option<&str>| Ok(Box::new(FakeManager) as Client));
    let start = Instant::now();
    let clock: pai_bff::session::Clock = Arc::new(move || start);
    pai_bff::router_with_session(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock,
        REVISION_KEY,
    )
}

/// Signs in as the administrator and returns the session cookie.
async fn sign_in(router: &Router) -> String {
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
    let response = tokio::time::timeout(DEADLINE, router.clone().oneshot(request))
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

/// `GET /api/instances` for a signed-in reader, as its status and JSON body.
async fn list(router: &Router) -> (StatusCode, Value) {
    let cookie = sign_in(router).await;
    let request = Request::builder()
        .method(Method::GET)
        .uri("/api/instances")
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .expect("request");
    let response = tokio::time::timeout(DEADLINE, router.clone().oneshot(request))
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
    let body =
        serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("not JSON ({e}): {:?}", bytes));
    (status, body)
}

fn row_of<'a>(rows: &'a Value, id: &str) -> &'a Value {
    rows.as_array()
        .and_then(|list| list.iter().find(|row| row["id"] == id))
        .unwrap_or_else(|| panic!("no row {id} in {rows}"))
}

/// bl5u 2a: each row's `urls` reach the page unchanged and in order.
#[tokio::test]
async fn bl5u_2a_the_instance_row_carries_its_urls() {
    let (status, rows) = list(&router()).await;
    assert_eq!(status, StatusCode::OK, "bl5u 2a: status, got {rows}");
    assert_eq!(
        row_of(&rows, "default")["urls"],
        json!(["http://127.0.0.1:8600/", "http://192.168.50.210:8600/"]),
        "bl5u 2a: urls of the row, got {rows}"
    );
}

/// bl5u 2b: a row whose address gives no url answers an empty `urls` list,
/// not a missing key.
#[tokio::test]
async fn bl5u_2b_a_row_with_no_address_answers_an_empty_urls_list() {
    let (_, rows) = list(&router()).await;
    assert_eq!(
        row_of(&rows, "lan")["urls"],
        json!([]),
        "bl5u 2b: empty urls, got {rows}"
    );
}
