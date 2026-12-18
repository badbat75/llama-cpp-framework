//! `GET /api/profiles/model`: the model-profile list of the Models page, read through the
//! manager as the signed-in user, through `pai_bff::router_with_session` with
//! a fake manager client and a fake authenticator (never the real bus, pipe,
//! PAM or LogonUser). Each request runs under a deadline, so a bff that waits
//! on the manager fails instead of hanging.
//!
//! The answer (fe/briefs/api-contract.md, `GET /api/profiles/model`): 200 and
//! `[{"id", "engine", "engineAvailable", "enabled", "model", "usedBy"}]`,
//! one entry per section of the engine's `models.ini` (enabled true) and
//! `models.ini.disabled` (enabled false), read as the session's user:
//! - `id` as the file spells it, `model` the section's `model` key as the
//!   model profile file holds it (no path resolution, no existence check, the
//!   server machine's separators kept), `""` when the section has no `model`
//!   key or it is empty. Every row carries a string `model`: a row without
//!   one is a malformed reply for the web UI.
//! - `engine` is the id of the engine whose model profile file holds the section:
//!   llama.cpp for both files, the only engine today. `engineAvailable` is
//!   true for every row while llama.cpp is the only engine: there is no
//!   engines route to check it against, so the row simply says the engine
//!   that owns the model profile file is installed.
//! - IP4f (`ARCHITECTURE.md` "Instance profiles", slice IP4 part f) retires the
//!   assignment record: the list reads nothing of it and answers no
//!   `assignments` field. A stray `assignments.ini` of an earlier install, and
//!   a read of it that fails, are no input and no failure: the rows are the
//!   pool's. The instance list (`Instances()`) is still read, for `usedBy`.
//! - The order is the GUI's (`model_profiles::load_listed`): the switched-on
//!   model profiles, then the switched-off ones, each group in file order; an id in
//!   both files is listed once, as on (the id matched without case, the row
//!   the copy from `models.ini`). The web UI does not sort.
//! - llama-server's global `[*]` section is not a model profile: it is the defaults
//!   every model profile starts from, and it is never a row. The page switches
//!   model profiles, and the global section is nothing a user switches off.
//! - A missing file is an empty group, not an error: no `models.ini.disabled`
//!   means no switched-off model profile, no `models.ini` means no model profile at all.
//! - Errors `{"key", "args": []}`, never the manager's detail: 401
//!   `session-required` (the manager not asked), 403
//!   `session-not-administrator` when the manager refused the call for the
//!   signed-in user (the sign-in's key for the same fact, and the session
//!   ends with the right that authorized it, as the server read's refusal
//!   since the session rule), 503 `client-unavailable` (no manager, or too
//!   slow), 502 `client-other` for anything else.
//! - The list is the same for any signed-in user: every session is a member
//!   of the administrators' group `pai` (sign-in refuses anyone else 403), so
//!   the route serves it to all of them and asks the manager as each one, who
//!   re-checks their membership at every call.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::ProfileName;
use pai_core::client::{
    ClientError, InstanceInfo, InstanceProfileInfo, InstanceState, ManagerClient, ManagerFile,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

/// How long the bff waits for the manager in these tests.
const TIMEOUT: Duration = Duration::from_millis(200);

/// How long a test waits for the bff's answer before failing.
const DEADLINE: Duration = Duration::from_secs(5);

const CLIENT: &str = "127.0.0.1:51000";

/// The revision secret the router is built with. The model-profile list carries no
/// revision, so it is inert here; the route just needs one.
const KEY: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// The names the manager knows the engine's model profile files by.
const ON: &str = "models.ini";
const OFF: &str = "models.ini.disabled";

/// A `models.ini` with three switched-on model profiles, in an order that is
/// neither alphabetical nor reversed, so a bff that sorts the list is caught.
/// `alpha`'s model has an inline comment after it: the file's parser ends the
/// value at the marker, and that is the value llama-server reads.
const FILE_ON: &str = "\
; The presets llama-server is offered (--models-preset).\r\n\
[zz-zama-70b]\r\n\
model = /models/Zamba-70B-Q4_K_M.gguf\r\n\
alias = Zama\r\n\
\r\n\
[Qwen3.8-27B]\r\n\
model = /models/Qwen3.8-27B-Q8_0.gguf\r\n\
ctx-size = 262144\r\n\
\r\n\
[alpha]\r\n\
; the router reads this file at launch\r\n\
model = C:\\Models\\alpha.gguf ; kept short for now\r\n\
n-gpu-layers = 99\r\n\
";

/// A `models.ini.disabled` with two switched-off model profiles, again in file
/// order and with ids whose case the file spells.
const FILE_OFF: &str = "\
; Presets switched OFF (llama-server never reads this file).\r\n\
[mistral-7b]\r\n\
model = /models/Mistral-7B-Instruct-v0.3-Q5_K_M.gguf\r\n\
\r\n\
[Bigger]\r\n\
model = /models/DeepSeek-R1-Distill-Qwen-32B-Q4_K_M.gguf\r\n\
n-gpu-layers = 4\r\n\
";

/// The seven fields of a row, `engine` and `engineAvailable` fixed to the only
/// engine there is today, and `usedBy` empty: these tests' manager lists no
/// instance profile, so no profile names the model.
fn row(id: &str, enabled: bool, model: &str) -> Value {
    json!({
        "id": id,
        "engine": "llama.cpp",
        "engineAvailable": true,
        "engines": [{"id": "llama.cpp", "available": true}],
        "enabled": enabled,
        "model": model,
        "name": id,
        "tags": [],
        "usedBy": [],
    })
}

type Log = Arc<Mutex<Vec<String>>>;

/// The files the manager holds, by name. A name that is not there is a file
/// that does not exist: the manager answers `read_file` with `None`.
type Files = Arc<Mutex<HashMap<String, String>>>;

/// The principal every connect was asked for, in order: `None` is a call the
/// bff makes as its own account.
type Principals = Arc<Mutex<Vec<Option<String>>>>;

fn principals_of(p: &Principals) -> Vec<Option<String>> {
    p.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// ── Fakes ───────────────────────────────────────────────────────────────

/// The failure a test makes the manager answer every coming read with: the
/// ones a model profile file read can meet.
#[derive(Clone)]
enum Failure {
    /// No manager: not running, no bus, no pipe.
    Unavailable,
    /// Any other failure, with a detail that must stay in the bff.
    Other(String),
}

impl Failure {
    fn into_error(self) -> ClientError {
        match self {
            Failure::Unavailable => ClientError::Unavailable,
            Failure::Other(detail) => ClientError::Other(detail),
        }
    }
}

/// What every connect of one app shares: the files, the read's failure and
/// how long a read takes. Shared cells so a test can change them after it
/// signed in.
#[derive(Clone, Default)]
struct Shared {
    files: Files,
    read_failure: Arc<Mutex<Option<Failure>>>,
    read_pause_ms: Arc<AtomicU64>,
    /// What `instances` answers: the rows a row's `usedBy` is built from.
    /// Empty by default: these tests' machine runs no instance, so no profile
    /// is served and every list is empty.
    rows: Arc<Mutex<Vec<InstanceInfo>>>,
    /// The failure `instances` answers with, in place of `rows`.
    rows_failure: Arc<Mutex<Option<Failure>>>,
    /// The one file a read fails on, in place of the plain `read_failure`: how
    /// a test makes one file unreadable and leaves the others readable.
    fail_read_of: Arc<Mutex<Option<String>>>,
    /// The instance profile pool, as `instance-profiles.ini` holds it: the
    /// source of a row's `usedBy`. Empty by default: no instance profile, so
    /// every `usedBy` is empty.
    pool: Arc<Mutex<String>>,
    /// What `ProfileNames` answers (V1a): the display names of every kind.
    names: Arc<Mutex<Vec<ProfileName>>>,
    /// The principal each `profile_names` call was made for (V1a).
    names_as: Arc<Mutex<Vec<Option<String>>>>,
    /// What `ProfileNames` fails with, instead of `names` (V1a).
    names_error: Arc<Mutex<Option<ClientError>>>,
    /// The pool's list answers no revision (as the D-Bus and pipe lists do).
    pool_list_without_revision: Arc<AtomicBool>,
    /// The pool read fails with `Unavailable` (the manager gone).
    pool_fails: Arc<AtomicBool>,
}

/// A manager that answers `read_file` from the files it holds, logs every
/// call (`read <name>`, `status <id>`, ...), and refuses the read for the
/// principals in `refuse`, the way the real manager refuses a user who is no
/// longer a member of `pai`. It is the client of one connect, so it knows the
/// principal that connect was handed (`as_user`).
struct FakeManager {
    shared: Shared,
    log: Log,
    as_user: Option<String>,
    refuse: Vec<String>,
}

impl FakeManager {
    fn record(&self, call: String) {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
    }

    fn refused(&self) -> bool {
        self.refuse
            .iter()
            .any(|u| Some(u.as_str()) == self.as_user.as_deref())
    }

    /// The pool's text, as the test put it in.
    fn pool_text(&self) -> String {
        self.shared
            .pool
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The pool's profiles, each with the pool's text as revision, unlogged.
    fn pool_profiles(&self) -> Vec<InstanceProfileInfo> {
        let pool = self.pool_text();
        pai_core::instance_profiles::parse(&pool)
            .into_iter()
            .map(|profile| InstanceProfileInfo {
                id: profile.id,
                server_profile: profile.server_profile.unwrap_or_default(),
                entries: profile.entries.into_iter().map(|e| e.model).collect(),
                revision: pool.clone(),
            })
            .collect()
    }
}

impl ManagerClient for FakeManager {
    /// The pool's instance profiles, each with the pool's text as revision,
    /// as the manager's `InstanceProfiles` answers them. Every read is logged
    /// (`instance-profiles`), so a pin counts the pool reads a request makes.
    /// A machine with no pool at all answers none and asks for nothing: the
    /// manager these tests' call pins are written for.
    fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        if self.pool_text().is_empty() {
            return Ok(Vec::new());
        }
        self.record("instance-profiles".to_string());
        if self.shared.pool_fails.load(Ordering::SeqCst) {
            return Err(ClientError::Unavailable);
        }
        let bare = self
            .shared
            .pool_list_without_revision
            .load(Ordering::SeqCst);
        Ok(self
            .pool_profiles()
            .into_iter()
            .map(|mut found| {
                if bare {
                    found.revision.clear();
                }
                found
            })
            .collect())
    }
    /// One instance profile of the pool, by id, logged as `instance-profile`.
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        self.record(format!("instance-profile {profile}"));
        self.pool_profiles()
            .into_iter()
            .find(|found| found.id == profile)
            .ok_or_else(|| ClientError::NoInstanceProfile(profile.to_string()))
    }
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        self.record(format!("read {name}"));
        if self.refused() {
            return Err(ClientError::NotAuthorized);
        }
        let pause = self.shared.read_pause_ms.load(Ordering::SeqCst);
        if pause > 0 {
            // The read runs in the route's blocking task, so this holds that
            // task and not the route.
            std::thread::sleep(Duration::from_millis(pause));
        }
        let failure = self
            .shared
            .read_failure
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(failure) = failure {
            return Err(failure.into_error());
        }
        if self
            .shared
            .fail_read_of
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_deref()
            == Some(name)
        {
            return Err(ClientError::Other("the records are unreadable".into()));
        }
        Ok(self
            .shared
            .files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
            .map(|text| ManagerFile {
                text: text.clone(),
                withheld: false,
            }))
    }
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        self.record("list".into());
        Ok(vec!["default".into()])
    }
    fn profile_names(&self) -> Result<Vec<ProfileName>, ClientError> {
        self.shared
            .names_as
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(self.as_user.clone());
        if let Some(fail) = self
            .shared
            .names_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            return Err(fail);
        }
        Ok(self
            .shared
            .names
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone())
    }
    /// The instances behind a row's `usedBy`: each with the engine and the
    /// server profile its record names by default.
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        self.record("instances".into());
        let failure = self
            .shared
            .rows_failure
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(failure) = failure {
            return Err(failure.into_error());
        }
        Ok(self
            .shared
            .rows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone())
    }
    fn status(&self, id: &str) -> Result<InstanceState, ClientError> {
        self.record(format!("status {id}"));
        Ok(InstanceState::Inactive)
    }
    fn start(&self, id: &str) -> Result<(), ClientError> {
        self.record(format!("start {id}"));
        Ok(())
    }
    fn stop(&self, id: &str) -> Result<(), ClientError> {
        self.record(format!("stop {id}"));
        Ok(())
    }
    fn restart(&self, id: &str) -> Result<(), ClientError> {
        self.record(format!("restart {id}"));
        Ok(())
    }
    fn write_file(
        &self,
        name: &str,
        _contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), ClientError> {
        self.record(format!("write {name}"));
        Ok(())
    }
    fn boot_enabled(&self, id: &str) -> Result<bool, ClientError> {
        self.record(format!("boot_enabled {id}"));
        Ok(false)
    }
    fn set_boot_enabled(&self, id: &str, enabled: bool) -> Result<(), ClientError> {
        self.record(format!("set_boot_enabled {id} {enabled}"));
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Err(ClientError::Unavailable)
    }
}

