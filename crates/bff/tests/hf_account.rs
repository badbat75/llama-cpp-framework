//! The bff's Hugging Face account (ARCHITECTURE.md "(9) M5", slice M5c, and the
//! rulings after M5c's security review under "Refresh", "Disconnect" and "The
//! listing"): `GET` and `DELETE /api/hf/account`, the refresh task, the access
//! token the listing sends, through `pai_bff::router_with_hf_account`.
//!
//! The fakes: a manager whose four HF verbs (`HfCredentials`, `ClearHfTokenAs`,
//! `RefreshHfToken`, the connect) each answer a scripted failure
//! (`NotAuthorized`, `Io`, `Unavailable`, `Other`, `Changed`) or stall at a gate;
//! a Hugging Face that answers scripted `GET`s and `POST`s, records every body
//! and fails a `POST` on demand; a wall clock and a session clock frozen by the
//! test. Never the bus, the network, curl or a real file.
//!
//! The bounds: the builder takes one `timeout`, which the account reads and
//! writes under (the manager's read and the write alike). The 503/504 pins use
//! [`SHORT`] so the handler gives up in 1 s; nothing sleeps to a fixed length:
//! every wait is a bounded poll for a condition, and a negative ("never") is
//! a bounded window of polls.
//!
//! No assertion prints a secret: a token is compared through [`label`] or
//! `contains`, and a body printed in a failure message is redacted by
//! [`Answer::shown`].

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::hf_account::{Account, Post, UnixClock};
use pai_bff::session::{AuthError, Authenticator, Clock, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::{ClientError, InstanceState, ManagerClient, ManagerFile, ModelInfoReply};
use pai_core::hf::{Fetch, HfError, Token};
use pai_core::hf_account::Record;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tower::ServiceExt;

/// The bound the account reads and writes under in most tests.
const TIMEOUT: Duration = Duration::from_secs(5);

/// The bound of the tests that wait for the bound to run out (503, 504, the
/// lock a refresh holds): short, so those tests take 300 ms, not 15 s.
const SHORT: Duration = Duration::from_secs(1);

/// How long a test waits for any one answer or condition before failing.
const DEADLINE: Duration = Duration::from_secs(10);

/// How long a negative ("never happens") is watched for.
const WATCH: Duration = Duration::from_millis(300);

const CLIENT: &str = "127.0.0.1:51004";
const KEY: [u8; 16] = [0; 16];
const REPO: &str = "o/r";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const LISTING_URL: &str = "/api/hf/files?repo=o/r";
const ACCOUNT_URL: &str = "/api/hf/account";
const HF_HOST: &str = "https://huggingface.co/";

/// The wall clock of every test, Unix seconds.
const NOW: i64 = 1_800_000_000;

const OLD_ACCESS: &str = "hf_oauth_old_access_0001";
const OLD_REFRESH: &str = "hf_oauth_old_refresh_0001";
const NEW_ACCESS: &str = "hf_oauth_new_access_0002";
const NEW_REFRESH: &str = "hf_oauth_new_refresh_0002";
const OTHER_ACCESS: &str = "hf_oauth_other_access_0004";
const OTHER_REFRESH: &str = "hf_oauth_other_refresh_0004";
/// A refresh token with the characters a form must encode.
const RESERVED_REFRESH: &str = "hf_oauth_r+e/f=r%e_0003";

const CLIENT_ID: &str = "pai-client";
const ACCOUNT_NAME: &str = "alice-hf";
const OTHER_ACCOUNT: &str = "bob-hf";
const OTHER_CLIENT: &str = "other-client";

// ── Records and bodies ──────────────────────────────────────────────

fn record(access: &str, refresh: &str, issued: i64, expires: i64) -> Record {
    Record {
        access: Token(access.to_string()),
        refresh: Token(refresh.to_string()),
        issued_at: issued,
        expires_at: expires,
        scopes: vec!["gated-repos".to_string()],
        account: ACCOUNT_NAME.to_string(),
        client_id: CLIENT_ID.to_string(),
    }
}

/// Well inside its life: 3600 s left of 4200, not due (half of it is 2100 s).
fn fresh() -> Record {
    record(OLD_ACCESS, OLD_REFRESH, NOW - 600, NOW + 3600)
}

/// 600 s left of 3600: under half its life, so due for a refresh.
fn due() -> Record {
    record(OLD_ACCESS, OLD_REFRESH, NOW - 3000, NOW + 600)
}

/// Its expiry has passed: the access token is not sent any more.
fn expired() -> Record {
    record(OLD_ACCESS, OLD_REFRESH, NOW - 7200, NOW - 60)
}

/// The SHA-256 hex of `text`, the form `RefreshHfToken` takes.
fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A token's identity for an assertion: a label, never the secret.
fn label(token: &Option<String>) -> &'static str {
    match token.as_deref() {
        None => "none",
        Some(OLD_ACCESS) => "access",
        Some(_) => "other",
    }
}

/// A token answer of HF: `refresh` is absent when `None`.
fn token_json(access: &str, refresh: Option<&str>, scope: &str) -> String {
    let mut body = json!({
        "access_token": access,
        "expires_in": 36000,
        "token_type": "bearer",
        "scope": scope,
    });
    if let Some(refresh) = refresh {
        body["refresh_token"] = json!(refresh);
    }
    body.to_string()
}

/// The HF answer to a refresh: a new pair, a 36000 s life, the requested scope.
fn token_body() -> String {
    token_json(NEW_ACCESS, Some(NEW_REFRESH), "gated-repos")
}

fn invalid_grant() -> String {
    json!({ "error": "invalid_grant" }).to_string()
}

/// The value of `name` in a form body, percent-decoded.
fn form_value(body: &str, name: &str) -> Option<String> {
    body.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| percent_decode(value))
    })
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(hex) = text.get(i + 1..i + 3) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ── Listing answers ───────────────────────────────────────────────

fn refs_json() -> String {
    json!({"branches": [{"name": "main", "targetCommit": COMMIT}]}).to_string()
}

fn tree_json() -> String {
    json!([
        {"type": "file", "path": "model-Q4_K_M.gguf",
         "lfs": {"oid": "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1", "size": 1000}}
    ])
    .to_string()
}

/// One canned answer of the fake Hugging Face's `get`.
#[derive(Clone)]
enum Canned {
    Http(u16, String),
    Fail(HfError),
}

/// The two answers of a listing that succeeds.
fn good_listing() -> Vec<Canned> {
    vec![
        Canned::Http(200, refs_json()),
        Canned::Http(200, tree_json()),
    ]
}

// ── Failures and gates ────────────────────────────────────────────

/// A manager failure, by kind (the variants the fakes can answer).
#[derive(Clone, Copy, Debug)]
enum Kind {
    NotAuthorized,
    Io,
    Unavailable,
    Other,
    Changed,
}

fn make(kind: Kind) -> ClientError {
    match kind {
        Kind::NotAuthorized => ClientError::NotAuthorized,
        Kind::Io => ClientError::Io("the file could not be read".to_string()),
        Kind::Unavailable => ClientError::Unavailable,
        Kind::Other => ClientError::Other("the manager said so".to_string()),
        Kind::Changed => ClientError::Changed,
    }
}

/// A call parked at a gate: it notes its arrival and waits until `open`.
struct Gate {
    held: Mutex<bool>,
    cvar: Condvar,
    reached: Mutex<usize>,
}

impl Gate {
    fn shut() -> Arc<Gate> {
        Arc::new(Gate {
            held: Mutex::new(true),
            cvar: Condvar::new(),
            reached: Mutex::new(0),
        })
    }

