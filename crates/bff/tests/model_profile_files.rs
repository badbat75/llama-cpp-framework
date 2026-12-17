//! `GET /api/profiles/model/{id}/files` and the delete with files,
//! `DELETE /api/profiles/model/{id}?files=model,mmproj,draft` (brief 48
//! section 4, CM6; `fe/briefs/api-contract.md`), through
//! `pai_bff::router_with_session_and_write_timeout` with a fake manager client
//! and a fake authenticator, never the real bus, pipe, PAM or LogonUser.
//!
//! The contract, as the brief writes it:
//! - Both routes sit behind a session: with none, 401 `session-required` and
//!   the manager is never asked.
//! - `GET .../files` is 200 `{"files": [...]}` in the role order `model`,
//!   `mmproj`, `draft`, each file with `role`, `path`, `shards`, `size`,
//!   `usedBy` and `deletable`. An unknown profile is 404
//!   `no-model-profile-named` `[id]`; on Windows 422 `not-on-this-os`.
//! - `DELETE` without `files` calls the plain verb (204). With `files` it calls
//!   the delete with its files, with `even_if_shared` always false: the bff
//!   never accepts `true`. The answer is 200 `{running, notConverged, removed,
//!   kept, failed, outside}`.
//! - A file another profile still links is 409 `model-profile-file-shared`
//!   `[path]`, nothing removed. A `files` value that is empty, repeated or
//!   unknown is 400 `model-profiles-malformed`, with no manager asked.
//! - A refusal of the signed-in user is 403 `session-not-administrator` and ends
//!   that session; no manager is 503 `client-unavailable`; anything else is 502
//!   `client-other` with no detail of the manager.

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
    role_word, Affected, ClientError, DeletedFiles, InstanceInfo, InstanceState, LinkedFileRow,
    ManagerClient, ManagerFile,
};
use pai_core::linked_files::{LinkedFile, Outcome, Role};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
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
const CLIENT: &str = "127.0.0.1:51007";

/// The revision secret these routers are built with; these routes hand out no
/// revision, the secret only keeps the builder whole.
const REVISION_KEY: [u8; 16] = [0; 16];

/// A model profile id: 8 lowercase hex digits, as the manager draws them.
const ID: &str = "1ffa699d";

type Log = Arc<Mutex<Vec<String>>>;

/// What the fake manager answers for the three verbs of the family.
#[derive(Clone)]
struct Fixture {
    /// What `linked_files` answers.
    linked: Result<Vec<LinkedFileRow>, ClientError>,
    /// What `delete_model_profile_with_files` answers: the refusal, or
    /// [`sample_delete`] when none.
    delete_files: Option<ClientError>,
    /// What `delete_model_profile` answers.
    delete: Result<Affected, ClientError>,
    /// How long the delete with files takes before it answers.
    delete_files_delay: Duration,
    /// The names the delete keeps for a Strata model profile (S8d8), in the answer when
    /// `delete_files` is None.
    strata_kept: Vec<String>,
}

impl Default for Fixture {
    fn default() -> Fixture {
        Fixture {
            linked: Ok(Vec::new()),
            delete_files: None,
            delete: Ok(Affected::default()),
            delete_files_delay: Duration::ZERO,
            strata_kept: Vec::new(),
        }
    }
}

/// What a delete with files removed, kept, failed and left outside, the one
/// answer the success tests pin.
fn sample_delete() -> DeletedFiles {
    DeletedFiles {
        outcome: Outcome {
            removed: vec![(PathBuf::from("/m/a.gguf"), 100)],
            kept: vec![("other.gguf".to_string(), vec!["b".to_string()])],
            failed: vec![(PathBuf::from("/m/c.gguf"), "busy".to_string())],
            dirs_removed: Vec::new(),
        },
        outside: vec!["/elsewhere/x.gguf".to_string()],
        kept: Vec::new(),
    }
}

/// A refusal of the manager's checks, as every transport carries it.
fn refusal(key: &'static str, values: &[&str]) -> ClientError {
    ClientError::Invalid(Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    })
}