/// `alice` and `root`, two signed-in sessions (both members of `pai`, the
/// group sign-in admits), both with the password `correct horse`.
struct FakeAuth;

impl Authenticator for FakeAuth {
    fn authenticate(&self, user: &str, password: &str) -> Result<Identity, AuthError> {
        match (user, password) {
            ("alice", "correct horse") => Ok(Identity {
                user: "alice".into(),
            }),
            ("root", "correct horse") => Ok(Identity {
                user: "root".into(),
            }),
            _ => Err(AuthError::BadCredentials),
        }
    }
}

/// A router over a manager holding `files` (a name it does not hold is a
/// missing file), with the manager's call log, the number of connects and the
/// principal of each.
struct App {
    router: Router,
    log: Log,
    connects: Arc<AtomicUsize>,
    principals: Principals,
    shared: Shared,
}

/// The app: a manager holding `files`, refusing the reads of `refuse`,
/// answering every connect with `connect_result`, and holding `pool` as its
/// instance profile pool.
fn app_for(
    files: &[(&str, &str)],
    refuse: &[&str],
    connect_result: Result<(), ClientError>,
    pool: &str,
) -> App {
    let shared = Shared::default();
    {
        let mut held = shared.files.lock().unwrap();
        for (name, text) in files {
            held.insert((*name).to_string(), (*text).to_string());
        }
    }
    *shared.pool.lock().unwrap_or_else(|e| e.into_inner()) = pool.to_string();
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let principals = Principals::default();
    let (l, c, p) = (log.clone(), connects.clone(), principals.clone());
    let refuse: Vec<String> = refuse.iter().map(|u| u.to_string()).collect();
    let shared_of_connect = shared.clone();
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        p.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(principal.map(str::to_string));
        connect_result.clone()?;
        Ok(Box::new(FakeManager {
            shared: shared_of_connect.clone(),
            log: l.clone(),
            as_user: principal.map(str::to_string),
            refuse: refuse.clone(),
        }) as Client)
    });
    let start = Instant::now();
    let router = pai_bff::router_with_session(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        Arc::new(move || start),
        KEY,
    );
    App {
        router,
        log,
        connects,
        principals,
        shared,
    }
}

