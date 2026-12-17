//! `POST /api/downloads`, `GET /api/downloads` and `DELETE /api/downloads/{job}`
//! (brief 48 section 4, CM6; `fe/briefs/api-contract.md`): the node's Hugging
//! Face download jobs, through `pai_bff::router_with_session_and_write_timeout`
//! with a fake manager client and a fake authenticator, never the real bus,
//! pipe, PAM or LogonUser.
//!
//! The contract, as the brief writes it:
//! - Every route sits behind a session: with none the answer is 401
//!   `session-required` and the manager is never connected to.
//! - `POST` `{"repo", "file", "sidecars", "name"}` is 202 `{"job"}`, the manager
//!   asked `start_download` as the signed-in user. A body the bff cannot read
//!   is 400 `downloads-malformed` with no manager asked.
//! - A manager refusal maps to its status and field: `model-profile-name-taken`
//!   409 on `name`, `invalid-model-profile-id` 422 on `name`, `download-busy`
//!   409, `download-placed-path-refused` 422 `[text]`, `not-on-this-os` 422.
//! - `GET` is 200 `{"jobs": [...]}` in start order; a job's `error` decodes an
//!   encoded refusal, and any other text is `download-failed`. On Windows (the
//!   manager's `not-on-this-os`) it is 200 `{"jobs": []}`.
//! - `DELETE` without a query cancels (204, a stopped job too); `?discard=1`
//!   drops the stopped jobs' partials (204). An unknown job is 404
//!   `download-unknown`, a discard of a running one 409 `download-running`, any
//!   other query value 400 `downloads-malformed`.
//! - A refusal of the signed-in user is 403 `session-not-administrator` and ends
//!   that session; no manager is 503 `client-unavailable`; a manager that took
//!   the write and answers past its limit is 504 `client-timeout`; anything
//!   else 502 `client-other` with no detail of the manager.
//! - The writes run under the write's own limit, the read under the shorter one.
//!
//! Every request runs under a deadline, so a bff that waits on the manager
//! fails instead of hanging.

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
    Affected, ClientError, DownloadJob, DownloadState, InstanceInfo, InstanceState, ManagerClient,
    ManagerFile,
};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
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
const CLIENT: &str = "127.0.0.1:51006";

/// The revision secret these routers are built with; the download routes hand
/// out no revision, the secret only keeps the builder whole.
const REVISION_KEY: [u8; 16] = [0; 16];

const START: &str = "/api/downloads";
const JOB: &str = "/api/downloads/dl00000001";

type Log = Arc<Mutex<Vec<String>>>;

/// What the fake manager answers for the four verbs of the family.
#[derive(Clone)]
struct Fixture {
    /// What `start_download` answers.
    start: Result<String, ClientError>,
    /// What `downloads` answers.
    downloads: Result<Vec<DownloadJob>, ClientError>,
    /// What `cancel_download` answers.
    cancel: Result<(), ClientError>,
    /// What `discard_download` answers.
    discard: Result<(), ClientError>,
    /// How long `start_download` takes before it answers.
    delay: Duration,
}

impl Default for Fixture {
    fn default() -> Fixture {
        Fixture {
            start: Ok("dl00000001".to_string()),
            downloads: Ok(Vec::new()),
            cancel: Ok(()),
            discard: Ok(()),
            delay: Duration::ZERO,
        }
    }
}

/// A refusal of the manager's checks, as every transport carries it.
fn refusal(key: &'static str, values: &[&str]) -> ClientError {
    ClientError::Invalid(Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    })
}

