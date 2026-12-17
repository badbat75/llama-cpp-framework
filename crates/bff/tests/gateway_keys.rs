//! `GET|POST /api/gateway/keys` and `DELETE /api/gateway/keys/{id}` (GK1,
//! ARCHITECTURE.md "Gateway keys from Settings > Gateway"): the gateway's API
//! keys listed, created and deleted as the signed-in user, through
//! `pai_bff::router_with_session` with a fake manager and a fake authenticator,
//! never the bus, pipe or PAM.
//!
//! The contract:
//! - a session is needed on every route: with none, 401 `session-required` and
//!   the manager is not connected to;
//! - each route connects as the signed-in user (`connect(Some(user))`);
//! - the list answers 200 `{keys: [{id, name, created, createdBy}]}` with
//!   `Cache-Control: no-store`, and no hash field;
//! - the create answers 201 `{id, key}` with `Cache-Control: no-store`; the key
//!   text is in the body and nowhere else; a manager reply that is no key is 502
//!   `client-other` with no key text;
//! - the delete answers 204;
//! - a body that is not `{"name": <text>}` is 400 `gateway-key-malformed` and an
//!   `{id}` that is not 8 lowercase hex is 404 `api-key-unknown`, both with the
//!   manager not asked;
//! - the manager's refusals: `api-key-name-invalid` 422 with field `name`,
//!   `api-keys-full` 409 with `64`, `api-key-unknown` 404,
//!   `api-key-record-invalid` 502, `api-key-no-random` 503 (the key texts are
//!   the manager's, `checks.rs`);
//! - the manager's `NotAuthorized` is 403 `session-not-administrator` and the
//!   session ends;
//! - a create the manager does not answer in time is 504 `client-timeout`, and
//!   the manager was asked exactly once (no retry).
//!
//! The fake implements the three key verbs (`create_api_key`, `list_api_keys`,
//! `delete_api_key`) itself: the trait's defaults answer `Other`.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::api_keys::{generate, Key};
use pai_core::checks::Refusal;
use pai_core::client::{
    ApiKeyInfo, ClientError, InstanceInfo, InstanceState, ManagerClient, ManagerFile,
};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(200);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:51013";
const REVISION_KEY: [u8; 16] = [0; 16];
const KEY_ID: &str = "0a1b2c3d";
const SECRET: [u8; 32] = [7; 32];

type Log = Arc<Mutex<Vec<String>>>;
type Principals = Arc<Mutex<Vec<Option<String>>>>;
type Answer = Arc<Mutex<Option<ClientError>>>;
type Rows = Arc<Mutex<Vec<ApiKeyInfo>>>;

/// The fake manager's three key verbs. `refuse` answers every one of them
/// with the error it holds, when it holds one.
struct FakeManager {
    log: Log,
    refuse: Answer,
    rows: Rows,
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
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
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn write_file(&self, _n: &str, _c: &str, _k: bool) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn set_boot_enabled(&self, _id: &str, _e: bool) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn authenticate(&self, _u: &str, _p: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }

    fn create_api_key(&self, name: &str) -> Result<Key, ClientError> {
        self.log_call(format!("create|{name}"));
        if let Some(err) = self.refusal() {
            return Err(err);
        }
        Ok(generate(KEY_ID, &SECRET))
    }
    fn list_api_keys(&self) -> Result<Vec<ApiKeyInfo>, ClientError> {
        self.log_call("list".to_string());
        if let Some(err) = self.refusal() {
            return Err(err);
        }
        Ok(self.rows.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }
    fn delete_api_key(&self, id: &str) -> Result<(), ClientError> {
        self.log_call(format!("delete|{id}"));
        if let Some(err) = self.refusal() {
            return Err(err);
        }
        Ok(())
    }
}

impl FakeManager {
    fn log_call(&self, call: String) {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
    }
    fn refusal(&self) -> Option<ClientError> {
        self.refuse
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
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

struct App {
    router: Router,
    log: Log,
    connects: Arc<AtomicUsize>,
    principals: Principals,
    refuse: Answer,
}

fn one_row() -> ApiKeyInfo {
    ApiKeyInfo {
        id: KEY_ID.into(),
        name: "ci-runner".into(),
        created: 1_765_324_800,
        created_by: "alice".into(),
    }
}

fn app() -> App {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let principals: Principals = Arc::new(Mutex::new(Vec::new()));
    let refuse: Answer = Arc::new(Mutex::new(None));
    let rows: Rows = Arc::new(Mutex::new(vec![one_row()]));
    let (l, c, p, r, w) = (
        log.clone(),
        connects.clone(),
        principals.clone(),
        refuse.clone(),
        rows.clone(),
    );
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        p.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(principal.map(str::to_string));
        Ok(Box::new(FakeManager {
            log: l.clone(),
            refuse: r.clone(),
            rows: w.clone(),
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
    App {
        router,
        log,
        connects,
        principals,
        refuse,
    }
}

struct Reply {
    status: StatusCode,
    cache_control: Option<String>,
    /// Every response header value, joined, for "the key text is in no header".
    headers: String,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {:?}", self.body))
    }
    /// The keyed refusal `{key, args, ...}` of a non-2xx answer.
    fn assert_key(&self, status: StatusCode, key: &str) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(self.json()["key"], key, "{}", self.body);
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
    fn refuse_with(&self, answer: ClientError) {
        *self.refuse.lock().unwrap_or_else(|e| e.into_inner()) = Some(answer);
    }
    async fn sign_in(&self) -> String {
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
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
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
    async fn send(
        &self,
        method: Method,
        uri: &str,
        cookie: Option<&str>,
        body: Option<&str>,
    ) -> Reply {
        let mut builder = Request::builder().method(method).uri(uri);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let request = builder
            .body(Body::from(body.unwrap_or("").to_string()))
            .expect("request");
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("answered in time")
            .expect("infallible");
        let status = response.status();
        let cache_control = response
            .headers()
            .get(header::CACHE_CONTROL)
            .map(|v| v.to_str().expect("ascii").to_string());
        let headers = response
            .headers()
            .values()
            .map(|v| v.to_str().unwrap_or("").to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        Reply {
            status,
            cache_control,
            headers,
            body: String::from_utf8_lossy(&bytes).to_string(),
        }
    }
    async fn list(&self, cookie: Option<&str>) -> Reply {
        self.send(Method::GET, "/api/gateway/keys", cookie, None)
            .await
    }
    async fn create(&self, cookie: Option<&str>, body: &str) -> Reply {
        self.send(Method::POST, "/api/gateway/keys", cookie, Some(body))
            .await
    }
    async fn delete(&self, cookie: Option<&str>, id: &str) -> Reply {
        self.send(
            Method::DELETE,
            &format!("/api/gateway/keys/{id}"),
            cookie,
            None,
        )
        .await
    }
}

const NAME: &str = r#"{"name":"ci-runner"}"#;

// ── Failures first ──────────────────────────────────────────────────

/// No session on any of the three routes: 401 `session-required`, and the
/// manager is not connected to.
#[tokio::test]
async fn gateway_keys_need_a_session() {
    let app = app();
    let before = app.connects();
    let replies = [
        app.list(None).await,
        app.create(None, NAME).await,
        app.delete(None, KEY_ID).await,
    ];
    for r in replies {
        r.assert_key(StatusCode::UNAUTHORIZED, "session-required");
    }
    assert_eq!(app.connects(), before, "a route with no session connected");
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

/// A create body that is not `{"name": <text>}` is 400 `gateway-key-malformed`,
/// and the manager is not asked.
#[tokio::test]
async fn gateway_key_create_with_a_bad_body_is_400_and_the_manager_is_not_asked() {
    let app = app();
    let cookie = app.sign_in().await;
    let before = app.connects();
    let bodies = [
        "{}",
        r#"{"name":1}"#,
        r#"{"name":null}"#,
        r#"{"title":"ci"}"#,
        r#"{"name":"ci","extra":true}"#,
        r#""ci-runner""#,
        "not json",
    ];
    for body in bodies {
        let r = app.create(Some(&cookie), body).await;
        r.assert_key(StatusCode::BAD_REQUEST, "gateway-key-malformed");
    }
    assert_eq!(app.connects(), before, "a bad body connected");
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

/// A delete whose `{id}` is not 8 lowercase hex is 404 `api-key-unknown`, and
/// the manager is not asked.
#[tokio::test]
async fn gateway_key_delete_of_an_id_that_is_not_8_lowercase_hex_is_404_and_the_manager_is_not_asked(
) {
    let app = app();
    let cookie = app.sign_in().await;
    let before = app.connects();
    for id in ["XYZ", "0A1B2C3D", "0a1b2c3", "0a1b2c3dd", "0a1b2c3g", "%20"] {
        let r = app.delete(Some(&cookie), id).await;
        r.assert_key(StatusCode::NOT_FOUND, "api-key-unknown");
    }
    assert_eq!(app.connects(), before, "a malformed id connected");
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

/// The manager's `api-key-name-invalid` is 422 with field `name`.
#[tokio::test]
async fn gateway_key_create_with_a_name_the_manager_refuses_is_422_with_the_field() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "api-key-name-invalid",
        values: vec![],
    }));
    let cookie = app.sign_in().await;
    let r = app.create(Some(&cookie), NAME).await;
    r.assert_key(StatusCode::UNPROCESSABLE_ENTITY, "api-key-name-invalid");
    assert_eq!(r.json()["field"], "name", "{}", r.body);
}

/// The manager's `api-keys-full` is 409 with its limit `64` as the argument.
#[tokio::test]
async fn gateway_key_create_when_the_keys_are_full_is_409_with_the_limit() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "api-keys-full",
        values: vec!["64".into()],
    }));
    let cookie = app.sign_in().await;
    let r = app.create(Some(&cookie), NAME).await;
    r.assert_key(StatusCode::CONFLICT, "api-keys-full");
    assert_eq!(r.json()["args"], json!(["64"]), "{}", r.body);
}

/// The manager's `api-key-unknown` on a delete is 404.
#[tokio::test]
async fn gateway_key_delete_of_a_key_the_manager_does_not_know_is_404() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "api-key-unknown",
        values: vec![],
    }));
    let cookie = app.sign_in().await;
    let r = app.delete(Some(&cookie), KEY_ID).await;
    r.assert_key(StatusCode::NOT_FOUND, "api-key-unknown");
}