/// A manager holding `on` as `models.ini` and `off` as `models.ini.disabled`,
/// and no instance profile at all.
fn app_holding(on: &str, off: &str) -> App {
    app_for(&[(ON, on), (OFF, off)], &[], Ok(()), "")
}

/// The same, with the instance profile pool `pool`.
fn app_holding_pool(on: &str, off: &str, pool: &str) -> App {
    app_for(&[(ON, on), (OFF, off)], &[], Ok(()), pool)
}

/// The manager holding the pool `POOL_ON` / `POOL_OFF` and `assignments` as
/// `assignments.ini`: the state of a machine whose records hand profiles to
/// instances. The instance list is empty until the test sets it.
fn app_pool(assignments: &str) -> App {
    app_for(
        &[(ON, POOL_ON), (OFF, POOL_OFF), (ASSIGNS, assignments)],
        &[],
        Ok(()),
        "",
    )
}

/// One instance's row: the id, the engine, the id's own server profile, port 0
/// and no tags.
fn info(id: &str) -> InstanceInfo {
    InstanceInfo {
        urls: Vec::new(),
        bind: String::new(),
        dynamic_port: false,
        id: id.to_string(),
        engine: "llama.cpp".to_string(),
        server_profile: Some(id.to_string()),
        port: 0,
        profile_tags: Vec::new(),
        instance_tags: Vec::new(),
        label: None,
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: None,
        hostname: None,
        // UL1 STUB fill (UL1b): the fixture's row carries no display.
        display: String::new(),
    }
}

/// The pool the assignment tests read: `alpha` switched on, `mistral-7b`
/// switched off.
const POOL_ON: &str = "[alpha]\r\nmodel = /models/alpha.gguf\r\n\r\n";
const POOL_OFF: &str = "[mistral-7b]\r\nmodel = /models/mistral.gguf\r\n\r\n";

/// The instance profile pool a row's `usedBy` is built from, as
/// `instance-profiles.ini` holds it: one `[<profile>]` section per profile with
/// its server profile, one `[<profile>/<configuration>]` section per
/// configuration (a Shadow), whose `same-as` names the model profile it copies.
/// Written for the matching: `beta` holds a configuration of `alpha` and of
/// `zz-zama-70b` (so the cell names `beta` for both), `Zeta` holds one of
/// `QWEN3.8-27B` and one of `mistral-7b` in spellings whose case the match must
/// meet, `alpha` holds one of `ALPHA` and one of `alpha`. The pool's order is
/// `beta`, `Zeta`, `alpha`: not sorted, so the ids a row answers come out as the
/// pool spells and orders them.
const IP_POOL: &str = "\
[beta]
serverProfile = default

[beta/1b1b1b1b]
same-as = alpha
n-gpu-layers = 99

[beta/2b2b2b2b]
same-as = zz-zama-70b
n-gpu-layers = 99

[Zeta]
serverProfile = big

[Zeta/3c3c3c3c]
same-as = QWEN3.8-27B
tensor-split = 1,0

[Zeta/4c4c4c4c]
same-as = mistral-7b
n-gpu-layers = 4

[alpha]
serverProfile = default

[alpha/5d5d5d5d]
same-as = ALPHA
n-gpu-layers = 99

[alpha/6d6d6d6d]
same-as = alpha
ctx-size = 4096
";

/// The name the manager knows the assignment records by.
const ASSIGNS: &str = "assignments.ini";

/// A manager holding `on` as `models.ini` and no `models.ini.disabled`.
fn app_holding_no_disabled(on: &str) -> App {
    app_for(&[(ON, on)], &[], Ok(()), "")
}

/// A manager holding `on`, refusing the reads of the named principals: the
/// member of `pai` removed after the sign-in.
fn app_refusing(refuse: &[&str], on: &str, off: &str) -> App {
    app_for(&[(ON, on), (OFF, off)], refuse, Ok(()), "")
}

/// A manager that answers every read with `failure`, holding both files.
fn app_read_failing(failure: Failure) -> App {
    let app = app_holding(FILE_ON, FILE_OFF);
    app.set_read_failure(failure);
    app
}

/// The manager of no model profile file at all: neither file exists.
fn app_no_files() -> App {
    app_for(&[], &[], Ok(()), "")
}

/// The app that cannot reach the manager at all.
fn app_no_manager() -> App {
    app_for(
        &[(ON, FILE_ON), (OFF, FILE_OFF)],
        &[],
        Err(ClientError::Unavailable),
        "",
    )
}

impl App {
    /// The manager's calls, in order.
    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The ids of the instance profiles that list `model`, read off the fake
    /// manager as the IP4e list answers a row's `usedBy` with them.
    fn used_by(&self, model: &str) -> Vec<String> {
        FakeManager {
            shared: self.shared.clone(),
            log: self.log.clone(),
            as_user: None,
            refuse: Vec::new(),
        }
        .used_by(model)
        .unwrap_or_else(|e| panic!("used_by {model}: {e:?}"))
    }

    /// The manager's calls, sorted and joined by a space: what the read asks
    /// for, without pinning the order the route makes the calls in.
    fn sorted_calls(&self) -> String {
        let mut calls = self.calls();
        calls.sort();
        calls.join(" ")
    }

