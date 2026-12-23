//! BLS5D (brief 67 Part D, BLs5d): the failed row's `failure` carries the run it
//! belongs to. Copied from `bls4_failure_row.rs` (this file's own fake); the BLs4 rules
//! are pinned there.
//! (ARCHITECTURE.md,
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
use pai_core::unit_failure::{FailureRead, FailureReason};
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
    fn instance_failure_read(&self, id: &str) -> Result<Option<FailureRead>, ClientError> {
        if !self.acting {
            return Err(ClientError::NotAuthorized);
        }
        match id {
            "lan" => Ok(Some(FailureRead {
                reason: FailureReason::Line(BIND_LINE.into()),
                run: Some("run-1".into()),
            })),
            "exit" => Ok(Some(FailureRead {
                reason: FailureReason::Keyed {
                    key: "instance-failed-exit-code",
                    args: vec!["1".into()],
                },
                run: None,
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

/// 67 SD.2: a failed row's `failure` carries the run beside the reason: `{key, args, run}`.
#[tokio::test]
async fn sd2_a_failed_row_carries_its_run_beside_the_reason() {
    let (router, _) = router();
    let (status, rows) = list(&router).await;
    assert_eq!(status, StatusCode::OK, "67 SD.2: status, got {rows}");
    assert_eq!(
        row_of(&rows, "lan")["failure"],
        json!({"key": "instance-failed-line", "args": [BIND_LINE], "run": "run-1"}),
        "67 SD.2: the run is the read's run, got {rows}"
    );
}

/// 67 SD.2: a reason with no run is the object without a `run` member: not `null`, not `""`.
#[tokio::test]
async fn sd2_a_reason_with_no_run_has_no_run_member() {
    let (router, _) = router();
    let (status, rows) = list(&router).await;
    assert_eq!(status, StatusCode::OK, "67 SD.2: status, got {rows}");
    assert_eq!(
        row_of(&rows, "exit")["failure"],
        json!({"key": "instance-failed-exit-code", "args": ["1"]}),
        "67 SD.2: no run member when the read names none, got {rows}"
    );
}

/// 67 SD.2: a reason that cannot be read stays `null` on its row, run or no run.
#[tokio::test]
async fn sd2_an_unreadable_reason_stays_null() {
    let (router, _) = router();
    let (status, rows) = list(&router).await;
    assert_eq!(status, StatusCode::OK, "67 SD.2: status, got {rows}");
    assert_eq!(
        row_of(&rows, "broken")["failure"],
        Value::Null,
        "67 SD.2: an unreadable reason is null, got {rows}"
    );
}

/// How the fallback fake answers the run read: the trait default's `Other` (a
/// transport that cannot make the call) or `NotAuthorized` (the signed-in user is
/// refused it).
#[derive(Clone, Copy)]
enum ReadAnswer {
    Unsupported,
    NotAuthorized,
}

/// One failed instance, `lan`. The reason is answered by `instance_failure` only; the
/// run read is answered as `read` says. Records every reason it is asked for.
struct FallbackManager {
    asks: Asks,
    read: ReadAnswer,
}

impl ManagerClient for FallbackManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec!["lan".into()])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Failed)
    }
    fn instance_failure(&self, id: &str) -> Result<Option<FailureReason>, ClientError> {
        self.asks.lock().unwrap().push(id.to_string());
        Ok(Some(FailureReason::Line(BIND_LINE.into())))
    }
    fn instance_failure_read(&self, _id: &str) -> Result<Option<FailureRead>, ClientError> {
        Err(match self.read {
            ReadAnswer::Unsupported => {
                ClientError::Other("an older manager has no InstanceFailureRead".into())
            }
            ReadAnswer::NotAuthorized => ClientError::NotAuthorized,
        })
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
        Ok(vec![InstanceInfo {
            id: "lan".into(),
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
        }])
    }
}

/// The router over a [`FallbackManager`] that answers the run read as `read` says.
fn fallback_router(read: ReadAnswer) -> (Router, Asks) {
    let asks: Asks = Arc::default();
    let shared = asks.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FallbackManager {
            asks: shared.clone(),
            read,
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

/// 67 SD.2: a manager that cannot make the run read (the trait default) still gives the
/// reason, with no `run` member: the bff falls back to `instance_failure`.
#[tokio::test]
async fn sd2_a_transport_without_the_run_read_falls_back_to_the_reason() {
    let (router, asks) = fallback_router(ReadAnswer::Unsupported);
    let (status, rows) = list(&router).await;
    assert_eq!(status, StatusCode::OK, "67 SD.2: status, got {rows}");
    assert_eq!(
        row_of(&rows, "lan")["failure"],
        json!({"key": "instance-failed-line", "args": [BIND_LINE]}),
        "67 SD.2: the fallback reason, with no run member, got {rows}"
    );
    assert_eq!(
        asks.lock().unwrap().as_slice(),
        ["lan".to_string()],
        "67 SD.2: the reason is asked once, for the failed row"
    );
}

/// 67 SD.2: a run read the signed-in user is refused gives `null`, and the reason is
/// never asked for: the refusal is not a reason to fall back.
#[tokio::test]
async fn sd2_a_refused_run_read_is_null_and_asks_no_reason() {
    let (router, asks) = fallback_router(ReadAnswer::NotAuthorized);
    let (status, rows) = list(&router).await;
    assert_eq!(status, StatusCode::OK, "67 SD.2: status, got {rows}");
    assert_eq!(
        row_of(&rows, "lan")["failure"],
        Value::Null,
        "67 SD.2: a refused read leaves the reason null, got {rows}"
    );
    assert!(
        asks.lock().unwrap().is_empty(),
        "67 SD.2: instance_failure is not asked after a refused read"
    );
}
