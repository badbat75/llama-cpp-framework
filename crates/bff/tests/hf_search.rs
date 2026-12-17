//! `GET /api/hf/search?q=<text>&sort=downloads|likes|updated` (brief 38,
//! criteria 38 H.1 to H.8; ARCHITECTURE.md "(10) Searching Hugging Face and
//! the optional file fields", slice 38H2), through
//! `pai_bff::router_with_session_and_hf` with a fake manager client, a fake
//! authenticator, a fake clock and a fake `pai_core::hf::Fetch`: never the
//! network, curl or a real session store.
//!
//! The contract:
//! - A session gates the route (401, nothing fetched).
//! - `q` is held to `parse_query`, `sort` to three words: else 400
//!   `hf-search-invalid`, nothing fetched. A `q` `parse_spec` accepts answers
//!   `spec` set, `repos` empty, nothing fetched.
//! - One request, `search_url(endpoint, q, 31, sort)`, no token; 31 rows got
//!   is `more` with 30 answered; ids failing `valid_repo_id` are dropped.
//! - A cache per `(q, sort)`, 10 minutes, 32 entries; a pool of 2 apart from
//!   the listings' (429 `hf-busy`); a node-wide window of 100 fetching
//!   searches per 300 s (429 `hf-rate-limited`, HF's own 429 likewise).

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
mod hermetic;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::{ClientError, InstanceState, ManagerClient, ManagerFile};
use pai_core::hf::{search_url, Fetch, HfError, SearchSort, Token};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_secs(5);
const DEADLINE: Duration = Duration::from_secs(10);
const CLIENT: &str = "127.0.0.1:51004";
const REVISION_KEY: [u8; 16] = [0; 16];
const ENDPOINT: &str = "https://huggingface.co/";

// ── Fakes ───────────────────────────────────────────────────────────────

/// A Hugging Face that records every url and token flag, answers the canned
/// `(status, body)` list in call order (an empty answer list: `[]`), and can
/// park its calls to hold searches in flight.
#[derive(Clone)]
struct FakeFetch {
    log: Arc<Mutex<Vec<String>>>,
    tokens: Arc<Mutex<Vec<bool>>>,
    answers: Arc<Mutex<VecDeque<(u16, String)>>>,
    active: Arc<AtomicUsize>,
    parking: Arc<AtomicBool>,
    park: Arc<(Mutex<bool>, Condvar)>,
    fails: Arc<AtomicUsize>,
}