/// A manager that knows the download verbs and logs every call: `start repo=..
/// file=.. sidecars=.. name=..`, `downloads`, `cancel <job>`, `discard <job>`.
struct FakeManager {
    fixture: Fixture,
    log: Log,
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
    fn start_download(
        &self,
        repo: &str,
        file: &str,
        sidecars: &[String],
        name: &str,
    ) -> Result<String, ClientError> {
        std::thread::sleep(self.fixture.delay);
        self.record(format!(
            "start repo={repo} file={file} sidecars={} name={name}",
            sidecars.join(",")
        ));
        self.fixture.start.clone()
    }
    fn downloads(&self) -> Result<Vec<DownloadJob>, ClientError> {
        self.record("downloads".to_string());
        self.fixture.downloads.clone()
    }
    fn cancel_download(&self, job: &str) -> Result<(), ClientError> {
        self.record(format!("cancel {job}"));
        self.fixture.cancel.clone()
    }
    fn discard_download(&self, job: &str) -> Result<(), ClientError> {
        self.record(format!("discard {job}"));
        self.fixture.discard.clone()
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
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Ok(None)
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

/// The authenticator these routers sign in through: any name with the one
/// password, never PAM, LogonUser or the manager.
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

/// A router over a connect of the test's making, with the log of the
/// manager's calls and the count of connects.
struct App {
    router: Router,
    log: Log,
    connects: Arc<AtomicUsize>,
}

/// A router whose connect hands out a fake manager with `fixture`.
fn app_for(fixture: Fixture, write_timeout: Duration) -> App {
    let log = Log::default();
    let l = log.clone();
    app_by(write_timeout, log, move || {
        Ok(Box::new(FakeManager {
            fixture: fixture.clone(),
            log: l.clone(),
        }) as Client)
    })
}

/// A router whose connect is `make`, called once per request that asks the
/// manager.
fn app_by(
    write_timeout: Duration,
    log: Log,
    make: impl Fn() -> Result<Client, ClientError> + Send + Sync + 'static,
) -> App {
    let connects = Arc::new(AtomicUsize::new(0));
    let count = connects.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        count.fetch_add(1, Ordering::SeqCst);
        make()
    });
    let now = Arc::new(Mutex::new(Instant::now()));
    let router = pai_bff::router_with_session_and_write_timeout(
        hermetic::wrap(connect),
        TIMEOUT,
        write_timeout,
        Arc::new(FakeAuth),
        Arc::new(move || *now.lock().unwrap_or_else(|e| e.into_inner())),
        REVISION_KEY,
    );
    App {
        router,
        log,
        connects,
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

    /// The status, then the body as `{"key", "args"}`.
    fn assert_error(&self, status: StatusCode, key: &str, args: &[&str]) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(
            self.json(),
            json!({ "key": key, "args": args }),
            "{}",
            self.body
        );
    }

    /// As [`Reply::assert_error`], and the form field the bff names.
    fn assert_error_field(&self, status: StatusCode, key: &str, args: &[&str], field: &str) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(
            self.json(),
            json!({ "key": key, "args": args, "field": field }),
            "{}",
            self.body
        );
    }

    /// 401 `session-required`: the gate's answer.
    fn assert_session_required(&self) {
        self.assert_error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    }
}

impl App {
    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Nothing was asked of the manager: no connect, no call.
    fn assert_asked_nothing(&self, what: &str) {
        assert_eq!(self.connects.load(Ordering::SeqCst), 0, "{what}: connected");
        assert!(self.calls().is_empty(), "{what}: {:?}", self.calls());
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

    /// One request, with an optional cookie and an optional body with its
    /// content type (`None` for no `Content-Type` header at all).
    async fn send(
        &self,
        method: Method,
        uri: &str,
        cookie: Option<&str>,
        body: Option<(&str, Option<&str>)>,
    ) -> Reply {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let body = match body {
            Some((text, content_type)) => {
                if let Some(t) = content_type {
                    builder = builder.header(header::CONTENT_TYPE, t);
                }
                Body::from(text.to_string())
            }
            None => Body::empty(),
        };
        let request = builder.body(body).expect("request");
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .unwrap_or_else(|_| panic!("no answer to {uri} within {DEADLINE:?}"))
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
            body: String::from_utf8(bytes.to_vec()).expect("utf-8 body"),
        }
    }

    /// The body of a valid start, with `sidecars` and `name` as given.
    async fn start(&self, cookie: &str, sidecars: &str, name: &str) -> Reply {
        let body = format!(
            r#"{{"repo":"ggml-org/Qwen4-35B-A3B-GGUF","file":"Qwen4-35B-A3B-Q8_0.gguf","sidecars":{sidecars},"name":"{name}"}}"#
        );
        self.send(
            Method::POST,
            START,
            Some(cookie),
            Some((&body, Some("application/json"))),
        )
        .await
    }
}

