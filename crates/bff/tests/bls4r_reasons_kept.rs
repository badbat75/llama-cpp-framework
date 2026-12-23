//! BLs4r (a leftover of the BLs4 review): the failed rows' reasons are read in
//! parallel under the list's one bound. A read that is still out at the bound
//! must cost only its own row: the reasons already back stay on theirs.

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
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(300);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:51211";
const REVISION_KEY: [u8; 16] = [0; 16];

/// Held by the slow read until the test lets it go (or the safety bound).
type Gate = Arc<Mutex<Receiver<()>>>;

/// `fast` and `slow` both failed. `fast` answers its reason at once; `slow`
/// blocks on the gate, past the list's bound.
struct FakeManager {
    gate: Gate,
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec!["fast".into(), "slow".into()])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Failed)
    }
    fn instance_failure(&self, id: &str) -> Result<Option<FailureReason>, ClientError> {
        if id == "slow" {
            // Bounded, so a broken test cannot hang the runtime's shutdown.
            let _ = self.gate.lock().unwrap().recv_timeout(DEADLINE);
            return Ok(Some(FailureReason::Line("too late".into())));
        }
        Ok(Some(FailureReason::Keyed {
            key: "instance-failed-exit-code",
            args: vec!["1".into()],
        }))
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
        Ok(["fast", "slow"]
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

fn router() -> (Router, Sender<()>) {
    let (release, gate) = channel();
    let gate: Gate = Arc::new(Mutex::new(gate));
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager { gate: gate.clone() }) as Client)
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
    (router, release)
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

/// BLs4r: one reason read still out at the bound drops only its own row's
/// reason; the reason that came back at once stays on its row, and the list is
/// answered 200 within the bound (plus slack), not held for the slow read.
#[tokio::test]
async fn bls4r_a_reason_back_before_the_bound_stays_when_another_read_is_still_out() {
    let (router, release) = router();
    let began = Instant::now();
    let (status, rows) = list(&router).await;
    let took = began.elapsed();
    // Let the blocked read go before any assert, so a red does not hang the runtime.
    let _ = release.send(());
    assert_eq!(
        status,
        StatusCode::OK,
        "bls4r: the list is answered, got {rows}"
    );
    assert!(
        took < TIMEOUT + Duration::from_secs(2),
        "bls4r: answered within the bound, took {took:?}"
    );
    assert_eq!(
        row_of(&rows, "fast")["failure"],
        json!({"key": "instance-failed-exit-code", "args": ["1"]}),
        "bls4r: the reason that came back in time stays, got {rows}"
    );
    assert_eq!(
        row_of(&rows, "slow").get("failure"),
        Some(&Value::Null),
        "bls4r: the read still out is null on its row, got {rows}"
    );
}
