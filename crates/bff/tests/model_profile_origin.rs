//! `GET /api/profiles/model/{id}`: the `origin` of the profile's model file
//! (brief 48 section 4, CM6; `fe/briefs/api-contract.md`), through
//! `pai_bff::router_with_session_and_write_timeout` with a fake manager client
//! and a fake authenticator, never the real bus, pipe, PAM or LogonUser.
//!
//! The contract, as the brief writes it: `"origin": {"repo", "tag", "commit"}`
//! on the profile read when the model file has a row in `model-origins.ini`,
//! `null` when it has none; `tag` may be `""`. The origin is not part of
//! `values`, and it is read through the manager as the signed-in user.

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
    Affected, ClientError, InstanceInfo, InstanceState, ManagerClient, ManagerFile, ModelOrigin,
};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

/// How long the bff waits for a read of the manager in these tests.
const TIMEOUT: Duration = Duration::from_millis(200);

/// How long the bff waits for a write of the manager in these tests.
const WRITE_TIMEOUT: Duration = Duration::from_millis(900);

/// How long a test waits for the bff's answer before failing.
const DEADLINE: Duration = Duration::from_secs(5);

/// The client address a sign-in is sent from (the lockout counters key on it).
const CLIENT: &str = "127.0.0.1:51008";

/// The revision secret these routers are built with.
const REVISION_KEY: [u8; 16] = [0; 16];

/// A model profile id: 8 lowercase hex digits, as the manager draws them.
const ID: &str = "1ffa699d";

/// The engine's `models.ini`: one section, named by the profile id.
const MODELS: &str = "[1ffa699d]\nmodel = /models/qwen4/q8.gguf\nn-gpu-layers = 99\n";

type Log = Arc<Mutex<Vec<String>>>;

/// What the fake manager answers for the origin row.
#[derive(Clone)]
struct Fixture {
    origin: Result<Option<ModelOrigin>, ClientError>,
    /// The profile is only in `models.ini.disabled`, not in `models.ini`.
    disabled_only: bool,
}

/// A manager that holds one model profile and logs every call.
struct FakeManager {
    fixture: Fixture,
    log: Log,
}

impl ManagerClient for FakeManager {
    fn model_origin(&self, profile: &str) -> Result<Option<ModelOrigin>, ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("origin {profile}"));
        self.fixture.origin.clone()
    }
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("read {name}"));
        let here = if self.fixture.disabled_only {
            "models.ini.disabled"
        } else {
            "models.ini"
        };
        Ok((name == here).then(|| ManagerFile {
            text: MODELS.to_string(),
            withheld: false,
        }))
    }
    /// The instance profiles that list the model: none, the read's `usedBy`.
    fn used_by(&self, _model: &str) -> Result<Vec<String>, ClientError> {
        Ok(Vec::new())
    }
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec!["default".to_string()])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Inactive)
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn write_file(
        &self,
        _name: &str,
        _contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), ClientError> {
        Ok(())
    }
    fn write_file_if(
        &self,
        _name: &str,
        _contents: &str,
        _expected: &str,
    ) -> Result<Affected, ClientError> {
        Ok(Affected::default())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        Ok(Vec::new())
    }
}

/// The authenticator these routers sign in through.
struct FakeAuth;

impl Authenticator for FakeAuth {
    fn authenticate(&self, user: &str, password: &str) -> Result<Identity, AuthError> {
        if password == "correct horse" {
            Ok(Identity {
                user: user.to_string(),
            })
        } else {
            Err(AuthError::BadCredentials)
        }
    }
}

/// A router over a fake manager, with the log of its calls and the count of
/// connects.
struct App {
    router: Router,
    log: Log,
}

fn app_for(fixture: Fixture) -> App {
    let log = Log::default();
    let l = log.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager {
            fixture: fixture.clone(),
            log: l.clone(),
        }) as Client)
    });
    let now = Arc::new(Mutex::new(Instant::now()));
    let router = pai_bff::router_with_session_and_write_timeout(
        hermetic::wrap(connect),
        TIMEOUT,
        WRITE_TIMEOUT,
        Arc::new(FakeAuth),
        Arc::new(move || *now.lock().unwrap_or_else(|e| e.into_inner())),
        REVISION_KEY,
    );
    App { router, log }
}