/// The manager's `api-key-record-invalid` is 502 on the list (the record is
/// broken, every route fails until root repairs it).
#[tokio::test]
async fn gateway_key_list_of_a_broken_record_is_502() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "api-key-record-invalid",
        values: vec!["sha256".into()],
    }));
    let cookie = app.sign_in().await;
    let r = app.list(Some(&cookie)).await;
    r.assert_key(StatusCode::BAD_GATEWAY, "api-key-record-invalid");
}

/// The manager's `api-key-no-random` is 503 on a create.
#[tokio::test]
async fn gateway_key_create_with_no_random_source_is_503() {
    let app = app();
    app.refuse_with(ClientError::Invalid(Refusal {
        key: "api-key-no-random",
        values: vec![],
    }));
    let cookie = app.sign_in().await;
    let r = app.create(Some(&cookie), NAME).await;
    r.assert_key(StatusCode::SERVICE_UNAVAILABLE, "api-key-no-random");
}

/// A create reply that is no key (the client's refusal, which carries no key
/// text) is 502 `client-other`, and no key text is in the body.
#[tokio::test]
async fn gateway_key_create_with_a_reply_that_is_no_key_is_502_with_no_key_text() {
    let app = app();
    app.refuse_with(ClientError::Other(
        "the manager's CreateApiKey reply is not a key".into(),
    ));
    let cookie = app.sign_in().await;
    let r = app.create(Some(&cookie), NAME).await;
    r.assert_key(StatusCode::BAD_GATEWAY, "client-other");
    assert!(!r.body.contains("pai_"), "{}", r.body);
}

/// A manager that refuses the signed-in user (not a `pai` member) is 403
/// `session-not-administrator` on any route, and the session ends.
#[tokio::test]
async fn gateway_key_refused_as_not_administrator_ends_the_session() {
    let app = app();
    app.refuse_with(ClientError::NotAuthorized);
    let cookie = app.sign_in().await;
    let r = app.create(Some(&cookie), NAME).await;
    r.assert_key(StatusCode::FORBIDDEN, "session-not-administrator");
    let after = app.list(Some(&cookie)).await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED, "{}", after.body);
}

