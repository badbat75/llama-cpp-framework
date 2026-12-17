//! PLAN step 17: the instance entry save reads a `null` value as the key's
//! removal, the same rule the model profile's own save already holds
//! (`model_profiles.rs` `parse_body`). The web UI sends a select's cleared
//! state as `null` (brief 26: turning `load-on-startup` off, or restoring a
//! field's default, sends `{...loaded.values, ...changes}`), so
//! `crates/bff/src/instance_pool.rs` `values_of` must drop the `null` keys from
//! the body it hands the manager, an empty entry included, and still refuse
//! (422 `model-profiles-malformed`) any other value that is not a string. The
//! manager's `SetInstanceProfileModel` writes the entry whole, so the keys it
//! is not handed are gone from it.
//!
//! The fake manager lands the text the MANAGER leaves (`write_entry_section` in
//! `crates/manager/src/manager/service.rs`: the entry rewritten where it sits),
//! not the bff's own writer's shape. Every request runs under a deadline.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::{
    Affected, ClientError, InstanceProfileInfo, InstanceState, ManagerClient, ManagerFile,
};
use pai_core::ini;
use pai_core::instance_profiles;
use serde_json::{json, Value};
use std::net::SocketAddr;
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

/// The pool's text, shared so a write the fake lands shows in the next read.
type Pool = Arc<Mutex<String>>;

/// The `(profile, model, values, revision)` of the last entry save handed to
/// the fake.
type Saved = (String, String, Vec<(String, String)>, String);

/// The last entry save the fake landed, `None` before one.
type LastSave = Arc<Mutex<Option<Saved>>>;

/// The manager's calls, in order.
type Log = Arc<Mutex<Vec<String>>>;

/// The pool these tests start from: `alpha` on `default`, with the entry
/// `alpha1` carrying the two keys the page turns one of off.
fn pool() -> String {
    let text = instance_profiles::add_profile("", "alpha", "default");
    instance_profiles::set_entry_keys(
        &text,
        "alpha",
        "alpha1",
        &[
            ("device".to_string(), "cuda0".to_string()),
            ("n-gpu-layers".to_string(), "99".to_string()),
        ],
    )
}

/// The shape of the entry save the MANAGER leaves (`write_entry_section`):
/// the entry `[<p>/<m>]` rewritten where it sits, with exactly the keys sent,
/// every other byte of the file its own.
fn write_entry_in_place(
    text: &str,
    profile: &str,
    model: &str,
    keys: &[(String, String)],
) -> String {
    let section = format!("{profile}/{model}");
    let eol = ini::detect_eol(text);
    let Some(body) = ini::text::section_text(text, &section) else {
        return text.to_string();
    };
    let at = text.find(&body).unwrap_or(0);
    let mut next = text[..at].to_string();
    next.push_str(&format!("[{section}]{eol}"));
    for (key, value) in keys {
        next.push_str(&format!("{key} = {value}{eol}"));
    }
    next.push_str(&text[at + body.len()..]);
    next
}

/// What every re-rendering write answers.
fn affected() -> Affected {
    Affected::default()
}

/// A manager that answers from the pool's text and logs every call. The pool
/// verbs the save reaches are `instance-profile <p>` (the read the revision is
/// hashed from) and `set-entry <p> <m>`.
struct FakeManager {
    pool: Pool,
    last_save: LastSave,
    log: Log,
}

impl FakeManager {
    fn record(&self, call: String) {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
    }

    fn pool(&self) -> String {
        self.pool.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(Vec::new())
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
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        self.record(format!("instance-profile {profile}"));
        let text = self.pool();
        match instance_profiles::parse(&text)
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(profile))
        {
            Some(p) => Ok(InstanceProfileInfo {
                id: p.id,
                server_profile: p.server_profile.unwrap_or_default(),
                entries: p.entries.into_iter().map(|e| e.model).collect(),
                revision: text,
            }),
            None => Err(ClientError::NoInstanceProfile(profile.to_string())),
        }
    }
    fn set_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
        values: &[(String, String)],
        revision: &str,
    ) -> Result<Affected, ClientError> {
        self.record(format!("set-entry {profile} {model}"));
        *self.last_save.lock().unwrap_or_else(|e| e.into_inner()) = Some((
            profile.to_string(),
            model.to_string(),
            values.to_vec(),
            revision.to_string(),
        ));
        let text = write_entry_in_place(&self.pool(), profile, model, values);
        *self.pool.lock().unwrap_or_else(|e| e.into_inner()) = text;
        Ok(affected())
    }
}

/// The authenticator these routers sign in through: any name with the one
/// password.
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

/// The app: a router over the fake manager, with the log and the fixture the
/// fake reads (its shared seams: the pool's text and the last save).
struct App {
    router: Router,
    pool: Pool,
    last_save: LastSave,
    log: Log,
}

/// A router over a fake manager and a fake authenticator, with a clock.
fn app() -> App {
    let pool: Pool = Arc::new(Mutex::new(pool()));
    let last_save: LastSave = Arc::new(Mutex::new(None));
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let shared_pool = pool.clone();
    let shared_save = last_save.clone();
    let shared_log = log.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager {
            pool: shared_pool.clone(),
            last_save: shared_save.clone(),
            log: shared_log.clone(),
        }) as Client)
    });
    let clock: pai_bff::session::Clock = Arc::new(Instant::now);
    let router = pai_bff::router_with_session(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock,
        REVISION_KEY,
    );
    App {
        router,
        pool,
        last_save,
        log,
    }
}