impl App {
    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Sign `alice` in and return the cookie the browser sends back.
    async fn sign_in(&self) -> String {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/api/session")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "username": "alice", "password": "correct horse" }).to_string(),
            ))
            .expect("request");
        request
            .extensions_mut()
            .insert(ConnectInfo(CLIENT.parse::<SocketAddr>().expect("address")));
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("sign-in answered in time")
            .expect("infallible");
        assert_eq!(response.status(), StatusCode::OK, "signed in");
        response
            .headers()
            .get(header::SET_COOKIE)
            .expect("a session cookie")
            .to_str()
            .expect("ascii cookie")
            .split(';')
            .next()
            .expect("name=value")
            .trim()
            .to_string()
    }

    /// `GET` of the profile's read, with the cookie, as the JSON answer.
    async fn read(&self, cookie: &str) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(Method::GET)
            .uri(format!("/api/profiles/model/{ID}"))
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .expect("request");
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("the read answered in time")
            .expect("infallible");
        let status = response.status();
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        let json =
            serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("not JSON ({e}): {bytes:?}"));
        (status, json)
    }
}

/// A profile whose model file has a row: the read carries the origin as
/// `{repo, tag, commit}`, and `origin` is not one of the section's `values`.
#[tokio::test]
async fn the_profile_read_carries_the_origin_of_its_model_file() {
    let fixture = Fixture {
        disabled_only: false,
        origin: Ok(Some(ModelOrigin {
            repo: "ggml-org/Qwen4-35B-A3B-GGUF".to_string(),
            tag: "".to_string(),
            commit: "7f2c9d1e".to_string(),
            sidecars: vec!["mmproj".to_string()],
        })),
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    let (status, body) = app.read(&cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["origin"],
        json!({ "repo": "ggml-org/Qwen4-35B-A3B-GGUF", "tag": "", "commit": "7f2c9d1e" }),
        "{body}"
    );
    assert!(
        body["values"].get("origin").is_none(),
        "the origin is in values: {body}"
    );
    assert!(
        app.calls().contains(&format!("origin {ID}")),
        "{:?}",
        app.calls()
    );
}

/// A model file with no row in `model-origins.ini` answers `origin: null`.
#[tokio::test]
async fn a_model_file_with_no_origin_row_answers_null() {
    let app = app_for(Fixture {
        origin: Ok(None),
        disabled_only: false,
    });
    let cookie = app.sign_in().await;
    let (status, body) = app.read(&cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body.get("origin"), Some(&Value::Null), "{body}");
}

/// A manager refusal of the checks, as every transport carries it.
fn refusal(key: &'static str, values: &[&str]) -> ClientError {
    ClientError::Invalid(Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    })
}

/// On Windows the origin read is refused `not-on-this-os`: the profile read
/// still answers 200, with `origin: null`.
#[tokio::test]
async fn the_read_answers_200_when_the_origin_is_not_on_this_os() {
    let app = app_for(Fixture {
        origin: Err(refusal("not-on-this-os", &[])),
        disabled_only: false,
    });
    let cookie = app.sign_in().await;
    let (status, body) = app.read(&cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body.get("origin"), Some(&Value::Null), "{body}");
}

/// A profile only in `models.ini.disabled`: the manager answers no origin
/// for it, `no-model-profile-named`, and the read still answers 200 with
/// `origin: null`.
#[tokio::test]
async fn the_read_answers_200_for_a_disabled_only_profile_with_no_origin() {
    let app = app_for(Fixture {
        origin: Err(refusal("no-model-profile-named", &[ID])),
        disabled_only: true,
    });
    let cookie = app.sign_in().await;
    let (status, body) = app.read(&cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["enabled"], json!(false), "{body}");
    assert_eq!(body.get("origin"), Some(&Value::Null), "{body}");
}

/// An older manager that does not know the origin verb: the read still
/// answers 200 with `origin: null`.
#[tokio::test]
async fn the_read_answers_200_when_the_manager_has_no_origin_verb() {
    let app = app_for(Fixture {
        origin: Err(ClientError::Other("no ModelOrigin".to_string())),
        disabled_only: false,
    });
    let cookie = app.sign_in().await;
    let (status, body) = app.read(&cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body.get("origin"), Some(&Value::Null), "{body}");
}

/// A refusal of the signed-in user on the origin read still propagates: 403
/// `session-not-administrator`, and the session ends.
#[tokio::test]
async fn a_refusal_of_the_user_on_the_origin_still_ends_the_session() {
    let app = app_for(Fixture {
        origin: Err(ClientError::NotAuthorized),
        disabled_only: false,
    });
    let cookie = app.sign_in().await;
    let (status, body) = app.read(&cookie).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(
        body,
        json!({ "key": "session-not-administrator", "args": [] }),
        "{body}"
    );
    let (status, body) = app.read(&cookie).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(
        body,
        json!({ "key": "session-required", "args": [] }),
        "{body}"
    );
}
