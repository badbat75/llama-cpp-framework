//! MT2: the tags of the model profiles in the bff, through
//! `pai_bff::router_with_session` with a fake manager client and a fake
//! authenticator, never the real bus, pipe, PAM or LogonUser. Each request is
//! handed to the router under a deadline, so a bff that waits on the manager
//! fails instead of hanging.
//!
//! The tags are the record `model-tags.ini` (ARCHITECTURE.md "Tags on model
//! profiles", MT1), read as the signed-in user through `read_file` over the
//! same connect the route already makes. The fake keeps the record the way the
//! manager writes it (`pai_core::model_tags::set` on a tags write), so a test
//! sees what a save changes and what it leaves.
//!
//! - `GET /api/profiles/model`: each row gains `tags`, the list of its section
//!   in the record, `[]` when the record has none or no section; the key is
//!   always there. A record the manager cannot read fails the list: 502
//!   `client-other`, the session kept.
//! - `GET /api/profiles/model/{id}`: the document gains `tags` the same way,
//!   and its `revision` does not move when the tags move (the record is not
//!   the section).
//! - `PUT /api/profiles/model/{id}/tags` `{"tags": [<string>, ...]}`: 204 with
//!   no body once the manager wrote the list, for the signed-in user. The
//!   manager judges the list (422 `server-bad-tags` with `field` "tags") and
//!   the profile (404 `no-model-profile-named`). A body the bff cannot read is
//!   400 `tags-malformed` and the manager is not asked. No session: 401, asking
//!   nothing. A refusal of the signed-in user: 403 `session-not-administrator`,
//!   the session ends. No manager: 503 `client-unavailable`. Any other failure:
//!   502 `client-other`, the session kept.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::checks::Refusal;
use pai_core::client::{ClientError, ManagerClient, ManagerFile};
use pai_core::model_tags;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

/// How long the bff waits for the manager in these tests.
const TIMEOUT: Duration = Duration::from_millis(200);

/// How long a test waits for the bff's answer before failing.
const DEADLINE: Duration = Duration::from_secs(5);

/// The client address a sign-in is sent from.
const CLIENT: &str = "127.0.0.1:51000";

/// The revision secret of the router: the revision is keyed, and these tests
/// compare one revision with another, never with a literal.
const KEY: [u8; 16] = [7; 16];

/// The limit the manager's writes are given, longer than the read's `TIMEOUT`.
const WRITE_TIMEOUT: Duration = Duration::from_millis(600);

/// How long a call a test stops holds, past both limits: bounded, so a call
/// nobody releases ends the test instead of hanging it.
const BLOCK: Duration = Duration::from_millis(1000);

/// How long a call a test lets land: past the read limit, inside the write's.
const SLOW_CALL_MS: u64 = 250;

/// The body cap of `origin::MAX_BODY`, copied here (it is private to the bff).
const MAX_BODY: usize = 64 * 1024;

/// The timing the fake manager is given per test: a connect or a call that
/// holds for the pause, and a call whose stream breaks after it was handed over.
#[derive(Clone, Default)]
struct Timing {
    connect_pause_ms: Arc<AtomicU64>,
    call_pause_ms: Arc<AtomicU64>,
    call_lost: Arc<AtomicBool>,
}

/// The engine's files, as the manager names them.
const ON: &str = "models.ini";
const RECORD: &str = "model-tags.ini";

/// Two switched-on model profiles, `alpha` and `beta`.
const MODELS: &str =
    "[alpha]\nmodel = /models/alpha.gguf\nn-gpu-layers = 99\n\n[beta]\nmodel = /models/beta.gguf\n";

type Log = Arc<Mutex<Vec<String>>>;
type Principals = Arc<Mutex<Vec<Option<String>>>>;

/// What the fake manager holds and answers. The files are shared by every
/// connect of one app, as the manager's disk is.
#[derive(Clone)]
struct Spec {
    files: Arc<Mutex<Vec<(String, String)>>>,
    /// Names whose read fails (the record the manager cannot read).
    broken: Vec<String>,
    /// What `set_model_profile_tags` answers.
    tags: Result<(), ClientError>,
}

impl Spec {
    fn holding(files: &[(&str, &str)]) -> Spec {
        Spec {
            files: Arc::new(Mutex::new(
                files
                    .iter()
                    .map(|(n, t)| (n.to_string(), t.to_string()))
                    .collect(),
            )),
            broken: Vec::new(),
            tags: Ok(()),
        }
    }