impl FakeFetch {
    fn new(answers: Vec<(u16, String)>) -> FakeFetch {
        FakeFetch {
            log: Arc::new(Mutex::new(Vec::new())),
            tokens: Arc::new(Mutex::new(Vec::new())),
            answers: Arc::new(Mutex::new(answers.into())),
            active: Arc::new(AtomicUsize::new(0)),
            parking: Arc::new(AtomicBool::new(false)),
            park: Arc::new((Mutex::new(false), Condvar::new())),
            fails: Arc::new(AtomicUsize::new(0)),
        }
    }
    fn asked(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn with_tokens(&self) -> Vec<bool> {
        self.tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn active(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }
    fn park(&self) {
        self.parking.store(true, Ordering::SeqCst);
    }
    fn fail_next(&self, n: usize) {
        self.fails.store(n, Ordering::SeqCst);
    }
    fn release(&self) {
        let (lock, cvar) = &*self.park;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
        cvar.notify_all();
    }
}

impl Fetch for FakeFetch {
    fn get(&self, url: &str, token: Option<&Token>) -> Result<(u16, String), HfError> {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(url.to_string());
        self.tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(token.is_some());
        if self.fails.load(Ordering::SeqCst) > 0 {
            self.fails.fetch_sub(1, Ordering::SeqCst);
            return Err(HfError::Network("fake: never reached".to_string()));
        }
        if self.parking.load(Ordering::SeqCst) {
            self.active.fetch_add(1, Ordering::SeqCst);
            let (lock, cvar) = &*self.park;
            let mut released = lock.lock().unwrap_or_else(|e| e.into_inner());
            while !*released {
                let (guard, _) = cvar
                    .wait_timeout(released, Duration::from_secs(30))
                    .unwrap_or_else(|e| e.into_inner());
                released = guard;
            }
            self.active.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(self
            .answers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()
            .unwrap_or_else(|| (200, "[]".to_string())))
    }
    fn get_range(
        &self,
        url: &str,
        _token: Option<&Token>,
        _start: u64,
        _len: u64,
    ) -> Result<(u16, Vec<u8>), HfError> {
        Err(HfError::Network(format!("no ranges here: {url}")))
    }
}

/// A fetch with no curl on the machine.
struct NoCurl;

impl Fetch for NoCurl {
    fn get(&self, _url: &str, _token: Option<&Token>) -> Result<(u16, String), HfError> {
        Err(HfError::MissingTool("fake: no curl".to_string()))
    }
    fn get_range(
        &self,
        _url: &str,
        _token: Option<&Token>,
        _start: u64,
        _len: u64,
    ) -> Result<(u16, Vec<u8>), HfError> {
        Err(HfError::MissingTool("fake: no curl".to_string()))
    }
}

struct FakeManager {
    log: Arc<Mutex<Vec<String>>>,
}

impl ManagerClient for FakeManager {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        self.log.lock().unwrap().push("list".into());
        Ok(vec!["default".into()])
    }
    fn status(&self, id: &str) -> Result<InstanceState, ClientError> {
        self.log.lock().unwrap().push(format!("status {id}"));
        Ok(InstanceState::Active)
    }
    fn instances(&self) -> Result<Vec<pai_core::client::InstanceInfo>, ClientError> {
        self.log.lock().unwrap().push("instances".into());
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
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        self.log.lock().unwrap().push(format!("read {name}"));
        Ok(None)
    }
    fn write_file(&self, name: &str, _c: &str, _k: bool) -> Result<(), ClientError> {
        self.log.lock().unwrap().push(format!("write {name}"));
        Ok(())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _e: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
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

/// The time the bff reads, which a test moves forward.
#[derive(Clone)]
struct FakeClock(Arc<Mutex<Instant>>);

impl FakeClock {
    fn clock(&self) -> pai_bff::session::Clock {
        let now = self.0.clone();
        Arc::new(move || *now.lock().unwrap_or_else(|e| e.into_inner()))
    }
    fn advance(&self, by: Duration) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) += by;
    }
}

struct App {
    router: Router,
    manager_log: Arc<Mutex<Vec<String>>>,
    connects: Arc<AtomicUsize>,
    fetch: FakeFetch,
    clock: FakeClock,
}

fn app(answers: Vec<(u16, String)>) -> App {
    let fetch = FakeFetch::new(answers);
    app_over(fetch.clone(), Arc::new(fetch))
}

fn app_over(fetch: FakeFetch, over: Arc<dyn Fetch + Send + Sync>) -> App {
    let manager_log = Arc::new(Mutex::new(Vec::new()));
    let connects = Arc::new(AtomicUsize::new(0));
    let (l, c) = (manager_log.clone(), connects.clone());
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        c.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeManager { log: l.clone() }) as Client)
    });
    let clock = FakeClock(Arc::new(Mutex::new(Instant::now())));
    let router = pai_bff::router_with_session_and_hf(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock.clock(),
        REVISION_KEY,
        over,
    );
    App {
        router,
        manager_log,
        connects,
        fetch,
        clock,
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
    fn assert_error(&self, status: StatusCode, key: &str) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(self.json()["key"], json!(key), "{}", self.body);
    }
    fn assert_ok(&self) -> Value {
        assert_eq!(self.status, StatusCode::OK, "{}", self.body);
        self.json()
    }
}

