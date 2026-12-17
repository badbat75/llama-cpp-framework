//! S20b-3: the instance profile pool's create, `POST /api/profiles/instance`,
//! carrying its selection, through `pai_bff::router_with_session_and_write_timeout`
//! with a fake manager client and a fake authenticator, never the real bus,
//! pipe, PAM or LogonUser.
//!
//! The contract (`ARCHITECTURE.md` "The instance profile copy carries the chosen
//! model profiles", sections (3) and (4), the S20b-3 slice):
//! - The create body gains `carry`, an optional array of model profile ids, only
//!   with `from`. Absent: today's call (the copy form rides
//!   `copy_instance_profile`, the named form `create_instance_profile_named`),
//!   pinned here for the copy form and by the family's own tests for the named
//!   one. Present: the handler calls the carrying method of the body's form,
//!   the list as given: the explicit-id body `copy_instance_profile_carrying`,
//!   the named (drawn-id) body `create_instance_profile_named_carrying`,
//!   answering the drawn id.
//! - An empty array, a non-array, a non-string element, or `carry` without
//!   `from` is 400 `instance-profile-malformed`, the manager not asked.
//! - The manager's refusals on this route: `no-instance-profile-model`
//!   `[from, model]` is 422 marking the `carry` field; `NoInstanceProfile` is
//!   422 `no-instance-profile-named` marking `from`, and the taken target the
//!   create's 409 marking `id`, as today.
//! - The in-use flag is client-side and never a wire field (the settled
//!   choice): a flag-shaped body key changes nothing about the ride.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::checks::Refusal;
use pai_core::client::{ClientError, ManagerClient};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

/// How long the bff waits for the manager in these tests.
const TIMEOUT: Duration = Duration::from_millis(200);

/// How long a test waits for the bff's answer before failing.
const DEADLINE: Duration = Duration::from_secs(5);

/// The client address a sign-in is sent from (the lockout counters key on it).
const CLIENT: &str = "127.0.0.1:52001";

/// The revision secret these routers are built with.
const REVISION_KEY: [u8; 16] = [0; 16];

/// The id a named create draws.
const DRAWN: &str = "0a1b2c3d";

/// The log of the manager's calls.
type Log = Arc<Mutex<Vec<String>>>;

/// What the fake manager answers on the create's verbs.
#[derive(Clone)]
struct Fixture {
    /// What `copy_instance_profile` answers.
    copy: Result<(), ClientError>,
    /// What `copy_instance_profile_carrying` answers.
    copy_carry: Result<(), ClientError>,
    /// What `create_instance_profile_named` answers.
    create_named: Result<String, ClientError>,
    /// What `create_instance_profile_named_carrying` answers.
    create_named_carrying: Result<String, ClientError>,
}

impl Default for Fixture {
    fn default() -> Fixture {
        Fixture {
            copy: Ok(()),
            copy_carry: Ok(()),
            create_named: Ok(DRAWN.to_string()),
            create_named_carrying: Ok(DRAWN.to_string()),
        }
    }
}