    fn with_tags(mut self, tags: Result<(), ClientError>) -> Spec {
        self.tags = tags;
        self
    }

    fn with_broken(mut self, name: &str) -> Spec {
        self.broken.push(name.to_string());
        self
    }

    /// The text the manager holds under `name`, if any.
    fn text_of(&self, name: &str) -> Option<String> {
        self.files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, t)| t.clone())
    }
}

/// A manager answering from `spec` and logging every call it is asked.
struct FakeManager {
    spec: Spec,
    log: Log,
    timing: Timing,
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
    /// The model file's origin row: none, so the read answers `origin: null`
    /// (CM6; the origin itself is pinned in `model_profile_origin.rs`).
    fn model_origin(
        &self,
        profile: &str,
    ) -> Result<Option<pai_core::client::ModelOrigin>, ClientError> {
        let _ = profile;
        Ok(None)
    }
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec![])
    }
    fn status(&self, _id: &str) -> Result<pai_core::client::InstanceState, ClientError> {
        Ok(pai_core::client::InstanceState::Inactive)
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
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        self.record(format!("read {name}"));
        if self.spec.broken.iter().any(|b| b == name) {
            return Err(ClientError::Other("the record cannot be read".into()));
        }
        Ok(self.spec.text_of(name).map(|text| ManagerFile {
            text,
            withheld: false,
        }))
    }
    fn write_file(&self, _name: &str, _contents: &str, _keep: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn instances(&self) -> Result<Vec<pai_core::client::InstanceInfo>, ClientError> {
        Ok(vec![])
    }
    fn instance_profiles(&self) -> Result<Vec<pai_core::client::InstanceProfileInfo>, ClientError> {
        Ok(vec![])
    }
    /// Keeps the record as the manager writes it: the section's `Tags` set,
    /// removed for an empty list, every other byte kept.
    fn set_model_profile_tags(&self, profile: &str, tags: &[String]) -> Result<(), ClientError> {
        self.record(format!("set_model_profile_tags {profile} {tags:?}"));
        let pause = self.timing.call_pause_ms.load(Ordering::SeqCst);
        if pause > 0 {
            std::thread::sleep(Duration::from_millis(pause));
        }
        if self.timing.call_lost.load(Ordering::SeqCst) {
            return Err(ClientError::Unavailable);
        }
        self.spec.tags.clone()?;
        let mut files = self.spec.files.lock().unwrap_or_else(|e| e.into_inner());
        let held = files.iter().position(|(n, _)| n == RECORD);
        let before = held.map(|i| files[i].1.clone()).unwrap_or_default();
        let after = model_tags::set(&before, profile, tags);
        match held {
            Some(i) => files[i].1 = after,
            None => files.push((RECORD.to_string(), after)),
        }
        Ok(())
    }
}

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

/// A router over a manager built per connect by `make`, with the call log,
/// the connects and the principal of each.
struct App {
    router: Router,
    log: Log,
    connects: Arc<AtomicUsize>,
    principals: Principals,
}

fn app(spec: Spec) -> App {
    app_timed(spec, Timing::default())
}

/// The app over a manager that holds its connects and calls as `timing` says,
/// under the write's limit `WRITE_TIMEOUT` and the read's `TIMEOUT`.
fn app_timed(spec: Spec, timing: Timing) -> App {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let principals = Principals::default();
    let connect: Connect = {
        let (l, connects, principals, timing) = (
            log.clone(),
            connects.clone(),
            principals.clone(),
            timing.clone(),
        );
        Arc::new(move |principal: Option<&str>| {
            connects.fetch_add(1, Ordering::SeqCst);
            principals
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(principal.map(str::to_string));
            let pause = timing.connect_pause_ms.load(Ordering::SeqCst);
            if pause > 0 {
                std::thread::sleep(Duration::from_millis(pause));
            }
            Ok(Box::new(FakeManager {
                spec: spec.clone(),
                log: l.clone(),
                timing: timing.clone(),
            }) as Client)
        })
    };
    let router = pai_bff::router_with_session_and_write_timeout(
        hermetic::wrap(connect),
        TIMEOUT,
        WRITE_TIMEOUT,
        Arc::new(FakeAuth),
        Arc::new(Instant::now),
        KEY,
    );
    App {
        router,
        log,
        connects,
        principals,
    }
}