    /// The manager answers `instances` with one row per id (its engine, its
    /// own server profile, no tags): the instances the records may name.
    fn set_rows(&self, ids: &[&str]) {
        *self.shared.rows.lock().unwrap() = ids.iter().map(|id| info(id)).collect();
    }

    /// The manager fails `instances` with `failure`.
    fn set_rows_failure(&self, failure: Failure) {
        *self.shared.rows_failure.lock().unwrap() = Some(failure);
    }

    /// The read of `name` fails, every other read answers.
    fn set_read_fails_of(&self, name: &str) {
        *self.shared.fail_read_of.lock().unwrap() = Some(name.to_string());
    }

    /// Answer every coming read with `failure`.
    fn set_read_failure(&self, failure: Failure) {
        *self.shared.read_failure.lock().unwrap() = Some(failure);
    }

    /// A read that takes `ms` milliseconds: the manager busy while the list is
    /// being read.
    fn set_read_pause_ms(&self, ms: u64) {
        self.shared.read_pause_ms.store(ms, Ordering::SeqCst);
    }

    /// Sign `alice` in and return the cookie the browser sends back.
    async fn sign_in(&self) -> String {
        self.sign_in_as("alice").await
    }

    /// Sign `user` in and return the cookie the browser sends back.
    async fn sign_in_as(&self, user: &str) -> String {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/api/session")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "username": user, "password": "correct horse" }).to_string(),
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
        let set_cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .expect("a session cookie")
            .to_str()
            .expect("ascii cookie")
            .to_string();
        set_cookie
            .split(';')
            .next()
            .expect("name=value")
            .trim()
            .to_string()
    }

    /// `GET uri` with `cookie` when given.
    async fn get(&self, uri: &str, cookie: Option<&str>) -> Reply {
        self.get_with(uri, cookie, &[]).await
    }

    /// `GET uri` with `cookie` and extra headers (a request that tries to name
    /// the user it wants the bff to act for).
    async fn get_with(&self, uri: &str, cookie: Option<&str>, extra: &[(&str, &str)]) -> Reply {
        let mut builder = Request::builder().method(Method::GET).uri(uri);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        for (name, value) in extra {
            builder = builder.header(*name, *value);
        }
        let request = builder.body(Body::empty()).expect("request");
        self.send(request).await
    }

    /// One request through the router, under the deadline every request runs
    /// under: a bff that never answers fails the test instead of hanging it.
    async fn send(&self, request: Request<Body>) -> Reply {
        let uri = request.uri().clone();
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .unwrap_or_else(|_| panic!("no answer to {uri} within {DEADLINE:?}"))
            .expect("infallible");
        let status = response.status();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .map(|v| v.to_str().expect("ascii content-type").to_string())
            .unwrap_or_default();
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        Reply {
            status,
            content_type,
            body: String::from_utf8(bytes.to_vec()).expect("utf-8 body"),
        }
    }

    /// Signed in as `alice`, `GET /api/profiles/model`.
    async fn list(&self) -> Reply {
        let cookie = self.sign_in().await;
        self.get("/api/profiles/model", Some(&cookie)).await
    }

    /// Signed in as `user`, `GET /api/profiles/model`.
    async fn list_as(&self, user: &str) -> Reply {
        let cookie = self.sign_in_as(user).await;
        self.get("/api/profiles/model", Some(&cookie)).await
    }
}

struct Reply {
    status: StatusCode,
    content_type: String,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {:?}", self.body))
    }

    /// An error answer: its status and `{"key": key, "args": []}`, nothing
    /// else.
    fn assert_error(&self, status: StatusCode, key: &str) {
        assert_eq!(self.status, status, "{}", self.body);
        assert!(
            self.content_type.starts_with("application/json"),
            "content-type {:?}",
            self.content_type
        );
        assert_eq!(
            self.json(),
            json!({ "key": key, "args": [] }),
            "{}",
            self.body
        );
    }

    /// The 200 list: a JSON array, answered as JSON.
    fn rows(&self) -> Vec<Value> {
        assert_eq!(self.status, StatusCode::OK, "{}", self.body);
        assert!(
            self.content_type.starts_with("application/json"),
            "content-type {:?}",
            self.content_type
        );
        self.json()
            .as_array()
            .unwrap_or_else(|| panic!("not a JSON array: {}", self.body))
            .clone()
    }

    /// `GET /api/session` for a session that is still signed in: `{"user"}`.
    fn assert_signed_in_as(&self, user: &str) {
        assert_eq!(self.status, StatusCode::OK, "signed in: {}", self.body);
        assert_eq!(self.json(), json!({ "user": user }), "{}", self.body);
    }
}

// ── Failure paths first: the session ────────────────────────────────────

/// No session cookie: 401 `session-required`, and the manager is not even
/// connected to.
#[tokio::test]
async fn without_a_session_it_is_session_required_and_the_manager_is_not_asked() {
    let app = app_holding(FILE_ON, FILE_OFF);
    let r = app.get("/api/profiles/model", None).await;
    r.assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "no connect");
    assert!(app.calls().is_empty(), "{:?}", app.calls());
    assert!(
        principals_of(&app.principals).is_empty(),
        "no principal named: {:?}",
        principals_of(&app.principals)
    );
}

/// A cookie naming no session (made up, or from before a restart) is the same.
#[tokio::test]
async fn an_unknown_session_is_session_required() {
    let app = app_holding(FILE_ON, FILE_OFF);
    let _real = app.sign_in().await;
    let r = app
        .get(
            "/api/profiles/model",
            Some(&format!("pai_session={}", "ab".repeat(32))),
        )
        .await;
    r.assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "no connect");
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

// ── The principal: the route acts for the signed-in user ────────────────

/// The connect is asked with the session's user as the principal, so the
/// manager re-checks that user's membership of `pai`: the session-free routes
/// connect with none (`tests/instances.rs`), this one names the user. Both
/// model profile files are read over that one connection.
#[tokio::test]
async fn the_read_connects_as_the_signed_in_user() {
    for user in ["alice", "root"] {
        let app = app_holding(FILE_ON, FILE_OFF);
        assert_eq!(app.list_as(user).await.rows().len(), 5, "{user}");
        assert_eq!(
            principals_of(&app.principals),
            vec![Some(user.to_string())],
            "{user}: the principal of the connect"
        );
        assert_eq!(
            app.sorted_calls(),
            "instances read model-profiles.ini read model-tags.ini read models.ini read models.ini.disabled read strata/models.ini"
        );
    }
}

/// The list is served to every signed-in user, with no more rights than the
/// read of the model profile files the manager already gives any caller.
#[tokio::test]
async fn every_signed_in_user_is_served_the_same_list() {
    let app = app_holding(FILE_ON, FILE_OFF);
    let as_alice = app.list_as("alice").await.rows();
    let as_root = app.list_as("root").await.rows();
    assert_eq!(as_alice, as_root, "the list is not per user");
    assert_eq!(
        principals_of(&app.principals),
        vec![Some("alice".to_string()), Some("root".to_string())],
        "each read asked for its own session's user"
    );
}

