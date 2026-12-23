//! BLs4 of "BLs: a start that fails at once is reported as failed" (ARCHITECTURE.md,
//! the BLs4 entry; brief 67's `failure`): `GET /api/instances` answers each row's
//! `failure`, the reason of its failed run, `null` for an instance that is not
//! failed. The manager is asked for a reason only for the rows whose state is
//! `failed`, and a reason that cannot be read is `null` on that row without
//! failing the list.
//!
//! The row's shape is the design's (ARCHITECTURE.md, step 5): `{key, args}` or
//! `null`; these tests pin only that the reason's text reaches the row, so the
//! key's spelling is the coder's. Through `pai_bff::router_with_session` with a
//! fake manager client and a fake authenticator, never the real bus, pipe or PAM.
//! The fake is this file's own.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::{ClientError, InstanceInfo, InstanceState, ManagerClient, ManagerFile};
use pai_core::unit_failure::FailureReason;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(500);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:51211";
const REVISION_KEY: [u8; 16] = [0; 16];
const BIND_LINE: &str = "bind: address already in use";

/// The ids `failure` was asked for, in order: the fake's record.
type Asks = Arc<Mutex<Vec<String>>>;

/// `default` runs, `lan` failed with the journal's line, `exit` failed with a keyed
/// reason, `broken` failed with a journal that cannot be read.
struct FakeManager {
    asks: Asks,
    /// Acting for the signed-in user (`alice`): the `As` form. The bff's own account
    /// is refused the reason, as polkit refuses it on a node.
    acting: bool,
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec![
            "default".into(),
            "lan".into(),
            "exit".into(),
            "broken".into(),
        ])
    }
    fn status(&self, id: &str) -> Result<InstanceState, ClientError> {
        Ok(match id {
            "default" => InstanceState::Active,
            _ => InstanceState::Failed,
        })
    }
    fn instance_failure(&self, id: &str) -> Result<Option<FailureReason>, ClientError> {
        self.asks.lock().unwrap().push(id.to_string());
        if !self.acting {
            return Err(ClientError::NotAuthorized);
        }
        match id {
            "lan" => Ok(Some(FailureReason::Line(BIND_LINE.into()))),
            "exit" => Ok(Some(FailureReason::Keyed {
                key: "instance-failed-exit-code",
                args: vec!["1".into()],
            })),
            _ => Err(ClientError::Other("the journal cannot be read".into())),
        }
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
        Ok(["default", "lan", "exit", "broken"]
            .iter()
            .map(|id| InstanceInfo {
                id: (*id).into(),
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
                urls: vec![],
                ..Default::default()
            })
            .collect())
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

/// The router, and the record of the reasons the manager was asked for.
fn router() -> (Router, Asks) {
    let asks: Asks = Arc::default();
    let shared = asks.clone();
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        Ok(Box::new(FakeManager {
            asks: shared.clone(),
            acting: principal == Some("alice"),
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
    (router, asks)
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

/// BLs4 1a: a failed row carries its reason in the flat shape `{key, args}`: a
/// journal line is `instance-failed-line` with the line as its one argument. A
/// running row carries `null`.
#[tokio::test]
async fn bls4_1a_a_line_reason_is_the_flat_line_key_and_a_running_row_null() {
    let (router, _) = router();
    let (status, rows) = list(&router).await;
    assert_eq!(status, StatusCode::OK, "bls4 1a: status, got {rows}");
    assert_eq!(
        row_of(&rows, "lan")["failure"],
        json!({"key": "instance-failed-line", "args": [BIND_LINE]}),
        "bls4 1a: the line's key and argument, got {rows}"
    );
    assert_eq!(
        row_of(&rows, "default")["failure"],
        Value::Null,
        "bls4 1a: a running row has no reason, got {rows}"
    );
}

/// BLs4 1b: the manager is asked for a reason only for the failed rows, not for a
/// running one.
#[tokio::test]
async fn bls4_1b_only_a_failed_row_is_asked_for_its_reason() {
    let (router, asks) = router();
    let _ = list(&router).await;
    // The reasons are read concurrently, so the order of the asks is not pinned: the set is.
    let mut asked = asks.lock().unwrap().clone();
    asked.sort();
    assert_eq!(
        asked,
        vec!["broken".to_string(), "exit".to_string(), "lan".to_string()],
        "bls4 1b: the failed rows are asked, the running one is not"
    );
}

/// BLs4 1c: a reason that cannot be read is `null` on its row, and the list is still
/// answered.
#[tokio::test]
async fn bls4_1c_an_unreadable_reason_is_null_and_the_list_is_answered() {
    let (router, _) = router();
    let (status, rows) = list(&router).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "bls4 1c: the list is answered, got {rows}"
    );
    let broken = row_of(&rows, "broken");
    assert_eq!(
        broken.get("failure"),
        Some(&Value::Null),
        "bls4 1c: the key is there and null for an unreadable journal, got {rows}"
    );
}

/// BLs4 1d: a keyed reason goes to the row as the manager gave it: its key and its
/// arguments, unchanged.
#[tokio::test]
async fn bls4_1d_a_keyed_reason_reaches_the_row_as_it_is() {
    let (router, _) = router();
    let (status, rows) = list(&router).await;
    assert_eq!(status, StatusCode::OK, "bls4 1d: status, got {rows}");
    assert_eq!(
        row_of(&rows, "exit")["failure"],
        json!({"key": "instance-failed-exit-code", "args": ["1"]}),
        "bls4 1d: the keyed reason as it is, got {rows}"
    );
}

/// BLs4 2: a failed row's reason is read as the signed-in user, not as the bff's own
/// account: the bff's account is refused the reason, so a row shows `null` unless
/// the read goes through the session's principal.
#[tokio::test]
async fn bls4_2_the_reason_is_read_as_the_signed_in_user_not_the_bff_account() {
    let (router, _) = router();
    let (status, rows) = list(&router).await;
    assert_eq!(status, StatusCode::OK, "bls4 2: status, got {rows}");
    assert_eq!(
        row_of(&rows, "lan")["failure"],
        json!({"key": "instance-failed-line", "args": [BIND_LINE]}),
        "bls4 2: the failed row shows the reason read as the signed-in user, got {rows}"
    );
}