async fn request(router: Router, uri: &str, cookie: Option<&str>) -> Reply {
    let mut builder = Request::builder().method(Method::GET).uri(uri);
    if let Some(c) = cookie {
        builder = builder.header(header::COOKIE, c);
    }
    let request = builder.body(Body::empty()).expect("request");
    let response = tokio::time::timeout(DEADLINE, router.oneshot(request))
        .await
        .unwrap_or_else(|_| panic!("no answer to {uri}"))
        .expect("infallible");
    let status = response.status();
    let bytes = tokio::time::timeout(DEADLINE, response.into_body().collect())
        .await
        .expect("body in time")
        .expect("body")
        .to_bytes();
    Reply {
        status,
        body: String::from_utf8_lossy(&bytes).to_string(),
    }
}

impl App {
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
            .expect("sign-in in time")
            .expect("infallible");
        assert_eq!(response.status(), StatusCode::OK, "signed in");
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
    async fn get(&self, uri: &str, cookie: Option<&str>) -> Reply {
        request(self.router.clone(), uri, cookie).await
    }
    /// Search `q` (already URL-safe) by `sort`, signed in.
    async fn search(&self, q: &str, sort: &str, cookie: &str) -> Reply {
        self.get(&search_uri(q, sort), Some(cookie)).await
    }
    fn assert_asked_nothing(&self, base: usize, what: &str) {
        assert_eq!(
            self.connects.load(Ordering::SeqCst),
            base,
            "{what}: connected"
        );
        assert!(
            self.manager_log.lock().unwrap().is_empty(),
            "{what}: manager asked"
        );
        assert!(
            self.fetch.asked().is_empty(),
            "{what}: {:?}",
            self.fetch.asked()
        );
    }
}

fn search_uri(q: &str, sort: &str) -> String {
    format!("/api/hf/search?q={q}&sort={sort}")
}

/// A search answer of `n` rows `o/m<i>`.
fn rows(n: usize) -> String {
    let items: Vec<Value> = (0..n)
        .map(|i| {
            json!({"id": format!("o/m{i}"), "downloads": 1000 - i, "likes": i,
                   "lastModified": "2026-11-30T10:20:30.000Z", "gated": false,
                   "siblings": [{"rfilename": "m-Q4_K_M.gguf"}]})
        })
        .collect();
    Value::Array(items).to_string()
}

fn ok(body: String) -> (u16, String) {
    (200, body)
}

fn assert_fetched_once(app: &App, expected: &str) {
    assert_eq!(app.fetch.asked(), vec![expected.to_string()]);
}

// ── The gate and the q and sort rules: nothing is fetched ───────────────

/// 38 H.8: no session is 401 `session-required`, nothing fetched.
#[tokio::test]
async fn h8_no_session_is_401_and_fetches_nothing() {
    let app = app(vec![ok(rows(1))]);
    let rep = app.get(&search_uri("qwen", "downloads"), None).await;
    rep.assert_error(StatusCode::UNAUTHORIZED, "session-required");
    app.assert_asked_nothing(0, "no session");
}

/// 38 H.3: a `q` `parse_query` refuses (missing, empty, blank, a control
/// character, over 200 characters) is 400 `hf-search-invalid`, nothing fetched.
#[tokio::test]
async fn h3_a_bad_q_is_400_hf_search_invalid_and_fetches_nothing() {
    let too_long = "a".repeat(201);
    let uris = [
        "/api/hf/search?sort=downloads".to_string(),
        search_uri("", "downloads"),
        search_uri("%20%20%20", "downloads"),
        search_uri("a%01b", "downloads"),
        search_uri(&too_long, "downloads"),
    ];
    for uri in uris {
        let app = app(vec![ok(rows(1))]);
        let cookie = app.sign_in().await;
        let base = app.connects.load(Ordering::SeqCst);
        let rep = app.get(&uri, Some(&cookie)).await;
        rep.assert_error(StatusCode::BAD_REQUEST, "hf-search-invalid");
        app.assert_asked_nothing(base, &uri);
    }
}

/// 38 H.3: 200 characters are accepted (the rule's edge).
#[tokio::test]
async fn h3_a_q_of_200_characters_is_accepted() {
    let app = app(vec![ok(rows(1))]);
    let cookie = app.sign_in().await;
    let rep = app.search(&"a".repeat(200), "downloads", &cookie).await;
    rep.assert_ok();
}