/// A name in the request never becomes the principal: a query parameter and a
/// header naming another user are ignored, the session's user is asked for.
#[tokio::test]
async fn a_name_in_the_request_is_never_the_principal() {
    let app = app_holding(FILE_ON, FILE_OFF);
    let cookie = app.sign_in_as("alice").await;
    let rows = app
        .get_with(
            "/api/profiles/model?user=root",
            Some(&cookie),
            &[("x-user", "root"), ("x-principal", "root")],
        )
        .await
        .rows();
    assert_eq!(rows.len(), 5, "{:?}", rows);
    assert_eq!(
        principals_of(&app.principals),
        vec![Some("alice".to_string())],
        "the session's user, never the request's"
    );
}

/// The read asks the manager the two pool files and the instance list (the ids
/// `usedBy` is built from), and nothing else: no status, no write, no read of
/// the retired assignment record.
#[tokio::test]
async fn the_read_asks_the_pool_files_and_the_instances() {
    let app = app_holding(FILE_ON, FILE_OFF);
    assert_eq!(app.list().await.rows().len(), 5);
    assert_eq!(
        app.sorted_calls(),
        "instances read model-profiles.ini read model-tags.ini read models.ini read models.ini.disabled read strata/models.ini",
        "the two reads, the record of the tags and the instance list, nothing beside them"
    );
}

/// The session ends for the user the manager refused, at once: 403
/// `session-not-administrator` (the sign-in's key for the same fact, not the
/// `client-not-authorized` of the session-free routes) and the same cookie
/// signed out. The refusal stops the route: the second file is not read.
#[tokio::test]
async fn a_refused_user_is_answered_403_and_signed_out() {
    let app = app_refusing(&["alice"], FILE_ON, FILE_OFF);
    let cookie = app.sign_in().await;
    app.get("/api/profiles/model", Some(&cookie))
        .await
        .assert_error(StatusCode::FORBIDDEN, "session-not-administrator");
    app.get("/api/session", Some(&cookie))
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required");
    assert_eq!(
        app.calls().len(),
        1,
        "the refusal ends the read: {:?}",
        app.calls()
    );
    assert_eq!(
        principals_of(&app.principals),
        vec![Some("alice".to_string())],
        "the refused read, nothing after it"
    );
}

/// Only that session ends: a read refused for `root` signs `root` out and
/// leaves `alice`'s session signed in and answered.
#[tokio::test]
async fn a_refusal_ends_that_session_and_no_other() {
    let app = app_refusing(&["root"], FILE_ON, FILE_OFF);
    let alice = app.sign_in_as("alice").await;
    let root = app.sign_in_as("root").await;
    app.get("/api/profiles/model", Some(&root))
        .await
        .assert_error(StatusCode::FORBIDDEN, "session-not-administrator");
    app.get("/api/session", Some(&root))
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required");
    let rows = app.get("/api/profiles/model", Some(&alice)).await.rows();
    assert_eq!(rows.len(), 5, "alice is answered: {rows:?}");
    app.get("/api/session", Some(&alice))
        .await
        .assert_signed_in_as("alice");
}

// ── Failure paths: the manager ──────────────────────────────────────────

/// No manager to connect to: 503 `client-unavailable`.
#[tokio::test]
async fn no_manager_is_unavailable() {
    let app = app_no_manager();
    app.list()
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable");
    assert_eq!(app.connects.load(Ordering::SeqCst), 1, "connected once");
}

/// A manager gone during the read is the same.
#[tokio::test]
async fn a_manager_gone_during_the_read_is_unavailable() {
    let app = app_read_failing(Failure::Unavailable);
    app.list()
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable");
}

/// A manager slower than the bff's timeout: 503, answered at the timeout and
/// not at the deadline, so the page is never left waiting.
#[tokio::test]
async fn a_manager_too_slow_is_unavailable() {
    let app = app_holding(FILE_ON, FILE_OFF);
    app.set_read_pause_ms(2000);
    let cookie = app.sign_in().await;
    let started = Instant::now();
    app.get("/api/profiles/model", Some(&cookie))
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable");
    let took = started.elapsed();
    assert!(
        took < Duration::from_secs(1),
        "answered after {took:?}, not at the {TIMEOUT:?} timeout"
    );
}

/// Any other failure is 502 `client-other` with no args: the manager's detail
/// (which `client-other`'s `{0}` would carry) stays in the bff.
#[tokio::test]
async fn any_other_failure_is_failed_without_the_detail() {
    let app = app_read_failing(Failure::Other(
        "org.freedesktop.DBus.Error.AccessDenied: secret-detail".into(),
    ));
    let r = app.list().await;
    r.assert_error(StatusCode::BAD_GATEWAY, "client-other");
    assert!(!r.body.contains("secret-detail"), "{}", r.body);
}

/// A 503 and a 502 are the bff's news and not a refusal of the user: the
/// session lives on.
#[tokio::test]
async fn a_failure_that_is_not_a_refusal_keeps_the_session() {
    for (failure, status, key) in [
        (
            Failure::Unavailable,
            StatusCode::SERVICE_UNAVAILABLE,
            "client-unavailable",
        ),
        (
            Failure::Other("the manager failed".into()),
            StatusCode::BAD_GATEWAY,
            "client-other",
        ),
    ] {
        let app = app_read_failing(failure);
        let cookie = app.sign_in().await;
        app.get("/api/profiles/model", Some(&cookie))
            .await
            .assert_error(status, key);
        app.get("/api/session", Some(&cookie))
            .await
            .assert_signed_in_as("alice");
    }
}

/// The list and the create are the methods of this path (MP2's
/// `POST /api/profiles/model`, pinned in `model_profile_create.rs`). Any other
/// method is 405 and asks the manager nothing (not even a connection), signed
/// in or not.
#[tokio::test]
async fn model_profiles_refuse_another_method_without_asking_the_manager() {
    for method in [Method::PUT, Method::PATCH, Method::DELETE] {
        let app = app_holding(FILE_ON, FILE_OFF);
        let cookie = app.sign_in().await;
        let request = Request::builder()
            .method(method.clone())
            .uri("/api/profiles/model")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .expect("request");
        let r = app.send(request).await;
        assert_eq!(
            r.status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{method} /api/profiles/model: {}",
            r.body
        );
        assert_eq!(
            app.connects.load(Ordering::SeqCst),
            0,
            "{method}: the route connected"
        );
        assert!(app.calls().is_empty(), "{method}: {:?}", app.calls());
    }
}

