//! `GET /api/strata/scan?profile=<id>` and `POST /api/strata/prepare` (brief S8d5,
//! ARCHITECTURE.md "Strata as the second engine" (7); `fe/briefs/api-contract.md`),
//! and the `engine`, `phase`, `shadow` fields of `GET /api/downloads` rows, through
//! `pai_bff::router_with_session_and_write_timeout` with a fake manager client and a
//! fake authenticator, never the real bus, pipe, PAM or LogonUser.
//!
//! - Every route sits behind a session: with none the answer is 401
//!   `session-required` and the manager is never connected to.
//! - The scan is 200 with the manager's answer as JSON; a missing or malformed
//!   `profile` is 400 with no manager asked; a keyed refusal keeps its key (422).
//! - The prepare is 202 `{"job"}` with the manager asked `StartStrataPrepareAs`
//!   as the signed-in user; a job running is 409 `download-busy`; a refusal of
//!   the user is 403 and ends the session; any other failure is 502 without the
//!   manager's detail.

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
use pai_core::strata_prepare::{ScanAnswer, ScanBuild, ScanFile, ScanMissing, ScanPrepared};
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
const CLIENT: &str = "127.0.0.1:51011";

/// The revision secret these routers are built with; the Strata routes hand
/// out no revision, the secret only keeps the builder whole.
const REVISION_KEY: [u8; 16] = [0; 16];

const SCAN: &str = "/api/strata/scan?profile=1ffa699d";
const PREPARE: &str = "/api/strata/prepare";
const DOWNLOADS: &str = "/api/downloads";

/// A valid prepare body with the optional instance profile.
const VALID_PREPARE: &str = r#"{"profile":"1ffa699d","build":0,"name":"qwen-strata","mtp":false,"vision":true,"instanceProfile":"strata-inst"}"#;

type Log = Arc<Mutex<Vec<String>>>;

/// What the fake manager answers for the Strata verbs and the download list.
#[derive(Clone)]
struct Fixture {
    /// What `strata_scan` answers.
    scan: Result<ScanAnswer, ClientError>,
    /// What `start_strata_prepare` answers.
    prepare: Result<String, ClientError>,
    /// What `downloads` answers.
    downloads: Result<Vec<DownloadJob>, ClientError>,
    /// How long `start_strata_prepare` takes before it answers.
    delay: Duration,
}

