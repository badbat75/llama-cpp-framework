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
mod hermetic;
use pai_bff::hf_account::{Account, Post, Sleep, UnixClock};
use pai_bff::session::{AuthError, Authenticator, Clock, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::{ClientError, InstanceState, ManagerClient, ManagerFile, ModelInfoReply};
use pai_core::hf::{Fetch, HfError, Token};
use pai_core::hf_account::Record;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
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
    /// The scripted `SetHfTokenAs` answers, in call order (an empty script writes and answers Ok).
    sets: VecDeque<SetStep>,
    /// The principal of each `SetHfTokenAs`, in call order.
    principals: Vec<String>,
    /// Parks the next `SetHfTokenAs` before it writes (one shot).
    set_gate: Option<Arc<Gate>>,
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

    fn set_hf_token(&self, principal: &str, record: &Record) -> Result<(), ClientError> {
        self.note("manager set");
        let step = {
            let mut state = self.state();
            state.principals.push(principal.to_string());
            state.sets.pop_front()
        };
        let gate = self.state().set_gate.take();
        if let Some(gate) = gate {
            gate.pass();
        }
        let step = step.unwrap_or(SetStep {
            write: true,
            fail: None,
            connect_after: None,
        });
        if step.write {
            self.state().record = Some(record.clone());
        }
        if let Some(kind) = step.connect_after {
            self.state().connect_fail = Some(kind);
        }
        match step.fail {
            Some(kind) => Err(make(kind)),
            None => Ok(()),
        }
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
    whoami_gate: Arc<Mutex<Option<Arc<Gate>>>>,
    faults: Faults,
}

impl FakeFetch {
    fn new(answers: Vec<Canned>, faults: Faults) -> FakeFetch {
        FakeFetch {
            faults,
            answers: Arc::new(Mutex::new(answers.into())),
            tokens: Arc::new(Mutex::new(Vec::new())),
            urls: Arc::new(Mutex::new(Vec::new())),
            tree_gate: Arc::new(Mutex::new(None)),
            whoami_gate: Arc::new(Mutex::new(None)),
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
    /// Parks the whoami call at `gate`.
    fn gate_whoami(&self, gate: Arc<Gate>) {
        *self.whoami_gate.lock().unwrap_or_else(|e| e.into_inner()) = Some(gate);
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
        let whoami = self
            .whoami_gate
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(gate) = whoami.filter(|_| url.contains("whoami")) {
            gate.pass();
        }
        let next = self
            .answers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front();
        let next = next.unwrap_or_else(|| {
            record_fault(&self.faults, "a listing had no canned answer".to_string());
            Canned::Http(599, "no canned answer".to_string())
        });
        match next {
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
    device_gate: Arc<Mutex<Option<Arc<Gate>>>>,
    faults: Faults,
}

impl FakePost {
    fn new(
        answers: Vec<(&'static str, u16, String)>,
        log: Arc<Mutex<Vec<String>>>,
        faults: Faults,
    ) -> FakePost {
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
            device_gate: Arc::new(Mutex::new(None)),
            faults,
        }
    }

    /// Queues one more answer of `kind`, after those already queued.
    fn push_answer(&self, kind: &'static str, status: u16, body: String) {
        self.answers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(kind)
            .or_default()
            .push_back((status, body));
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
    /// Parks the next device request only (one shot).
    fn gate_device(&self, gate: Arc<Gate>) {
        *self.device_gate.lock().unwrap_or_else(|e| e.into_inner()) = Some(gate);
    }

    fn gate_revoke(&self, gate: Arc<Gate>) {
        *self.revoke_gate.lock().unwrap_or_else(|e| e.into_inner()) = Some(gate);
    }
}

impl Post for FakePost {
    fn post(&self, url: &str, body: &str, _content_type: &str) -> Result<(u16, String), HfError> {
        let kind = if url.ends_with("oauth/token") {
            "token"
        } else if url.ends_with("oauth/device") {
            "device"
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
        if kind == "device" {
            let gate = self
                .device_gate
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            if let Some(gate) = gate {
                gate.pass();
            }
        }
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
        let (status, body) = next.unwrap_or_else(|| {
            record_fault(
                &self.faults,
                format!("the {kind} post had no canned answer"),
            );
            (599, "no canned answer".to_string())
        });
        // Status 0 stands for a transport failure (no answer at all).
        if status == 0 {
            return Err(HfError::Network("the fake network is down".into()));
        }
        Ok((status, body))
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
    faults: Faults,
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
    app_timed(
        timeout,
        write_timeout,
        client_id,
        record,
        canned,
        posts,
        wall_clock(),
        Arc::new(|_: Duration| {}),
        Faults::default(),
    )
}

/// [`app_split`] with the wall clock and the poll's sleep given.
#[allow(clippy::too_many_arguments)]
fn app_timed(
    timeout: Duration,
    write_timeout: Duration,
    client_id: Option<&str>,
    record: Option<Record>,
    canned: Vec<Canned>,
    posts: Vec<(&'static str, u16, String)>,
    wall: UnixClock,
    sleep: Sleep,
    faults: Faults,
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
        sets: VecDeque::new(),
        principals: Vec::new(),
        set_gate: None,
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
    let fetch = FakeFetch::new(canned, Arc::clone(&faults));
    let post = FakePost::new(posts, log.clone(), Arc::clone(&faults));
    let (router, account) = pai_bff::router_with_hf_account(
        hermetic::wrap(connect),
        timeout,
        write_timeout,
        Arc::new(FakeAuth),
        session_clock(),
        wall,
        KEY,
        Arc::new(fetch.clone()),
        Arc::new(post.clone()),
        sleep,
        client_id,
    );
    App {
        rest: Arc::strong_count(&account),
        faults,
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
    fn gate_set(&self, gate: Arc<Gate>) {
        self.state().set_gate = Some(gate);
    }
    fn script_set(&self, steps: Vec<SetStep>) {
        self.state().sets = steps.into();
    }
    fn principals(&self) -> Vec<String> {
        self.state().principals.clone()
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
            .replace(DEVICE_CODE, "<device code>")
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
            DEVICE_CODE,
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

/// M5j: with no usable client id (none set, none by default) `configured` is
/// false even when a record exists: the contract says `configured` is true
/// exactly when the client id is set (fe/briefs/api-contract.md).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5j_a_record_with_no_client_id_reads_configured_false() {
    let app = app(None, Some(fresh()), vec![], vec![]);
    let cookie = app.sign_in().await;
    let answer = send(app.router.clone(), Method::GET, ACCOUNT_URL, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    let json = answer.json();
    field_is(&json, "configured", json!(false));
    field_is(&json, "connected", json!(true));
    field_is(&json, "state", json!("ok"));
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

// ── M5d: the device flow ──────────────────────────────────────────

/// The device code the flow holds: a secret no reply, log or Debug shows.
const DEVICE_CODE: &str = "dev_code_secret_0005";
const USER_CODE: &str = "WDJB-MJHT";
const VERIFY: &str = "https://huggingface.co/device";
const FLOW_URL: &str = "/api/hf/account/flow";
const GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// The flow's lifetime cap in seconds (ARCHITECTURE.md, "The flow").
const FLOW_CAP: i64 = 900;
/// The lifetime of the token answers ([`token_json`]), in seconds.
const LIFETIME: i64 = 36000;
/// A poll that sleeps this many times has never ended: the fake sleep records
/// it in the faults, then panics to stop the poll.
const MAX_SLEEPS: usize = 500;

/// What the fakes found wrong during a test (a missing canned answer, a poll
/// that never ended): `settle` asserts there is none.
type Faults = Arc<Mutex<Vec<String>>>;

fn record_fault(faults: &Faults, what: String) {
    faults.lock().unwrap_or_else(|e| e.into_inner()).push(what);
}

/// One scripted `SetHfTokenAs` answer: whether the record is written, the
/// failure answered, and the failure every later connect answers (a re-read
/// refused, or the bff's own account).
#[derive(Clone)]
struct SetStep {
    write: bool,
    fail: Option<Kind>,
    connect_after: Option<Kind>,
}

/// The fake wall clock and the fake sleep of the device poll. Frozen, a sleep
/// only records its wait; running, it also advances the clock by the wait.
#[derive(Clone)]
struct FakeTime {
    now: Arc<AtomicI64>,
    running: bool,
    slept: Arc<Mutex<Vec<Duration>>>,
    faults: Faults,
}

impl FakeTime {
    fn frozen() -> FakeTime {
        FakeTime::with(false)
    }

    fn running() -> FakeTime {
        FakeTime::with(true)
    }

    fn with(running: bool) -> FakeTime {
        FakeTime {
            now: Arc::new(AtomicI64::new(NOW)),
            running,
            slept: Arc::new(Mutex::new(Vec::new())),
            faults: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn faults(&self) -> Faults {
        Arc::clone(&self.faults)
    }

    fn set(&self, at: i64) {
        self.now.store(at, Ordering::SeqCst);
    }

    fn wall(&self) -> UnixClock {
        let now = Arc::clone(&self.now);
        Arc::new(move || now.load(Ordering::SeqCst))
    }

    fn sleep(&self) -> Sleep {
        let (now, slept, running) = (Arc::clone(&self.now), Arc::clone(&self.slept), self.running);
        let faults = self.faults();
        Arc::new(move |wait: Duration| {
            let count = {
                let mut slept = slept.lock().unwrap_or_else(|e| e.into_inner());
                slept.push(wait);
                slept.len()
            };
            if count > MAX_SLEEPS {
                record_fault(
                    &faults,
                    format!("the poll slept {count} times: it never ends"),
                );
                panic!("the poll slept {count} times: it never ends");
            }
            if running {
                let secs = i64::try_from(wait.as_secs()).unwrap_or(i64::MAX);
                let at = now.load(Ordering::SeqCst);
                now.store(at.saturating_add(secs), Ordering::SeqCst);
            }
        })
    }

    fn slept(&self) -> Vec<Duration> {
        self.slept.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// The device answer, `device_body`'s fields with `changes` applied: a value
/// replaces its field, `null` removes it.
fn device_body(changes: &[(&str, Value)]) -> String {
    let mut body = json!({
        "device_code": DEVICE_CODE,
        "user_code": USER_CODE,
        "verification_uri": VERIFY,
        "expires_in": 900,
        "interval": 5,
    });
    for (key, value) in changes {
        if value.is_null() {
            body.as_object_mut().expect("an object").remove(*key);
        } else {
            body[*key] = value.clone();
        }
    }
    body.to_string()
}

/// The device code answer of a flow that is started.
fn device_ok() -> (&'static str, u16, String) {
    ("device", 200, device_body(&[]))
}

/// A poll answer that is an OAuth error, as Hugging Face sends it (400).
fn poll_error(code: &str) -> (&'static str, u16, String) {
    ("token", 400, json!({ "error": code }).to_string())
}

/// The token exchange's answer: the new pair with the requested scope.
fn pair() -> (&'static str, u16, String) {
    ("token", 200, token_body())
}

fn revoke_ok() -> (&'static str, u16, String) {
    ("revoke", 200, "{}".to_string())
}

/// The name `whoami-v2` answers with.
fn who(name: &str) -> Canned {
    Canned::Http(200, json!({ "name": name }).to_string())
}

/// An app whose device flow runs on `time`, with the client id `client_id`.
fn app_flow(
    client_id: Option<&str>,
    time: &FakeTime,
    record: Option<Record>,
    canned: Vec<Canned>,
    posts: Vec<(&'static str, u16, String)>,
) -> App {
    // Unless a test says otherwise, whoami names the account.
    let canned = if canned.is_empty() {
        vec![who(ACCOUNT_NAME)]
    } else {
        canned
    };
    app_timed(
        TIMEOUT,
        TIMEOUT,
        client_id,
        record,
        canned,
        posts,
        time.wall(),
        time.sleep(),
        time.faults(),
    )
}

/// Parks the poll at its first token request: the flow stays pending until
/// the gate opens.
fn park_poll(app: &App) -> Arc<Gate> {
    let gate = Gate::shut();
    app.post.gate_token(Arc::clone(&gate));
    // The poll that reaches the gate ends on a denial: the test's own answers come first.
    app.post.push_answer(
        "token",
        400,
        json!({ "error": "access_denied" }).to_string(),
    );
    gate
}

/// Waits until the parked poll has asked for its token.
async fn parked(gate: &Gate) {
    wait_for("the poll never asked for its token", || gate.reached() > 0).await;
}

/// Waits until `holds` is true, polling every 10 ms, failing with `what` at the deadline.
async fn wait_for(what: &str, holds: impl Fn() -> bool) {
    let until = Instant::now() + DEADLINE;
    while !holds() {
        assert!(Instant::now() < until, "{what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Waits until every task that holds the account has finished.
async fn settle(app: &App) {
    let rest = app.rest;
    wait_for("a task still holds the account", || {
        Arc::strong_count(&app.account) == rest
    })
    .await;
    let faults = app.faults.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert!(faults.is_empty(), "the fakes found faults: {faults:?}");
}

/// `POST /api/hf/account` as `cookie`'s session.
async fn press(app: &App, cookie: &str) -> Answer {
    send(app.router.clone(), Method::POST, ACCOUNT_URL, Some(cookie)).await
}

/// `GET /api/hf/account`, as `cookie`'s session when given.
async fn account(app: &App, cookie: Option<&str>) -> Answer {
    send(app.router.clone(), Method::GET, ACCOUNT_URL, cookie).await
}

/// `DELETE /api/hf/account/flow`, as `cookie`'s session when given.
async fn delete_flow(app: &App, cookie: Option<&str>) -> Answer {
    send(app.router.clone(), Method::DELETE, FLOW_URL, cookie).await
}

/// Reads the account as `cookie` until `holds` is true of the reply, and
/// returns it; fails with `what` at the deadline.
async fn reply_when(app: &App, cookie: &str, what: &str, holds: impl Fn(&Value) -> bool) -> Value {
    let until = Instant::now() + DEADLINE;
    loop {
        let answer = account(app, Some(cookie)).await;
        let reply = answer.json();
        if holds(&reply) {
            return reply;
        }
        assert!(Instant::now() < until, "{what}: {}", answer.shown());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

// ── The guards of the new routes ──────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_press_with_no_session_is_401_and_asks_hugging_face_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let answer = send(app.router.clone(), Method::POST, ACCOUNT_URL, None).await;
    answer.assert_error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    assert_eq!(
        app.post.count("device"),
        0,
        "a device code was asked with no session"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_cancel_with_no_session_is_401_and_cancels_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    parked(&gate).await;
    delete_flow(&app, None)
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    reply_when(&app, &cookie, "the flow was cancelled", |r| {
        r["flow"]["state"] == "pending"
    })
    .await;
    gate.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_cross_origin_press_is_403_and_asks_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let answer = send_with(
        app.router.clone(),
        Method::POST,
        ACCOUNT_URL,
        Some(&cookie),
        &[("origin", "https://evil.example")],
    )
    .await;
    answer.assert_error(StatusCode::FORBIDDEN, "request-cross-origin", &[]);
    assert_eq!(app.post.count("device"), 0, "a device code was asked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_cross_origin_cancel_is_403_and_cancels_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    parked(&gate).await;
    let answer = send_with(
        app.router.clone(),
        Method::DELETE,
        FLOW_URL,
        Some(&cookie),
        &[("origin", "https://evil.example")],
    )
    .await;
    answer.assert_error(StatusCode::FORBIDDEN, "request-cross-origin", &[]);
    reply_when(&app, &cookie, "the flow was cancelled", |r| {
        r["flow"]["state"] == "pending"
    })
    .await;
    gate.open();
    settle(&app).await;
}

// ── The client id ─────────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_an_unset_client_id_is_409_and_sends_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(None, &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_error(StatusCode::CONFLICT, "hf-client-id-missing", &[]);
    assert_eq!(app.post.count("device"), 0, "a device code was asked");
    assert_eq!(app.post.count("token"), 0, "a token was asked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_malformed_client_id_is_409_and_sends_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(Some("bad id"), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_error(StatusCode::CONFLICT, "hf-client-id-invalid", &[]);
    assert_eq!(app.post.count("device"), 0, "a device code was asked");
}

// ── Starting the flow ─────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_press_answers_202_with_the_pending_flow_and_its_code() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    let answer = press(&app, &cookie).await;
    answer.assert_status(StatusCode::ACCEPTED);
    let flow = answer.json();
    let mut keys: Vec<&str> = flow
        .as_object()
        .expect("the flow is an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["expiresIn", "key", "state", "userCode", "verificationUri"]
    );
    field_is(&flow, "state", json!("pending"));
    field_is(&flow, "userCode", json!(USER_CODE));
    field_is(&flow, "verificationUri", json!(VERIFY));
    field_is(&flow, "expiresIn", json!(FLOW_CAP));
    field_is(&flow, "key", Value::Null);
    gate.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_the_device_request_carries_the_client_id_and_the_gated_repos_scope() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let bodies = app.post.bodies("device");
    assert_eq!(bodies.len(), 1, "one device code asked");
    assert_eq!(
        form_value(&bodies[0], "client_id").as_deref(),
        Some(CLIENT_ID)
    );
    assert_eq!(
        form_value(&bodies[0], "scope").as_deref(),
        Some("gated-repos")
    );
    gate.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_second_press_in_the_same_session_answers_the_same_flow_with_no_request() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    let first = press(&app, &cookie).await;
    first.assert_status(StatusCode::ACCEPTED);
    let second = press(&app, &cookie).await;
    second.assert_status(StatusCode::ACCEPTED);
    assert!(
        first.json()["userCode"] == second.json()["userCode"],
        "the second press began a flow of its own"
    );
    assert_eq!(
        app.post.count("device"),
        1,
        "a second device code was asked"
    );
    gate.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_another_session_gets_409_flow_running_and_asks_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let owner = app.sign_in().await;
    let other = app.sign_in().await;
    let gate = park_poll(&app);
    press(&app, &owner)
        .await
        .assert_status(StatusCode::ACCEPTED);
    press(&app, &other)
        .await
        .assert_error(StatusCode::CONFLICT, "hf-flow-running", &[]);
    assert_eq!(
        app.post.count("device"),
        1,
        "another session asked a device code"
    );
    gate.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_another_session_reads_the_flow_as_other_with_no_code() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let owner = app.sign_in().await;
    let other = app.sign_in().await;
    let gate = park_poll(&app);
    press(&app, &owner)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let answer = account(&app, Some(&other)).await;
    answer.assert_status(StatusCode::OK);
    let flow = answer.json()["flow"].clone();
    field_is(&flow, "state", json!("other"));
    assert!(
        flow["userCode"].is_null(),
        "another session was shown the code"
    );
    assert!(
        flow["verificationUri"].is_null(),
        "another session was shown the page"
    );
    assert!(
        !answer.body.contains(USER_CODE),
        "the code is in another session's reply"
    );
    gate.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_the_time_left_is_the_seconds_left_at_that_answer() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    parked(&gate).await;
    time.set(NOW + 100);
    let answer = account(&app, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    field_is(&answer.json()["flow"], "expiresIn", json!(FLOW_CAP - 100));
    gate.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_verification_uri_off_the_hugging_face_host_is_502_and_polls_nothing() {
    let time = FakeTime::frozen();
    let bad = [
        "https://huggingface.co.evil.example/device",
        "http://huggingface.co/device",
        "https://evil.example/device",
    ];
    let posts: Vec<(&'static str, u16, String)> = bad
        .iter()
        .map(|uri| {
            (
                "device",
                200,
                device_body(&[("verification_uri", json!(uri))]),
            )
        })
        .collect();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    for _ in bad {
        press(&app, &cookie)
            .await
            .assert_error(StatusCode::BAD_GATEWAY, "hf-bad-answer", &[]);
    }
    assert_eq!(
        app.post.count("token"),
        0,
        "a token was polled for a foreign page"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_device_interval_out_of_range_is_502_hf_bad_answer() {
    let time = FakeTime::frozen();
    let posts = [json!(0), json!(301), json!("5"), json!(4294967296u64)]
        .into_iter()
        .map(|v| ("device", 200, device_body(&[("interval", v)])))
        .collect();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    for _ in 0..4 {
        press(&app, &cookie)
            .await
            .assert_error(StatusCode::BAD_GATEWAY, "hf-bad-answer", &[]);
    }
    assert_eq!(app.post.count("token"), 0, "a poll began on a bad answer");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_device_expires_in_out_of_range_is_502_hf_bad_answer() {
    let time = FakeTime::frozen();
    let posts = [json!(0), json!(31536001u64), json!(u64::MAX)]
        .into_iter()
        .map(|v| ("device", 200, device_body(&[("expires_in", v)])))
        .collect();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    for _ in 0..3 {
        press(&app, &cookie)
            .await
            .assert_error(StatusCode::BAD_GATEWAY, "hf-bad-answer", &[]);
    }
    assert_eq!(app.post.count("token"), 0, "a poll began on a bad answer");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_device_answer_missing_a_field_is_502_hf_bad_answer() {
    let time = FakeTime::frozen();
    let posts = [
        ("device", 200, device_body(&[("device_code", Value::Null)])),
        ("device", 200, device_body(&[("user_code", Value::Null)])),
        (
            "device",
            200,
            device_body(&[("verification_uri", Value::Null)]),
        ),
    ]
    .to_vec();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    for _ in 0..3 {
        press(&app, &cookie)
            .await
            .assert_error(StatusCode::BAD_GATEWAY, "hf-bad-answer", &[]);
    }
    assert_eq!(app.post.count("token"), 0, "a poll began on a bad answer");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_an_expires_in_above_fifteen_minutes_is_capped_at_900_seconds() {
    let time = FakeTime::frozen();
    let posts = vec![("device", 200, device_body(&[("expires_in", json!(100000))]))];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    let answer = press(&app, &cookie).await;
    answer.assert_status(StatusCode::ACCEPTED);
    field_is(&answer.json(), "expiresIn", json!(FLOW_CAP));
    gate.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_clock_near_the_end_of_time_neither_panics_nor_goes_negative() {
    let time = FakeTime::frozen();
    time.set(i64::MAX - 100);
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    let answer = press(&app, &cookie).await;
    answer.assert_status(StatusCode::ACCEPTED);
    let left = answer.json()["expiresIn"]
        .as_i64()
        .expect("expiresIn is a number");
    assert!((0..=100).contains(&left), "expiresIn is {left}");
    gate.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_hugging_face_rejecting_the_client_id_is_502_hf_client_rejected() {
    let time = FakeTime::frozen();
    let posts = vec![(
        "device",
        400,
        json!({ "error": "invalid_client" }).to_string(),
    )];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_error(StatusCode::BAD_GATEWAY, "hf-client-rejected", &[]);
    assert!(
        account(&app, Some(&cookie)).await.json()["flow"].is_null(),
        "a flow began on a refusal"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_an_unreachable_hugging_face_on_the_press_is_504_hf_unreachable() {
    let time = FakeTime::frozen();
    let posts = vec![("device", 0, String::new())];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_error(StatusCode::GATEWAY_TIMEOUT, "hf-unreachable", &[]);
}

// ── The poll's waits ──────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_the_poll_waits_the_interval_and_never_less_than_five_seconds() {
    let time = FakeTime::frozen();
    let posts = vec![device_ok_with_interval(1), pair()];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow never connected", |r| {
        r["connected"] == true
    })
    .await;
    assert_eq!(
        time.slept().first(),
        Some(&Duration::from_secs(5)),
        "the first wait is below the five seconds"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_slow_down_waits_five_seconds_longer() {
    let time = FakeTime::frozen();
    let posts = vec![device_ok(), poll_error("slow_down"), pair()];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow never connected", |r| {
        r["connected"] == true
    })
    .await;
    assert_eq!(
        time.slept(),
        vec![Duration::from_secs(5), Duration::from_secs(10)],
        "the waits before the two polls"
    );
}

fn device_ok_with_interval(interval: u64) -> (&'static str, u16, String) {
    ("device", 200, device_body(&[("interval", json!(interval))]))
}

// ── The poll's answers ────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_access_denied_ends_the_flow_denied_and_writes_nothing() {
    let time = FakeTime::frozen();
    let posts = vec![device_ok(), poll_error("access_denied")];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let reply = reply_when(&app, &cookie, "the flow was not denied", |r| {
        r["flow"]["state"] == "denied"
    })
    .await;
    field_is(&reply["flow"], "key", json!("hf-flow-denied"));
    settle(&app).await;
    assert_eq!(
        app.count("manager set"),
        0,
        "a denied flow wrote the record"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_expired_token_ends_the_flow_expired_and_writes_nothing() {
    let time = FakeTime::frozen();
    let posts = vec![device_ok(), poll_error("expired_token")];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let reply = reply_when(&app, &cookie, "the flow was not expired", |r| {
        r["flow"]["state"] == "expired"
    })
    .await;
    field_is(&reply["flow"], "key", json!("hf-flow-expired"));
    settle(&app).await;
    assert_eq!(
        app.count("manager set"),
        0,
        "an expired flow wrote the record"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_an_unknown_poll_error_ends_the_flow_failed_and_writes_nothing() {
    let time = FakeTime::frozen();
    let posts = vec![device_ok(), poll_error("invalid_request")];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let reply = reply_when(&app, &cookie, "the flow was not failed", |r| {
        r["flow"]["state"] == "failed"
    })
    .await;
    field_is(&reply["flow"], "key", json!("hf-flow-failed"));
    settle(&app).await;
    assert_eq!(
        app.count("manager set"),
        0,
        "a failed flow wrote the record"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_poll_answer_that_is_not_json_ends_the_flow_with_hf_bad_answer() {
    let time = FakeTime::frozen();
    let posts = vec![device_ok(), ("token", 200, "<html>busy</html>".to_string())];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let reply = reply_when(&app, &cookie, "the flow was not ended", |r| {
        r["flow"]["key"] == "hf-bad-answer"
    })
    .await;
    assert!(
        reply["flow"]["state"] != "pending",
        "the flow is still pending"
    );
    settle(&app).await;
    assert_eq!(app.count("manager set"), 0, "a bad answer wrote the record");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_server_error_on_a_poll_goes_on_until_the_answer_arrives() {
    let time = FakeTime::frozen();
    let posts = vec![
        device_ok(),
        ("token", 503, "the service is busy".to_string()),
        pair(),
    ];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow ended on a server error", |r| {
        r["connected"] == true
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_scope_wider_than_gated_repos_is_too_wide_and_revokes_the_new_pair() {
    let time = FakeTime::frozen();
    let wide = token_json(NEW_ACCESS, Some(NEW_REFRESH), "gated-repos read-repos");
    let posts = vec![device_ok(), ("token", 200, wide), revoke_ok()];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let reply = reply_when(&app, &cookie, "the flow was not too wide", |r| {
        r["flow"]["key"] == "hf-scope-too-wide"
    })
    .await;
    assert!(
        reply["flow"]["state"] != "pending",
        "the flow is still pending"
    );
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    settle(&app).await;
    assert_eq!(
        app.count("manager set"),
        0,
        "a too wide scope wrote the record"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_token_answer_missing_its_refresh_token_or_lifetime_is_hf_bad_answer() {
    // (answer, the token revoked): a refresh token missing revokes the access
    // token, a lifetime missing revokes the refresh token (well formed).
    let cases = [
        (
            json!({ "access_token": NEW_ACCESS, "scope": "gated-repos", "expires_in": 36000 })
                .to_string(),
            NEW_ACCESS,
        ),
        (
            json!({ "access_token": NEW_ACCESS, "refresh_token": NEW_REFRESH, "scope": "gated-repos" })
                .to_string(),
            NEW_REFRESH,
        ),
    ];
    for (answer, revoked) in cases {
        let time = FakeTime::frozen();
        let posts = vec![device_ok(), ("token", 200, answer), revoke_ok()];
        let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
        let cookie = app.sign_in().await;
        press(&app, &cookie)
            .await
            .assert_status(StatusCode::ACCEPTED);
        reply_when(&app, &cookie, "the flow was not ended", |r| {
            r["flow"]["key"] == "hf-bad-answer"
        })
        .await;
        wait_for("the carried token was not revoked", || {
            app.post.sent("revoke", revoked)
        })
        .await;
        settle(&app).await;
        assert_eq!(
            app.count("manager set"),
            0,
            "an incomplete answer wrote the record"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_the_token_exchange_carries_the_device_code_grant_and_client_id() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair()],
    );
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow never connected", |r| {
        r["connected"] == true
    })
    .await;
    let bodies = app.post.bodies("token");
    assert_eq!(bodies.len(), 1, "one token exchange asked");
    assert_eq!(form_value(&bodies[0], "grant_type").as_deref(), Some(GRANT));
    assert_eq!(
        form_value(&bodies[0], "device_code").as_deref(),
        Some(DEVICE_CODE)
    );
    assert_eq!(
        form_value(&bodies[0], "client_id").as_deref(),
        Some(CLIENT_ID)
    );
}

// ── Success and the record ────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_success_writes_the_pair_for_the_signed_in_user_and_shows_connected() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair()],
    );
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let reply = reply_when(&app, &cookie, "the flow never connected", |r| {
        r["connected"] == true
    })
    .await;
    field_is(&reply, "state", json!("ok"));
    assert!(reply["flow"].is_null(), "a success leaves no flow");
    let record = app.record().expect("the record was written");
    assert_eq!(record.access.secret(), NEW_ACCESS);
    assert_eq!(record.refresh.secret(), NEW_REFRESH);
    assert_eq!(record.issued_at, NOW);
    assert_eq!(record.expires_at, NOW + LIFETIME);
    assert_eq!(record.client_id, CLIENT_ID);
    assert_eq!(record.scopes, vec!["gated-repos".to_string()]);
    assert_eq!(
        app.principals(),
        vec!["alice".to_string()],
        "not the signed-in user"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_the_account_name_comes_from_whoami() {
    let time = FakeTime::frozen();
    let canned = vec![who(ACCOUNT_NAME)];
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        canned,
        vec![device_ok(), pair()],
    );
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let reply = reply_when(&app, &cookie, "the flow never connected", |r| {
        r["connected"] == true
    })
    .await;
    field_is(&reply, "account", json!(ACCOUNT_NAME));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_failed_whoami_leaves_the_account_blank_and_still_connects() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![Canned::Http(599, "the whoami is down".to_string())],
        vec![device_ok(), pair()],
    );
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let reply = reply_when(&app, &cookie, "the flow never connected", |r| {
        r["connected"] == true
    })
    .await;
    assert!(
        reply["account"].is_null(),
        "an account name with no whoami answer"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_connect_again_replaces_the_record_on_success() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        Some(fresh()),
        vec![],
        vec![device_ok(), pair()],
    );
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the new pair was not written", || {
        app.record()
            .is_some_and(|r| r.access.secret() == NEW_ACCESS)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_cancel_with_a_record_in_place_leaves_the_old_record() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        Some(fresh()),
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    parked(&gate).await;
    delete_flow(&app, Some(&cookie))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    gate.open();
    settle(&app).await;
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    assert_eq!(
        app.record()
            .map(|r| r.access.secret().to_string())
            .as_deref(),
        Some(OLD_ACCESS),
        "the cancelled connect replaced the record"
    );
    assert_eq!(
        app.count("manager set"),
        0,
        "a cancelled connect wrote the record"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_denied_connect_again_leaves_the_old_record() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        Some(fresh()),
        vec![],
        vec![device_ok(), poll_error("access_denied")],
    );
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow was not denied", |r| {
        r["flow"]["state"] == "denied"
    })
    .await;
    settle(&app).await;
    assert_eq!(
        app.record()
            .map(|r| r.access.secret().to_string())
            .as_deref(),
        Some(OLD_ACCESS),
        "a refused connect replaced the record"
    );
    assert_eq!(
        app.count("manager clear"),
        0,
        "a refused connect cleared the record"
    );
}

// ── Cancel, sign-out and the deadline, against an answer in flight ──

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_cancel_racing_a_success_answer_writes_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    parked(&gate).await;
    delete_flow(&app, Some(&cookie))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    gate.open();
    settle(&app).await;
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    assert!(app.record().is_none(), "a cancelled flow wrote the record");
    assert_eq!(
        app.count("manager set"),
        0,
        "a cancelled flow wrote the record"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_sign_out_racing_a_success_answer_writes_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    parked(&gate).await;
    send(
        app.router.clone(),
        Method::DELETE,
        "/api/session",
        Some(&cookie),
    )
    .await;
    account(&app, Some(&cookie)).await.assert_error(
        StatusCode::UNAUTHORIZED,
        "session-required",
        &[],
    );
    gate.open();
    settle(&app).await;
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    assert!(app.record().is_none(), "a signed-out flow wrote the record");
    assert_eq!(
        app.count("manager set"),
        0,
        "a signed-out flow wrote the record"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_deadline_passing_during_an_answer_writes_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    let cookie = app.sign_in().await;
    let gate = park_poll(&app);
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    parked(&gate).await;
    time.set(NOW + 1000);
    gate.open();
    settle(&app).await;
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    assert!(
        app.record().is_none(),
        "an answer after the deadline wrote the record"
    );
    assert_eq!(
        app.count("manager set"),
        0,
        "an answer after the deadline wrote the record"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_the_deadline_ends_a_flow_nobody_approves_and_writes_nothing() {
    let time = FakeTime::running();
    // Pending until the deadline: 900 s at 5 s a poll is 180 polls.
    let mut posts = vec![device_ok()];
    posts.extend((0..200).map(|_| poll_error("authorization_pending")));
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let reply = reply_when(&app, &cookie, "the flow never reached its deadline", |r| {
        r["flow"]["state"] == "expired"
    })
    .await;
    field_is(&reply["flow"], "key", json!("hf-flow-expired"));
    settle(&app).await;
    assert_eq!(
        app.count("manager set"),
        0,
        "an unapproved flow wrote the record"
    );
}

// ── Cancel without a pending flow ─────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_cancel_with_no_flow_is_204() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![]);
    let cookie = app.sign_in().await;
    delete_flow(&app, Some(&cookie))
        .await
        .assert_status(StatusCode::NO_CONTENT);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_cancel_of_an_ended_flow_is_204() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), poll_error("access_denied")],
    );
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow was not denied", |r| {
        r["flow"]["state"] == "denied"
    })
    .await;
    delete_flow(&app, Some(&cookie))
        .await
        .assert_status(StatusCode::NO_CONTENT);
}

// ── Secrets: no reply, log or Debug ───────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_no_device_code_or_token_is_in_a_reply_or_the_log() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair()],
    );
    let cookie = app.sign_in().await;
    let pressed = press(&app, &cookie).await;
    pressed.assert_status(StatusCode::ACCEPTED);
    assert!(
        !pressed.holds_token(),
        "the press answer holds a secret: {}",
        pressed.shown()
    );
    let connected = reply_when(&app, &cookie, "the flow never connected", |r| {
        r["connected"] == true
    })
    .await;
    assert!(
        !connected.to_string().contains(DEVICE_CODE),
        "a reply holds the device code"
    );
    let log = app.manager_log();
    for secret in [DEVICE_CODE, NEW_ACCESS, NEW_REFRESH] {
        assert!(
            !log.iter().any(|event| event.contains(secret)),
            "the manager log holds a secret"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_the_device_and_token_answers_debug_hide_their_secrets() {
    let device = pai_core::hf_account::parse_device(&device_body(&[])).expect("a device answer");
    let tokens = pai_core::hf_account::parse_tokens(&token_body()).expect("a token answer");
    let shown = format!("{device:?} {tokens:?}");
    for secret in [DEVICE_CODE, NEW_ACCESS, NEW_REFRESH] {
        assert!(!shown.contains(secret), "a Debug shows a secret");
    }
}

// ── SetHfTokenAs failing: each row ────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_set_io_not_landed_over_an_older_record_repairs_it_and_revokes_the_new_pair() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        Some(fresh()),
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    app.script_set(vec![SetStep {
        write: false,
        fail: Some(Kind::Io),
        connect_after: None,
    }]);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    reply_when(&app, &cookie, "the flow did not fail", |r| {
        r["flow"]["key"] == "hf-flow-failed"
    })
    .await;
    assert_eq!(
        app.expected(),
        vec![sha256_hex(OLD_REFRESH)],
        "the repair does not compare against the older record"
    );
    assert_eq!(
        app.record()
            .map(|r| r.access.secret().to_string())
            .as_deref(),
        Some(OLD_ACCESS),
        "the older record was not written back"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_set_io_not_landed_with_no_record_clears_and_revokes_the_new_pair() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    app.script_set(vec![SetStep {
        write: false,
        fail: Some(Kind::Io),
        connect_after: None,
    }]);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    reply_when(&app, &cookie, "the flow did not fail", |r| {
        r["flow"]["key"] == "hf-flow-failed"
    })
    .await;
    assert_eq!(app.count("manager clear"), 1, "the record was not cleared");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_set_io_with_a_failed_re_read_revokes_the_new_pair() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    app.script_set(vec![SetStep {
        write: false,
        fail: Some(Kind::Io),
        connect_after: Some(Kind::Unavailable),
    }]);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    settle(&app).await;
    assert_eq!(app.count("manager set"), 1, "the set was not asked once");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_set_io_with_a_failed_repair_revokes_the_new_pair() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        Some(fresh()),
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    app.script_set(vec![SetStep {
        write: false,
        fail: Some(Kind::Io),
        connect_after: None,
    }]);
    app.script_refresh(vec![step(None, false, Some(Kind::Io), None)]);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    reply_when(&app, &cookie, "the flow did not fail", |r| {
        r["flow"]["key"] == "hf-flow-failed"
    })
    .await;
    settle(&app).await;
    assert_eq!(
        app.count("manager refresh"),
        1,
        "the repair was not asked once"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_set_io_that_landed_connects_with_no_repair_and_no_revoke() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        Some(fresh()),
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    app.script_set(vec![SetStep {
        write: true,
        fail: Some(Kind::Io),
        connect_after: None,
    }]);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the new pair was not held", || {
        app.record()
            .is_some_and(|r| r.access.secret() == NEW_ACCESS)
    })
    .await;
    settle(&app).await;
    assert!(app.expected().is_empty(), "a landed write was repaired");
    assert_eq!(app.post.count("revoke"), 0, "a landed write was revoked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_set_refused_for_the_user_revokes_the_pair_and_ends_the_session() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    app.state().connect_user_fail = Some(Kind::NotAuthorized);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    account(&app, Some(&cookie)).await.assert_error(
        StatusCode::UNAUTHORIZED,
        "session-required",
        &[],
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_the_bffs_own_refusal_never_ends_the_session() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    app.script_set(vec![SetStep {
        write: false,
        fail: Some(Kind::Io),
        connect_after: Some(Kind::NotAuthorized),
    }]);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    settle(&app).await;
    let answer = account(&app, Some(&cookie)).await;
    assert!(
        answer.status != StatusCode::UNAUTHORIZED,
        "the bff's own refusal ended the user's session"
    );
    answer.assert_error(StatusCode::BAD_GATEWAY, "client-not-authorized", &[]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_press_under_a_foreign_host_is_403_and_asks_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let request = Request::builder()
        .method(Method::POST)
        .uri(ACCOUNT_URL)
        .header(header::HOST, "evil.example")
        .header(header::COOKIE, cookie.as_str())
        .body(Body::empty())
        .expect("request");
    let response = tokio::time::timeout(DEADLINE, app.router.clone().oneshot(request))
        .await
        .expect("answered in time")
        .expect("infallible");
    assert_eq!(
        response.status(),
        StatusCode::FORBIDDEN,
        "a foreign Host is refused"
    );
    assert_eq!(app.post.count("device"), 0, "a device code was asked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_authorization_pending_goes_on_until_the_answer_arrives() {
    let time = FakeTime::frozen();
    let posts = vec![device_ok(), poll_error("authorization_pending"), pair()];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow ended on a pending answer", |r| {
        r["connected"] == true
    })
    .await;
    assert_eq!(
        time.slept(),
        vec![Duration::from_secs(5), Duration::from_secs(5)],
        "a pending answer changes the wait"
    );
}

// ── M5d review pins: Starting, lapse, whoami, disconnect, back-off ──

/// Starts a request on its own task, so a test can drop it while it waits.
fn spawn_request(
    app: &App,
    method: Method,
    uri: &'static str,
    cookie: Option<&str>,
) -> tokio::task::JoinHandle<Answer> {
    let router = app.router.clone();
    let cookie = cookie.map(str::to_string);
    tokio::spawn(async move { send(router, method, uri, cookie.as_deref()).await })
}

/// Presses until one is accepted: a flow that is still starting answers 409.
async fn press_until_accepted(app: &App, cookie: &str) -> Answer {
    let until = Instant::now() + DEADLINE;
    loop {
        let answer = press(app, cookie).await;
        if answer.status == StatusCode::ACCEPTED {
            return answer;
        }
        assert!(
            answer.status == StatusCode::CONFLICT && Instant::now() < until,
            "the press never started: {}",
            answer.shown()
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_press_dropped_during_the_device_request_lets_a_new_press_work_once_it_ends() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let token = park_poll(&app);
    let device = Gate::shut();
    app.post.gate_device(Arc::clone(&device));
    let pressed = spawn_request(&app, Method::POST, ACCOUNT_URL, Some(&cookie));
    wait_for("the device request never started", || device.reached() > 0).await;
    pressed.abort();
    device.open();
    let answer = press_until_accepted(&app, &cookie).await;
    field_is(&answer.json(), "userCode", json!(USER_CODE));
    assert_eq!(
        app.post.count("device"),
        1,
        "a second device code was asked"
    );
    token.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_second_press_during_starting_is_409_hf_flow_running_even_in_the_same_session() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let token = park_poll(&app);
    let device = Gate::shut();
    app.post.gate_device(Arc::clone(&device));
    let first = spawn_request(&app, Method::POST, ACCOUNT_URL, Some(&cookie));
    wait_for("the device request never started", || device.reached() > 0).await;
    press(&app, &cookie)
        .await
        .assert_error(StatusCode::CONFLICT, "hf-flow-running", &[]);
    device.open();
    first
        .await
        .expect("the first press")
        .assert_status(StatusCode::ACCEPTED);
    token.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_cancel_during_starting_drops_it_and_the_device_answer_starts_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let token = park_poll(&app);
    let device = Gate::shut();
    app.post.gate_device(Arc::clone(&device));
    let first = spawn_request(&app, Method::POST, ACCOUNT_URL, Some(&cookie));
    wait_for("the device request never started", || device.reached() > 0).await;
    delete_flow(&app, Some(&cookie))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    device.open();
    first
        .await
        .expect("the press")
        .assert_error(StatusCode::CONFLICT, "hf-flow-ended", &[]);
    assert_eq!(app.post.count("token"), 0, "a cancelled flow polled");
    assert!(
        account(&app, Some(&cookie)).await.json()["flow"].is_null(),
        "a cancelled flow is still shown"
    );
    token.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_sign_out_during_starting_frees_the_slot_for_another_press() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), device_ok()],
    );
    let owner = app.sign_in().await;
    let token = park_poll(&app);
    let device = Gate::shut();
    app.post.gate_device(Arc::clone(&device));
    let first = spawn_request(&app, Method::POST, ACCOUNT_URL, Some(&owner));
    wait_for("the device request never started", || device.reached() > 0).await;
    send(
        app.router.clone(),
        Method::DELETE,
        "/api/session",
        Some(&owner),
    )
    .await;
    let other = app.sign_in().await;
    press_until_accepted(&app, &other).await;
    assert_eq!(app.post.count("device"), 2, "the slot was not freed");
    device.open();
    let _ = first.await;
    token.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_starting_flow_older_than_hf_timeout_lapses_and_a_new_press_starts() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), device_ok()],
    );
    let cookie = app.sign_in().await;
    let token = park_poll(&app);
    let device = Gate::shut();
    app.post.gate_device(Arc::clone(&device));
    let first = spawn_request(&app, Method::POST, ACCOUNT_URL, Some(&cookie));
    wait_for("the device request never started", || device.reached() > 0).await;
    time.set(NOW + 26);
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    assert_eq!(app.post.count("device"), 2, "the lapsed flow kept the slot");
    device.open();
    let _ = first.await;
    token.open();
    settle(&app).await;
}

/// Sets up a press that parks at its whoami, then runs `then` while it is parked.
async fn parked_at_whoami(time: &FakeTime) -> (App, String, Arc<Gate>) {
    let app = app_flow(
        Some(CLIENT_ID),
        time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    let cookie = app.sign_in().await;
    let whoami = Gate::shut();
    app.fetch.gate_whoami(Arc::clone(&whoami));
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the whoami never started", || whoami.reached() > 0).await;
    (app, cookie, whoami)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_sign_out_during_the_whoami_writes_nothing_and_revokes_the_new_pair() {
    let time = FakeTime::frozen();
    let (app, cookie, whoami) = parked_at_whoami(&time).await;
    send(
        app.router.clone(),
        Method::DELETE,
        "/api/session",
        Some(&cookie),
    )
    .await;
    whoami.open();
    settle(&app).await;
    assert_eq!(
        app.count("manager set"),
        0,
        "a signed-out flow wrote the record"
    );
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the new refresh token was not revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_cancel_during_the_whoami_writes_nothing_and_revokes_the_new_pair() {
    let time = FakeTime::frozen();
    let (app, cookie, whoami) = parked_at_whoami(&time).await;
    delete_flow(&app, Some(&cookie))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    whoami.open();
    settle(&app).await;
    assert_eq!(
        app.count("manager set"),
        0,
        "a cancelled flow wrote the record"
    );
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the new refresh token was not revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_deadline_during_the_whoami_writes_nothing_and_revokes_the_new_pair() {
    let time = FakeTime::frozen();
    let (app, _cookie, whoami) = parked_at_whoami(&time).await;
    time.set(NOW + 1000);
    whoami.open();
    settle(&app).await;
    assert_eq!(
        app.count("manager set"),
        0,
        "an expired flow wrote the record"
    );
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the new refresh token was not revoked"
    );
}

/// A flow parked at its poll's token request, with the device code shown.
async fn pending_flow(app: &App, cookie: &str) -> Arc<Gate> {
    let token = park_poll(app);
    press(app, cookie).await.assert_status(StatusCode::ACCEPTED);
    wait_for("the poll never started", || token.reached() > 0).await;
    token
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_disconnect_by_the_owner_ends_its_pending_flow_and_its_answer_writes_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    let cookie = app.sign_in().await;
    let token = pending_flow(&app, &cookie).await;
    send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await
    .assert_status(StatusCode::OK);
    let reply = reply_when(&app, &cookie, "the disconnect did not end the flow", |r| {
        r["flow"]["key"] == "hf-flow-ended"
    })
    .await;
    field_is(&reply["flow"], "state", json!("failed"));
    token.open();
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    settle(&app).await;
    assert_eq!(
        app.count("manager set"),
        0,
        "a disconnected flow wrote the record"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_disconnect_by_another_session_ends_the_pending_flow_of_its_owner() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    let owner = app.sign_in().await;
    let other = app.sign_in().await;
    let token = pending_flow(&app, &owner).await;
    send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&other),
    )
    .await
    .assert_status(StatusCode::OK);
    let reply = reply_when(&app, &owner, "the disconnect did not end the flow", |r| {
        r["flow"]["key"] == "hf-flow-ended"
    })
    .await;
    field_is(&reply["flow"], "state", json!("failed"));
    token.open();
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    settle(&app).await;
    assert_eq!(
        app.count("manager set"),
        0,
        "a disconnected flow wrote the record"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_disconnect_refused_for_the_user_leaves_the_pending_flow() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    let owner = app.sign_in().await;
    let other = app.sign_in().await;
    let token = pending_flow(&app, &owner).await;
    app.state().connect_user_fail = Some(Kind::NotAuthorized);
    send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&other),
    )
    .await
    .assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
    app.state().connect_user_fail = None;
    let third = app.sign_in().await;
    press(&app, &third)
        .await
        .assert_error(StatusCode::CONFLICT, "hf-flow-running", &[]);
    token.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_disconnect_racing_a_writing_flow_leaves_no_record_and_revokes_it() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    let cookie = app.sign_in().await;
    let set = Gate::shut();
    app.gate_set(Arc::clone(&set));
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the set never started", || set.reached() > 0).await;
    let cleared = spawn_request(&app, Method::DELETE, ACCOUNT_URL, Some(&cookie));
    set.open();
    cleared
        .await
        .expect("the disconnect")
        .assert_status(StatusCode::OK);
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    settle(&app).await;
    assert!(
        app.record().is_none(),
        "a record stayed after the disconnect"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_get_answers_while_the_set_is_gated() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair()],
    );
    let cookie = app.sign_in().await;
    let set = Gate::shut();
    app.gate_set(Arc::clone(&set));
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the set never started", || set.reached() > 0).await;
    let answer = account(&app, Some(&cookie)).await;
    answer.assert_status(StatusCode::OK);
    set.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_connect_empties_the_listing_cache() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![
            Canned::Http(200, refs_json()),
            Canned::Http(200, tree_json()),
            who(ACCOUNT_NAME),
            Canned::Http(200, refs_json()),
            Canned::Http(200, tree_json()),
        ],
        vec![device_ok(), pair()],
    );
    let cookie = app.sign_in().await;
    send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie))
        .await
        .assert_status(StatusCode::OK);
    assert_eq!(app.fetch.calls(), 2, "the first listing");
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow never connected", |r| {
        r["connected"] == true && r["flow"].is_null()
    })
    .await;
    send(app.router.clone(), Method::GET, LISTING_URL, Some(&cookie))
        .await
        .assert_status(StatusCode::OK);
    assert_eq!(
        app.fetch.calls(),
        5,
        "the listing after a connect was served from the cache"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_set_refused_by_the_manager_as_not_authorized_revokes_and_ends_the_session() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    app.script_set(vec![SetStep {
        write: false,
        fail: Some(Kind::NotAuthorized),
        connect_after: None,
    }]);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    settle(&app).await;
    account(&app, Some(&cookie)).await.assert_error(
        StatusCode::UNAUTHORIZED,
        "session-required",
        &[],
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_failed_landing_reads_failed_while_its_revoke_is_gated() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        Some(fresh()),
        vec![],
        vec![device_ok(), pair(), revoke_ok()],
    );
    let cookie = app.sign_in().await;
    app.script_set(vec![SetStep {
        write: false,
        fail: Some(Kind::Io),
        connect_after: None,
    }]);
    app.script_refresh(vec![step(None, false, Some(Kind::Io), None)]);
    let revoke = Gate::shut();
    app.post.gate_revoke(Arc::clone(&revoke));
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the revoke never started", || revoke.reached() > 0).await;
    let reply = reply_when(&app, &cookie, "the flow did not read failed", |r| {
        r["flow"]["key"] == "hf-flow-failed"
    })
    .await;
    field_is(&reply["flow"], "state", json!("failed"));
    revoke.open();
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_the_back_off_doubles_each_failed_poll_and_stops_at_300_seconds() {
    let time = FakeTime::frozen();
    let mut posts = vec![device_ok()];
    posts.extend((0..7).map(|_| ("token", 503, "the service is busy".to_string())));
    posts.push(pair());
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow never connected", |r| {
        r["connected"] == true
    })
    .await;
    let secs = |s: u64| Duration::from_secs(s);
    assert_eq!(
        time.slept(),
        vec![
            secs(5),
            secs(10),
            secs(20),
            secs(40),
            secs(80),
            secs(160),
            secs(300),
            secs(300)
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_transport_failure_on_a_poll_doubles_the_wait() {
    let time = FakeTime::frozen();
    let posts = vec![device_ok(), ("token", 0, String::new()), pair()];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow never connected", |r| {
        r["connected"] == true
    })
    .await;
    assert_eq!(
        time.slept(),
        vec![Duration::from_secs(5), Duration::from_secs(10)]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_poll_403_without_a_code_ends_the_flow_failed() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        None,
        vec![],
        vec![device_ok(), ("token", 403, "{}".to_string())],
    );
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    let reply = reply_when(&app, &cookie, "the flow was not failed", |r| {
        r["flow"]["key"] == "hf-flow-failed"
    })
    .await;
    field_is(&reply["flow"], "state", json!("failed"));
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_poll_403_with_an_error_code_is_read_as_that_code() {
    let time = FakeTime::frozen();
    let posts = vec![device_ok(), poll_error("access_denied")];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow was not denied", |r| {
        r["flow"]["key"] == "hf-flow-denied"
    })
    .await;
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_device_request_that_is_throttled_or_failing_is_504_hf_unreachable() {
    let time = FakeTime::frozen();
    for answer in [
        ("device", 429, "{}".to_string()),
        ("device", 503, "busy".to_string()),
        ("device", 0, String::new()),
    ] {
        let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![answer]);
        let cookie = app.sign_in().await;
        press(&app, &cookie)
            .await
            .assert_error(StatusCode::GATEWAY_TIMEOUT, "hf-unreachable", &[]);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_device_request_refused_as_unauthorized_is_502_hf_client_rejected() {
    let time = FakeTime::frozen();
    let posts = vec![(
        "device",
        401,
        json!({ "error": "invalid_client" }).to_string(),
    )];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_error(StatusCode::BAD_GATEWAY, "hf-client-rejected", &[]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_zero_lifetime_with_a_well_formed_refresh_token_revokes_it() {
    let time = FakeTime::frozen();
    let lifeless = json!({
        "access_token": NEW_ACCESS,
        "refresh_token": NEW_REFRESH,
        "expires_in": 0,
        "scope": "gated-repos",
    })
    .to_string();
    let posts = vec![device_ok(), ("token", 200, lifeless), revoke_ok()];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow was not ended", |r| {
        r["flow"]["key"] == "hf-bad-answer"
    })
    .await;
    wait_for("the new refresh token was not revoked", || {
        app.post.sent("revoke", NEW_REFRESH)
    })
    .await;
    settle(&app).await;
    assert_eq!(app.count("manager set"), 0, "a bad answer wrote the record");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_malformed_refresh_token_with_a_well_formed_access_token_revokes_the_access_token() {
    let time = FakeTime::frozen();
    let malformed = json!({
        "access_token": NEW_ACCESS,
        "refresh_token": "not a token",
        "expires_in": 36000,
        "scope": "gated-repos",
    })
    .to_string();
    let posts = vec![device_ok(), ("token", 200, malformed), revoke_ok()];
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], posts);
    let cookie = app.sign_in().await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    reply_when(&app, &cookie, "the flow was not ended", |r| {
        r["flow"]["key"] == "hf-bad-answer"
    })
    .await;
    wait_for("the access token was not revoked", || {
        app.post.sent("revoke", NEW_ACCESS)
    })
    .await;
    settle(&app).await;
    assert_eq!(app.count("manager set"), 0, "a bad answer wrote the record");
}

/// A refresh tick leaves a pending pair; a connect then writes its own record,
/// whose account is `whoami`'s; the next tick settles the pending pair.
async fn tick_settles_after_connect(whoami: Canned) -> App {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        Some(due()),
        vec![whoami],
        vec![
            ("token", 200, token_body()),
            device_ok(),
            (
                "token",
                200,
                token_json(OTHER_ACCESS, Some(OTHER_REFRESH), "gated-repos"),
            ),
            revoke_ok(),
        ],
    );
    app.script_refresh(vec![step(None, false, Some(Kind::Io), None)]);
    let cookie = app.sign_in().await;
    app.account.refresh_tick();
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the connect did not write its record", || {
        app.record()
            .is_some_and(|r| r.access.secret() == OTHER_ACCESS)
    })
    .await;
    app.account.refresh_tick();
    settle(&app).await;
    app
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_tick_settles_a_pending_pair_of_the_same_account_by_dropping_it() {
    let app = tick_settles_after_connect(who(ACCOUNT_NAME)).await;
    assert!(
        !app.post.sent("revoke", NEW_REFRESH),
        "the pending pair was revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_tick_settles_a_pending_pair_against_a_blank_account_by_revoking_it() {
    let app = tick_settles_after_connect(Canned::Http(599, "the whoami is down".to_string())).await;
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the pending pair was not revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_claim_waits_for_the_record_lock_and_a_cancel_before_it_ends_the_flow() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        Some(due()),
        vec![],
        vec![
            (
                "token",
                200,
                token_json(OTHER_ACCESS, Some(OTHER_REFRESH), "gated-repos"),
            ),
            device_ok(),
            pair(),
            revoke_ok(),
        ],
    );
    // The tick holds record_lock while its refresh write is parked.
    let refresh = Gate::shut();
    app.script_refresh(vec![step(Some(Arc::clone(&refresh)), false, None, None)]);
    let cookie = app.sign_in().await;
    let account = Arc::clone(&app.account);
    let tick = std::thread::spawn(move || account.refresh_tick());
    wait_for("the refresh write never started", || refresh.reached() > 0).await;
    press(&app, &cookie)
        .await
        .assert_status(StatusCode::ACCEPTED);
    wait_for("the whoami never ran", || {
        app.fetch.urls().iter().any(|u| u.contains("whoami"))
    })
    .await;
    delete_flow(&app, Some(&cookie))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    refresh.open();
    tick.join().expect("the tick");
    settle(&app).await;
    assert_eq!(
        app.count("manager set"),
        0,
        "a claim wrote the record after its cancel"
    );
    assert!(
        app.post.sent("revoke", NEW_REFRESH),
        "the new refresh token was not revoked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_disconnect_during_starting_ends_it_and_the_device_answer_starts_nothing() {
    let time = FakeTime::frozen();
    let app = app_flow(Some(CLIENT_ID), &time, None, vec![], vec![device_ok()]);
    let cookie = app.sign_in().await;
    let device = Gate::shut();
    app.post.gate_device(Arc::clone(&device));
    let first = spawn_request(&app, Method::POST, ACCOUNT_URL, Some(&cookie));
    wait_for("the device request never started", || device.reached() > 0).await;
    send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&cookie),
    )
    .await
    .assert_status(StatusCode::OK);
    device.open();
    first
        .await
        .expect("the press")
        .assert_error(StatusCode::CONFLICT, "hf-flow-ended", &[]);
    assert_eq!(app.post.count("token"), 0, "a disconnected flow polled");
    settle(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn m5d_a_disconnect_whose_clear_fails_leaves_the_pending_flow() {
    let time = FakeTime::frozen();
    let app = app_flow(
        Some(CLIENT_ID),
        &time,
        Some(fresh()),
        vec![],
        vec![device_ok()],
    );
    let owner = app.sign_in().await;
    let token = pending_flow(&app, &owner).await;
    app.script_clear(ClearStep::Fail(Kind::Other));
    let answer = send(
        app.router.clone(),
        Method::DELETE,
        ACCOUNT_URL,
        Some(&owner),
    )
    .await;
    assert!(
        answer.status != StatusCode::OK,
        "a failed clear answered ok"
    );
    let third = app.sign_in().await;
    press(&app, &third)
        .await
        .assert_error(StatusCode::CONFLICT, "hf-flow-running", &[]);
    token.open();
    settle(&app).await;
}