/// A create the manager takes but does not answer within the limit is 504
/// `client-timeout`, and the manager was asked exactly once: no retry, so no
/// second key.
#[tokio::test]
async fn gateway_key_create_that_times_out_is_504_and_is_not_retried() {
    let app = app();
    app.refuse_with(ClientError::Unavailable);
    let cookie = app.sign_in().await;
    let before = app.calls().len();
    let r = app.create(Some(&cookie), NAME).await;
    r.assert_key(StatusCode::GATEWAY_TIMEOUT, "client-timeout");
    assert_eq!(
        app.calls()[before..],
        ["create|ci-runner".to_string()],
        "the create was not asked exactly once"
    );
}

// ── The answers ─────────────────────────────────────────────────────

/// A create answers 201 `{id, key}` with `Cache-Control: no-store`, and the
/// manager is asked once with the name.
#[tokio::test]
async fn gateway_key_create_answers_201_with_no_store() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app.create(Some(&cookie), NAME).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
    assert_eq!(r.cache_control.as_deref(), Some("no-store"), "{}", r.body);
    assert_eq!(r.json()["id"], KEY_ID, "{}", r.body);
    assert_eq!(r.json()["key"], generate(KEY_ID, &SECRET).as_str());
    assert_eq!(
        app.calls().last().map(String::as_str),
        Some("create|ci-runner")
    );
}

/// The key text is in the create's body and in no response header; the list
/// that follows carries no text at all.
#[tokio::test]
async fn gateway_key_text_is_in_the_create_body_and_nowhere_else() {
    let app = app();
    let cookie = app.sign_in().await;
    let text = generate(KEY_ID, &SECRET).as_str().to_string();
    let created = app.create(Some(&cookie), NAME).await;
    assert!(created.body.contains(&text), "{}", created.body);
    assert!(!created.headers.contains(&text), "{}", created.headers);
    let listed = app.list(Some(&cookie)).await;
    assert!(!listed.body.contains(&text), "{}", listed.body);
    assert!(!listed.body.contains("pai_"), "{}", listed.body);
}

/// The list answers 200 `{keys: [...]}` with `Cache-Control: no-store`, the
/// rows in the manager's order, each with exactly `id`, `name`, `created` and
/// `createdBy`: no hash field.
#[tokio::test]
async fn gateway_key_list_answers_200_with_no_store_and_no_hash_field() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app.list(Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.cache_control.as_deref(), Some("no-store"), "{}", r.body);
    let keys = r.json()["keys"].clone();
    assert_eq!(
        keys,
        json!([{"id": KEY_ID, "name": "ci-runner", "created": 1_765_324_800i64, "createdBy": "alice"}]),
        "{}",
        r.body
    );
    let row = keys[0].as_object().expect("a row");
    let mut fields: Vec<&str> = row.keys().map(String::as_str).collect();
    fields.sort_unstable();
    assert_eq!(fields, ["created", "createdBy", "id", "name"], "{}", r.body);
    assert!(!r.body.to_lowercase().contains("sha"), "{}", r.body);
}

/// A delete answers 204 and the manager is asked with the id.
#[tokio::test]
async fn gateway_key_delete_answers_204_and_names_the_id() {
    let app = app();
    let cookie = app.sign_in().await;
    let r = app.delete(Some(&cookie), KEY_ID).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert_eq!(
        app.calls().last().map(String::as_str),
        Some("delete|0a1b2c3d")
    );
}

/// Each of the three routes connects as the signed-in user: the fake records
/// the principal of every connect made by the three calls.
#[tokio::test]
async fn gateway_key_routes_connect_as_the_signed_in_user() {
    let app = app();
    let cookie = app.sign_in().await;
    let before = app.principals().len();
    app.list(Some(&cookie)).await;
    app.create(Some(&cookie), NAME).await;
    app.delete(Some(&cookie), KEY_ID).await;
    assert_eq!(
        app.principals()[before..],
        [
            Some("alice".to_string()),
            Some("alice".to_string()),
            Some("alice".to_string()),
        ]
    );
}