/// A reply: its status and body.
struct Reply {
    status: StatusCode,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {:?}", self.body))
    }

    /// The answer's `revision`, as text (empty when there is none).
    fn revision(&self) -> String {
        self.json()["revision"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    }
}

impl App {
    /// The pool's text as the fake holds it now.
    fn pool(&self) -> String {
        self.pool.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The manager's calls, in order.
    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The `(profile, model, values, revision)` of the last entry save, `None`
    /// when no save reached the manager.
    fn last_save(&self) -> Option<Saved> {
        self.last_save
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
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
        assert_eq!(response.status(), StatusCode::OK, "signed in as alice");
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

    /// `GET /api/profiles/instance/{p}/models/{m}`: the entry and its revision.
    async fn entry(&self, cookie: &str, profile: &str, model: &str) -> Reply {
        let request = Request::builder()
            .method(Method::GET)
            .uri(format!("/api/profiles/instance/{profile}/models/{model}"))
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .expect("request");
        self.answer(request, "the entry read").await
    }

    /// `PUT /api/profiles/instance/{p}/models/{m}` with a JSON body.
    async fn save_entry(&self, cookie: &str, profile: &str, model: &str, body: &Value) -> Reply {
        let request = Request::builder()
            .method(Method::PUT)
            .uri(format!("/api/profiles/instance/{profile}/models/{model}"))
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("request");
        self.answer(request, "the entry save").await
    }

    /// The router's answer to `request`, read into a [`Reply`] under the
    /// deadline: a bff that waits on the manager fails, it does not hang.
    async fn answer(&self, request: Request<Body>, what: &str) -> Reply {
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .unwrap_or_else(|_| panic!("no answer to {what} within {DEADLINE:?}"))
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

/// The entry `alpha1` read back: its keys, in the file's order.
fn entry_keys(app: &App) -> Vec<(String, String)> {
    let text = app.pool();
    let profile = instance_profiles::parse(&text)
        .into_iter()
        .find(|p| p.id == "alpha")
        .expect("alpha in the pool");
    profile
        .entries
        .into_iter()
        .find(|e| e.model == "alpha1")
        .expect("alpha1 in the profile")
        .keys
}

/// 17.1: one key sent `null` and one sent as a string: the save answers 200,
/// and the manager's `SetInstanceProfileModel` call carries only the string
/// pair, so the `null` key is gone from the entry.
#[tokio::test]
async fn step17_a_null_key_is_dropped_and_only_the_string_pair_reaches_the_manager() {
    let app = app();
    let cookie = app.sign_in().await;
    let entry = app.entry(&cookie, "alpha", "alpha1").await;
    assert_eq!(entry.status, StatusCode::OK, "read first: {}", entry.body);
    let sent = entry.revision();
    let before = app.pool();
    let reply = app
        .save_entry(
            &cookie,
            "alpha",
            "alpha1",
            &json!({
                "values": { "load-on-startup": null, "device": "cuda1" },
                "revision": sent
            }),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let (profile, model, values, revision) =
        app.last_save().expect("the entry save reached the manager");
    assert_eq!(profile, "alpha", "the save's profile");
    assert_eq!(model, "alpha1", "the save's model");
    assert_eq!(
        values,
        vec![("device".to_string(), "cuda1".to_string())],
        "one key sent null, one string: only the string pair"
    );
    assert_eq!(
        revision, before,
        "the manager is handed the pool text the bff read"
    );
    assert_eq!(
        entry_keys(&app),
        vec![("device".to_string(), "cuda1".to_string())],
        "the null key is gone from the entry, the string key stays"
    );
    assert!(reply.revision().len() == 64, "a hash: {}", reply.body);
}

/// 17.2: a body whose every value is `null` answers 200, and the manager's
/// call carries an empty entry (every key gone).
#[tokio::test]
async fn step17_a_body_of_nulls_answers_200_and_the_manager_gets_an_empty_entry() {
    let app = app();
    let cookie = app.sign_in().await;
    let entry = app.entry(&cookie, "alpha", "alpha1").await;
    assert_eq!(entry.status, StatusCode::OK, "read first: {}", entry.body);
    let sent = entry.revision();
    let reply = app
        .save_entry(
            &cookie,
            "alpha",
            "alpha1",
            &json!({
                "values": { "device": null, "n-gpu-layers": null },
                "revision": sent
            }),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let (profile, model, values, _) = app.last_save().expect("the entry save reached the manager");
    assert_eq!(profile, "alpha", "the save's profile");
    assert_eq!(model, "alpha1", "the save's model");
    assert!(values.is_empty(), "an empty entry: {:?}", values);
    assert!(
        entry_keys(&app).is_empty(),
        "the entry is empty: {:?}",
        entry_keys(&app)
    );
}

/// 17.3: a value that is neither a string nor `null` (a number) is still
/// refused 422 `model-profiles-malformed`, with no manager call.
#[tokio::test]
async fn step17_a_number_value_is_still_refused_and_reaches_no_manager() {
    let app = app();
    let cookie = app.sign_in().await;
    let entry = app.entry(&cookie, "alpha", "alpha1").await;
    let sent = entry.revision();
    let reply = app
        .save_entry(
            &cookie,
            "alpha",
            "alpha1",
            &json!({
                "values": { "device": 7, "n-gpu-layers": "9" },
                "revision": sent
            }),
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
        json!({ "key": "model-profiles-malformed", "args": [] }),
        "{}",
        reply.body
    );
    assert!(
        !app.calls().iter().any(|c| c.starts_with("set-entry")),
        "no save asked: {:?}",
        app.calls()
    );
    assert!(
        app.last_save().is_none(),
        "no entry save reached the manager"
    );
}