/// The routes moved to `/api/profiles/model...`, so the model profile paths are paths
/// the router does not route: the keyed `unknown-route` 404 (LO1), with no
/// manager call, signed in like anywhere else. A model profile route still
/// served would answer its own body instead.
#[tokio::test]
async fn the_old_model_profile_paths_are_the_routers_keyed_404() {
    let app = app_holding(FILE_ON, FILE_OFF);
    let cookie = app.sign_in().await;
    for (method, uri) in [
        (Method::GET, "/api/presets"),
        (Method::GET, "/api/presets/alpha"),
        (Method::PUT, "/api/presets/alpha"),
        (Method::PUT, "/api/presets/alpha/enabled"),
    ] {
        let request = Request::builder()
            .method(method.clone())
            .uri(uri)
            .header(header::COOKIE, cookie.clone())
            .body(Body::empty())
            .expect("request");
        let r = app.send(request).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{method} {uri}");
        assert_eq!(
            r.content_type, "application/json",
            "{method} {uri}: content type"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&r.body).expect("json"),
            serde_json::json!({"key": "unknown-route", "args": []}),
            "{method} {uri}: body"
        );
    }
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "no connect");
    assert!(app.calls().is_empty(), "{:?}", app.calls());
    // The session is untouched: an unknown path is not a refusal.
    app.get("/api/session", Some(&cookie))
        .await
        .assert_signed_in_as("alice");
}

// ── What it answers ─────────────────────────────────────────────────────

/// Both files, every row with its six fields, in the GUI's order: the
/// switched-on model profiles in their file order, then the switched-off ones in
/// theirs, each id as the file spells it and each model as the file holds it.
#[tokio::test]
async fn both_files_answer_the_list_in_the_guis_order() {
    let app = app_holding(FILE_ON, FILE_OFF);
    assert_eq!(
        app.list().await.rows(),
        vec![
            row("zz-zama-70b", true, "/models/Zamba-70B-Q4_K_M.gguf"),
            row("Qwen3.8-27B", true, "/models/Qwen3.8-27B-Q8_0.gguf"),
            row("alpha", true, "C:\\Models\\alpha.gguf"),
            row(
                "mistral-7b",
                false,
                "/models/Mistral-7B-Instruct-v0.3-Q5_K_M.gguf"
            ),
            row(
                "Bigger",
                false,
                "/models/DeepSeek-R1-Distill-Qwen-32B-Q4_K_M.gguf"
            ),
        ]
    );
}

/// IP4e: a row's `usedBy` names the instance profiles that list that model, in
/// the pool's order, none twice, the model's id compared without case (the
/// design's IP4, contract `The model profile list`): the Models page's Used by
/// cell and the delete minus read it.
#[tokio::test]
async fn a_row_names_the_instance_profiles_that_list_its_model() {
    let app = app_holding_pool(FILE_ON, FILE_OFF, IP_POOL);
    let rows = app.list().await.rows();
    let named = |id: &str| -> Vec<String> {
        rows.iter()
            .find(|row| row["id"] == json!(id))
            .unwrap_or_else(|| panic!("no row {id}: {rows:?}"))["usedBy"]
            .as_array()
            .unwrap_or_else(|| panic!("usedBy is no list: {rows:?}"))
            .iter()
            .map(|v| v.as_str().expect("an id").to_string())
            .collect()
    };
    assert_eq!(
        named("alpha"),
        ["beta", "alpha"],
        "the pool's order and spelling, the profile's own entry listing it \
         named, its two sections for one entry naming the profile once"
    );
    assert_eq!(
        named("Qwen3.8-27B"),
        ["Zeta"],
        "the entry spelling the model's id in upper case meets it"
    );
    assert_eq!(
        named("mistral-7b"),
        ["Zeta"],
        "the entry spelling the model's id in lower case meets it"
    );
    assert_eq!(
        named("zz-zama-70b"),
        ["beta"],
        "beta lists that id too, so its cell names beta"
    );
    assert_eq!(
        named("Bigger"),
        Vec::<String>::new(),
        "no profile lists Bigger"
    );
}

/// A list with no model rows reads no pool and answers no rows, even when the
/// pool read would fail: the pool is read for the rows' `usedBy` only.
#[tokio::test]
async fn a_list_with_no_model_rows_reads_no_pool_and_answers_none() {
    let app = app_holding_pool("", "", IP_POOL);
    app.shared.pool_fails.store(true, Ordering::SeqCst);
    let reply = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.rows(), Vec::<Value>::new(), "no model, no row");
    assert!(
        !app.calls()
            .iter()
            .any(|call| call.starts_with("instance-profile")),
        "no pool read for a list with no rows: {:?}",
        app.calls()
    );
}

/// A list whose pool answers no revision (the D-Bus and pipe lists) reads the
/// pool once for the whole list and each profile with entries once, never per
/// row: one `InstanceProfiles` and one `GetInstanceProfile` per profile.
#[tokio::test]
async fn a_list_without_a_list_revision_reads_each_profile_once_for_the_whole_list() {
    let app = app_holding_pool(FILE_ON, FILE_OFF, IP_POOL);
    app.shared
        .pool_list_without_revision
        .store(true, Ordering::SeqCst);
    let rows = app.list().await.rows();
    assert!(rows.len() > 1, "the fixture has several rows: {rows:?}");
    let mut profile_reads: Vec<String> = app
        .calls()
        .into_iter()
        .filter(|call| call.starts_with("instance-profile "))
        .collect();
    profile_reads.sort();
    assert_eq!(
        profile_reads,
        [
            "instance-profile Zeta",
            "instance-profile alpha",
            "instance-profile beta"
        ],
        "{} rows, one read per profile with entries, never per row: {:?}",
        rows.len(),
        app.calls()
    );
    assert_eq!(
        app.calls()
            .iter()
            .filter(|call| call.as_str() == "instance-profiles")
            .count(),
        1,
        "one pool list for the whole request"
    );
}

/// A list row names the profile holding a configuration (a Shadow) whose
/// `same-as` is the row's model: `beta`'s `5a1b2c3d` is `alpha`'s Shadow, so
/// `alpha`'s row names `beta`.
#[tokio::test]
async fn a_row_names_the_profile_that_holds_a_shadow_of_its_model() {
    let pool = "[beta]\nServerProfile = default\n\n[beta/5a1b2c3d]\nsame-as = alpha\n";
    let app = app_holding_pool(FILE_ON, FILE_OFF, pool);
    let rows = app.list().await.rows();
    let alpha = rows
        .iter()
        .find(|row| row["id"] == json!("alpha"))
        .unwrap_or_else(|| panic!("no row alpha: {rows:?}"));
    assert_eq!(
        alpha["usedBy"],
        json!(["beta"]),
        "the profile holding a configuration of alpha is named in alpha's row"
    );
}

/// A list reads the pool once, whatever the row count: the rows' `usedBy` are
/// built from one `InstanceProfiles` read of the manager, not one per row.
#[tokio::test]
async fn a_list_reads_the_pool_once_whatever_the_row_count() {
    let app = app_holding_pool(FILE_ON, FILE_OFF, IP_POOL);
    let rows = app.list().await.rows();
    assert!(rows.len() > 1, "the fixture has several rows: {rows:?}");
    let reads = app
        .calls()
        .iter()
        .filter(|call| call.as_str() == "instance-profiles")
        .count();
    assert_eq!(
        reads,
        1,
        "{} rows, one pool read for the list: {:?}",
        rows.len(),
        app.calls()
    );
}