/// 38 H.3: a sort that is not one of the three words is 400
/// `hf-search-invalid`, nothing fetched (the page's three words, not the
/// API's `lastModified`).
#[tokio::test]
async fn h3_a_bad_sort_is_400_hf_search_invalid_and_fetches_nothing() {
    for sort in ["oldest", "lastModified", "", "Downloads"] {
        let app = app(vec![ok(rows(1))]);
        let cookie = app.sign_in().await;
        let base = app.connects.load(Ordering::SeqCst);
        let rep = app.search("qwen", sort, &cookie).await;
        rep.assert_error(StatusCode::BAD_REQUEST, "hf-search-invalid");
        app.assert_asked_nothing(base, sort);
    }
}

// ── The request ─────────────────────────────────────────────────────────

/// 38 H.2: each sort word asks `search_url` of the fixed endpoint with
/// limit 31 and the API's sort field, `q` folded and percent-encoded, and
/// carries no token (38 H.6). The answer echoes `query` and `sort`.
#[tokio::test]
async fn h2_each_sort_word_is_one_request_of_search_url_with_no_token() {
    for (word, sort, field) in [
        ("downloads", SearchSort::Downloads, "sort=downloads"),
        ("likes", SearchSort::Likes, "sort=likes"),
        ("updated", SearchSort::LastModified, "sort=lastModified"),
    ] {
        let app = app(vec![ok(rows(2))]);
        let cookie = app.sign_in().await;
        let rep = app
            .search("%20qwen%20%20coder%20", word, &cookie)
            .await
            .assert_ok();
        let expected = search_url(ENDPOINT, "qwen coder", 31, sort);
        assert_fetched_once(&app, &expected);
        assert!(
            expected
                .starts_with("https://huggingface.co/api/models?search=qwen%20coder&filter=gguf"),
            "{expected}"
        );
        assert!(expected.contains(field) && expected.contains("limit=31"));
        assert_eq!(app.fetch.with_tokens(), vec![false], "no token rides");
        assert_eq!(rep["query"], json!("qwen coder"), "the folded query");
        assert_eq!(rep["sort"], json!(word));
    }
}

// ── The answer ──────────────────────────────────────────────────────────

/// 38 H.1: a `q` `parse_spec` accepts is a repo: `spec` set, `repos` empty,
/// `more` false, nothing fetched.
#[tokio::test]
async fn h1_a_q_that_is_a_repo_answers_spec_and_fetches_nothing() {
    let app = app(vec![ok(rows(1))]);
    let cookie = app.sign_in().await;
    let base = app.connects.load(Ordering::SeqCst);
    let rep = app.search("unsloth%2Fgemma-3-GGUF", "likes", &cookie).await;
    let doc = rep.assert_ok();
    assert_eq!(doc["spec"], json!("unsloth/gemma-3-GGUF"), "{doc}");
    assert_eq!(doc["repos"], json!([]));
    assert_eq!(doc["more"], json!(false));
    assert_eq!(doc["query"], json!("unsloth/gemma-3-GGUF"));
    assert_eq!(doc["sort"], json!("likes"));
    app.assert_asked_nothing(base, "a repo as the query");
}