/// The app whose connect answers `make`'s result: a connect that fails is
/// the manager that cannot be reached.
fn app_connecting(
    make: impl Fn(&Log) -> Result<Client, ClientError> + Send + Sync + 'static,
) -> App {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let principals = Principals::default();
    let connect: Connect = {
        let (l, connects, principals) = (log.clone(), connects.clone(), principals.clone());
        Arc::new(move |principal: Option<&str>| {
            connects.fetch_add(1, Ordering::SeqCst);
            principals
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(principal.map(str::to_string));
            make(&l)
        })
    };
    let router = pai_bff::router_with_session(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        Arc::new(Instant::now),
        KEY,
    );
    App {
        router,
        log,
        connects,
        principals,
    }
}

/// The app whose manager cannot be reached at all.
fn app_unreachable() -> App {
    app_connecting(|_| Err(ClientError::Unavailable))
}

struct Reply {
    status: StatusCode,
    headers: Vec<(String, String)>,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {:?}", self.body))
    }

    fn assert_error(&self, status: StatusCode, key: &str) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(
            self.json(),
            json!({ "key": key, "args": [] }),
            "{}",
            self.body
        );
    }

    fn set_cookies(&self) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(n, _)| n == "set-cookie")
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

impl App {
    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn principals(&self) -> Vec<Option<String>> {
        self.principals
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn connects(&self) -> usize {
        self.connects.load(Ordering::SeqCst)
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

    async fn get(&self, uri: &str, cookie: Option<&str>) -> Reply {
        let mut builder = Request::builder().method(Method::GET).uri(uri);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        self.answer(builder.body(Body::empty()).expect("request"), uri)
            .await
    }

    /// `PUT` of `body` as JSON, the tags write's shape.
    async fn put(&self, uri: &str, cookie: Option<&str>, body: &str) -> Reply {
        let mut builder = Request::builder()
            .method(Method::PUT)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        self.answer(
            builder.body(Body::from(body.to_string())).expect("request"),
            uri,
        )
        .await
    }

    async fn answer(&self, request: Request<Body>, uri: &str) -> Reply {
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .unwrap_or_else(|_| panic!("no answer to {uri} within {DEADLINE:?}"))
            .expect("infallible");
        let status = response.status();
        let headers = response
            .headers()
            .iter()
            .map(|(n, v)| {
                (
                    n.as_str().to_string(),
                    String::from_utf8_lossy(v.as_bytes()).to_string(),
                )
            })
            .collect();
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        Reply {
            status,
            headers,
            body: String::from_utf8(bytes.to_vec()).expect("utf-8 body"),
        }
    }
}

/// The row of `id` in a list answer.
fn row<'a>(list: &'a Value, id: &str) -> &'a Value {
    list.as_array()
        .expect("a list of rows")
        .iter()
        .find(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("no row {id} in {list}"))
}

/// The tags a list row or a page document holds, as strings.
fn tags_of(value: &Value) -> Vec<String> {
    value["tags"]
        .as_array()
        .unwrap_or_else(|| panic!("tags is not a list: {value}"))
        .iter()
        .map(|t| t.as_str().expect("a string tag").to_string())
        .collect()
}

// The list.

#[tokio::test]
async fn mt2_a_row_carries_the_tags_of_its_record_section() {
    let app = app(Spec::holding(&[
        (ON, MODELS),
        (RECORD, "[alpha]\nTags = coding,fast\n"),
    ]));
    let cookie = app.sign_in().await;
    let list = app.get("/api/profiles/model", Some(&cookie)).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    let rows = list.json();
    assert_eq!(tags_of(row(&rows, "alpha")), ["coding", "fast"]);
    assert_eq!(tags_of(row(&rows, "beta")), Vec::<String>::new());
}

#[tokio::test]
async fn mt2_a_row_with_no_record_or_no_section_has_an_empty_tags_list() {
    let app = app(Spec::holding(&[(ON, MODELS)]));
    let cookie = app.sign_in().await;
    let list = app.get("/api/profiles/model", Some(&cookie)).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    let rows = list.json();
    for id in ["alpha", "beta"] {
        assert_eq!(row(&rows, id)["tags"], json!([]), "{id}: {rows}");
    }
}

#[tokio::test]
async fn mt2_the_record_section_matches_the_id_in_any_letter_case() {
    let app = app(Spec::holding(&[
        (ON, MODELS),
        (RECORD, "[ALPHA]\nTags = coding\n"),
    ]));
    let cookie = app.sign_in().await;
    let list = app.get("/api/profiles/model", Some(&cookie)).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert_eq!(tags_of(row(&list.json(), "alpha")), ["coding"]);
}