/// A manager that answers from a [`Fixture`] and logs every call
/// (`copy-instance-profile <from> <p>`,
/// `copy-instance-profile-carrying <from> <p> <carry>`,
/// `create-named <name> server=<sp> from=<from>`,
/// `create-named-carrying <name> server=<sp> from=<from> carry=<carry>`).
struct FakeManager {
    fixture: Fixture,
    log: Log,
    /// The principal this connect was handed.
    principal: Option<String>,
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
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Err(ClientError::Other("the create asked no list".into()))
    }
    fn status(&self, _id: &str) -> Result<pai_core::client::InstanceState, ClientError> {
        Err(ClientError::Other("the create asked no status".into()))
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Other("the create asked no start".into()))
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Other("the create asked no stop".into()))
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Other("the create asked no restart".into()))
    }
    fn read_file(&self, _name: &str) -> Result<Option<pai_core::client::ManagerFile>, ClientError> {
        Err(ClientError::Other("the create asked no read".into()))
    }
    fn write_file(
        &self,
        _name: &str,
        _contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), ClientError> {
        Err(ClientError::Other("the create asked no write".into()))
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Err(ClientError::Other("the create asked no boot".into()))
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Err(ClientError::Other("the create asked no boot".into()))
    }
    fn create_instance_profile(
        &self,
        profile: &str,
        server_profile: &str,
    ) -> Result<(), ClientError> {
        self.record(format!("create-profile {profile} {server_profile}"));
        Ok(())
    }
    fn copy_instance_profile(&self, from: &str, profile: &str) -> Result<(), ClientError> {
        self.record(format!("copy-instance-profile {from} {profile}"));
        self.fixture.copy.clone()
    }
    fn copy_instance_profile_carrying(
        &self,
        from: &str,
        profile: &str,
        carry: &[&str],
    ) -> Result<(), ClientError> {
        self.record(format!(
            "copy-instance-profile-carrying {from} {profile} {}",
            carry.join(",")
        ));
        self.fixture.copy_carry.clone()
    }
    fn create_instance_profile_named(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
    ) -> Result<String, ClientError> {
        self.record(format!(
            "create-named {name} server={server_profile} from={from}"
        ));
        self.fixture.create_named.clone()
    }
    fn create_instance_profile_named_carrying(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
        carry: &[&str],
    ) -> Result<String, ClientError> {
        self.record(format!(
            "create-named-carrying {name} server={server_profile} from={from} carry={}",
            carry.join(",")
        ));
        self.fixture.create_named_carrying.clone()
    }
}