    /// Called by a fake: note the arrival, then wait for `open` (bounded, so a
    /// failing test does not hang the runner).
    fn pass(&self) {
        *self.reached.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        let until = Instant::now() + DEADLINE;
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        while *held {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let (guard, _) = self
                .cvar
                .wait_timeout(held, left)
                .unwrap_or_else(|e| e.into_inner());
            held = guard;
        }
    }

    fn reached(&self) -> usize {
        *self.reached.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn open(&self) {
        *self.held.lock().unwrap_or_else(|e| e.into_inner()) = false;
        self.cvar.notify_all();
    }
}

/// Polls `holds` until it is true, failing with `what` at the deadline.
fn eventually(what: &str, mut holds: impl FnMut() -> bool) {
    let until = Instant::now() + DEADLINE;
    while !holds() {
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Waits until every task that holds the account has finished: the strong count is back at rest.
fn settled(app: &App) {
    let rest = app.rest;
    eventually("a task still holds the account", || {
        Arc::strong_count(&app.account) == rest
    });
}

/// Polls `holds` for [`WATCH`]: it must stay false the whole time.
fn never(what: &str, mut holds: impl FnMut() -> bool) {
    let until = Instant::now() + WATCH;
    while Instant::now() < until {
        assert!(!holds(), "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

// ── The fake manager ──────────────────────────────────────────────

/// One scripted `HfCredentials` answer.
#[derive(Clone)]
enum ReadStep {
    Ok,
    Fail(Kind),
    Stall(Arc<Gate>),
}

/// One scripted `ClearHfTokenAs` answer.
#[derive(Clone)]
enum ClearStep {
    Ok,
    Fail(Kind),
    /// Parks, then clears: the write goes on after the handler gave up.
    Stall(Arc<Gate>),
    /// Clears, then answers the failure: the write landed and the answer was lost.
    Landed(Kind),
}

/// One scripted `RefreshHfToken` answer: optionally parked, then the record
/// is written (`write`), the record is set to `after` (`Some(None)` clears
/// it, `Some(Some(r))` holds `r`), and the answer is `fail` or `Ok`.
#[derive(Clone)]
struct RefreshStep {
    stall: Option<Arc<Gate>>,
    write: bool,
    fail: Option<Kind>,
    after: Option<Option<Record>>,
}

/// The fake manager's state: the record, and the scripts its verbs follow in
/// call order (an empty script is the normal answer).
struct State {
    record: Option<Record>,
    reads: VecDeque<ReadStep>,
    clear: ClearStep,
    refresh: VecDeque<RefreshStep>,
    /// Every connect answers this failure.
    connect_fail: Option<Kind>,
    /// Only a connect for a named principal (the clear's) answers this failure.
    connect_user_fail: Option<Kind>,
    /// The `expected` digest of each `RefreshHfToken`, in call order.
    expected: Vec<String>,
}

#[derive(Clone)]
struct FakeManager {
    state: Arc<Mutex<State>>,
    log: Arc<Mutex<Vec<String>>>,
}

impl FakeManager {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn note(&self, what: &str) {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(what.to_string());
    }
}

impl ManagerClient for FakeManager {
    fn hf_credentials(&self) -> Result<Option<Record>, ClientError> {
        self.note("manager read");
        let step = self.state().reads.pop_front().unwrap_or(ReadStep::Ok);
        match step {
            ReadStep::Ok => Ok(self.state().record.clone()),
            ReadStep::Fail(kind) => Err(make(kind)),
            ReadStep::Stall(gate) => {
                gate.pass();
                Ok(self.state().record.clone())
            }
        }
    }

    fn set_hf_token(&self, _principal: &str, record: &Record) -> Result<(), ClientError> {
        self.note("manager set");
        self.state().record = Some(record.clone());
        Ok(())
    }

    fn clear_hf_token(&self, _principal: &str) -> Result<(), ClientError> {
        self.note("manager clear");
        let step = std::mem::replace(&mut self.state().clear, ClearStep::Ok);
        match step {
            ClearStep::Ok => {
                self.state().record = None;
                Ok(())
            }
            ClearStep::Fail(kind) => Err(make(kind)),
            ClearStep::Stall(gate) => {
                gate.pass();
                self.state().record = None;
                Ok(())
            }
            ClearStep::Landed(kind) => {
                self.state().record = None;
                Err(make(kind))
            }
        }
    }

    fn refresh_hf_token(&self, expected: &str, record: &Record) -> Result<(), ClientError> {
        self.note("manager refresh");
        let step = {
            let mut state = self.state();
            state.expected.push(expected.to_string());
            state.refresh.pop_front()
        };
        if let Some(step) = step {
            if let Some(gate) = &step.stall {
                gate.pass();
            }
            let mut state = self.state();
            if step.write {
                state.record = Some(record.clone());
            }
            if let Some(after) = step.after {
                state.record = after;
            }
            return match step.fail {
                Some(kind) => Err(make(kind)),
                None => Ok(()),
            };
        }
        // The normal answer: the held refresh token must be the expected one.
        let mut state = self.state();
        let Some(current) = state.record.clone() else {
            return Err(ClientError::Changed);
        };
        if sha256_hex(current.refresh.secret()) != expected {
            return Err(ClientError::Changed);
        }
        state.record = Some(record.clone());
        Ok(())
    }

    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec!["default".into()])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Active)
    }
    fn instances(&self) -> Result<Vec<pai_core::client::InstanceInfo>, ClientError> {
        Ok(vec![])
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
    fn model_info(&self, _profile: &str) -> Result<ModelInfoReply, ClientError> {
        Err(ClientError::Other("unused".into()))
    }
}

// ── The fake Hugging Face ─────────────────────────────────────────

/// Answers each `get` from a FIFO, records the token label and the URL, and
/// can park the tree call at a gate.
#[derive(Clone)]
struct FakeFetch {
    answers: Arc<Mutex<VecDeque<Canned>>>,
    tokens: Arc<Mutex<Vec<Option<String>>>>,
    urls: Arc<Mutex<Vec<String>>>,
    tree_gate: Arc<Mutex<Option<Arc<Gate>>>>,
}

impl FakeFetch {
    fn new(answers: Vec<Canned>) -> FakeFetch {
        FakeFetch {
            answers: Arc::new(Mutex::new(answers.into())),
            tokens: Arc::new(Mutex::new(Vec::new())),
            urls: Arc::new(Mutex::new(Vec::new())),
            tree_gate: Arc::new(Mutex::new(None)),
        }
    }
    /// The label of the token each call carried, in call order.
    fn carried(&self) -> Vec<&'static str> {
        self.tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(label)
            .collect()
    }
    fn calls(&self) -> usize {
        self.urls.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
    fn urls(&self) -> Vec<String> {
        self.urls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn gate_tree(&self, gate: Arc<Gate>) {
        *self.tree_gate.lock().unwrap_or_else(|e| e.into_inner()) = Some(gate);
    }
}

impl Fetch for FakeFetch {
    fn get(&self, url: &str, token: Option<&Token>) -> Result<(u16, String), HfError> {
        self.tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(token.map(|t| t.secret().to_string()));
        self.urls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(url.to_string());
        let gate = self
            .tree_gate
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(gate) = gate.filter(|_| url.contains("/tree/")) {
            gate.pass();
        }
        let next = self
            .answers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front();
        match next.unwrap_or(Canned::Http(599, "no canned answer".to_string())) {
            Canned::Http(status, body) => Ok((status, body)),
            Canned::Fail(error) => Err(error),
        }
    }

    fn get_range(
        &self,
        _url: &str,
        _token: Option<&Token>,
        _start: u64,
        _len: u64,
    ) -> Result<(u16, Vec<u8>), HfError> {
        Err(HfError::Network("the bff lists, it reads no range".into()))
    }
}

/// The fake Hugging Face `POST`s: `token` (the refresh) and `revoke`, each
/// answering its queue in call order (a missing answer is 599), recording every
/// body, and the refresh optionally parked at a gate.
/// The scripted answers of each kind of Hugging Face `POST`, in call order.
type PostAnswers = Arc<Mutex<HashMap<&'static str, VecDeque<(u16, String)>>>>;

#[derive(Clone)]
struct FakePost {
    answers: PostAnswers,
    posts: Arc<Mutex<Vec<(&'static str, String)>>>,
    log: Arc<Mutex<Vec<String>>>,
    token_gate: Arc<Mutex<Option<Arc<Gate>>>>,
    revoke_gate: Arc<Mutex<Option<Arc<Gate>>>>,
}

impl FakePost {
    fn new(answers: Vec<(&'static str, u16, String)>, log: Arc<Mutex<Vec<String>>>) -> FakePost {
        let mut by_kind: HashMap<&'static str, VecDeque<(u16, String)>> = HashMap::new();
        for (kind, status, body) in answers {
            by_kind.entry(kind).or_default().push_back((status, body));
        }
        FakePost {
            answers: Arc::new(Mutex::new(by_kind)),
            posts: Arc::new(Mutex::new(Vec::new())),
            log,
            token_gate: Arc::new(Mutex::new(None)),
            revoke_gate: Arc::new(Mutex::new(None)),
        }
    }
    fn count(&self, kind: &str) -> usize {
        self.posts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(k, _)| *k == kind)
            .count()
    }
    /// Whether any post of `kind` carried `text` in its body.
    fn sent(&self, kind: &str, text: &str) -> bool {
        self.posts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|(k, body)| *k == kind && body.contains(text))
    }
    /// The bodies of the posts of `kind`, in call order.
    fn bodies(&self, kind: &str) -> Vec<String> {
        self.posts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(k, _)| *k == kind)
            .map(|(_, body)| body.clone())
            .collect()
    }
    fn gate_token(&self, gate: Arc<Gate>) {
        *self.token_gate.lock().unwrap_or_else(|e| e.into_inner()) = Some(gate);
    }
    fn gate_revoke(&self, gate: Arc<Gate>) {
        *self.revoke_gate.lock().unwrap_or_else(|e| e.into_inner()) = Some(gate);
    }
}

impl Post for FakePost {
    fn post(&self, url: &str, body: &str, _content_type: &str) -> Result<(u16, String), HfError> {
        let kind = if url.ends_with("oauth/token") {
            "token"
        } else if url.ends_with("api/credentials/revoke") {
            "revoke"
        } else {
            "other"
        };
        self.posts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((kind, body.to_string()));
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("hf post {kind}"));
        if kind == "token" {
            let gate = self
                .token_gate
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if let Some(gate) = gate {
                gate.pass();
            }
        }
        if kind == "revoke" {
            let gate = self
                .revoke_gate
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if let Some(gate) = gate {
                gate.pass();
            }
        }
        let next = self
            .answers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(kind)
            .and_then(|queue| queue.pop_front());
        Ok(next.unwrap_or((599, "no canned answer".to_string())))
    }
}

// ── The app ───────────────────────────────────────────────────────

struct App {
    rest: usize,
    router: Router,
    account: Arc<Account>,
    log: Arc<Mutex<Vec<String>>>,
    state: Arc<Mutex<State>>,
    fetch: FakeFetch,
    post: FakePost,
    connects: Arc<AtomicUsize>,
}

/// An app holding `record` (or none), a listing answering `canned`, the
/// Hugging Face posts answering `posts`, and the account read and written
/// under `timeout`; `client_id` is the app's client id.
fn app_with(
    timeout: Duration,
    client_id: Option<&str>,
    record: Option<Record>,
    canned: Vec<Canned>,
    posts: Vec<(&'static str, u16, String)>,
) -> App {
    app_split(timeout, timeout, client_id, record, canned, posts)
}

/// An app whose account reads under `timeout` and writes under `write_timeout`.
fn app_split(
    timeout: Duration,
    write_timeout: Duration,
    client_id: Option<&str>,
    record: Option<Record>,
    canned: Vec<Canned>,
    posts: Vec<(&'static str, u16, String)>,
) -> App {
    let log = Arc::new(Mutex::new(Vec::new()));
    let state = Arc::new(Mutex::new(State {
        record,
        reads: VecDeque::new(),
        clear: ClearStep::Ok,
        refresh: VecDeque::new(),
        connect_fail: None,
        connect_user_fail: None,
        expected: Vec::new(),
    }));
    let connects = Arc::new(AtomicUsize::new(0));
    let (st, l, c) = (state.clone(), log.clone(), connects.clone());
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        let (all, user) = {
            let s = st.lock().unwrap_or_else(|e| e.into_inner());
            (s.connect_fail, s.connect_user_fail)
        };
        if let Some(kind) = all {
            return Err(make(kind));
        }
        if principal.is_some() {
            if let Some(kind) = user {
                return Err(make(kind));
            }
        }
        Ok(Box::new(FakeManager {
            state: st.clone(),
            log: l.clone(),
        }) as Client)
    });
    let fetch = FakeFetch::new(canned);
    let post = FakePost::new(posts, log.clone());
    let (router, account) = pai_bff::router_with_hf_account(
        connect,
        timeout,
        write_timeout,
        Arc::new(FakeAuth),
        session_clock(),
        wall_clock(),
        KEY,
        Arc::new(fetch.clone()),
        Arc::new(post.clone()),
        client_id,
    );
    App {
        rest: Arc::strong_count(&account),
        router,
        account,
        log,
        state,
        fetch,
        post,
        connects,
    }
}

fn app(
    client_id: Option<&str>,
    record: Option<Record>,
    canned: Vec<Canned>,
    posts: Vec<(&'static str, u16, String)>,
) -> App {
    app_with(TIMEOUT, client_id, record, canned, posts)
}

impl App {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn manager_log(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    /// How many times `event` was logged.
    fn count(&self, event: &str) -> usize {
        self.manager_log().iter().filter(|e| *e == event).count()
    }
    fn record(&self) -> Option<Record> {
        self.state().record.clone()
    }
    fn set_record(&self, record: Option<Record>) {
        self.state().record = record;
    }
    fn script_reads(&self, steps: Vec<ReadStep>) {
        self.state().reads = steps.into();
    }
    fn script_clear(&self, step: ClearStep) {
        self.state().clear = step;
    }
    fn script_refresh(&self, steps: Vec<RefreshStep>) {
        self.state().refresh = steps.into();
    }
    fn connect_fails(&self, kind: Option<Kind>) {
        self.state().connect_fail = kind;
    }
    /// The `expected` digests of the refresh calls, in call order.
    fn expected(&self) -> Vec<String> {
        self.state().expected.clone()
    }
    /// Sign in as `alice` and return the cookie the browser sends back.
    async fn sign_in(&self) -> String {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/api/session")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "username": "alice", "password": "correct horse" }).to_string(),
            ))
            .expect("request");
        request.extensions_mut().insert(axum::extract::ConnectInfo(
            CLIENT.parse::<SocketAddr>().expect("address"),
        ));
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
}

/// The session clock: frozen, no session ends in these tests.
fn session_clock() -> Clock {
    let now = Instant::now();
    Arc::new(move || now)
}

/// The wall clock the record is read against: frozen at `NOW`.
fn wall_clock() -> UnixClock {
    Arc::new(|| NOW)
}

/// The authenticator: `alice` with one password.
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

/// One answer: its status and body.
struct Answer {
    status: StatusCode,
    body: String,
}

impl Answer {
    /// The body with the tokens replaced, for a failure message.
    fn shown(&self) -> String {
        self.body
            .replace(OLD_ACCESS, "<old access>")
            .replace(OLD_REFRESH, "<old refresh>")
            .replace(NEW_ACCESS, "<new access>")
            .replace(NEW_REFRESH, "<new refresh>")
            .replace(OTHER_ACCESS, "<other access>")
            .replace(OTHER_REFRESH, "<other refresh>")
            .replace(RESERVED_REFRESH, "<reserved refresh>")
    }
    fn holds_token(&self) -> bool {
        [
            OLD_ACCESS,
            OLD_REFRESH,
            NEW_ACCESS,
            NEW_REFRESH,
            OTHER_ACCESS,
            OTHER_REFRESH,
            RESERVED_REFRESH,
        ]
        .iter()
        .any(|t| self.body.contains(t))
    }
    fn json(&self) -> Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.shown()))
    }
    /// An error answer: the status and `{"key", "args"}`.
    fn assert_error(&self, status: StatusCode, key: &str, args: &[&str]) {
        assert_eq!(self.status, status, "status: {}", self.shown());
        assert_eq!(
            self.json(),
            json!({ "key": key, "args": args }),
            "{}",
            self.shown()
        );
    }
    fn assert_status(&self, status: StatusCode) {
        assert_eq!(self.status, status, "status: {}", self.shown());
    }
}

/// `method uri` through `router`, with the cookie and extra headers, answered in time.
async fn send_with(
    router: Router,
    method: Method,
    uri: &str,
    cookie: Option<&str>,
    headers: &[(&str, &str)],
) -> Answer {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "localhost");
    if let Some(c) = cookie {
        builder = builder.header(header::COOKIE, c);
    }
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let request = builder.body(Body::empty()).expect("request");
    let response = tokio::time::timeout(DEADLINE, router.oneshot(request))
        .await
        .unwrap_or_else(|_| panic!("no answer to {uri} within {DEADLINE:?}"))
        .expect("infallible");
    let status = response.status();
    let bytes = tokio::time::timeout(DEADLINE, response.into_body().collect())
        .await
        .expect("body read in time")
        .expect("body readable")
        .to_bytes();
    Answer {
        status,
        body: String::from_utf8_lossy(&bytes).to_string(),
    }
}