/// 38 H.1: the document's shape and order, `spec` null, the key set of a
/// row, `updated` RFC 3339 or null, ids failing `valid_repo_id` dropped.
#[tokio::test]
async fn h1_the_answer_is_the_designs_document_in_hf_order() {
    let body = json!([
        {"id": "o/first", "downloads": 500, "likes": 7, "gated": "auto",
         "lastModified": "2026-11-30T10:20:30.000Z",
         "gguf": {"total": 7000000000u64, "architecture": "llama"},
         "siblings": [{"rfilename": "a-Q4_K_M.gguf"}, {"rfilename": "a-Q8_0.gguf"},
                      {"rfilename": "a-mmproj-f16.gguf"}]},
        {"id": "not a repo id", "downloads": 9999},
        {"id": "a/b/c", "downloads": 9998},
        {"id": "o/second", "downloads": 100, "likes": 1, "gated": false,
         "lastModified": "yesterday", "siblings": []}
    ])
    .to_string();
    let app = app(vec![ok(body)]);
    let cookie = app.sign_in().await;
    let doc = app.search("llama", "downloads", &cookie).await.assert_ok();
    assert_eq!(doc["spec"], Value::Null);
    assert_eq!(doc["more"], json!(false));
    let repos = doc["repos"].as_array().expect("repos");
    let ids: Vec<&Value> = repos.iter().map(|r| &r["repo"]).collect();
    assert_eq!(ids, vec![&json!("o/first"), &json!("o/second")], "{doc}");
    let first = &repos[0];
    let mut keys: Vec<&str> = first
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec![
            "downloads",
            "gated",
            "kind",
            "likes",
            "mmproj",
            "params",
            "quants",
            "repo",
            "updated"
        ]
    );
    assert_eq!(first["downloads"], json!(500));
    assert_eq!(first["likes"], json!(7));
    assert_eq!(first["gated"], json!(true));
    assert_eq!(first["updated"], json!("2026-11-30T10:20:30.000Z"));
    assert_eq!(first["params"], json!(7000000000u64));
    assert_eq!(first["quants"], json!(["Q4_K_M", "Q8_0"]));
    assert_eq!(first["mmproj"], json!(true));
    let second = &repos[1];
    assert_eq!(second["updated"], Value::Null, "not RFC 3339");
    assert_eq!(second["gated"], json!(false));
    assert_eq!(second["params"], Value::Null);
    assert_eq!(second["kind"], Value::Null, "no architecture, no marker");
    assert_eq!(second["mmproj"], json!(false));
}

/// 38 H.2: 31 rows got is `more`, the 31st dropped; 30 is not.
#[tokio::test]
async fn h2_thirty_one_rows_answer_thirty_and_more() {
    let app = app(vec![ok(rows(31)), ok(rows(30))]);
    let cookie = app.sign_in().await;
    let full = app.search("big", "downloads", &cookie).await.assert_ok();
    assert_eq!(full["more"], json!(true));
    let repos = full["repos"].as_array().unwrap();
    assert_eq!(repos.len(), 30);
    assert_eq!(
        repos[29]["repo"],
        json!("o/m29"),
        "the 31st is the one dropped"
    );
    let exact = app.search("exact", "downloads", &cookie).await.assert_ok();
    assert_eq!(exact["more"], json!(false));
    assert_eq!(exact["repos"].as_array().unwrap().len(), 30);
}

/// An id dropped from a full page still counts toward `more` (the 31 rows
/// the remote sent, not the rows kept) is not pinned: only the plain case is.
#[tokio::test]
async fn h4_an_answer_of_only_invalid_ids_is_ok_and_empty() {
    let app = app(vec![ok(json!([{"id": "x"}, {"id": "a/b/c"}]).to_string())]);
    let cookie = app.sign_in().await;
    let doc = app.search("zzz", "downloads", &cookie).await.assert_ok();
    assert_eq!(doc["repos"], json!([]));
    assert_eq!(doc["spec"], Value::Null);
}

// ── The cache ───────────────────────────────────────────────────────────

/// 38 H.7: a second identical search fetches nothing and answers the same;
/// another sort or another q is another entry.
#[tokio::test]
async fn h7_the_cache_is_per_q_and_sort() {
    let app = app(vec![ok(rows(2)), ok(rows(3)), ok(rows(4))]);
    let cookie = app.sign_in().await;
    let first = app.search("qwen", "downloads", &cookie).await.assert_ok();
    let again = app.search("qwen", "downloads", &cookie).await.assert_ok();
    assert_eq!(first, again);
    assert_eq!(app.fetch.asked().len(), 1, "the second search was cached");
    let other_sort = app.search("qwen", "likes", &cookie).await.assert_ok();
    assert_eq!(other_sort["repos"].as_array().unwrap().len(), 3);
    let other_q = app.search("llama", "downloads", &cookie).await.assert_ok();
    assert_eq!(other_q["repos"].as_array().unwrap().len(), 4);
    assert_eq!(app.fetch.asked().len(), 3);
    // The folded query is the key: the same words with other spacing hit.
    app.search("%20qwen%20", "downloads", &cookie)
        .await
        .assert_ok();
    assert_eq!(app.fetch.asked().len(), 3, "folded q is the same entry");
}