/// The start of a valid body, the one the other tests change.
const VALID_START: &str = r#"{"repo":"ggml-org/Qwen4-35B-A3B-GGUF","file":"Qwen4-35B-A3B-Q8_0.gguf","sidecars":["mmproj"],"name":"qwen4-35b"}"#;

// ── The session gate ──────────────────────────────────────────────────────

/// With no session, the three routes answer 401 and the manager is never asked.
#[tokio::test]
async fn no_session_is_refused_before_the_manager_is_asked() {
    let app = app_for(Fixture::default(), WRITE_TIMEOUT);
    app.send(
        Method::POST,
        START,
        None,
        Some((VALID_START, Some("application/json"))),
    )
    .await
    .assert_session_required();
    app.send(Method::GET, START, None, None)
        .await
        .assert_session_required();
    app.send(Method::DELETE, JOB, None, None)
        .await
        .assert_session_required();
    app.assert_asked_nothing("no session");
}

// ── POST /api/downloads ───────────────────────────────────────────────────

/// A body the bff cannot read is 400 `downloads-malformed`, and the manager is
/// never asked. Every case is checked; the failures are listed together.
#[tokio::test]
async fn a_malformed_start_body_is_refused_with_no_manager_asked() {
    let app = app_for(Fixture::default(), WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    let cases: Vec<(&str, String, Option<&str>)> = vec![
        (
            "not JSON",
            "{not json".to_string(),
            Some("application/json"),
        ),
        ("no JSON content type", VALID_START.to_string(), None),
        (
            "an unknown field",
            VALID_START.replace("}", r#","extra":1}"#),
            Some("application/json"),
        ),
        (
            "a missing name",
            r#"{"repo":"r/x","file":"f.gguf","sidecars":[]}"#.to_string(),
            Some("application/json"),
        ),
        (
            "a non-string repo",
            r#"{"repo":1,"file":"f.gguf","sidecars":[],"name":"n"}"#.to_string(),
            Some("application/json"),
        ),
        (
            "an empty repo",
            r#"{"repo":"","file":"f.gguf","sidecars":[],"name":"n"}"#.to_string(),
            Some("application/json"),
        ),
        (
            "an empty file",
            r#"{"repo":"r/x","file":"","sidecars":[],"name":"n"}"#.to_string(),
            Some("application/json"),
        ),
        (
            "an empty name",
            r#"{"repo":"r/x","file":"f.gguf","sidecars":[],"name":""}"#.to_string(),
            Some("application/json"),
        ),
        (
            "a control character in the name",
            r#"{"repo":"r/x","file":"f.gguf","sidecars":[],"name":"a\u0001b"}"#.to_string(),
            Some("application/json"),
        ),
        (
            "a comma in a sidecar",
            r#"{"repo":"r/x","file":"f.gguf","sidecars":["mmproj,MTP"],"name":"n"}"#.to_string(),
            Some("application/json"),
        ),
        (
            "an unknown sidecar word",
            r#"{"repo":"r/x","file":"f.gguf","sidecars":["vision"],"name":"n"}"#.to_string(),
            Some("application/json"),
        ),
        (
            "two of MTP, DFlash, DSpark",
            r#"{"repo":"r/x","file":"f.gguf","sidecars":["MTP","DFlash"],"name":"n"}"#.to_string(),
            Some("application/json"),
        ),
        (
            "sidecars not a list",
            r#"{"repo":"r/x","file":"f.gguf","sidecars":"mmproj","name":"n"}"#.to_string(),
            Some("application/json"),
        ),
    ];
    let mut failures = Vec::new();
    for (label, body, content_type) in cases {
        let reply = app
            .send(
                Method::POST,
                START,
                Some(&cookie),
                Some((&body, content_type)),
            )
            .await;
        if reply.status != StatusCode::BAD_REQUEST
            || reply.json() != json!({ "key": "downloads-malformed", "args": [] })
        {
            failures.push(format!("{label}: {} {}", reply.status, reply.body));
        }
    }
    assert!(failures.is_empty(), "not refused:\n{}", failures.join("\n"));
    app.assert_asked_nothing("malformed bodies");
}

/// A valid start is 202 `{"job"}`: the manager gets the repository, the file,
/// the sidecars and the name, and it asks as the signed-in user.
#[tokio::test]
async fn a_valid_start_answers_202_with_the_job_and_asks_the_manager() {
    let app = app_for(Fixture::default(), WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    let reply = app.start(&cookie, r#"["mmproj"]"#, "qwen4-35b").await;
    assert_eq!(reply.status, StatusCode::ACCEPTED, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "job": "dl00000001" }));
    assert_eq!(
        app.calls(),
        vec![
            "start repo=ggml-org/Qwen4-35B-A3B-GGUF file=Qwen4-35B-A3B-Q8_0.gguf sidecars=mmproj name=qwen4-35b"
                .to_string()
        ]
    );
}

/// A taken profile name is 409 `model-profile-name-taken` on `name`.
#[tokio::test]
async fn a_taken_name_is_409_on_the_name_field() {
    let fixture = Fixture {
        start: Err(refusal("model-profile-name-taken", &["qwen4-35b"])),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    app.start(&cookie, "[]", "qwen4-35b")
        .await
        .assert_error_field(
            StatusCode::CONFLICT,
            "model-profile-name-taken",
            &["qwen4-35b"],
            "name",
        );
}

/// An invalid profile name is 422 `invalid-model-profile-id` on `name`.
#[tokio::test]
async fn an_invalid_name_is_422_on_the_name_field() {
    let fixture = Fixture {
        start: Err(refusal("invalid-model-profile-id", &["bad name"])),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    app.start(&cookie, "[]", "bad name")
        .await
        .assert_error_field(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid-model-profile-id",
            &["bad name"],
            "name",
        );
}

/// A second job while one runs is 409 `download-busy` with no args.
#[tokio::test]
async fn a_second_job_while_one_runs_is_409_download_busy() {
    let fixture = Fixture {
        start: Err(refusal("download-busy", &[])),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    app.start(&cookie, "[]", "qwen4-35b").await.assert_error(
        StatusCode::CONFLICT,
        "download-busy",
        &[],
    );
}

/// A text the job's files cannot hold is 422 `download-placed-path-refused`
/// with the text as its arg.
#[tokio::test]
async fn an_unplaceable_text_is_422_placed_path_refused() {
    let fixture = Fixture {
        start: Err(refusal("download-placed-path-refused", &["a/../b"])),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    app.start(&cookie, "[]", "qwen4-35b").await.assert_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        "download-placed-path-refused",
        &["a/../b"],
    );
}

/// On Windows the start is 422 `not-on-this-os` with no args.
#[tokio::test]
async fn a_start_on_windows_is_422_not_on_this_os() {
    let fixture = Fixture {
        start: Err(refusal("not-on-this-os", &[])),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    app.start(&cookie, "[]", "qwen4-35b").await.assert_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        "not-on-this-os",
        &[],
    );
}

/// A refusal of the signed-in user is 403 `session-not-administrator`, and it
/// ends that session.
#[tokio::test]
async fn a_refusal_of_the_user_is_403_and_ends_the_session() {
    let fixture = Fixture {
        start: Err(ClientError::NotAuthorized),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    app.start(&cookie, "[]", "qwen4-35b").await.assert_error(
        StatusCode::FORBIDDEN,
        "session-not-administrator",
        &[],
    );
    app.send(Method::GET, START, Some(&cookie), None)
        .await
        .assert_session_required();
}

/// No manager to connect to is 503 `client-unavailable`, the manager never
/// handed the write over.
#[tokio::test]
async fn no_manager_is_503_client_unavailable() {
    let app = app_by(WRITE_TIMEOUT, Log::default(), || {
        Err(ClientError::Unavailable)
    });
    let cookie = app.sign_in().await;
    app.start(&cookie, "[]", "qwen4-35b").await.assert_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "client-unavailable",
        &[],
    );
}

/// A manager failure the bff does not name is 502 `client-other`, without the
/// manager's detail.
#[tokio::test]
async fn an_unnamed_manager_failure_is_502_without_its_detail() {
    let fixture = Fixture {
        start: Err(ClientError::Other("secret detail of the bus".to_string())),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    let reply = app.start(&cookie, "[]", "qwen4-35b").await;
    reply.assert_error(StatusCode::BAD_GATEWAY, "client-other", &[]);
    assert!(!reply.body.contains("secret detail"), "{}", reply.body);
}

/// A start the manager takes after the read limit but within the write limit
/// is still answered 202: a write runs under its own, longer limit.
#[tokio::test]
async fn a_start_slower_than_the_read_limit_still_answers_202() {
    let fixture = Fixture {
        delay: Duration::from_millis(400),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    let reply = app.start(&cookie, "[]", "qwen4-35b").await;
    assert_eq!(reply.status, StatusCode::ACCEPTED, "{}", reply.body);
}

/// A manager that takes the start and is still busy past the write limit is
/// 504 `client-timeout`: the outcome is unknown.
#[tokio::test]
async fn a_start_past_the_write_limit_is_504_client_timeout() {
    let fixture = Fixture {
        delay: Duration::from_millis(1500),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    app.start(&cookie, "[]", "qwen4-35b").await.assert_error(
        StatusCode::GATEWAY_TIMEOUT,
        "client-timeout",
        &[],
    );
}

// ── GET /api/downloads ────────────────────────────────────────────────────

/// The jobs answer 200 `{"jobs"}` in start order, each with the seven fields
/// of the contract: a running job, and a done one that names its profile.
#[tokio::test]
async fn the_jobs_list_answers_each_job_with_its_fields_in_start_order() {
    let fixture = Fixture {
        downloads: Ok(vec![
            DownloadJob {
                job: "dl00000001".to_string(),
                name: "qwen4-35b".to_string(),
                repo: "ggml-org/Qwen4-35B-A3B-GGUF".to_string(),
                state: DownloadState::Running,
                done: 13_207_024_435,
                total: 52_613_349_376,
                profile: None,
                error: None,
                engine: "llama.cpp".to_string(),
                phase: None,
                shadow: None,
                source: None,
                shadow_name: None,
            },
            DownloadJob {
                job: "dl00000002".to_string(),
                name: "tiny".to_string(),
                repo: "r/tiny".to_string(),
                state: DownloadState::Done,
                done: 10,
                total: 10,
                profile: Some("1ffa699d".to_string()),
                error: None,
                engine: "llama.cpp".to_string(),
                phase: None,
                shadow: None,
                source: None,
                shadow_name: None,
            },
        ]),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, START, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json(),
        json!({ "jobs": [
            {
                "job": "dl00000001", "state": "running", "name": "qwen4-35b",
                "repo": "ggml-org/Qwen4-35B-A3B-GGUF", "done": 13_207_024_435u64,
                "total": 52_613_349_376u64, "profile": null, "error": null,
                "engine": "llama.cpp", "phase": null, "shadow": null,
                "source": null, "shadowName": null
            },
            {
                "job": "dl00000002", "state": "done", "name": "tiny", "repo": "r/tiny",
                "done": 10, "total": 10, "profile": "1ffa699d", "error": null,
                "engine": "llama.cpp", "phase": null, "shadow": null,
                "source": null, "shadowName": null
            }
        ] }),
        "{}",
        reply.body
    );
}

/// A failed job's error: an encoded refusal is decoded to its key and args,
/// any other text becomes `download-failed` with the text as its arg.
#[tokio::test]
async fn a_failed_job_error_is_decoded_or_named_download_failed() {
    let encoded = Refusal {
        key: "download-placed-path-refused",
        values: vec!["a/../b".to_string()],
    }
    .encode();
    let failed = |job: &str, error: &str| DownloadJob {
        job: job.to_string(),
        name: "qwen4-35b".to_string(),
        repo: "r/x".to_string(),
        state: DownloadState::Failed,
        done: 0,
        total: 0,
        profile: None,
        error: Some(error.to_string()),
        engine: "llama.cpp".to_string(),
        phase: None,
        shadow: None,
        source: None,
        shadow_name: None,
    };
    let fixture = Fixture {
        downloads: Ok(vec![
            failed("dl00000001", "disk full"),
            failed("dl00000002", &encoded),
        ]),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, START, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let jobs = reply.json()["jobs"].clone();
    assert_eq!(
        jobs[0]["error"],
        json!({ "key": "download-failed", "args": ["disk full"] }),
        "{}",
        reply.body
    );
    assert_eq!(
        jobs[1]["error"],
        json!({ "key": "download-placed-path-refused", "args": ["a/../b"] }),
        "{}",
        reply.body
    );
}

/// On Windows the list is 200 `{"jobs": []}`, the manager's `not-on-this-os`
/// read as no jobs, so the Models list reads the same on every OS.
#[tokio::test]
async fn the_jobs_list_on_windows_is_200_with_no_jobs() {
    let fixture = Fixture {
        downloads: Err(refusal("not-on-this-os", &[])),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, START, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "jobs": [] }), "{}", reply.body);
}

// ── DELETE /api/downloads/{job} ───────────────────────────────────────────

/// Without a query the delete cancels the job (its partial kept): 204, and the
/// manager is asked `cancel` and never `discard`.
#[tokio::test]
async fn a_delete_without_a_query_cancels_and_keeps_the_partial() {
    let app = app_for(Fixture::default(), WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::DELETE, JOB, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert_eq!(app.calls(), vec!["cancel dl00000001".to_string()]);
}

/// `?discard=1` drops the stopped jobs' partials: 204, and the manager is asked
/// `discard` for the job.
#[tokio::test]
async fn a_delete_with_discard_drops_the_partial() {
    let app = app_for(Fixture::default(), WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    let reply = app
        .send(
            Method::DELETE,
            &format!("{JOB}?discard=1"),
            Some(&cookie),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert_eq!(app.calls(), vec!["discard dl00000001".to_string()]);
}

/// A discard of a running job is 409 `download-running` with no args.
#[tokio::test]
async fn a_discard_of_a_running_job_is_409_download_running() {
    let fixture = Fixture {
        discard: Err(refusal("download-running", &[])),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    app.send(
        Method::DELETE,
        &format!("{JOB}?discard=1"),
        Some(&cookie),
        None,
    )
    .await
    .assert_error(StatusCode::CONFLICT, "download-running", &[]);
}

/// A job the manager does not know is 404 `download-unknown` with the job as
/// its arg. The key is not yet in `pai_core::checks::KEYS` (see the report).
#[tokio::test]
async fn an_unknown_job_is_404_download_unknown() {
    let fixture = Fixture {
        cancel: Err(refusal("download-unknown", &["dl00000001"])),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    app.send(Method::DELETE, JOB, Some(&cookie), None)
        .await
        .assert_error(StatusCode::NOT_FOUND, "download-unknown", &["dl00000001"]);
}

/// A query other than `discard=1` is 400 `downloads-malformed`, and the manager
/// is never asked.
#[tokio::test]
async fn a_delete_with_any_other_query_is_400_with_no_manager_asked() {
    let app = app_for(Fixture::default(), WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    let mut failures = Vec::new();
    for query in ["discard=2", "discard=", "force=1", "discard=1&discard=1"] {
        let reply = app
            .send(
                Method::DELETE,
                &format!("{JOB}?{query}"),
                Some(&cookie),
                None,
            )
            .await;
        if reply.status != StatusCode::BAD_REQUEST
            || reply.json() != json!({ "key": "downloads-malformed", "args": [] })
        {
            failures.push(format!("?{query}: {} {}", reply.status, reply.body));
        }
    }
    assert!(failures.is_empty(), "not refused:\n{}", failures.join("\n"));
    app.assert_asked_nothing("malformed queries");
}

/// On Windows the delete is 422 `not-on-this-os`.
#[tokio::test]
async fn a_delete_on_windows_is_422_not_on_this_os() {
    let fixture = Fixture {
        cancel: Err(refusal("not-on-this-os", &[])),
        ..Fixture::default()
    };
    let app = app_for(fixture, WRITE_TIMEOUT);
    let cookie = app.sign_in().await;
    app.send(Method::DELETE, JOB, Some(&cookie), None)
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "not-on-this-os", &[]);
}