#[tokio::test]
async fn mt2_a_record_the_manager_cannot_read_fails_the_list_and_keeps_the_session() {
    let app = app(Spec::holding(&[(ON, MODELS)]).with_broken(RECORD));
    let cookie = app.sign_in().await;
    let list = app.get("/api/profiles/model", Some(&cookie)).await;
    list.assert_error(StatusCode::BAD_GATEWAY, "client-other");
    let again = app.get("/api/profiles/model", Some(&cookie)).await;
    assert_eq!(
        again.status,
        StatusCode::BAD_GATEWAY,
        "the session lives on, the read fails"
    );
    assert!(
        again.set_cookies().is_empty(),
        "a failed read ends no session: {:?}",
        again.headers
    );
}

// The page document.

#[tokio::test]
async fn mt2_the_page_document_carries_the_tags_of_its_section() {
    let app = app(Spec::holding(&[
        (ON, MODELS),
        (RECORD, "[alpha]\nTags = coding,fast\n"),
    ]));
    let cookie = app.sign_in().await;
    let page = app
        .get("/api/profiles/model/alpha/document", Some(&cookie))
        .await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert_eq!(tags_of(&page.json()), ["coding", "fast"]);
    let bare = app
        .get("/api/profiles/model/beta/document", Some(&cookie))
        .await;
    assert_eq!(tags_of(&bare.json()), Vec::<String>::new());
}

#[tokio::test]
async fn mt2_a_record_the_manager_cannot_read_fails_the_page_read() {
    let app = app(Spec::holding(&[(ON, MODELS)]).with_broken(RECORD));
    let cookie = app.sign_in().await;
    let page = app
        .get("/api/profiles/model/alpha/document", Some(&cookie))
        .await;
    page.assert_error(StatusCode::BAD_GATEWAY, "client-other");
}

#[tokio::test]
async fn mt2_a_tags_save_moves_no_revision() {
    let app = app(Spec::holding(&[(ON, MODELS)]));
    let cookie = app.sign_in().await;
    let before = app
        .get("/api/profiles/model/alpha/document", Some(&cookie))
        .await;
    let revision = before.json()["revision"].clone();
    let saved = app
        .put(
            "/api/profiles/model/alpha/tags",
            Some(&cookie),
            r#"{"tags":["coding"]}"#,
        )
        .await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    let after = app
        .get("/api/profiles/model/alpha/document", Some(&cookie))
        .await;
    assert_eq!(
        tags_of(&after.json()),
        ["coding"],
        "the save shows on the page"
    );
    assert_eq!(
        after.json()["revision"],
        revision,
        "the section's revision stays"
    );
}

// The write.