/// 38 H.7: an entry is good for 10 minutes: a search just under it is cached,
/// one just past it fetches again.
#[tokio::test]
async fn h7_an_entry_lives_ten_minutes() {
    let app = app(vec![ok(rows(1)), ok(rows(1))]);
    let cookie = app.sign_in().await;
    app.search("qwen", "downloads", &cookie).await.assert_ok();
    app.clock.advance(Duration::from_secs(9 * 60 + 59));
    app.search("qwen", "downloads", &cookie).await.assert_ok();
    assert_eq!(app.fetch.asked().len(), 1, "still cached at 9 min 59 s");
    app.clock.advance(Duration::from_secs(2));
    app.search("qwen", "downloads", &cookie).await.assert_ok();
    assert_eq!(app.fetch.asked().len(), 2, "expired after 10 min");
}

/// 38 H.7: 32 entries: the 33rd distinct search evicts the first, which
/// fetches again; the 32nd stays cached.
#[tokio::test]
async fn h7_the_cache_holds_32_entries() {
    let app = app(Vec::new());
    let cookie = app.sign_in().await;
    for i in 0..33 {
        app.search(&format!("q{i}"), "downloads", &cookie)
            .await
            .assert_ok();
    }
    assert_eq!(app.fetch.asked().len(), 33);
    app.search("q32", "downloads", &cookie).await.assert_ok();
    assert_eq!(app.fetch.asked().len(), 33, "the newest is cached");
    app.search("q0", "downloads", &cookie).await.assert_ok();
    assert_eq!(app.fetch.asked().len(), 34, "the oldest was evicted");
}

// ── The node-wide window ────────────────────────────────────────────────

/// 38 H.7, H.8: 100 searches that reach Hugging Face fit in 300 s, cache
/// hits not counted (they are served at the limit too); the 101st is 429
/// `hf-rate-limited` and fetches nothing; the window slides (after 300 s a
/// search is allowed).
#[tokio::test]
async fn h8_the_101st_search_in_the_window_is_429_hf_rate_limited() {
    let app = app(Vec::new());
    let cookie = app.sign_in().await;
    for i in 0..99 {
        app.search(&format!("w{i}"), "downloads", &cookie)
            .await
            .assert_ok();
    }
    // Cache hits are not counted, however many.
    for _ in 0..50 {
        app.search("w98", "downloads", &cookie).await.assert_ok();
    }
    app.search("w99", "downloads", &cookie).await.assert_ok();
    assert_eq!(app.fetch.asked().len(), 100);
    let refused = app.search("w100", "downloads", &cookie).await;
    refused.assert_error(StatusCode::TOO_MANY_REQUESTS, "hf-rate-limited");
    assert_eq!(app.fetch.asked().len(), 100, "the 101st fetched nothing");
    app.search("w99", "downloads", &cookie).await.assert_ok();
    app.clock.advance(Duration::from_secs(301));
    app.search("w100", "downloads", &cookie).await.assert_ok();
    assert_eq!(app.fetch.asked().len(), 101, "the window slid");
}

/// 38 H.8: Hugging Face's own 429 is 429 `hf-rate-limited`.
#[tokio::test]
async fn h8_hugging_faces_own_429_is_hf_rate_limited() {
    let app = app(vec![(429, "{\"error\":\"slow down\"}".to_string())]);
    let cookie = app.sign_in().await;
    let rep = app.search("qwen", "downloads", &cookie).await;
    rep.assert_error(StatusCode::TOO_MANY_REQUESTS, "hf-rate-limited");
}