/// A manager that knows the three verbs and logs every call: `linked <id>`,
/// `delete-files <id> roles=<words> even=<bool>`, `delete-model <id>`.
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
    fn linked_files(&self, profile: &str) -> Result<Vec<LinkedFileRow>, ClientError> {
        self.record(format!("linked {profile}"));
        self.fixture.linked.clone()
    }
    fn delete_model_profile_with_files(
        &self,
        profile: &str,
        roles: &[Role],
        even_if_shared: bool,
    ) -> Result<DeletedFiles, ClientError> {
        let words: Vec<&str> = roles.iter().map(|r| role_word(*r)).collect();
        self.record(format!(
            "delete-files {profile} roles={} even={even_if_shared}",
            words.join(",")
        ));
        std::thread::sleep(self.fixture.delete_files_delay);
        match &self.fixture.delete_files {
            Some(refused) => Err(refused.clone()),
            None => Ok(DeletedFiles {
                kept: self.fixture.strata_kept.clone(),
                ..sample_delete()
            }),
        }
    }
    fn delete_model_profile(&self, profile: &str) -> Result<Affected, ClientError> {
        self.record(format!("delete-model {profile}"));
        self.fixture.delete.clone()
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

/// A router whose connect is `make`, called once per request that asks the
/// manager.
fn app_by(log: Log, make: impl Fn() -> Result<Client, ClientError> + Send + Sync + 'static) -> App {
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
        WRITE_TIMEOUT,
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

    /// One request with an optional cookie, under the deadline.
    async fn send(&self, method: Method, uri: &str, cookie: Option<&str>) -> Reply {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let request = builder.body(Body::empty()).expect("request");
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

/// The files route of the profile `ID`.
fn files_uri() -> String {
    format!("/api/profiles/model/{ID}/files")
}

/// The delete route of the profile `ID`, with an optional query.
fn delete_uri(query: &str) -> String {
    if query.is_empty() {
        format!("/api/profiles/model/{ID}")
    } else {
        format!("/api/profiles/model/{ID}?{query}")
    }
}

/// A linked file of `role`: its path, its shard count, its bytes and the
/// other profiles that use it.
fn linked(role: Role, path: &str, shards: usize, size: u64, used_by: &[&str]) -> LinkedFile {
    LinkedFile {
        role,
        path: PathBuf::from(path),
        files: (0..shards)
            .map(|i| PathBuf::from(format!("{path}.part{i}")))
            .collect(),
        size,
        used_by: used_by.iter().map(|u| u.to_string()).collect(),
    }
}

// ── The session gate ──────────────────────────────────────────────────────

/// With no session, the files read and both deletes answer 401 and the manager
/// is never asked.
#[tokio::test]
async fn no_session_is_refused_before_the_manager_is_asked() {
    let app = app_for(Fixture::default());
    app.send(Method::GET, &files_uri(), None)
        .await
        .assert_session_required();
    app.send(Method::DELETE, &delete_uri(""), None)
        .await
        .assert_session_required();
    app.send(Method::DELETE, &delete_uri("files=model"), None)
        .await
        .assert_session_required();
    app.assert_asked_nothing("no session");
}

// ── GET /api/profiles/model/{id}/files ────────────────────────────────────

/// The linked files answer in the role order `model`, `mmproj`, `draft`, each
/// with its path, its shard count, its bytes, its users and whether the delete
/// may take it, even when the manager lists them in another order.
#[tokio::test]
async fn the_linked_files_answer_in_role_order_with_their_fields() {
    let fixture = Fixture {
        linked: Ok(vec![
            LinkedFileRow {
                file: linked(Role::Draft, "/outside/draft.gguf", 1, 5, &[]),
                deletable: false,
            },
            LinkedFileRow {
                file: linked(Role::Model, "/m/split-00001-of-00003.gguf", 3, 300, &[]),
                deletable: true,
            },
            LinkedFileRow {
                file: linked(Role::Mmproj, "/m/mmproj.gguf", 1, 20, &["other-profile"]),
                deletable: true,
            },
        ]),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, &files_uri(), Some(&cookie)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json(),
        json!({ "files": [
            {
                "role": "model", "path": "/m/split-00001-of-00003.gguf", "shards": 3,
                "size": 300, "usedBy": [], "deletable": true
            },
            {
                "role": "mmproj", "path": "/m/mmproj.gguf", "shards": 1,
                "size": 20, "usedBy": ["other-profile"], "deletable": true
            },
            {
                "role": "draft", "path": "/outside/draft.gguf", "shards": 1,
                "size": 5, "usedBy": [], "deletable": false
            }
        ] }),
        "{}",
        reply.body
    );
    assert_eq!(app.calls(), vec![format!("linked {ID}")]);
}

/// PLE1 3: a `ple` file the manager lists answers with the role word `ple`, after
/// the model, with its path, shards, bytes, users and deletable flag.
#[tokio::test]
async fn ple1_3_a_ple_file_answers_with_the_role_word_ple_after_the_model() {
    let fixture = Fixture {
        linked: Ok(vec![
            LinkedFileRow {
                file: linked(Role::Ple, "/m/engram/ple-00001.gguf", 1, 7, &[]),
                deletable: true,
            },
            LinkedFileRow {
                file: linked(Role::Model, "/m/model.gguf", 1, 300, &[]),
                deletable: true,
            },
        ]),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, &files_uri(), Some(&cookie)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json(),
        json!({ "files": [
            {
                "role": "model", "path": "/m/model.gguf", "shards": 1,
                "size": 300, "usedBy": [], "deletable": true
            },
            {
                "role": "ple", "path": "/m/engram/ple-00001.gguf", "shards": 1,
                "size": 7, "usedBy": [], "deletable": true
            }
        ] }),
        "PLE1 3: {}",
        reply.body
    );
}

/// PLE1 (a): the delete with files takes the role word `ple`, alone and beside
/// `model`, and asks the manager for exactly those roles.
#[tokio::test]
async fn ple1_4_the_delete_with_files_accepts_the_ple_role_word() {
    for (query, roles) in [("files=ple", "ple"), ("files=model,ple", "model,ple")] {
        let app = app_for(Fixture::default());
        let cookie = app.sign_in().await;
        let reply = app
            .send(Method::DELETE, &delete_uri(query), Some(&cookie))
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{query}: {}", reply.body);
        assert_eq!(
            app.calls(),
            vec![format!("delete-files {ID} roles={roles} even=false")],
            "PLE1 4: {query}"
        );
    }
}

/// An unknown profile is 404 `no-model-profile-named` with the id as its arg.
#[tokio::test]
async fn an_unknown_profile_is_404_on_its_files() {
    let fixture = Fixture {
        linked: Err(refusal("no-model-profile-named", &[ID])),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    app.send(Method::GET, &files_uri(), Some(&cookie))
        .await
        .assert_error(StatusCode::NOT_FOUND, "no-model-profile-named", &[ID]);
}

/// On Windows the files read is 422 `not-on-this-os`.
#[tokio::test]
async fn the_files_read_on_windows_is_422_not_on_this_os() {
    let fixture = Fixture {
        linked: Err(refusal("not-on-this-os", &[])),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    app.send(Method::GET, &files_uri(), Some(&cookie))
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "not-on-this-os", &[]);
}

/// A refusal of the signed-in user is 403 `session-not-administrator`, and it
/// ends that session.
#[tokio::test]
async fn a_files_read_refused_to_the_user_is_403_and_ends_the_session() {
    let fixture = Fixture {
        linked: Err(ClientError::NotAuthorized),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    app.send(Method::GET, &files_uri(), Some(&cookie))
        .await
        .assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
    app.send(Method::GET, &files_uri(), Some(&cookie))
        .await
        .assert_session_required();
}

/// No manager to connect to is 503 `client-unavailable`.
#[tokio::test]
async fn the_files_read_with_no_manager_is_503() {
    let app = app_by(Log::default(), || Err(ClientError::Unavailable));
    let cookie = app.sign_in().await;
    app.send(Method::GET, &files_uri(), Some(&cookie))
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
}

/// A manager failure the bff does not name is 502 `client-other`, without the
/// manager's detail.
#[tokio::test]
async fn an_unnamed_files_read_failure_is_502_without_its_detail() {
    let fixture = Fixture {
        linked: Err(ClientError::Other("secret detail of the bus".to_string())),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    let reply = app.send(Method::GET, &files_uri(), Some(&cookie)).await;
    reply.assert_error(StatusCode::BAD_GATEWAY, "client-other", &[]);
    assert!(!reply.body.contains("secret detail"), "{}", reply.body);
}

// ── DELETE /api/profiles/model/{id} ───────────────────────────────────────

/// Without `files` the delete is the plain verb: 204, the manager asked
/// `delete_model_profile` and never the delete with files.
#[tokio::test]
async fn a_delete_without_files_calls_the_plain_verb() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let reply = app
        .send(Method::DELETE, &delete_uri(""), Some(&cookie))
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert_eq!(app.calls(), vec![format!("delete-model {ID}")]);
}

/// With `files` the delete asks for the three roles, `even_if_shared` false,
/// and answers 200 with what was removed, kept, failed and left outside.
#[tokio::test]
async fn a_delete_with_files_answers_what_it_removed_kept_failed_and_left() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let reply = app
        .send(
            Method::DELETE,
            &delete_uri("files=model,mmproj,draft"),
            Some(&cookie),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json(),
        json!({
            "running": [],
            "notConverged": [],
            "removed": [{ "path": "/m/a.gguf", "size": 100 }],
            "kept": [{ "path": "other.gguf", "usedBy": ["b"] }],
            "failed": [{ "path": "/m/c.gguf" }],
            "outside": ["/elsewhere/x.gguf"],
            "strataKept": []
        }),
        "{}",
        reply.body
    );
    assert_eq!(
        app.calls(),
        vec![format!(
            "delete-files {ID} roles=model,mmproj,draft even=false"
        )]
    );
}

/// S8d8: the names the delete keeps for a Strata model profile are answered beside
/// `outside`, under `strataKept` (the name the answer's in-use `kept` leaves free).
#[tokio::test]
async fn a_delete_with_files_names_the_strata_kept_files_beside_outside() {
    let app = app_for(Fixture {
        strata_kept: vec!["shard2.gguf".to_string(), "mmproj.gguf".to_string()],
        ..Fixture::default()
    });
    let cookie = app.sign_in().await;
    let reply = app
        .send(
            Method::DELETE,
            &delete_uri("files=model,mmproj"),
            Some(&cookie),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json()["strataKept"],
        json!(["shard2.gguf", "mmproj.gguf"]),
        "S8d8 bff: the Strata-kept names are answered: {}",
        reply.body
    );
    assert_eq!(
        reply.json()["outside"],
        json!(["/elsewhere/x.gguf"]),
        "S8d8 bff: outside is unchanged: {}",
        reply.body
    );
}

/// A `files` query that tries to set `even_if_shared` never reaches the manager
/// as true: the call, if one is made, is with false, or the query is refused.
/// Red now: the plain verb answers 204 and no delete with files is asked.
#[tokio::test]
async fn the_bff_never_sends_even_if_shared_as_true() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    for query in [
        "files=model&even_if_shared=true",
        "files=model&even_if_shared=1",
    ] {
        let reply = app
            .send(Method::DELETE, &delete_uri(query), Some(&cookie))
            .await;
        let calls = app.calls();
        assert!(
            calls.iter().all(|c| !c.contains("even=true")),
            "{query}: the manager was asked to share-delete: {calls:?}"
        );
        let asked_false = calls.contains(&format!("delete-files {ID} roles=model even=false"));
        let refused = reply.status == StatusCode::BAD_REQUEST
            && reply.json() == json!({ "key": "model-profiles-malformed", "args": [] });
        assert!(
            asked_false || refused,
            "{query}: neither asked with false nor refused: {} {} {calls:?}",
            reply.status,
            reply.body
        );
    }
}

/// A `files` value that is empty, repeated or unknown is 400
/// `model-profiles-malformed`, and the manager is never asked.
#[tokio::test]
async fn a_malformed_files_value_is_400_with_no_manager_asked() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let mut failures = Vec::new();
    for query in ["files=", "files=model,model", "files=video", "files=model,"] {
        let reply = app
            .send(Method::DELETE, &delete_uri(query), Some(&cookie))
            .await;
        if reply.status != StatusCode::BAD_REQUEST
            || reply.json() != json!({ "key": "model-profiles-malformed", "args": [] })
        {
            failures.push(format!("{query}: {} {}", reply.status, reply.body));
        }
    }
    assert!(failures.is_empty(), "not refused:\n{}", failures.join("\n"));
    app.assert_asked_nothing("malformed files");
}

/// A file another profile still links is 409 `model-profile-file-shared` with
/// the path as its arg; the manager was asked and removed nothing.
#[tokio::test]
async fn a_shared_file_is_409_and_the_delete_stops() {
    let fixture = Fixture {
        delete_files: Some(refusal("model-profile-file-shared", &["/m/mmproj.gguf"])),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    app.send(Method::DELETE, &delete_uri("files=mmproj"), Some(&cookie))
        .await
        .assert_error(
            StatusCode::CONFLICT,
            "model-profile-file-shared",
            &["/m/mmproj.gguf"],
        );
    assert_eq!(
        app.calls(),
        vec![format!("delete-files {ID} roles=mmproj even=false")]
    );
}

/// An instance profile listing the model still refuses the delete with files:
/// 409 `model-profile-assigned` with its values as args, as the plain delete.
#[tokio::test]
async fn a_delete_with_files_of_an_assigned_profile_is_409() {
    let fixture = Fixture {
        delete_files: Some(refusal("model-profile-assigned", &[ID, "p1"])),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    app.send(Method::DELETE, &delete_uri("files=model"), Some(&cookie))
        .await
        .assert_error(StatusCode::CONFLICT, "model-profile-assigned", &[ID, "p1"]);
}

/// An unknown profile is 404 `no-model-profile-named` with the id as its arg.
#[tokio::test]
async fn an_unknown_profile_is_404_on_the_delete_with_files() {
    let fixture = Fixture {
        delete_files: Some(refusal("no-model-profile-named", &[ID])),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    app.send(Method::DELETE, &delete_uri("files=model"), Some(&cookie))
        .await
        .assert_error(StatusCode::NOT_FOUND, "no-model-profile-named", &[ID]);
}

/// On Windows the delete with files is 422 `not-on-this-os`.
#[tokio::test]
async fn the_delete_with_files_on_windows_is_422_not_on_this_os() {
    let fixture = Fixture {
        delete_files: Some(refusal("not-on-this-os", &[])),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    app.send(Method::DELETE, &delete_uri("files=model"), Some(&cookie))
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "not-on-this-os", &[]);
}

/// A delete with files the manager carries out but answers after the write
/// limit is 504 `client-timeout` with its keyed body, as every 504 of the
/// writes: the outcome is unknown and the manager was asked.
#[tokio::test]
async fn a_delete_with_files_answered_past_the_write_limit_is_504_with_no_body() {
    let fixture = Fixture {
        delete_files_delay: Duration::from_millis(1500),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    let reply = app
        .send(Method::DELETE, &delete_uri("files=model"), Some(&cookie))
        .await;
    reply.assert_error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[]);
    assert_eq!(
        app.calls(),
        vec![format!("delete-files {ID} roles=model even=false")]
    );
}

/// A refusal of the signed-in user on the delete with files is 403
/// `session-not-administrator`, and it ends that session.
#[tokio::test]
async fn a_delete_with_files_refused_to_the_user_is_403_and_ends_the_session() {
    let fixture = Fixture {
        delete_files: Some(ClientError::NotAuthorized),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    app.send(Method::DELETE, &delete_uri("files=model"), Some(&cookie))
        .await
        .assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
    app.send(Method::GET, &files_uri(), Some(&cookie))
        .await
        .assert_session_required();
}