/// A connect that counts the calls and hands out `make(principal)` each time.
fn connect_logging(
    count: &Arc<AtomicUsize>,
    make: impl Fn(Option<&str>) -> Result<Client, ClientError> + Send + Sync + 'static,
) -> Connect {
    let count = count.clone();
    Arc::new(move |principal: Option<&str>| {
        count.fetch_add(1, Ordering::SeqCst);
        make(principal)
    })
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

    /// An error answer: its status, and `{"key": key, "args": args}` as JSON,
    /// with no `field`. A route the bff does not route answers a bare 404 with
    /// an empty body, so every one of these is red, not accidentally green.
    fn assert_error(&self, status: StatusCode, key: &str, args: &[&str]) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(
            self.json(),
            json!({ "key": key, "args": args }),
            "{}",
            self.body
        );
    }

    /// An error answer with the `field` the form marks.
    fn assert_error_field(&self, status: StatusCode, key: &str, args: &[&str], field: &str) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(
            self.json(),
            json!({ "key": key, "args": args, "field": field }),
            "{}",
            self.body
        );
    }

    /// A body nothing can be made of: 400, refused as a malformed body.
    fn assert_malformed(&self) {
        assert_eq!(self.status, StatusCode::BAD_REQUEST, "{}", self.body);
        let doc = self.json();
        let key = doc["key"].as_str().unwrap_or_default();
        assert!(
            key.ends_with("-malformed"),
            "not a body refusal: {}",
            self.body
        );
        assert_eq!(doc["args"], json!([]), "{}", self.body);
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

/// The time the session routes read.
struct FakeClock(Arc<Mutex<Instant>>);

impl FakeClock {
    fn new() -> FakeClock {
        FakeClock(Arc::new(Mutex::new(Instant::now())))
    }

    fn clock(&self) -> pai_bff::session::Clock {
        let now = self.0.clone();
        Arc::new(move || *now.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// The app whose manager answers from `fixture`; the fake is built again at
/// every connect.
fn app_for(fixture: Fixture) -> App {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let l = log.clone();
    let shared = fixture.clone();
    let connect = connect_logging(&connects, move |principal| {
        l.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("as {}", principal.unwrap_or("-")));
        let mut manager = FakeManager {
            fixture: shared.clone(),
            log: l.clone(),
            principal: None,
        };
        manager.principal = principal.map(str::to_string);
        Ok(Box::new(manager) as Client)
    });
    let clock = FakeClock::new();
    App {
        router: pai_bff::router_with_session_and_write_timeout(
            hermetic::wrap(connect),
            TIMEOUT,
            TIMEOUT,
            Arc::new(FakeAuth),
            clock.clock(),
            REVISION_KEY,
        ),
        log,
        connects,
    }
}

/// A router over a fake manager and a fake authenticator, with the log of the
/// manager's calls and the count of connects.
struct App {
    router: Router,
    log: Log,
    connects: Arc<AtomicUsize>,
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

    /// No call starts with `prefix`.
    fn assert_no_call(&self, prefix: &str, what: &str) {
        assert!(
            !self.calls().iter().any(|c| c.starts_with(prefix)),
            "{what}: {:?}",
            self.calls()
        );
    }

    /// The one call starting with `prefix`, as recorded.
    fn only_call(&self, prefix: &str) -> String {
        let calls = self.calls();
        let found: Vec<&String> = calls.iter().filter(|c| c.starts_with(prefix)).collect();
        assert!(!found.is_empty(), "no call {prefix:?}: {calls:?}");
        assert_eq!(found.len(), 1, "more than one call {prefix:?}: {calls:?}");
        found.into_iter().next().expect("one call").clone()
    }

    /// The principal of the one call starting with `prefix`: `None` for the
    /// bff's own account. The pool's verbs are the manager's `As` methods, so a
    /// write asked as the bff itself is a manager that checks no group.
    fn actor_of(&self, prefix: &str) -> Option<String> {
        let log = self.calls();
        let mut actor: Option<String> = None;
        let mut found: Vec<Option<String>> = Vec::new();
        for line in &log {
            if let Some(rest) = line.strip_prefix("as ") {
                actor = (rest != "-").then(|| rest.to_string());
            } else if line.starts_with(prefix) {
                found.push(actor.clone());
            }
        }
        assert!(!found.is_empty(), "no call {prefix:?}: {log:?}");
        assert_eq!(found.len(), 1, "more than one call {prefix:?}: {log:?}");
        found.into_iter().next().expect("one call")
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

    /// Sign in and `POST /api/profiles/instance` with `body`.
    async fn create(&self, body: &str) -> Reply {
        let cookie = self.sign_in().await;
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/api/profiles/instance")
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("request");
        request
            .extensions_mut()
            .insert(ConnectInfo(CLIENT.parse::<SocketAddr>().expect("address")));
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("create answered in time")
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

// ── The rides: each body form calls its carrying method ──────────────────

/// (3): the explicit-id body with `carry` rides
/// `copy_instance_profile_carrying` with the list as given, the body's own
/// order, as the signed-in user, answering the create's 201 `{"id"}`; no plain
/// copy and no create is asked.
#[tokio::test]
async fn s20b3_the_explicit_id_form_with_carry_rides_the_carrying_copy() {
    let app = app_for(Fixture::default());
    let reply = app
        .create(r#"{"id": "gamma", "from": "alpha", "carry": ["alpha2", "alpha1"]}"#)
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "id": "gamma" }), "{}", reply.body);
    assert_eq!(
        app.only_call("copy-instance-profile-carrying"),
        "copy-instance-profile-carrying alpha gamma alpha2,alpha1",
        "the list rides as the body gave it: {:?}",
        app.calls()
    );
    assert_eq!(
        app.actor_of("copy-instance-profile-carrying"),
        Some("alice".to_string()),
        "the carrying copy is asked as the signed-in user"
    );
    app.assert_no_call(
        "copy-instance-profile ",
        "the carrying verb replaces the plain copy",
    );
    app.assert_no_call("create-named ", "no named create");
    app.assert_no_call("create-profile", "no plain create");
}

/// (3), absent carry: the explicit-id body without `carry` rides
/// `copy_instance_profile` as today. Day-one green guard: today's behaviour,
/// pinned so the coder's change cannot move it.
#[tokio::test]
async fn s20b3_without_carry_the_explicit_id_form_rides_today_s_copy() {
    let app = app_for(Fixture::default());
    let reply = app.create(r#"{"id": "gamma", "from": "alpha"}"#).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "id": "gamma" }), "{}", reply.body);
    assert_eq!(
        app.only_call("copy-instance-profile "),
        "copy-instance-profile alpha gamma"
    );
    app.assert_no_call(
        "copy-instance-profile-carrying",
        "no carrying verb without a list",
    );
}

/// (3): the named body with `carry` rides
/// `create_instance_profile_named_carrying` with the list as given and answers
/// the drawn id, 201 `{"id"}`; no plain named create is asked.
#[tokio::test]
async fn s20b3_the_named_form_with_carry_rides_the_carrying_create() {
    let app = app_for(Fixture::default());
    let reply = app
        .create(r#"{"name": "Gamma box", "from": "alpha", "carry": ["alpha2", "alpha1"]}"#)
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "id": DRAWN }), "{}", reply.body);
    assert_eq!(
        app.only_call("create-named-carrying"),
        "create-named-carrying Gamma box server= from=alpha carry=alpha2,alpha1",
        "the list rides as the body gave it: {:?}",
        app.calls()
    );
    assert_eq!(
        app.actor_of("create-named-carrying"),
        Some("alice".to_string()),
        "the carrying create is asked as the signed-in user"
    );
    app.assert_no_call(
        "create-named ",
        "the carrying verb replaces the plain create",
    );
}

// ── The four malformed bodies, the manager not asked ─────────────────────

/// (3): `carry` that is not an array is 400 `instance-profile-malformed`, the
/// manager not connected to.
#[tokio::test]
async fn s20b3_a_carry_that_is_not_an_array_is_400() {
    let app = app_for(Fixture::default());
    let reply = app
        .create(r#"{"id": "gamma", "from": "alpha", "carry": "alpha1"}"#)
        .await;
    reply.assert_malformed();
    app.assert_asked_nothing("a carry that is not an array");
}

/// (3): a `carry` element that is not a string is 400
/// `instance-profile-malformed`, the manager not connected to.
#[tokio::test]
async fn s20b3_a_carry_element_that_is_not_a_string_is_400() {
    let app = app_for(Fixture::default());
    let reply = app
        .create(r#"{"id": "gamma", "from": "alpha", "carry": [7]}"#)
        .await;
    reply.assert_malformed();
    app.assert_asked_nothing("a carry element that is not a string");
}

/// (3): an empty `carry` array is 400 `instance-profile-malformed`, the
/// manager not connected to (the verb's own `instance-profile-empty-carry` is
/// for direct callers, (4) check 3).
#[tokio::test]
async fn s20b3_an_empty_carry_is_400() {
    let app = app_for(Fixture::default());
    let reply = app
        .create(r#"{"id": "gamma", "from": "alpha", "carry": []}"#)
        .await;
    reply.assert_malformed();
    app.assert_asked_nothing("an empty carry");
}

/// (3): `carry` without `from` is 400 `instance-profile-malformed`, the
/// manager not connected to: the list rides only with a source to carry from.
#[tokio::test]
async fn s20b3_a_carry_without_from_is_400() {
    let app = app_for(Fixture::default());
    let reply = app
        .create(r#"{"id": "gamma", "server": "big", "carry": ["alpha1"]}"#)
        .await;
    reply.assert_malformed();
    app.assert_asked_nothing("a carry without from");
}

// ── The manager's refusals on this route ─────────────────────────────────

/// (4) check 4: a carry id the source does not list is
/// `no-instance-profile-model` `[from, model]`, 422 marking the `carry` field.
#[tokio::test]
async fn s20b3_a_carry_id_the_source_does_not_list_is_422_on_the_carry_field() {
    let app = app_for(Fixture {
        copy_carry: Err(ClientError::Invalid(Refusal {
            key: "no-instance-profile-model",
            values: vec!["alpha".to_string(), "ghost".to_string()],
        })),
        ..Fixture::default()
    });
    let reply = app
        .create(r#"{"id": "gamma", "from": "alpha", "carry": ["ghost"]}"#)
        .await;
    reply.assert_error_field(
        StatusCode::UNPROCESSABLE_ENTITY,
        "no-instance-profile-model",
        &["alpha", "ghost"],
        "carry",
    );
}

/// (4) check 4, on the named carrying create: a carry id the source does not
/// list rides `copy_failure`'s mapping, 422 `no-instance-profile-model`
/// `[from, model]` marking the `carry` field, not the pool's 404 write failure.
#[tokio::test]
async fn s20b3_the_named_carrying_create_refusal_422_on_the_carry_field() {
    let app = app_for(Fixture {
        create_named_carrying: Err(ClientError::Invalid(Refusal {
            key: "no-instance-profile-model",
            values: vec!["alpha".to_string(), "ghost".to_string()],
        })),
        ..Fixture::default()
    });
    let reply = app
        .create(r#"{"name": "Gamma box", "from": "alpha", "carry": ["ghost"]}"#)
        .await;
    reply.assert_error_field(
        StatusCode::UNPROCESSABLE_ENTITY,
        "no-instance-profile-model",
        &["alpha", "ghost"],
        "carry",
    );
}

/// (4) check 3: the verb's own `instance-profile-empty-carry` refusal keeps
/// the manager's key at 422 with its args and no field (the record gives it no
/// mapping of its own, so the pool's generic keyed refusal answers it).
#[tokio::test]
async fn s20b3_the_manager_s_empty_carry_refusal_keeps_its_key_at_422() {
    let app = app_for(Fixture {
        copy_carry: Err(ClientError::Invalid(Refusal {
            key: "instance-profile-empty-carry",
            values: Vec::new(),
        })),
        ..Fixture::default()
    });
    let reply = app
        .create(r#"{"id": "gamma", "from": "alpha", "carry": ["alpha1"]}"#)
        .await;
    reply.assert_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        "instance-profile-empty-carry",
        &[],
    );
}

/// (4) check 2, as today: a source the pool has no section for is
/// `NoInstanceProfile`, 422 `no-instance-profile-named` marking the `from`
/// field, on the carrying copy too.
#[tokio::test]
async fn s20b3_a_source_the_carrying_copy_has_not_is_422_on_the_from_field() {
    let app = app_for(Fixture {
        copy_carry: Err(ClientError::NoInstanceProfile("gone".into())),
        ..Fixture::default()
    });
    let reply = app
        .create(r#"{"id": "gamma", "from": "gone", "carry": ["alpha1"]}"#)
        .await;
    reply.assert_error_field(
        StatusCode::UNPROCESSABLE_ENTITY,
        "no-instance-profile-named",
        &["gone"],
        "from",
    );
}

/// The target mapping is unchanged on the carrying copy: a name the pool has
/// is the create's 409 `instance-profile-name-taken` marking the `id` field.
#[tokio::test]
async fn s20b3_a_taken_target_on_the_carrying_copy_is_409_on_the_id_field() {
    let app = app_for(Fixture {
        copy_carry: Err(ClientError::InstanceProfileExists("beta".into())),
        ..Fixture::default()
    });
    let reply = app
        .create(r#"{"id": "beta", "from": "alpha", "carry": ["alpha1"]}"#)
        .await;
    reply.assert_error_field(
        StatusCode::CONFLICT,
        "instance-profile-name-taken",
        &["beta"],
        "id",
    );
}

// ── The flag is no wire field ────────────────────────────────────────────

/// (2), the settled choice: the in-use flag is client-side and never a wire
/// field. A flag-shaped body key beside a valid carry changes nothing about
/// the ride: the same carrying call with the same list.
#[tokio::test]
async fn s20b3_the_hide_flag_is_no_wire_field_and_changes_no_ride() {
    let app = app_for(Fixture::default());
    let reply = app
        .create(r#"{"id": "gamma", "from": "alpha", "carry": ["alpha1"], "hideInUse": true}"#)
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(
        app.only_call("copy-instance-profile-carrying"),
        "copy-instance-profile-carrying alpha gamma alpha1",
        "the flag key changes nothing about the ride: {:?}",
        app.calls()
    );
}