// ── The failures, as /api/hf/files maps them ────────────────────────────

/// 38 H.8: no answer is 504 `hf-unreachable`; and a failed search is not
/// cached and gives its slot back (a retry fetches again and is not 429).
#[tokio::test]
async fn h8_a_transport_failure_is_504_and_is_not_cached() {
    let app = app(vec![ok(rows(1))]);
    let cookie = app.sign_in().await;
    app.fetch.fail_next(2);
    for _ in 0..2 {
        let rep = app.search("qwen", "downloads", &cookie).await;
        rep.assert_error(StatusCode::GATEWAY_TIMEOUT, "hf-unreachable");
    }
    app.search("qwen", "downloads", &cookie).await.assert_ok();
    assert_eq!(app.fetch.asked().len(), 3, "each failure was fetched again");
}

/// 38 H.8: not JSON, not an array, and a non-2xx other than 429 are 502
/// `hf-bad-answer`.
#[tokio::test]
async fn h8_a_bad_answer_is_502_hf_bad_answer() {
    for answer in [
        (200, "<html>nope</html>".to_string()),
        (200, "{\"models\": []}".to_string()),
        (500, "oops".to_string()),
    ] {
        let app = app(vec![answer.clone()]);
        let cookie = app.sign_in().await;
        let rep = app.search("qwen", "downloads", &cookie).await;
        assert_eq!(
            rep.status,
            StatusCode::BAD_GATEWAY,
            "{answer:?}: {}",
            rep.body
        );
        assert_eq!(rep.json()["key"], json!("hf-bad-answer"), "{answer:?}");
    }
}

/// 38 H.8: no curl is 503 `hf-tool-missing`.
#[tokio::test]
async fn h8_no_curl_is_503_hf_tool_missing() {
    let app = app_over(FakeFetch::new(Vec::new()), Arc::new(NoCurl));
    let cookie = app.sign_in().await;
    let rep = app.search("qwen", "downloads", &cookie).await;
    rep.assert_error(StatusCode::SERVICE_UNAVAILABLE, "hf-tool-missing");
}

// ── The pool of two ─────────────────────────────────────────────────────

/// 38 H.7, H.8: at most 2 searches at once: a third concurrent one is 429
/// `hf-busy`, fetching nothing; the two in flight finish; and a listing
/// (`/api/hf/files`) still starts beside two searches (a separate pool).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn h7_a_third_concurrent_search_is_429_hf_busy_and_listings_have_their_own_pool() {
    let app = app(Vec::new());
    let cookie = app.sign_in().await;
    app.fetch.park();
    let mut searches = Vec::new();
    for q in ["pa", "pb"] {
        let (router, c) = (app.router.clone(), cookie.clone());
        let uri = search_uri(q, "downloads");
        searches.push(tokio::spawn(async move {
            request(router, &uri, Some(&c)).await
        }));
    }
    let started = Instant::now();
    while app.fetch.active() < 2 && started.elapsed() < DEADLINE {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(app.fetch.active(), 2, "two searches in flight");
    let third = app.search("pc", "downloads", &cookie).await;
    third.assert_error(StatusCode::TOO_MANY_REQUESTS, "hf-busy");
    assert_eq!(
        app.fetch.asked().len(),
        2,
        "the refused search fetched nothing"
    );
    // A listing is not held out by the two searches: its fetch gets in.
    let (router, c) = (app.router.clone(), cookie.clone());
    let listing =
        tokio::spawn(async move { request(router, "/api/hf/files?repo=o/r", Some(&c)).await });
    let started = Instant::now();
    while app.fetch.active() < 3 && started.elapsed() < DEADLINE {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(app.fetch.active(), 3, "a listing runs beside two searches");
    app.fetch.release();
    for h in searches {
        let rep = tokio::time::timeout(DEADLINE, h)
            .await
            .expect("answered")
            .expect("task");
        assert_eq!(rep.status, StatusCode::OK, "{}", rep.body);
    }
    let _ = tokio::time::timeout(DEADLINE, listing).await;
}