impl Default for Fixture {
    fn default() -> Fixture {
        Fixture {
            scan: Ok(ScanAnswer::default()),
            prepare: Ok("dl00000001".to_string()),
            downloads: Ok(Vec::new()),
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

/// A scan answer with one build that misses its second shard.
fn one_build_missing_a_shard() -> ScanAnswer {
    ScanAnswer {
        builds: vec![ScanBuild {
            family: "qwen".to_string(),
            model: "Qwen4-35B-A3B-Q8_0".to_string(),
            title: "Qwen4 35B".to_string(),
            missing: vec![ScanMissing {
                name: "Qwen4-35B-A3B-Q8_0-00002-of-00002.gguf".to_string(),
                role: "shard2".to_string(),
                bytes: Some(1024),
            }],
            ..ScanBuild::default()
        }],
        problems: Vec::new(),
        catalog: Vec::new(),
    }
}

/// A manager that knows the Strata verbs and the list, and logs every call.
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
    fn strata_scan(&self, profile: &str) -> Result<ScanAnswer, ClientError> {
        self.record(format!("strata_scan {profile}"));
        self.fixture.scan.clone()
    }
    fn start_strata_prepare(
        &self,
        profile: &str,
        build: u32,
        instance_profile: Option<&str>,
        mtp: bool,
        vision: bool,
    ) -> Result<String, ClientError> {
        std::thread::sleep(self.fixture.delay);
        self.record(format!(
            "strata_prepare profile={profile} build={build} instance={} mtp={mtp} vision={vision}",
            instance_profile.unwrap_or("none")
        ));
        self.fixture.prepare.clone()
    }
    fn downloads(&self) -> Result<Vec<DownloadJob>, ClientError> {
        self.record("downloads".to_string());
        self.fixture.downloads.clone()
    }
    fn start_download(
        &self,
        _repo: &str,
        _file: &str,
        _sidecars: &[String],
        _name: &str,
    ) -> Result<String, ClientError> {
        Err(ClientError::Other("not used here".to_string()))
    }
    fn cancel_download(&self, _job: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn discard_download(&self, _job: &str) -> Result<(), ClientError> {
        Ok(())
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

/// A router over a connect of the test's making, with the log of the manager's
/// calls, the count of connects and the principal each connect was made for.
struct App {
    router: Router,
    log: Log,
    connects: Arc<AtomicUsize>,
    principals: Arc<Mutex<Vec<Option<String>>>>,
}

/// A router whose connect hands out a fake manager with `fixture`.
fn app_for(fixture: Fixture) -> App {
    let log = Log::default();
    let l = log.clone();
    app_by(log, move || {
        Ok(Box::new(FakeManager {
            fixture: fixture.clone(),
            log: l.clone(),
        }) as Client)
    })
}

/// A router whose connect is `make`, called once per request that asks the manager.
fn app_by(log: Log, make: impl Fn() -> Result<Client, ClientError> + Send + Sync + 'static) -> App {
    let connects = Arc::new(AtomicUsize::new(0));
    let principals = Arc::new(Mutex::new(Vec::new()));
    let (count, seen) = (connects.clone(), principals.clone());
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        count.fetch_add(1, Ordering::SeqCst);
        seen.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(principal.map(str::to_string));
        make()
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
    App {
        router,
        log,
        connects,
        principals,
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

    /// 202 `{"job"}`: the prepare was started.
    fn assert_accepted(&self, job: &str) {
        assert_eq!(self.status, StatusCode::ACCEPTED, "{}", self.body);
        assert_eq!(self.json(), json!({ "job": job }), "{}", self.body);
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

    /// One request, with an optional cookie and an optional JSON body.
    async fn send(
        &self,
        method: Method,
        uri: &str,
        cookie: Option<&str>,
        body: Option<&str>,
    ) -> Reply {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let body = match body {
            Some(text) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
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
}

// ── The session gate ──────────────────────────────────────────────────────

/// With no session, both routes answer 401 and the manager is never asked.
#[tokio::test]
async fn no_session_is_refused_before_the_manager_is_asked() {
    let app = app_for(Fixture::default());
    app.send(Method::GET, SCAN, None, None)
        .await
        .assert_session_required();
    app.send(Method::POST, PREPARE, None, Some(VALID_PREPARE))
        .await
        .assert_session_required();
    app.assert_asked_nothing("no session");
}

// ── The scan ──────────────────────────────────────────────────────────────

/// A scan with no `profile`, an empty one or one that is not an id is 400, and
/// the manager is never asked.
#[tokio::test]
async fn a_scan_without_a_well_formed_profile_is_400_with_no_manager_asked() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    for uri in [
        "/api/strata/scan",
        "/api/strata/scan?profile=",
        "/api/strata/scan?profile=../../etc",
        "/api/strata/scan?profile=%zz",
    ] {
        let reply = app.send(Method::GET, uri, Some(&cookie), None).await;
        assert_eq!(
            reply.status,
            StatusCode::BAD_REQUEST,
            "{uri}: {}",
            reply.body
        );
    }
    app.assert_asked_nothing("malformed scan");
}

/// A keyed refusal of the scan keeps its key: 422, the key and no args.
#[tokio::test]
async fn a_scan_refusal_keeps_its_key_as_422() {
    for key in [
        "strata-profile-no-model",
        "strata-backend-ambiguous",
        "no-model-profile-named",
    ] {
        let app = app_for(Fixture {
            scan: Err(refusal(key, &[])),
            ..Fixture::default()
        });
        let cookie = app.sign_in().await;
        app.send(Method::GET, SCAN, Some(&cookie), None)
            .await
            .assert_error(StatusCode::UNPROCESSABLE_ENTITY, key, &[]);
    }
}

/// A scan answers the manager's builds as JSON, the manager asked `strata_scan`
/// for the profile as the signed-in user.
#[tokio::test]
async fn a_scan_answers_the_builds_the_manager_found_as_the_user() {
    let app = app_for(Fixture {
        scan: Ok(one_build_missing_a_shard()),
        ..Fixture::default()
    });
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, SCAN, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let body = reply.json();
    assert_eq!(
        body["builds"][0]["model"], "Qwen4-35B-A3B-Q8_0",
        "{}",
        reply.body
    );
    assert_eq!(
        body["builds"][0]["missing"][0]["name"], "Qwen4-35B-A3B-Q8_0-00002-of-00002.gguf",
        "{}",
        reply.body
    );
    assert_eq!(app.calls(), vec!["strata_scan 1ffa699d".to_string()]);
    let principals = app.principals.lock().expect("principals").clone();
    assert_eq!(principals, vec![Some("alice".to_string())]);
}

/// No manager to connect to is 503 `client-unavailable` for the scan.
#[tokio::test]
async fn no_manager_is_503_client_unavailable_for_the_scan() {
    let app = app_by(Log::default(), || Err(ClientError::Unavailable));
    let cookie = app.sign_in().await;
    app.send(Method::GET, SCAN, Some(&cookie), None)
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
}

// ── The prepare ───────────────────────────────────────────────────────────

/// A prepare body that is not JSON, or lacks its profile, is 400 with no
/// manager asked.
#[tokio::test]
async fn a_prepare_without_a_valid_body_is_400_with_no_manager_asked() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    for body in [
        "not json",
        "{}",
        r#"{"build":0,"name":"x","mtp":false,"vision":false}"#,
    ] {
        let reply = app
            .send(Method::POST, PREPARE, Some(&cookie), Some(body))
            .await;
        assert_eq!(
            reply.status,
            StatusCode::BAD_REQUEST,
            "{body}: {}",
            reply.body
        );
    }
    app.assert_asked_nothing("malformed prepare");
}

/// A valid prepare is 202 `{"job"}` and the manager asked `StartStrataPrepareAs`
/// with the body's fields as the signed-in user; without `instanceProfile` the
/// manager gets none.
#[tokio::test]
async fn a_prepare_answers_202_with_the_job_and_asks_the_manager_as_the_user() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    app.send(Method::POST, PREPARE, Some(&cookie), Some(VALID_PREPARE))
        .await
        .assert_accepted("dl00000001");
    let without =
        r#"{"profile":"1ffa699d","build":1,"name":"qwen-plain","mtp":true,"vision":false}"#;
    app.send(Method::POST, PREPARE, Some(&cookie), Some(without))
        .await
        .assert_accepted("dl00000001");
    assert_eq!(
        app.calls(),
        vec![
            "strata_prepare profile=1ffa699d build=0 instance=strata-inst mtp=false vision=true"
                .to_string(),
            "strata_prepare profile=1ffa699d build=1 instance=none mtp=true vision=false"
                .to_string(),
        ]
    );
    let principals = app.principals.lock().expect("principals").clone();
    assert!(
        principals.iter().all(|p| p.as_deref() == Some("alice")),
        "{principals:?}"
    );
}

/// A job already running is 409 `download-busy`, the manager's own refusal.
#[tokio::test]
async fn a_prepare_while_a_job_runs_is_409_download_busy() {
    let app = app_for(Fixture {
        prepare: Err(refusal("download-busy", &[])),
        ..Fixture::default()
    });
    let cookie = app.sign_in().await;
    app.send(Method::POST, PREPARE, Some(&cookie), Some(VALID_PREPARE))
        .await
        .assert_error(StatusCode::CONFLICT, "download-busy", &[]);
}

/// A refusal of the signed-in user is 403 `session-not-administrator` and ends
/// that session.
#[tokio::test]
async fn a_prepare_refused_for_the_user_is_403_and_ends_the_session() {
    let app = app_for(Fixture {
        prepare: Err(ClientError::NotAuthorized),
        ..Fixture::default()
    });
    let cookie = app.sign_in().await;
    app.send(Method::POST, PREPARE, Some(&cookie), Some(VALID_PREPARE))
        .await
        .assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
    app.send(Method::GET, DOWNLOADS, Some(&cookie), None)
        .await
        .assert_session_required();
}

/// A manager failure the bff does not name is 502 `client-other`, without the
/// manager's detail.
#[tokio::test]
async fn an_unnamed_prepare_failure_is_502_without_its_detail() {
    let app = app_for(Fixture {
        prepare: Err(ClientError::Other("secret detail of the bus".to_string())),
        ..Fixture::default()
    });
    let cookie = app.sign_in().await;
    let reply = app
        .send(Method::POST, PREPARE, Some(&cookie), Some(VALID_PREPARE))
        .await;
    reply.assert_error(StatusCode::BAD_GATEWAY, "client-other", &[]);
    assert!(!reply.body.contains("secret detail"), "{}", reply.body);
}

// ── The list's new fields ─────────────────────────────────────────────────

/// A Strata row carries its engine, phase and shadow; the list answers them as
/// the fields of each row.
#[tokio::test]
async fn a_strata_row_carries_its_engine_phase_and_shadow() {
    let fixture = Fixture {
        downloads: Ok(vec![DownloadJob {
            job: "dl00000003".to_string(),
            name: "qwen-strata".to_string(),
            repo: "unsloth/Qwen4".to_string(),
            state: DownloadState::Done,
            done: 10,
            total: 10,
            profile: Some("9c0a11e2".to_string()),
            error: None,
            engine: "strata".to_string(),
            phase: Some("Writing the pack".to_string()),
            shadow: Some("strata-inst/qwen-strata".to_string()),
            source: Some("swift".to_string()),
            shadow_name: None,
        }]),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, DOWNLOADS, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let row = &reply.json()["jobs"][0];
    assert_eq!(row["engine"], "strata", "{}", reply.body);
    assert_eq!(row["phase"], "Writing the pack", "{}", reply.body);
    assert_eq!(row["shadow"], "strata-inst/qwen-strata", "{}", reply.body);
}

/// S8d8a: a Strata row names the llama.cpp model profile its prepare started from, as `source`.
#[tokio::test]
async fn a_strata_row_names_the_llama_profile_it_started_from() {
    let fixture = Fixture {
        downloads: Ok(vec![DownloadJob {
            job: "dl00000004".to_string(),
            name: "qwen-strata".to_string(),
            repo: "unsloth/Qwen4".to_string(),
            state: DownloadState::Running,
            done: 0,
            total: 0,
            profile: None,
            error: None,
            engine: "strata".to_string(),
            phase: None,
            shadow: None,
            source: Some("swift".to_string()),
            shadow_name: None,
        }]),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, DOWNLOADS, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let row = &reply.json()["jobs"][0];
    assert_eq!(row["source"], "swift", "{}", reply.body);
}

/// S8d8a: a Strata row whose source the job no longer has answers `source` null.
#[tokio::test]
async fn a_strata_row_without_a_source_answers_null() {
    let fixture = Fixture {
        downloads: Ok(vec![DownloadJob {
            job: "dl00000005".to_string(),
            name: "qwen-strata".to_string(),
            repo: "unsloth/Qwen4".to_string(),
            state: DownloadState::Running,
            done: 0,
            total: 0,
            profile: None,
            error: None,
            engine: "strata".to_string(),
            phase: None,
            shadow: None,
            source: None,
            shadow_name: None,
        }]),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, DOWNLOADS, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let row = &reply.json()["jobs"][0];
    assert_eq!(row.get("source"), Some(&json!(null)), "{}", reply.body);
}

/// 107.16: a done Strata row carries the name of the Shadow the prepare added, as `shadowName`.
#[tokio::test]
async fn a_done_strata_row_carries_the_shadow_name() {
    let fixture = Fixture {
        downloads: Ok(vec![DownloadJob {
            job: "dl00000006".to_string(),
            name: "qwen-strata".to_string(),
            repo: "unsloth/Qwen4".to_string(),
            state: DownloadState::Done,
            done: 10,
            total: 10,
            profile: Some("9c0a11e2".to_string()),
            error: None,
            engine: "strata".to_string(),
            phase: None,
            shadow: Some("strata-inst/9c0a11e2".to_string()),
            source: None,
            shadow_name: Some("Qwen 27B".to_string()),
        }]),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, DOWNLOADS, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let row = &reply.json()["jobs"][0];
    assert_eq!(row["shadowName"], "Qwen 27B", "{}", reply.body);
}

/// 107.16: a Strata row with no Shadow reported yet answers `shadowName` null (the key is there).
#[tokio::test]
async fn a_strata_row_without_a_shadow_name_answers_null() {
    let fixture = Fixture {
        downloads: Ok(vec![DownloadJob {
            job: "dl00000007".to_string(),
            name: "qwen-strata".to_string(),
            repo: "unsloth/Qwen4".to_string(),
            state: DownloadState::Running,
            done: 0,
            total: 0,
            profile: None,
            error: None,
            engine: "strata".to_string(),
            phase: None,
            shadow: None,
            source: None,
            shadow_name: None,
        }]),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, DOWNLOADS, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let row = &reply.json()["jobs"][0];
    assert_eq!(row.get("shadowName"), Some(&json!(null)), "{}", reply.body);
}

// ── The contract's pins, beyond the first set ─────────────────────────────

/// A scan build carries every field the contract names, under its camelCase
/// name, and `problems` sits beside `builds`.
#[tokio::test]
async fn a_scan_build_carries_every_field_the_contract_names_in_camel_case() {
    let scan = ScanAnswer {
        builds: vec![ScanBuild {
            family: "qwen".to_string(),
            model: "Qwen4".to_string(),
            title: "Qwen4 35B".to_string(),
            custom: true,
            can_start: false,
            files: vec![ScanFile {
                role: "model".to_string(),
                name: "a.gguf".to_string(),
                path: "/m/a.gguf".to_string(),
                bytes: 7,
            }],
            missing: vec![ScanMissing {
                name: "b.gguf".to_string(),
                role: "shard2".to_string(),
                bytes: Some(1024),
            }],
            optional_missing: vec![ScanMissing {
                name: "mmproj.gguf".to_string(),
                role: "vision".to_string(),
                bytes: None,
            }],
            prepared: vec![ScanPrepared {
                what: "ple".to_string(),
                name: "ple.bin".to_string(),
                bytes: 3,
            }],
        }],
        problems: vec!["a problem".to_string()],
        catalog: Vec::new(),
    };
    let app = app_for(Fixture {
        scan: Ok(scan),
        ..Fixture::default()
    });
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, SCAN, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let body = reply.json();
    let build = &body["builds"][0];
    assert_eq!(build["model"], "Qwen4", "{}", reply.body);
    assert_eq!(build["custom"], true, "{}", reply.body);
    assert_eq!(build["canStart"], false, "{}", reply.body);
    assert_eq!(build["files"][0]["role"], "model", "{}", reply.body);
    assert_eq!(build["files"][0]["path"], "/m/a.gguf", "{}", reply.body);
    assert_eq!(build["files"][0]["bytes"], 7, "{}", reply.body);
    assert_eq!(build["missing"][0]["name"], "b.gguf", "{}", reply.body);
    assert_eq!(build["missing"][0]["bytes"], 1024, "{}", reply.body);
    assert_eq!(
        build["optionalMissing"][0]["name"], "mmproj.gguf",
        "{}",
        reply.body
    );
    assert!(
        build["optionalMissing"][0]["bytes"].is_null(),
        "{}",
        reply.body
    );
    assert_eq!(build["prepared"][0]["what"], "ple", "{}", reply.body);
    assert_eq!(build["prepared"][0]["bytes"], 3, "{}", reply.body);
    assert_eq!(body["problems"][0], "a problem", "{}", reply.body);
    assert!(build.get("can_start").is_none(), "{}", reply.body);
    assert!(build.get("optional_missing").is_none(), "{}", reply.body);
}

/// A malformed query string without a session is 401 `session-required`: the
/// session gate answers before the query is read, and the manager is never asked.
#[tokio::test]
async fn a_malformed_query_without_a_session_is_401_before_the_query_is_read() {
    let app = app_for(Fixture::default());
    app.send(Method::GET, "/api/strata/scan?profile=%zz", None, None)
        .await
        .assert_session_required();
    app.assert_asked_nothing("malformed query, no session");
}

/// A malformed query string with a session is 400 `model-profiles-malformed`,
/// and the manager is never asked.
#[tokio::test]
async fn a_malformed_query_with_a_session_is_400_model_profiles_malformed_with_no_manager_asked() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    app.send(
        Method::GET,
        "/api/strata/scan?profile=%zz",
        Some(&cookie),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "model-profiles-malformed", &[]);
    app.assert_asked_nothing("malformed query, with a session");
}

/// A prepare body that breaks a rule of its shape (an extra key, an empty or
/// control-character name, a build out of range or not a number, a profile that
/// is not a generated id, a flag that is not a boolean, an instance profile that
/// is null or not text) is 400 with no manager asked.
#[tokio::test]
async fn a_prepare_that_breaks_a_rule_of_its_shape_is_400_with_no_manager_asked() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let bodies = [
        r#"{"profile":"1ffa699d","build":0,"name":"n","mtp":false,"vision":false,"extra":1}"#,
        r#"{"profile":"1ffa699d","build":0,"name":"","mtp":false,"vision":false}"#,
        r#"{"profile":"1ffa699d","build":0,"name":"a\u0007b","mtp":false,"vision":false}"#,
        r#"{"profile":"1ffa699d","build":-1,"name":"n","mtp":false,"vision":false}"#,
        r#"{"profile":"1ffa699d","build":"0","name":"n","mtp":false,"vision":false}"#,
        r#"{"profile":"1ffa699d","build":4294967296,"name":"n","mtp":false,"vision":false}"#,
        r#"{"profile":"1FFA699D","build":0,"name":"n","mtp":false,"vision":false}"#,
        r#"{"profile":"../x","build":0,"name":"n","mtp":false,"vision":false}"#,
        r#"{"profile":"1ffa699d","build":0,"name":"n","mtp":"yes","vision":false}"#,
        r#"{"profile":"1ffa699d","build":0,"name":"n","mtp":false,"vision":1}"#,
        r#"{"profile":"1ffa699d","build":0,"name":"n","mtp":false,"vision":false,"instanceProfile":null}"#,
        r#"{"profile":"1ffa699d","build":0,"name":"n","mtp":false,"vision":false,"instanceProfile":5}"#,
    ];
    for body in bodies {
        let reply = app
            .send(Method::POST, PREPARE, Some(&cookie), Some(body))
            .await;
        assert_eq!(
            reply.status,
            StatusCode::BAD_REQUEST,
            "{body}: {}",
            reply.body
        );
    }
    app.assert_asked_nothing("prepare shape");
}

/// The manager's refusals of a prepare keep their keys: a taken name is 409 on
/// the `name` field with the name, an unknown build and an unknown instance
/// profile are 422 under their own keys.
#[tokio::test]
async fn a_prepare_refusal_keeps_its_key_and_status() {
    let taken = app_for(Fixture {
        prepare: Err(refusal("model-profile-name-taken", &["qwen-strata"])),
        ..Fixture::default()
    });
    let cookie = taken.sign_in().await;
    taken
        .send(Method::POST, PREPARE, Some(&cookie), Some(VALID_PREPARE))
        .await
        .assert_error_field(
            StatusCode::CONFLICT,
            "model-profile-name-taken",
            &["qwen-strata"],
            "name",
        );
    for key in ["strata-build-unknown", "strata-instance-profile-unknown"] {
        let app = app_for(Fixture {
            prepare: Err(refusal(key, &[])),
            ..Fixture::default()
        });
        let cookie = app.sign_in().await;
        let reply = app
            .send(Method::POST, PREPARE, Some(&cookie), Some(VALID_PREPARE))
            .await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{key}: {}",
            reply.body
        );
        assert_eq!(reply.json()["key"], key, "{}", reply.body);
    }
}

/// NB7: `name` is optional and not used: a prepare without one is 202 and the manager is asked
/// as for one with a name (the call carries none).
#[tokio::test]
async fn nb7_a_prepare_without_a_name_is_202() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let body = r#"{"profile":"1ffa699d","build":0,"mtp":false,"vision":true}"#;
    app.send(Method::POST, PREPARE, Some(&cookie), Some(body))
        .await
        .assert_accepted("dl00000001");
    assert_eq!(
        app.calls(),
        vec![
            "strata_prepare profile=1ffa699d build=0 instance=none mtp=false vision=true"
                .to_string()
        ]
    );
}

/// NB7: a profile that already has a Strata form is 409 `strata-form-exists` naming it; a
/// neutral value Strata refuses is 422 under Strata's own key with `field` the key it names.
#[tokio::test]
async fn nb7_a_prepare_refusal_on_a_migrated_node_keeps_its_key_and_status() {
    let exists = app_for(Fixture {
        prepare: Err(refusal("strata-form-exists", &["Qwen"])),
        ..Fixture::default()
    });
    let cookie = exists.sign_in().await;
    let reply = exists
        .send(Method::POST, PREPARE, Some(&cookie), Some(VALID_PREPARE))
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.json()["key"], "strata-form-exists", "{}", reply.body);
    assert_eq!(reply.json()["args"], json!(["Qwen"]), "{}", reply.body);

    let Err(rule) = pai_core::strata_cfg::check_model_value("top-k", "0") else {
        panic!("control: Strata refuses top-k = 0")
    };
    let value = app_for(Fixture {
        prepare: Err(ClientError::Invalid(rule.clone())),
        ..Fixture::default()
    });
    let cookie = value.sign_in().await;
    let reply = value
        .send(Method::POST, PREPARE, Some(&cookie), Some(VALID_PREPARE))
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.json()["key"], rule.key, "{}", reply.body);
    assert_eq!(reply.json()["field"], rule.values[0], "{}", reply.body);
}

/// A prepare the manager takes past the write's limit is 504 `client-timeout`.
#[tokio::test]
async fn a_prepare_past_the_write_limit_is_504_client_timeout() {
    let app = app_for(Fixture {
        delay: Duration::from_millis(1500),
        ..Fixture::default()
    });
    let cookie = app.sign_in().await;
    app.send(Method::POST, PREPARE, Some(&cookie), Some(VALID_PREPARE))
        .await
        .assert_error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[]);
}

/// A prepare body over the bff's 64 KiB limit is 413 `payload-too-large`, and
/// the manager is never asked.
#[tokio::test]
async fn an_oversized_prepare_body_is_413_with_no_manager_asked() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let name = "a".repeat(70 * 1024);
    let body =
        format!(r#"{{"profile":"1ffa699d","build":0,"name":"{name}","mtp":false,"vision":false}}"#);
    app.send(Method::POST, PREPARE, Some(&cookie), Some(&body))
        .await
        .assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload-too-large", &[]);
    app.assert_asked_nothing("oversized prepare");
}

/// The manager's refusal of the profile name keeps its key: 422
/// `invalid-model-profile-id` on the `name` field, with the name as its arg.
#[tokio::test]
async fn a_prepare_with_an_invalid_name_is_422_on_the_name_field() {
    let app = app_for(Fixture {
        prepare: Err(refusal("invalid-model-profile-id", &["bad name"])),
        ..Fixture::default()
    });
    let cookie = app.sign_in().await;
    let body = r#"{"profile":"1ffa699d","build":0,"name":"bad name","mtp":false,"vision":false}"#;
    app.send(Method::POST, PREPARE, Some(&cookie), Some(body))
        .await
        .assert_error_field(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid-model-profile-id",
            &["bad name"],
            "name",
        );
}

/// CA2: the scan reply carries the catalog titles in order, an empty list when there are none.
#[tokio::test]
async fn ca2_the_scan_reply_carries_the_catalog_titles() {
    for (catalog, want) in [
        (
            vec!["Qwen4-35B-A3B", "Gemma-4"],
            json!(["Qwen4-35B-A3B", "Gemma-4"]),
        ),
        (vec![], json!([])),
    ] {
        let app = app_for(Fixture {
            scan: Ok(ScanAnswer {
                catalog: catalog.iter().map(|t| t.to_string()).collect(),
                ..one_build_missing_a_shard()
            }),
            ..Fixture::default()
        });
        let cookie = app.sign_in().await;
        let reply = app.send(Method::GET, SCAN, Some(&cookie), None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(reply.json()["catalog"], want, "{}", reply.body);
        assert_eq!(reply.json()["builds"][0]["model"], "Qwen4-35B-A3B-Q8_0");
    }
}