/// Every row's `usedBy` is the pool's ids that list that model, for every row
/// of both files: the list builds each cell from the manager's pool, so a cell
/// is never left out of a row, and never invented for one.
#[tokio::test]
async fn every_rows_cell_is_the_pool_ids_that_list_its_model() {
    let app = app_holding_pool(FILE_ON, FILE_OFF, IP_POOL);
    for row in app.list().await.rows() {
        let id = row["id"].as_str().expect("an id").to_string();
        assert_eq!(
            row["usedBy"],
            json!(app.used_by(&id)),
            "the cell of {id} names the profiles that list it: {row}"
        );
    }
}

/// A row carries exactly the fields of the contract, with the types the
/// web UI reads: `engine` and `engineAvailable` for every row of both files
/// (llama.cpp is the only engine, and it is available), `model` a string even
/// for a section that has none, and `usedBy` an array of ids (IP4e: the
/// instance profiles that list the model).
#[tokio::test]
async fn every_row_carries_exactly_its_fields() {
    let app = app_holding(FILE_ON, FILE_OFF);
    let rows = app.list().await.rows();
    assert!(!rows.is_empty(), "{rows:?}");
    for row in rows {
        let obj = row.as_object().expect("a JSON object");
        let mut names: Vec<&str> = obj.keys().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "enabled",
                "engine",
                "engineAvailable",
                "engines",
                "id",
                "model",
                "name",
                "tags",
                "usedBy"
            ],
            "{row}"
        );
        assert!(row["id"].is_string(), "{row}");
        assert_eq!(row["engine"], json!("llama.cpp"), "{row}");
        assert_eq!(row["engineAvailable"], json!(true), "{row}");
        assert!(row["enabled"].is_boolean(), "{row}");
        assert!(
            row["model"].is_string(),
            "a model the web UI can read: {row}"
        );
        assert!(
            row["usedBy"].is_array(),
            "a list of ids the web UI can read: {row}"
        );
    }
}

/// Sets what `ProfileNames` answers, as `(kind, id, name)` (V1a).
fn set_names(app: &App, rows: &[(&str, &str, &str)]) {
    *app.shared.names.lock().unwrap_or_else(|e| e.into_inner()) = rows
        .iter()
        .map(|(kind, id, name)| ProfileName {
            kind: kind.to_string(),
            id: id.to_string(),
            name: name.to_string(),
        })
        .collect();
}

/// V1a: a `ProfileNames` that fails leaves every row's `name` null, with the
/// rest of the list as it is: the list answers 200 with the key present.
#[tokio::test]
async fn v1a_the_list_whose_names_read_fails_answers_null_names() {
    let app = app_holding(
        "[alpha]\nmodel = /models/a.gguf\n[beta]\nmodel = /models/b.gguf\n",
        "",
    );
    *app.shared
        .names_error
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(ClientError::Io("the names went away".into()));
    let rows = app.list().await.rows();
    assert_eq!(rows.len(), 2, "{rows:?}");
    for row in &rows {
        assert!(
            row.as_object().expect("an object").contains_key("name"),
            "{row}"
        );
        assert!(row["name"].is_null(), "{row}");
    }
    assert_eq!(rows[0]["model"], json!("/models/a.gguf"), "{rows:?}");
    assert_eq!(rows[1]["id"], json!("beta"), "{rows:?}");
}

/// V1a: a `ProfileNames` that refuses the signed-in user is 403
/// `session-not-administrator` on the list, and the session ends.
#[tokio::test]
async fn v1a_the_list_whose_names_read_is_refused_is_403_and_ends_the_session() {
    let app = app_holding("[alpha]\nmodel = /models/a.gguf\n", "");
    *app.shared
        .names_error
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(ClientError::NotAuthorized);
    let cookie = app.sign_in().await;
    app.get("/api/profiles/model", Some(&cookie))
        .await
        .assert_error(StatusCode::FORBIDDEN, "session-not-administrator");
    assert_eq!(
        app.get("/api/session", Some(&cookie)).await.status,
        StatusCode::UNAUTHORIZED,
        "the refused session is ended"
    );
}

/// V1a: each row carries `name`, the display name `ProfileNames` answers for the
/// model profile, its id when the answer does not hold it. A row of another kind
/// with the same id is no answer.
#[tokio::test]
async fn v1a_each_row_is_named_by_its_display_name_or_its_id() {
    let app = app_holding(
        "[alpha]\nmodel = /models/a.gguf\n[beta]\nmodel = /models/b.gguf\n",
        "",
    );
    set_names(
        &app,
        &[
            ("model", "alpha", "Alpha tuned"),
            ("instance", "beta", "Wrong"),
        ],
    );
    let rows = app.list().await.rows();
    let seen = app
        .shared
        .names_as
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    assert_eq!(
        seen,
        vec![Some("alice".to_string())],
        "the names read is one call as the signed-in user"
    );
    assert_eq!(rows[0]["name"], json!("Alpha tuned"), "{rows:?}");
    assert_eq!(rows[1]["name"], json!("beta"), "{rows:?}");
}

/// `model` is the section's key as the file holds it: the machine's separators
/// and spaces kept, an inline comment ended by the file's parser, `""` when the
/// key is absent, empty, or the section has no keys at all.
#[tokio::test]
async fn the_model_is_the_raw_value_and_empty_when_the_key_is_absent() {
    let on = "\
[plain]\r\n\
model = /models/plain.gguf\r\n\
\r\n\
[spaced]\r\n\
   model   =   /models/spaced.gguf   \r\n\
\r\n\
[commented]\r\n\
model = /models/commented.gguf ; a note\r\n\
\r\n\
[windows]\r\n\
model = C:\\Models\\alpha.gguf\r\n\
\r\n\
[no-key]\r\n\
n-gpu-layers = 8\r\n\
\r\n\
[empty-value]\r\n\
model =\r\n\
\r\n\
[bare]\r\n\
";
    let app = app_holding(on, "");
    let rows = app.list().await.rows();
    let models: Vec<&str> = rows
        .iter()
        .map(|row| row["model"].as_str().expect("a string model"))
        .collect();
    assert_eq!(
        models,
        [
            "/models/plain.gguf",
            "/models/spaced.gguf",
            "/models/commented.gguf",
            "C:\\Models\\alpha.gguf",
            "",
            "",
            "",
        ],
        "{rows:?}"
    );
}