#[tokio::test]
async fn mt2_a_tags_save_hands_the_list_to_the_manager_as_the_signed_in_user() {
    let app = app(Spec::holding(&[(ON, MODELS)]));
    let cookie = app.sign_in().await;
    let saved = app
        .put(
            "/api/profiles/model/alpha/tags",
            Some(&cookie),
            r#"{"tags":["coding","fast"]}"#,
        )
        .await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    assert_eq!(saved.body, "", "204 carries no body");
    assert!(
        app.calls()
            .contains(&r#"set_model_profile_tags alpha ["coding", "fast"]"#.to_string()),
        "the list arrived: {:?}",
        app.calls()
    );
    assert_eq!(app.principals().last(), Some(&Some("alice".to_string())));
}

#[tokio::test]
async fn mt2_an_empty_list_clears_the_tags() {
    let app = app(Spec::holding(&[
        (ON, MODELS),
        (RECORD, "[alpha]\nTags = coding\n"),
    ]));
    let cookie = app.sign_in().await;
    let saved = app
        .put(
            "/api/profiles/model/alpha/tags",
            Some(&cookie),
            r#"{"tags":[]}"#,
        )
        .await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    assert!(
        app.calls()
            .contains(&"set_model_profile_tags alpha []".to_string()),
        "{:?}",
        app.calls()
    );
    let page = app
        .get("/api/profiles/model/alpha/document", Some(&cookie))
        .await;
    assert_eq!(tags_of(&page.json()), Vec::<String>::new());
}

#[tokio::test]
async fn mt2_a_body_that_is_no_tags_list_is_400_and_the_manager_is_not_asked() {
    let app = app(Spec::holding(&[(ON, MODELS)]));
    let cookie = app.sign_in().await;
    for body in [
        "{}",
        r#"{"tags":"coding"}"#,
        r#"{"tags":[1]}"#,
        r#"{"tags":[null]}"#,
        "not json",
    ] {
        let reply = app
            .put("/api/profiles/model/alpha/tags", Some(&cookie), body)
            .await;
        reply.assert_error(StatusCode::BAD_REQUEST, "tags-malformed");
    }
    assert!(
        app.calls().iter().all(|c| !c.starts_with("set_")),
        "a malformed body reached the manager: {:?}",
        app.calls()
    );
}

#[tokio::test]
async fn mt2_a_tags_save_with_no_session_asks_nothing() {
    let app = app(Spec::holding(&[(ON, MODELS)]));
    let reply = app
        .put(
            "/api/profiles/model/alpha/tags",
            None,
            r#"{"tags":["coding"]}"#,
        )
        .await;
    reply.assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert!(reply.set_cookies().is_empty(), "{:?}", reply.headers);
    assert_eq!(app.connects(), 0, "the manager was connected to");
}

// The manager's refusals and failures.

#[tokio::test]
async fn mt2_a_list_the_manager_refuses_is_422_with_the_tags_field() {
    let app = app(
        Spec::holding(&[(ON, MODELS)]).with_tags(Err(ClientError::Invalid(Refusal {
            key: "server-bad-tags",
            values: vec!["Bad Tag".to_string()],
        }))),
    );
    let cookie = app.sign_in().await;
    let reply = app
        .put(
            "/api/profiles/model/alpha/tags",
            Some(&cookie),
            r#"{"tags":["Bad Tag"]}"#,
        )
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(
        reply.json(),
        json!({ "key": "server-bad-tags", "args": ["Bad Tag"], "field": "tags" }),
        "{}",
        reply.body
    );
    let again = app
        .get("/api/profiles/model/alpha/document", Some(&cookie))
        .await;
    assert_eq!(
        again.status,
        StatusCode::OK,
        "a refused list keeps the session"
    );
}

#[tokio::test]
async fn mt2_a_profile_the_manager_does_not_hold_is_404() {
    let app = app(
        Spec::holding(&[(ON, MODELS)]).with_tags(Err(ClientError::Invalid(Refusal {
            key: "no-model-profile-named",
            values: vec!["gamma".to_string()],
        }))),
    );
    let cookie = app.sign_in().await;
    let reply = app
        .put(
            "/api/profiles/model/gamma/tags",
            Some(&cookie),
            r#"{"tags":["coding"]}"#,
        )
        .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
    assert_eq!(
        reply.json()["key"],
        "no-model-profile-named",
        "{}",
        reply.body
    );
}

#[tokio::test]
async fn mt2_a_refusal_of_the_signed_in_user_ends_the_session() {
    let app = app(Spec::holding(&[(ON, MODELS)]).with_tags(Err(ClientError::NotAuthorized)));
    let cookie = app.sign_in().await;
    let reply = app
        .put(
            "/api/profiles/model/alpha/tags",
            Some(&cookie),
            r#"{"tags":["coding"]}"#,
        )
        .await;
    reply.assert_error(StatusCode::FORBIDDEN, "session-not-administrator");
    let after = app.get("/api/profiles/model", Some(&cookie)).await;
    after.assert_error(StatusCode::UNAUTHORIZED, "session-required");
}

#[tokio::test]
async fn mt2_no_manager_is_503() {
    let app = app_unreachable();
    let cookie = app.sign_in().await;
    let reply = app
        .put(
            "/api/profiles/model/alpha/tags",
            Some(&cookie),
            r#"{"tags":["coding"]}"#,
        )
        .await;
    reply.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable");
}

#[tokio::test]
async fn mt2_any_other_manager_failure_is_502_and_keeps_the_session() {
    let app = app(Spec::holding(&[(ON, MODELS)])
        .with_tags(Err(ClientError::Other("the record is not writable".into()))));
    let cookie = app.sign_in().await;
    let reply = app
        .put(
            "/api/profiles/model/alpha/tags",
            Some(&cookie),
            r#"{"tags":["coding"]}"#,
        )
        .await;
    reply.assert_error(StatusCode::BAD_GATEWAY, "client-other");
    let after = app.get("/api/profiles/model", Some(&cookie)).await;
    assert_eq!(after.status, StatusCode::OK, "the session lives on");
}

// The write's limits and the body cap.

/// A body over the cap is the extractor's 413, answered before the manager is
/// connected to.
#[tokio::test]
async fn mt2_a_body_over_the_cap_is_413_and_the_manager_is_not_asked() {
    let app = app(Spec::holding(&[(ON, MODELS)]));
    let cookie = app.sign_in().await;
    let filler = "x".repeat(MAX_BODY + 1 - r#"{"tags":[""]}"#.len());
    let body = format!(r#"{{"tags":["{filler}"]}}"#);
    assert_eq!(body.len(), MAX_BODY + 1, "the body is one over the cap");
    let reply = app
        .put("/api/profiles/model/alpha/tags", Some(&cookie), &body)
        .await;
    reply.assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload-too-large");
    assert_eq!(app.connects(), 0, "the manager was connected to");
}

/// The write the manager holds past the write's limit, after it was handed
/// over: 504 `client-timeout`, the session lives, the log proves the call came.
#[tokio::test]
async fn mt2_a_write_the_manager_holds_past_the_write_limit_is_504() {
    let timing = Timing::default();
    let app = app_timed(Spec::holding(&[(ON, MODELS)]), timing.clone());
    let cookie = app.sign_in().await;
    timing
        .call_pause_ms
        .store(BLOCK.as_millis() as u64, Ordering::SeqCst);
    let reply = app
        .put(
            "/api/profiles/model/alpha/tags",
            Some(&cookie),
            r#"{"tags":["coding"]}"#,
        )
        .await;
    reply.assert_error(StatusCode::GATEWAY_TIMEOUT, "client-timeout");
    assert_eq!(
        app.calls(),
        vec![r#"set_model_profile_tags alpha ["coding"]"#.to_string()],
        "the call the manager received"
    );
    assert_eq!(app.connects(), 1, "one connect, the write's own");
    let after = app.get("/api/profiles/model", Some(&cookie)).await;
    assert_eq!(after.status, StatusCode::OK, "the session lives on");
}

/// The stream dies after the list was handed over: the outcome is unknown, so
/// 504 `client-timeout`, not 503.
#[tokio::test]
async fn mt2_a_stream_that_dies_after_the_hand_over_is_504() {
    let timing = Timing::default();
    let app = app_timed(Spec::holding(&[(ON, MODELS)]), timing.clone());
    let cookie = app.sign_in().await;
    timing.call_lost.store(true, Ordering::SeqCst);
    let reply = app
        .put(
            "/api/profiles/model/alpha/tags",
            Some(&cookie),
            r#"{"tags":["coding"]}"#,
        )
        .await;
    reply.assert_error(StatusCode::GATEWAY_TIMEOUT, "client-timeout");
    assert_eq!(
        app.calls(),
        vec![r#"set_model_profile_tags alpha ["coding"]"#.to_string()],
        "the call the manager took and lost"
    );
}

/// The session is read before the body: a body nothing can be made of, with no
/// session, is 401 and not 400, and the manager is not asked.
#[tokio::test]
async fn mt2_a_malformed_body_with_no_session_is_401() {
    let app = app(Spec::holding(&[(ON, MODELS)]));
    let reply = app
        .put("/api/profiles/model/alpha/tags", None, "not json")
        .await;
    reply.assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert_eq!(app.connects(), 0, "the manager was connected to");
}

/// The connect that does not return inside the write's limit: nothing was
/// handed over, so 503 `client-unavailable` and the manager is never asked.
#[tokio::test]
async fn mt2_a_connect_that_never_returns_is_503_and_nothing_is_asked() {
    let timing = Timing::default();
    let app = app_timed(Spec::holding(&[(ON, MODELS)]), timing.clone());
    let cookie = app.sign_in().await;
    timing
        .connect_pause_ms
        .store(BLOCK.as_millis() as u64, Ordering::SeqCst);
    let reply = app
        .put(
            "/api/profiles/model/alpha/tags",
            Some(&cookie),
            r#"{"tags":["coding"]}"#,
        )
        .await;
    reply.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable");
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

/// A write the manager answers inside the write's limit, though past the
/// read's, is 204: the tags write runs under the write's limit.
#[tokio::test]
async fn mt2_a_write_past_the_read_limit_inside_the_write_limit_is_204() {
    let timing = Timing::default();
    let app = app_timed(Spec::holding(&[(ON, MODELS)]), timing.clone());
    let cookie = app.sign_in().await;
    timing.call_pause_ms.store(SLOW_CALL_MS, Ordering::SeqCst);
    let reply = app
        .put(
            "/api/profiles/model/alpha/tags",
            Some(&cookie),
            r#"{"tags":["coding"]}"#,
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}