/// `method uri` through `router`, with the cookie, answered in time.
async fn send(router: Router, method: Method, uri: &str, cookie: Option<&str>) -> Answer {
    send_with(router, method, uri, cookie, &[]).await
}

/// Checks one field of a reply without printing its value.
fn field_is(json: &Value, key: &str, expected: Value) {
    assert!(json[key] == expected, "{key} is not as pinned");
}

/// A refresh step: optionally parked, then the write, `after`, the answer.
fn step(
    stall: Option<Arc<Gate>>,
    write: bool,
    fail: Option<Kind>,
    after: Option<Option<Record>>,
) -> RefreshStep {
    RefreshStep {
        stall,
        write,
        fail,
        after,
    }
}

// ── No session, the manager's read ─────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_no_session_is_401_for_the_account_and_nothing_is_done() {
    let app = app(Some(CLIENT_ID), Some(fresh()), good_listing(), vec![]);
    for method in [Method::GET, Method::DELETE] {
        let answer = send(app.router.clone(), method, ACCOUNT_URL, None).await;
        answer.assert_error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    }
    assert_eq!(app.connects.load(Ordering::SeqCst), 0, "connected");
    assert!(app.manager_log().is_empty(), "the manager was asked");
    assert_eq!(app.post.count("revoke"), 0, "a revoke was posted");
    assert_eq!(app.fetch.calls(), 0, "Hugging Face was asked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_get_with_the_manager_unavailable_is_503_client_unavailable() {
    let app = app(Some(CLIENT_ID), Some(fresh()), vec![], vec![]);
    let cookie = app.sign_in().await;
    app.script_reads(vec![ReadStep::Fail(Kind::Unavailable)]);
    let answer = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    answer.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_get_with_the_manager_connect_unavailable_is_503_client_unavailable() {
    let app = app(Some(CLIENT_ID), Some(fresh()), vec![], vec![]);
    let cookie = app.sign_in().await;
    app.connect_fails(Some(Kind::Unavailable));
    let answer = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    answer.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_the_bffs_own_not_authorized_on_a_read_is_502_and_keeps_the_session() {
    let app = app(Some(CLIENT_ID), Some(fresh()), vec![], vec![]);
    let cookie = app.sign_in().await;
    app.script_reads(vec![ReadStep::Fail(Kind::NotAuthorized)]);
    let refused = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    refused.assert_error(StatusCode::BAD_GATEWAY, "client-not-authorized", &[]);
    let kept = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    assert!(kept.status != StatusCode::UNAUTHORIZED, "the session ended");
    kept.assert_status(StatusCode::OK);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_the_bffs_own_not_authorized_on_a_delete_is_502_and_keeps_the_session() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![],
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    app.script_reads(vec![ReadStep::Fail(Kind::NotAuthorized)]);
    let refused = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    refused.assert_error(StatusCode::BAD_GATEWAY, "client-not-authorized", &[]);
    assert_eq!(app.count("manager clear"), 0, "the record was cleared");
    let kept = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    kept.assert_status(StatusCode::OK);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_an_unreadable_record_is_still_cleared_with_revoked_false() {
    let app = app(Some(CLIENT_ID), Some(fresh()), vec![], vec![]);
    let cookie = app.sign_in().await;
    app.script_reads(vec![ReadStep::Fail(Kind::Io)]);
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_status(StatusCode::OK);
    field_is(&answer.json(), "revoked", json!(false));
    assert_eq!(app.count("manager clear"), 1, "the clear was not asked");
    assert!(app.record().is_none(), "the record stood");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_delete_whose_read_is_unavailable_clears_nothing() {
    let app = app(Some(CLIENT_ID), Some(fresh()), vec![], vec![]);
    let cookie = app.sign_in().await;
    app.script_reads(vec![ReadStep::Fail(Kind::Unavailable)]);
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_status(StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(app.count("manager clear"), 0, "the record was cleared");
    assert!(app.record().is_some(), "the record was cleared");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_delete_whose_read_is_other_clears_nothing_and_answers_502() {
    let app = app(Some(CLIENT_ID), Some(fresh()), vec![], vec![]);
    let cookie = app.sign_in().await;
    app.script_reads(vec![ReadStep::Fail(Kind::Other)]);
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_error(StatusCode::BAD_GATEWAY, "client-other", &[]);
    assert_eq!(app.count("manager clear"), 0, "the record was cleared");
}

// ── DELETE under WriteState ────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_delete_not_asked_is_503_and_the_task_never_clears() {
    let app = app_with(SHORT, Some(CLIENT_ID), Some(fresh()), vec![], vec![]);
    let cookie = app.sign_in().await;
    let gate = Gate::shut();
    app.script_reads(vec![ReadStep::Stall(gate.clone())]);
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
    gate.open();
    settled(&app);
    assert_eq!(
        app.count("manager clear"),
        0,
        "the write went on after the handler gave up"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_delete_asked_and_timed_out_is_504_and_the_task_goes_on() {
    let app = app_with(
        SHORT,
        Some(CLIENT_ID),
        Some(fresh()),
        [good_listing(), good_listing()].concat(),
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    let warm = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    warm.assert_status(StatusCode::OK);
    let gate = Gate::shut();
    app.script_clear(ClearStep::Stall(gate.clone()));
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[]);
    gate.open();
    eventually("the task did not revoke the refresh token", || {
        app.post.sent("revoke", OLD_REFRESH)
    });
    assert!(app.record().is_none(), "the task did not clear the record");
    let after = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    after.assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.calls(),
        4,
        "the listing before the delete was kept by the cache"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_dropped_delete_still_clears_and_revokes() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![],
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    let gate = Gate::shut();
    app.script_clear(ClearStep::Stall(gate.clone()));
    let router = app.router.clone();
    let request =
        tokio::spawn(async move { send(router, Method::DELETE, ACCOUNT_URL, Some(&cookie)).await });
    eventually("the clear was not asked", || app.count("manager clear") > 0);
    request.abort();
    gate.open();
    eventually("the dropped delete did not revoke", || {
        app.post.sent("revoke", OLD_REFRESH)
    });
    assert!(app.record().is_none(), "the dropped delete did not clear");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_delete_waits_for_a_refresh_write_and_the_task_clears_nothing_once_given_up() {
    let app = app_with(
        SHORT,
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![("token", 200, token_body())],
    );
    let cookie = app.sign_in().await;
    let gate = Gate::shut();
    app.state()
        .refresh
        .push_back(step(Some(gate.clone()), true, None, None));
    let account = app.account.clone();
    let tick = std::thread::spawn(move || account.refresh_tick());
    eventually("the refresh was not asked", || {
        app.count("manager refresh") == 1
    });
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
    gate.open();
    tick.join().expect("the tick finished");
    settled(&app);
    assert_eq!(
        app.count("manager clear"),
        0,
        "a write went on after the delete gave up"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_refresh_landing_before_a_delete_s_read_is_revoked_by_the_delete() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 200, token_body()),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    let cookie = app.sign_in().await;
    app.account.refresh_tick();
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_status(StatusCode::OK);
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the pair the refresh landed was not revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_refresh_in_flight_at_a_delete_leaves_no_unrevoked_pair() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 200, token_body()),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    let gate = Gate::shut();
    app.post.gate_token(gate.clone());
    let cookie = app.sign_in().await;
    let account = app.account.clone();
    let tick = std::thread::spawn(move || account.refresh_tick());
    eventually("the refresh was not asked of Hugging Face", || {
        gate.reached() == 1
    });
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_status(StatusCode::OK);
    gate.open();
    tick.join().expect("the tick finished");
    assert!(
        app.record().is_none(),
        "the refresh wrote a record after the disconnect"
    );
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the new pair was not revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_delete_still_clears_the_record_when_the_revoke_fails() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![],
        vec![("revoke", 500, "down".to_string())],
    );
    let cookie = app.sign_in().await;
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_status(StatusCode::OK);
    field_is(&answer.json(), "revoked", json!(false));
    assert!(app.record().is_none(), "the local clear did not stand");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_delete_revokes_the_refresh_token_and_clears_the_record() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![],
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_status(StatusCode::OK);
    field_is(&answer.json(), "revoked", json!(true));
    assert!(app.record().is_none(), "the record was not cleared");
    assert!(
        app.post.sent("revoke", OLD_REFRESH),
        "the refresh token was not revoked"
    );
    assert!(
        !app.post.sent("revoke", OLD_ACCESS),
        "the access token was sent to the revoke"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_delete_with_a_pending_pair_revokes_it_and_the_held_refresh_token() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 200, token_body()),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    let cookie = app.sign_in().await;
    // The write fails and the re-read after it fails too: the pair stays pending.
    app.script_reads(vec![ReadStep::Ok, ReadStep::Fail(Kind::Io)]);
    app.script_refresh(vec![step(None, false, Some(Kind::Io), None)]);
    app.account.refresh_tick();
    assert_eq!(
        app.post.count("revoke"),
        0,
        "a pending pair was revoked by the tick"
    );
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_status(StatusCode::OK);
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the pending pair was not revoked"
    );
    assert!(
        app.post.sent("revoke", OLD_REFRESH),
        "the held refresh token was not revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_disconnect_empties_the_listing_cache() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        [good_listing(), good_listing()].concat(),
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    let first = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    first.assert_status(StatusCode::OK);
    assert_eq!(app.fetch.calls(), 2, "the first listing");
    let cleared = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    cleared.assert_status(StatusCode::OK);
    let second = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    second.assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.calls(),
        4,
        "the listing after a disconnect was served from the cache"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_listing_overtaken_by_a_disconnect_is_not_kept() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        [good_listing(), good_listing()].concat(),
        vec![("revoke", 200, "{}".to_string())],
    );
    let gate = Gate::shut();
    app.fetch.gate_tree(gate.clone());
    let cookie = app.sign_in().await;
    let router = app.router.clone();
    let listing_cookie = cookie.clone();
    let listing =
        tokio::spawn(
            async move { send(router, Method::GET, LISTING_URL, Some(&listing_cookie)).await },
        );
    eventually("the listing did not reach the tree call", || {
        gate.reached() == 1
    });
    let cleared = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    cleared.assert_status(StatusCode::OK);
    gate.open();
    let first = listing.await.expect("the listing task finished");
    first.assert_status(StatusCode::OK);
    let second = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    second.assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.calls(),
        4,
        "a listing read across a disconnect was kept in the cache"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_clear_not_authorized_is_403_and_ends_the_session_with_a_record() {
    let app = app(Some(CLIENT_ID), Some(fresh()), vec![], vec![]);
    let cookie = app.sign_in().await;
    app.script_clear(ClearStep::Fail(Kind::NotAuthorized));
    let refused = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    refused.assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
    let after = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    after.assert_error(StatusCode::UNAUTHORIZED, "session-required", &[]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_clear_not_authorized_without_a_record_is_403_and_ends_the_session() {
    let app = app(Some(CLIENT_ID), None, vec![], vec![]);
    let cookie = app.sign_in().await;
    app.script_clear(ClearStep::Fail(Kind::NotAuthorized));
    let refused = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    refused.assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
    let after = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    after.assert_error(StatusCode::UNAUTHORIZED, "session-required", &[]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_cross_origin_delete_is_403_and_clears_nothing() {
    let app = app(Some(CLIENT_ID), Some(fresh()), vec![], vec![]);
    let cookie = app.sign_in().await;
    let answer = send_with(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
        &[("origin", "https://evil.example")],
    )
    .await;
    answer.assert_error(StatusCode::FORBIDDEN, "request-cross-origin", &[]);
    assert_eq!(app.count("manager clear"), 0, "the record was cleared");
    assert!(app.record().is_some(), "the record was cleared");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_same_origin_delete_is_not_refused_by_the_guard() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![],
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    let answer = send_with(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
        &[("origin", "http://localhost")],
    )
    .await;
    answer.assert_status(StatusCode::OK);
}

// ── The refresh ───────────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_refresh_tick_with_no_record_posts_nothing() {
    let app = app(Some(CLIENT_ID), None, vec![], vec![]);
    app.account.refresh_tick();
    assert_eq!(app.post.count("token"), 0, "a refresh was posted");
    assert!(app.record().is_none(), "a record was written");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_refresh_tick_posts_nothing_while_the_token_is_not_due() {
    let app = app(Some(CLIENT_ID), Some(fresh()), vec![], vec![]);
    app.account.refresh_tick();
    assert_eq!(app.post.count("token"), 0, "a refresh was posted");
    assert_eq!(app.count("manager refresh"), 0, "the record was refreshed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_refresh_happens_once_under_two_ticks() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![("token", 200, token_body())],
    );
    app.account.refresh_tick();
    app.account.refresh_tick();
    assert_eq!(app.post.count("token"), 1, "refreshes posted");
    assert_eq!(app.count("manager refresh"), 1, "refreshes written");
    assert!(
        app.record()
            .is_some_and(|r| r.access.secret() == NEW_ACCESS),
        "the record does not hold the new access token"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_two_concurrent_ticks_ask_hugging_face_once() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![("token", 200, token_body())],
    );
    let gate = Gate::shut();
    app.post.gate_token(gate.clone());
    let first = app.account.clone();
    let a = std::thread::spawn(move || first.refresh_tick());
    eventually("the first tick was not parked in its token post", || {
        gate.reached() == 1
    });
    let second = app.account.clone();
    let b = std::thread::spawn(move || second.refresh_tick());
    never(
        "the second tick asked Hugging Face while the first was in flight",
        || app.post.count("token") > 1,
    );
    gate.open();
    a.join().expect("the first tick finished");
    b.join().expect("the second tick finished");
    assert_eq!(app.post.count("token"), 1, "refreshes posted");
    assert_eq!(app.count("manager refresh"), 1, "refreshes written");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_transient_refresh_failure_is_retried_at_the_next_tick() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 500, "try later".to_string()),
            ("token", 200, token_body()),
        ],
    );
    app.account.refresh_tick();
    assert!(
        app.record()
            .is_some_and(|r| r.access.secret() == OLD_ACCESS),
        "the failed refresh wrote a record"
    );
    app.account.refresh_tick();
    assert_eq!(app.post.count("token"), 2, "refreshes posted");
    assert!(
        app.record()
            .is_some_and(|r| r.access.secret() == NEW_ACCESS),
        "the retry did not write the new pair"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_invalid_grant_is_asked_once_and_no_more() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![("token", 400, invalid_grant())],
    );
    app.account.refresh_tick();
    app.account.refresh_tick();
    assert_eq!(app.post.count("token"), 1, "refreshes posted");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_invalid_grant_answers_refresh_failed_on_the_account() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![("token", 400, invalid_grant())],
    );
    let cookie = app.sign_in().await;
    app.account.refresh_tick();
    let answer = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    assert!(
        answer.json()["state"] == json!("refresh-failed"),
        "state is not refresh-failed"
    );
    assert!(
        app.record()
            .is_some_and(|r| r.access.secret() == OLD_ACCESS),
        "the refused refresh wrote a record"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_invalid_grant_then_a_new_record_is_refreshed() {
    let new_refresh = "hf_oauth_second_refresh_0005";
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 400, invalid_grant()),
            ("token", 200, token_body()),
        ],
    );
    app.account.refresh_tick();
    app.set_record(Some(record(
        "hf_oauth_second_access_0005",
        new_refresh,
        NOW - 3000,
        NOW + 600,
    )));
    app.account.refresh_tick();
    assert_eq!(
        app.post.count("token"),
        2,
        "the new record was not refreshed"
    );
    assert!(
        app.post.sent("token", new_refresh),
        "the new record's refresh token was not asked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_refresh_answer_without_a_refresh_token_keeps_the_old_one() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![("token", 200, token_json(NEW_ACCESS, None, "gated-repos"))],
    );
    app.account.refresh_tick();
    let held = app.record().expect("a record");
    assert!(
        held.access.secret() == NEW_ACCESS,
        "the new access token was not written"
    );
    assert!(
        held.refresh.secret() == OLD_REFRESH,
        "the refresh token was not kept"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_scope_too_wide_on_a_refresh_revokes_the_new_refresh_and_writes_nothing() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            (
                "token",
                200,
                token_json(NEW_ACCESS, Some(NEW_REFRESH), "gated-repos admin"),
            ),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    let cookie = app.sign_in().await;
    app.account.refresh_tick();
    assert_eq!(app.count("manager refresh"), 0, "the pair was written");
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the new refresh token was not revoked"
    );
    assert!(
        !app.post.sent("revoke", OLD_REFRESH),
        "the held refresh token was revoked"
    );
    let answer = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    assert!(
        answer.json()["state"] == json!("refresh-failed"),
        "state is not refresh-failed"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_scope_too_wide_with_the_held_refresh_token_revokes_the_access_alone() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            (
                "token",
                200,
                token_json(NEW_ACCESS, Some(OLD_REFRESH), "gated-repos admin"),
            ),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    app.account.refresh_tick();
    assert!(
        app.post.sent("revoke", NEW_ACCESS),
        "the new access token was not revoked"
    );
    assert!(
        !app.post.sent("revoke", OLD_REFRESH),
        "the held refresh token was revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_the_refresh_form_carries_the_grant_the_client_id_and_a_reserved_token() {
    let record_with_reserved = record(OLD_ACCESS, RESERVED_REFRESH, NOW - 3000, NOW + 600);
    let app = app(
        Some(CLIENT_ID),
        Some(record_with_reserved),
        vec![],
        vec![("token", 200, token_body())],
    );
    app.account.refresh_tick();
    let bodies = app.post.bodies("token");
    let body = bodies.first().expect("a refresh was posted");
    assert!(
        form_value(body, "grant_type").as_deref() == Some("refresh_token"),
        "the grant is not refresh_token"
    );
    assert!(
        form_value(body, "client_id").as_deref() == Some(CLIENT_ID),
        "the client id is not sent"
    );
    assert!(
        form_value(body, "refresh_token").as_deref() == Some(RESERVED_REFRESH),
        "the reserved refresh token does not decode to itself"
    );
    let expected = app.expected();
    assert!(
        expected.first().map(String::as_str) == Some(sha256_hex(RESERVED_REFRESH).as_str()),
        "the expected digest is not the SHA-256 of the held refresh token"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_io_after_a_landed_write_revokes_nothing() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![("token", 200, token_body())],
    );
    app.script_refresh(vec![step(None, true, Some(Kind::Io), None)]);
    app.account.refresh_tick();
    assert_eq!(
        app.post.count("revoke"),
        0,
        "a pair the record holds was revoked"
    );
    assert!(
        app.record()
            .is_some_and(|r| r.access.secret() == NEW_ACCESS),
        "the landed write was undone"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_io_before_the_write_with_the_old_pair_held_is_pending_and_never_revokes() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![("token", 200, token_body())],
    );
    app.script_refresh(vec![step(None, false, Some(Kind::Io), None)]);
    app.account.refresh_tick();
    assert_eq!(app.post.count("revoke"), 0, "a pending pair was revoked");
    assert_eq!(
        app.count("manager refresh"),
        1,
        "the first write was not asked"
    );
    // The next tick settles the pending pair first: compare-and-swap again,
    // and Hugging Face is not asked a second time.
    app.account.refresh_tick();
    assert_eq!(
        app.post.count("token"),
        1,
        "Hugging Face was asked while a pair was pending"
    );
    assert_eq!(
        app.count("manager refresh"),
        2,
        "the pending pair was not compared-and-swapped again"
    );
    assert_eq!(app.post.count("revoke"), 0, "a pending pair was revoked");
    assert!(
        app.record()
            .is_some_and(|r| r.access.secret() == NEW_ACCESS),
        "the retried write did not land"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_io_before_the_write_with_the_new_pair_held_drops_it_and_revokes_nothing() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![("token", 200, token_body())],
    );
    app.script_refresh(vec![step(
        None,
        false,
        Some(Kind::Io),
        Some(Some(record(NEW_ACCESS, NEW_REFRESH, NOW - 60, NOW + 36000))),
    )]);
    app.account.refresh_tick();
    app.account.refresh_tick();
    assert_eq!(app.post.count("revoke"), 0, "a landed pair was revoked");
    assert_eq!(
        app.count("manager refresh"),
        1,
        "a landed pair was written again"
    );
    assert_eq!(app.post.count("token"), 1, "Hugging Face was asked again");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_io_before_the_write_with_the_re_read_failing_stays_pending() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![("token", 200, token_body())],
    );
    app.script_reads(vec![ReadStep::Ok, ReadStep::Fail(Kind::Io)]);
    app.script_refresh(vec![step(None, false, Some(Kind::Io), None)]);
    app.account.refresh_tick();
    assert_eq!(app.post.count("revoke"), 0, "a pending pair was revoked");
    app.account.refresh_tick();
    assert_eq!(
        app.post.count("token"),
        1,
        "Hugging Face was asked while a pair was pending"
    );
    assert_eq!(
        app.count("manager refresh"),
        2,
        "the pending pair was not retried"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_changed_with_no_record_revokes_the_new_pair() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 200, token_body()),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    app.script_refresh(vec![step(None, false, Some(Kind::Changed), Some(None))]);
    app.account.refresh_tick();
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the new pair was not revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_changed_with_another_account_revokes_the_new_pair() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 200, token_body()),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    let other = Record {
        account: OTHER_ACCOUNT.to_string(),
        ..record(OTHER_ACCESS, OTHER_REFRESH, NOW - 60, NOW + 36000)
    };
    app.script_refresh(vec![step(
        None,
        false,
        Some(Kind::Changed),
        Some(Some(other)),
    )]);
    app.account.refresh_tick();
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the new pair was not revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_changed_with_another_client_revokes_the_new_pair() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 200, token_body()),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    let other = Record {
        client_id: OTHER_CLIENT.to_string(),
        ..record(OTHER_ACCESS, OTHER_REFRESH, NOW - 60, NOW + 36000)
    };
    app.script_refresh(vec![step(
        None,
        false,
        Some(Kind::Changed),
        Some(Some(other)),
    )]);
    app.account.refresh_tick();
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the new pair was not revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_changed_with_another_pair_of_the_same_account_and_client_drops_without_revoking() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 200, token_body()),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    let other = record(OTHER_ACCESS, OTHER_REFRESH, NOW - 60, NOW + 36000);
    app.script_refresh(vec![step(
        None,
        false,
        Some(Kind::Changed),
        Some(Some(other)),
    )]);
    app.account.refresh_tick();
    assert_eq!(
        app.post.count("revoke"),
        0,
        "a pair of the same account was revoked"
    );
    assert_eq!(app.post.count("token"), 1, "refreshes posted");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_changed_with_the_held_refresh_token_never_revokes_it() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            (
                "token",
                200,
                token_json(NEW_ACCESS, Some(OLD_REFRESH), "gated-repos"),
            ),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    app.script_refresh(vec![step(None, false, Some(Kind::Changed), None)]);
    app.account.refresh_tick();
    assert!(
        !app.post.sent("revoke", OLD_REFRESH),
        "the held refresh token was revoked"
    );
}

// ── The listing's token ───────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_the_listing_sends_the_access_token_while_it_is_fresh_and_asks_only_hugging_face() {
    let app = app(Some(CLIENT_ID), Some(fresh()), good_listing(), vec![]);
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.carried(),
        vec!["access", "access"],
        "the listing's tokens"
    );
    assert!(
        app.fetch.urls().iter().all(|url| url.starts_with(HF_HOST)),
        "a listing asked a host other than Hugging Face"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_an_expired_access_token_is_not_sent() {
    let app = app(Some(CLIENT_ID), Some(expired()), good_listing(), vec![]);
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.carried(),
        vec!["none", "none"],
        "the listing's tokens"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_the_access_token_is_not_sent_at_its_expiry_instant() {
    let at_expiry = record(OLD_ACCESS, OLD_REFRESH, NOW - 3600, NOW);
    let app = app(Some(CLIENT_ID), Some(at_expiry), good_listing(), vec![]);
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.carried(),
        vec!["none", "none"],
        "the listing's tokens"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_401_with_the_token_on_refs_is_asked_once_more_without_it() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![
            Canned::Http(401, "bad token".to_string()),
            Canned::Http(200, refs_json()),
            Canned::Http(200, tree_json()),
        ],
        vec![],
    );
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.carried(),
        vec!["access", "none", "none"],
        "the listing's tokens"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_403_with_the_token_on_refs_is_asked_once_more_without_it() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![
            Canned::Http(403, "gated".to_string()),
            Canned::Http(200, refs_json()),
            Canned::Http(200, tree_json()),
        ],
        vec![],
    );
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.carried(),
        vec!["access", "none", "none"],
        "the listing's tokens"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_401_on_the_tree_call_with_the_token_is_asked_once_more_without_it() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![
            Canned::Http(200, refs_json()),
            Canned::Http(401, "bad token".to_string()),
            Canned::Http(200, tree_json()),
        ],
        vec![],
    );
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.carried(),
        vec!["access", "access", "none"],
        "the listing's tokens"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_401_on_the_retry_too_is_one_refusal_after_one_retry() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![
            Canned::Http(401, "bad token".to_string()),
            Canned::Http(401, "no access".to_string()),
        ],
        vec![],
    );
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    answer.assert_error(StatusCode::NOT_FOUND, "hf-repo-unavailable", &[REPO]);
    assert_eq!(
        app.fetch.carried(),
        vec!["access", "none"],
        "the refs calls"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_listing_with_a_hung_manager_goes_on_anonymously() {
    let app = app(Some(CLIENT_ID), Some(fresh()), good_listing(), vec![]);
    let cookie = app.sign_in().await;
    let gate = Gate::shut();
    app.script_reads(vec![ReadStep::Stall(gate.clone())]);
    let answer = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    gate.open();
    answer.assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.carried(),
        vec!["none", "none"],
        "the listing's tokens"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_public_listing_with_no_record_sends_no_token() {
    let app = app(Some(CLIENT_ID), None, good_listing(), vec![]);
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.carried(),
        vec!["none", "none"],
        "the listing's tokens"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_the_runner_sends_the_token_on_stdin_and_never_in_the_argv() {
    let config = pai_bff::hf::runner_config(
        "https://huggingface.co/api/models/o/r/refs",
        Some(&Token(OLD_ACCESS.to_string())),
    )
    .expect("a config");
    assert!(
        config.contains(OLD_ACCESS),
        "the token is not on the stdin config"
    );
    let argv = pai_bff::hf::runner_command();
    assert!(
        !argv
            .get_args()
            .any(|a| a.to_string_lossy().contains(OLD_ACCESS)),
        "the token is in the argv"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_no_reply_of_the_account_routes_holds_a_token() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        good_listing(),
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    let account = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    let listing = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    let cleared = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    for answer in [account, listing, cleared] {
        assert!(
            !answer.holds_token(),
            "a reply holds a token: {}",
            answer.shown()
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_transport_error_naming_the_token_answers_no_text() {
    let leaked = HfError::Network(format!("curl: could not reach {OLD_ACCESS}"));
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![Canned::Fail(leaked)],
        vec![],
    );
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    answer.assert_error(StatusCode::GATEWAY_TIMEOUT, "hf-unreachable", &[]);
    assert!(!answer.holds_token(), "a reply holds a token");
}

// ── The account read ──────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_on_this_node_the_account_reads_configured_false() {
    let app = app(None, None, vec![], vec![]);
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    let json = answer.json();
    field_is(&json, "configured", json!(false));
    field_is(&json, "connected", json!(false));
    field_is(&json, "state", json!("none"));
    field_is(&json, "flow", Value::Null);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_the_account_reads_configured_with_a_client_id_and_no_record() {
    let app = app(Some(CLIENT_ID), None, vec![], vec![]);
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    let json = answer.json();
    field_is(&json, "configured", json!(true));
    field_is(&json, "connected", json!(false));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_the_account_reads_connected_with_a_fresh_record() {
    let app = app(Some(CLIENT_ID), Some(fresh()), vec![], vec![]);
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    let json = answer.json();
    field_is(&json, "connected", json!(true));
    field_is(&json, "state", json!("ok"));
    field_is(&json, "account", json!(ACCOUNT_NAME));
    field_is(&json, "scopes", json!(["gated-repos"]));
    assert!(!answer.holds_token(), "the account read holds a token");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_the_account_reads_expired_once_the_access_token_has_run_out() {
    let app = app(Some(CLIENT_ID), Some(expired()), vec![], vec![]);
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    field_is(&answer.json(), "state", json!("expired"));
}

// ── Round 3: the write bound, the clear's error table, the pending pair ──

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_read_bound_shorter_than_a_stalled_clear_still_answers_200() {
    let app = app_split(
        SHORT,
        TIMEOUT,
        Some(CLIENT_ID),
        Some(fresh()),
        vec![],
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    let gate = Gate::shut();
    app.script_clear(ClearStep::Stall(gate.clone()));
    let router = app.router.clone();
    let delete_cookie = cookie.clone();
    let request = tokio::spawn(async move {
        send(router, Method::DELETE, ACCOUNT_URL, Some(&delete_cookie)).await
    });
    eventually("the clear was not asked", || app.count("manager clear") > 0);
    // The clear stalls past the read bound, and still within the write bound.
    tokio::time::sleep(SHORT * 2).await;
    gate.open();
    let answer = request.await.expect("the delete task finished");
    answer.assert_status(StatusCode::OK);
    field_is(&answer.json(), "revoked", json!(true));
}

/// A clear that landed and then answered `kind`: the answer is 200, revoked,
/// and the listing cache is empty after it.
async fn landed_clear_answers_200(kind: Kind) {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        [good_listing(), good_listing()].concat(),
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    let warm = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    warm.assert_status(StatusCode::OK);
    app.script_clear(ClearStep::Landed(kind));
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_status(StatusCode::OK);
    field_is(&answer.json(), "revoked", json!(true));
    assert!(app.record().is_none(), "the record stood");
    let after = send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie)).await;
    after.assert_status(StatusCode::OK);
    assert_eq!(app.fetch.calls(), 4, "the listing cache was not emptied");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_landed_clear_that_answers_io_is_200_revoked_and_empties_the_cache() {
    landed_clear_answers_200(Kind::Io).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_landed_clear_that_answers_unavailable_is_200_revoked_and_empties_the_cache() {
    landed_clear_answers_200(Kind::Unavailable).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_landed_clear_that_answers_other_is_200_revoked_and_empties_the_cache() {
    landed_clear_answers_200(Kind::Other).await;
}

/// A clear that did not land (the record is still held) and answered `kind`:
/// the clear's own answer, and nothing revoked.
async fn held_clear_error_answers(kind: Kind, status: StatusCode, key: &str) {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![],
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    app.script_clear(ClearStep::Fail(kind));
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_error(status, key, &[]);
    assert_eq!(
        app.post.count("revoke"),
        0,
        "a record still held was revoked"
    );
    assert!(app.record().is_some(), "the record was cleared");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_held_clear_that_answers_io_is_502_and_revokes_nothing() {
    held_clear_error_answers(Kind::Io, StatusCode::BAD_GATEWAY, "client-other").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_held_clear_that_answers_unavailable_is_504_and_revokes_nothing() {
    held_clear_error_answers(
        Kind::Unavailable,
        StatusCode::GATEWAY_TIMEOUT,
        "client-timeout",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_held_clear_that_answers_other_is_502_and_revokes_nothing() {
    held_clear_error_answers(Kind::Other, StatusCode::BAD_GATEWAY, "client-other").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_failed_re_read_after_a_clear_error_answers_the_clear_error_and_revokes_nothing() {
    let app = app(
        Some(CLIENT_ID),
        Some(fresh()),
        vec![],
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    app.script_clear(ClearStep::Fail(Kind::Io));
    app.script_reads(vec![ReadStep::Ok, ReadStep::Fail(Kind::Io)]);
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_error(StatusCode::BAD_GATEWAY, "client-other", &[]);
    assert_eq!(
        app.post.count("revoke"),
        0,
        "a record was revoked after a failed re-read"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_revoke_past_the_bound_after_a_landed_clear_answers_200_revoked() {
    let app = app_with(
        SHORT,
        Some(CLIENT_ID),
        Some(fresh()),
        vec![],
        vec![("revoke", 200, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    let gate = Gate::shut();
    app.post.gate_revoke(gate.clone());
    let router = app.router.clone();
    let delete_cookie = cookie.clone();
    let request = tokio::spawn(async move {
        send(router, Method::DELETE, ACCOUNT_URL, Some(&delete_cookie)).await
    });
    eventually("the revoke was not asked", || gate.reached() == 1);
    // The revoke outlasts the handler's bound, which the landed clear waits past.
    tokio::time::sleep(SHORT * 2).await;
    gate.open();
    let answer = request.await.expect("the delete task finished");
    answer.assert_status(StatusCode::OK);
    field_is(&answer.json(), "revoked", json!(true));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_pending_pair_dropped_as_another_pair_of_the_same_account_is_not_asked_again() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 200, token_body()),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    let other = record(OTHER_ACCESS, OTHER_REFRESH, NOW - 60, NOW + 36000);
    app.script_refresh(vec![step(None, false, Some(Kind::Io), Some(Some(other)))]);
    app.account.refresh_tick();
    app.account.refresh_tick();
    assert_eq!(
        app.post.count("token"),
        1,
        "the dropped pair was asked again"
    );
    assert_eq!(
        app.count("manager refresh"),
        1,
        "the dropped pair was compared-and-swapped again"
    );
    assert_eq!(
        app.post.count("revoke"),
        0,
        "a pair of the same account was revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_pending_pair_held_with_another_access_lands_by_compare_and_swap_at_the_next_tick() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 200, token_body()),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    let held = record(OTHER_ACCESS, NEW_REFRESH, NOW - 60, NOW + 36000);
    app.script_refresh(vec![step(None, false, Some(Kind::Io), Some(Some(held)))]);
    app.account.refresh_tick();
    app.account.refresh_tick();
    assert_eq!(app.post.count("token"), 1, "Hugging Face was asked again");
    assert_eq!(
        app.count("manager refresh"),
        2,
        "the pending pair was not compared-and-swapped at the next tick"
    );
    assert!(
        app.record()
            .is_some_and(|r| r.access.secret() == NEW_ACCESS),
        "the pending pair did not land"
    );
    assert_eq!(app.post.count("revoke"), 0, "a landed pair was revoked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_a_pending_pair_whose_refresh_is_the_held_one_gives_exactly_one_revoke() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 200, token_body()),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    let cookie = app.sign_in().await;
    let held = record(OTHER_ACCESS, NEW_REFRESH, NOW - 60, NOW + 36000);
    app.script_refresh(vec![step(None, false, Some(Kind::Io), Some(Some(held)))]);
    app.account.refresh_tick();
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_status(StatusCode::OK);
    let bodies = app.post.bodies("revoke");
    assert_eq!(bodies.len(), 1, "the revoke count");
    assert!(
        bodies[0].contains(NEW_REFRESH),
        "the one revoke is not the refresh token"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5c_the_held_refresh_token_is_revoked_before_the_pending_one() {
    let app = app(
        Some(CLIENT_ID),
        Some(due()),
        vec![],
        vec![
            ("token", 200, token_body()),
            ("revoke", 200, "{}".to_string()),
        ],
    );
    let cookie = app.sign_in().await;
    // The write fails and the held pair stays: the pending pair differs from it.
    app.script_refresh(vec![step(None, false, Some(Kind::Io), None)]);
    app.account.refresh_tick();
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await;
    answer.assert_status(StatusCode::OK);
    let bodies = app.post.bodies("revoke");
    assert_eq!(bodies.len(), 2, "the revoke count");
    assert!(
        bodies[0].contains(OLD_REFRESH),
        "the pending pair was revoked before the held token"
    );
    assert!(
        bodies[1].contains(NEW_REFRESH),
        "the pending pair was not revoked"
    );
}