/// An id in both files is listed once, as enabled, with the section
/// `models.ini` holds (the copy llama-server serves): the id matched without
/// case, as the GUI's list does.
#[tokio::test]
async fn an_id_in_both_files_is_listed_once_as_enabled() {
    let on = "[Qwen3-32B]\r\nmodel = /models/on.gguf\r\n";
    let off = "[qwen3-32b]\r\nmodel = /models/off.gguf\r\n\
[other]\r\nmodel = /models/other.gguf\r\n";
    let app = app_holding(on, off);
    assert_eq!(
        app.list().await.rows(),
        vec![
            row("Qwen3-32B", true, "/models/on.gguf"),
            row("other", false, "/models/other.gguf"),
        ]
    );
}

/// llama-server's global `[*]` section, the defaults every model profile starts from,
/// is not a model profile: it is never a row, in either file, and the model profiles beside
/// it keep their place and their order.
#[tokio::test]
async fn the_global_section_is_not_a_model_profile() {
    let on = "\
[*]\r\n\
model = /models/global.gguf\r\n\
n-gpu-layers = 99\r\n\
\r\n\
[alpha]\r\n\
model = /models/alpha.gguf\r\n\
";
    let off = "\
[*]\r\n\
ctx-size = 4096\r\n\
\r\n\
[mistral-7b]\r\n\
model = /models/Mistral-7B-Q5_K_M.gguf\r\n\
";
    let app = app_holding(on, off);
    assert_eq!(
        app.list().await.rows(),
        vec![
            row("alpha", true, "/models/alpha.gguf"),
            row("mistral-7b", false, "/models/Mistral-7B-Q5_K_M.gguf"),
        ]
    );
}

/// No `models.ini.disabled` is not an error: the switched-on model profiles alone,
/// and the bff still asked the manager for the file (it answers it is not
/// there).
#[tokio::test]
async fn a_missing_disabled_file_is_not_an_error() {
    let app = app_holding_no_disabled(FILE_ON);
    assert_eq!(
        app.list().await.rows(),
        vec![
            row("zz-zama-70b", true, "/models/Zamba-70B-Q4_K_M.gguf"),
            row("Qwen3.8-27B", true, "/models/Qwen3.8-27B-Q8_0.gguf"),
            row("alpha", true, "C:\\Models\\alpha.gguf"),
        ]
    );
    assert_eq!(
        app.sorted_calls(),
        "instances read model-profiles.ini read model-tags.ini read models.ini read models.ini.disabled read strata/models.ini"
    );
}

/// Neither file exists: 200 and an empty list (the page's empty state), not an
/// error: a missing file is an empty group.
#[tokio::test]
async fn no_model_profile_file_at_all_is_an_empty_list() {
    let app = app_no_files();
    assert_eq!(app.list().await.rows(), Vec::<Value>::new());
    assert_eq!(
        app.sorted_calls(),
        "instances read model-profiles.ini read model-tags.ini read models.ini read models.ini.disabled read strata/models.ini"
    );
}

/// Both files there and no section in either: 200 and an empty list, with a
/// comment-only file and a blank one.
#[tokio::test]
async fn files_with_no_sections_answer_an_empty_list() {
    let app = app_holding("; nothing switched on\r\n", "\r\n");
    assert_eq!(app.list().await.rows(), Vec::<Value>::new());
}

/// The other routes are unchanged beside the new one: `GET /api/version`
/// answers the framework's version, the machine's name and its operating system
/// to a signed-in reader.
#[tokio::test]
async fn version_is_still_served_beside_the_model_profiles() {
    let app = app_no_manager();
    let cookie = app.sign_in().await;
    let r = app.get("/api/version", Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let os = pai_core::host::os(std::path::Path::new("/"));
    assert_eq!(
        r.json(),
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "name": pai_bff::listen::hostname(),
            "os": { "name": os.name, "version": os.version, "kernel": os.kernel },
        })
    );
}

// ── The retired assignment record: the list reads nothing of it (IP4f) ───

/// IP4f (`ARCHITECTURE.md` "Instance profiles", slice IP4 part f): the
/// assignment record is retired, so the list is the pool's alone. A row carries
/// no `assignments` field, no read of the record is asked, and the stray
/// `assignments.ini` an earlier install left is no input: the record naming
/// `alpha` for `default` adds nothing to the row, and an id it names that the
/// pool does not hold adds no row.
#[tokio::test]
async fn a_row_answers_no_assignments_and_the_record_is_never_read() {
    let app = app_pool("[default]\r\nalpha = on\r\nzz-zama-70b = on\r\n");
    app.set_rows(&["default", "lab"]);
    let rows = app.list().await.rows();
    assert_eq!(
        rows.iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["alpha", "mistral-7b"],
        "the list is the pool's: a record naming a profile the pool lacks adds no row"
    );
    for row in rows {
        assert!(
            row.get("assignments").is_none(),
            "the retired field is answered: {row}"
        );
    }
    assert_eq!(
        app.sorted_calls(),
        "instances read model-profiles.ini read model-tags.ini read models.ini read models.ini.disabled read strata/models.ini",
        "the retired assignments file is not read, the model record is"
    );
}

/// The record unreadable is no failure of the list: nothing reads it, so a
/// machine with an unreachable stray file answers the rows.
#[tokio::test]
async fn the_retired_record_unreadable_answers_the_list() {
    let app = app_pool("[default]\r\nalpha = on\r\n");
    app.set_rows(&["default"]);
    app.set_read_fails_of(ASSIGNS);
    assert_eq!(
        app.list().await.rows().len(),
        2,
        "the pool's rows, unreadable record"
    );
}

/// The instance list is `usedBy`'s source, so a read of it that fails fails the
/// list: an answer of empty `usedBy` would tell the page no instance profile
/// lists the model, on a machine whose records are simply unreachable. The
/// pool files readable is no help: the same keys as a pool read that fails.
#[tokio::test]
async fn the_instance_list_unreadable_fails_the_list_rather_than_answer_empty_rows() {
    for (failure, status, key) in [
        (
            Failure::Unavailable,
            StatusCode::SERVICE_UNAVAILABLE,
            "client-unavailable",
        ),
        (
            Failure::Other("no rows".into()),
            StatusCode::BAD_GATEWAY,
            "client-other",
        ),
    ] {
        let app = app_pool("[default]\r\nalpha = on\r\n");
        app.set_rows(&["default"]);
        app.set_rows_failure(failure);
        app.list().await.assert_error(status, key);
    }
}

/// An unknown `/api/` path is the keyed `unknown-route` 404 signed out too (LO1):
/// the router answers it before any session is read, and asks the manager nothing.
#[tokio::test]
async fn an_unknown_api_path_is_the_keyed_404_signed_out_too() {
    let app = app_holding(FILE_ON, FILE_OFF);
    for uri in ["/api/presets", "/api/profiles/model/alpha/no-such"] {
        let r = app.get(uri, None).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(r.content_type, "application/json", "{uri}: content type");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&r.body).expect("json"),
            serde_json::json!({"key": "unknown-route", "args": []}),
            "{uri}: body"
        );
    }
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "no connect");
}
