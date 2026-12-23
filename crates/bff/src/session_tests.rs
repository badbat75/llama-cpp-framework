//! The sign-in store, read directly: what a check leaves behind when the
//! handler that asked for it is gone or has answered already (SI1): a dropped
//! or late success inserts no session. The count is the store's own
//! `sessions` map; a check's slots are freed only when its task ends, so the
//! wait for them to free is the wait for that end.

use super::*;
use axum::body::Bytes;
use axum::http::HeaderValue;
use axum::response::Response;
use serde_json::json;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};

/// An authenticator whose checks block until the test answers them: `true`
/// is a member's right password, `false` (or a dropped sender) a wrong one.
struct Gate {
    entered: AtomicUsize,
    release: Mutex<Receiver<bool>>,
}

impl Authenticator for Gate {
    fn authenticate(&self, user: &str, _password: &str) -> Result<Identity, AuthError> {
        self.entered.fetch_add(1, Ordering::SeqCst);
        let member = {
            let release = self.release.lock().unwrap_or_else(|e| e.into_inner());
            release.recv().unwrap_or(false)
        };
        if member {
            Ok(Identity {
                user: user.to_string(),
            })
        } else {
            Err(AuthError::BadCredentials)
        }
    }
}

/// The sign-in store over a gate, one check bounded by `bound`.
fn gated(bound: Duration) -> (Arc<Sessions>, Arc<Gate>, Sender<bool>) {
    let (tx, rx) = channel();
    let gate = Arc::new(Gate {
        entered: AtomicUsize::new(0),
        release: Mutex::new(rx),
    });
    let clock: Clock = Arc::new(Instant::now);
    (sessions_with(gate.clone(), clock, bound), gate, tx)
}

/// One sign-in, as the route takes it, from 127.0.0.1.
async fn post(s: Arc<Sessions>, user: &str, password: &str) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    let body = Bytes::from(json!({ "username": user, "password": password }).to_string());
    let client = ConnectInfo("127.0.0.1:51000".parse::<SocketAddr>().expect("address"));
    sign_in(State(s), client, headers, Ok(body)).await
}

/// Whether the address 127.0.0.1 holds a check in flight.
fn held(s: &Sessions) -> bool {
    let ip: IpAddr = "127.0.0.1".parse().expect("address");
    let store = s.store();
    store.addresses.get(&ip).is_some_and(|a| a.in_flight > 0)
}

/// Waits, bounded, until `cond` holds.
async fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

/// The success is answered, and its check ends: the slots it held are free.
async fn wait_until_free(s: &Sessions) {
    wait_until("the check to end", || !held(s)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_success_inserts_one_session() {
    let (s, _gate, release) = gated(Duration::from_secs(5));
    release.send(true).expect("the gate is open");
    let reply = post(s.clone(), "alice", "correct horse").await;
    assert_eq!(reply.status(), StatusCode::OK);
    assert_eq!(s.store().sessions.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_success_inserts_no_session() {
    let (s, gate, release) = gated(Duration::from_secs(5));
    let task = tokio::spawn({
        let s = s.clone();
        async move { post(s, "alice", "correct horse").await }
    });
    wait_until("the success inside the authenticator", || {
        gate.entered.load(Ordering::SeqCst) == 1
    })
    .await;
    task.abort();
    let _ = task.await;

    release.send(true).expect("the gate is open");
    wait_until_free(&s).await;
    assert_eq!(s.store().sessions.len(), 0, "a dropped success signed in");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_late_success_inserts_no_session() {
    let (s, _gate, release) = gated(Duration::from_millis(100));
    let reply = post(s.clone(), "alice", "correct horse").await;
    assert_eq!(reply.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(reply.headers().get(header::SET_COOKIE).is_none());

    release.send(true).expect("the gate is open");
    wait_until_free(&s).await;
    assert_eq!(s.store().sessions.len(), 0, "a late success signed in");
}

// SI3: the account name a sign-in checks, keys and names. The pure function
// is compiled on every OS; only its Windows call site is type-checked.

#[test]
fn si3_dot_host_folds_to_the_name() {
    assert_eq!(account_name(r".\alice", None), "alice");
    assert_eq!(account_name(r".\alice", Some("PC")), "alice");
}

#[test]
fn si3_computer_host_folds_ignoring_ascii_case() {
    assert_eq!(account_name(r"PC\alice", Some("PC")), "alice");
    assert_eq!(account_name(r"pc\alice", Some("PC")), "alice");
    assert_eq!(account_name(r"PC\alice", Some("pc")), "alice");
}

#[test]
fn si3_the_user_name_keeps_its_case() {
    assert_eq!(account_name(r".\Alice", None), "Alice");
    assert_eq!(account_name(r"PC\Alice", Some("PC")), "Alice");
}

#[test]
fn si3_another_host_is_untouched() {
    assert_eq!(account_name(r"PC\alice", None), r"PC\alice");
    assert_eq!(account_name(r"PC\alice", Some("OTHER")), r"PC\alice");
}

#[test]
fn si3_a_name_with_a_backslash_of_another_host_is_untouched() {
    assert_eq!(
        account_name(r"OTHER\PC\alice", Some("PC")),
        r"OTHER\PC\alice"
    );
}

#[test]
fn si3_a_rest_with_a_backslash_is_untouched() {
    assert_eq!(account_name(r".\a\b", None), r".\a\b");
    assert_eq!(account_name(r"PC\a\b\c", Some("PC")), r"PC\a\b\c");
    assert_eq!(account_name(r".\.\alice", Some("PC")), r".\.\alice");
    assert_eq!(account_name(r"PC\.\alice", Some("PC")), r"PC\.\alice");
    assert_eq!(account_name(r"PC\PC\alice", Some("PC")), r"PC\PC\alice");
}

#[test]
fn si3_a_rest_with_an_at_sign_is_untouched() {
    assert_eq!(account_name(r".\a@b", Some("PC")), r".\a@b");
    assert_eq!(account_name(r"PC\a@b", Some("PC")), r"PC\a@b");
}

#[test]
fn si3_empty_halves_are_untouched() {
    assert_eq!(account_name(r".\", Some("PC")), r".\");
    assert_eq!(account_name(r"PC\", Some("PC")), r"PC\");
    assert_eq!(account_name(r"\alice", None), r"\alice");
    assert_eq!(account_name(r"\alice", Some("")), r"\alice");
    assert_eq!(account_name("", Some("PC")), "");
}

#[test]
fn si3_upn_and_domain_names_are_untouched() {
    assert_eq!(
        account_name("alice@corp.example", Some("PC")),
        "alice@corp.example"
    );
    assert_eq!(account_name("alice@PC", Some("PC")), "alice@PC");
    assert_eq!(account_name(r"CORP\alice", Some("PC")), r"CORP\alice");
    assert_eq!(account_name("alice", Some("PC")), "alice");
}

// ST1: the idle limit is read at each judgement of a session.

/// A clock and an idle limit the test moves, and the store over them.
struct Idle {
    s: Arc<Sessions>,
    now: Arc<Mutex<Instant>>,
    minutes: Arc<AtomicUsize>,
    release: Sender<bool>,
}

fn minutes(n: u64) -> Duration {
    Duration::from_secs(n * 60)
}

impl Idle {
    fn new(figure: usize) -> Idle {
        let (release, rx) = channel();
        let gate = Arc::new(Gate {
            entered: AtomicUsize::new(0),
            release: Mutex::new(rx),
        });
        let now = Arc::new(Mutex::new(Instant::now()));
        let clock: Clock = {
            let now = now.clone();
            Arc::new(move || *now.lock().unwrap_or_else(|e| e.into_inner()))
        };
        let figure = Arc::new(AtomicUsize::new(figure));
        let idle: IdleLimit = {
            let figure = figure.clone();
            Arc::new(move || minutes(figure.load(Ordering::SeqCst) as u64))
        };
        Idle {
            s: sessions_with_idle(gate, clock, idle),
            now,
            minutes: figure,
            release,
        }
    }

    fn set(&self, figure: usize) {
        self.minutes.store(figure, Ordering::SeqCst);
    }

    fn advance(&self, by: Duration) {
        *self.now.lock().unwrap_or_else(|e| e.into_inner()) += by;
    }

    /// Signs `user` in: the session's id and the headers that carry it.
    async fn sign_in(&self, user: &str) -> (String, HeaderMap) {
        self.release.send(true).expect("the gate is open");
        let reply = post(self.s.clone(), user, "correct horse").await;
        assert_eq!(reply.status(), StatusCode::OK);
        let set = reply.headers()[header::SET_COOKIE]
            .to_str()
            .expect("cookie")
            .to_string();
        let pair = set.split(';').next().expect("a pair").to_string();
        let id = pair.split_once('=').expect("name=value").1.to_string();
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, pair.parse().expect("header"));
        (id, headers)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn st1_a_shortened_limit_ends_a_session_already_idle_past_it() {
    let t = Idle::new(30);
    let (_, current) = t.sign_in("alice").await;
    let (_, peeked) = t.sign_in("bob").await;
    let (alive, _) = t.sign_in("carol").await;
    t.advance(minutes(16));
    t.set(15);
    assert!(t.s.current(&current).is_none(), "current");
    assert!(t.s.peeked(&peeked).is_none(), "peeked");
    assert!(!t.s.alive(&alive), "alive");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn st1_the_sweep_at_a_sign_in_uses_the_limit_of_the_moment() {
    let t = Idle::new(30);
    t.sign_in("alice").await;
    t.advance(minutes(16));
    t.set(15);
    t.sign_in("bob").await;
    assert_eq!(t.s.store().sessions.len(), 1, "alice was idle past 15");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn st1_a_lengthened_limit_keeps_a_live_session() {
    let t = Idle::new(30);
    let (_, headers) = t.sign_in("alice").await;
    t.advance(minutes(20));
    t.set(60);
    // Something is asked after the change while the session is still live.
    assert!(!t.s.alive("unknown"));
    t.advance(minutes(25));
    assert!(t.s.current(&headers).is_some(), "idle 45 of 60 minutes");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn st1_a_lengthened_limit_does_not_revive_an_expired_session() {
    let t = Idle::new(15);
    let (_, current) = t.sign_in("alice").await;
    let (_, peeked) = t.sign_in("bob").await;
    let (alive, _) = t.sign_in("carol").await;
    t.advance(minutes(20));
    t.set(60);
    assert!(t.s.current(&current).is_none(), "current");
    assert!(t.s.peeked(&peeked).is_none(), "peeked");
    assert!(!t.s.alive(&alive), "alive");
}

#[test]
fn st1_the_file_is_read_at_each_call_and_a_bad_line_is_30() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("bff.ini");
    std::fs::write(&path, "[Bff]\nSessionIdle = 15\n").expect("seed");
    let idle = bff_ini_idle(path.clone());
    assert_eq!(idle(), minutes(15), "the line");
    std::fs::write(&path, "[Bff]\nSessionIdle = 60\n").expect("rewrite");
    assert_eq!(idle(), minutes(60), "the changed line, no restart");
    std::fs::write(&path, "[Bff]\nSessionIdle = never\n").expect("bad");
    assert_eq!(idle(), minutes(30), "a bad line");
}

#[test]
fn st1_a_missing_or_unreadable_file_keeps_the_last_figure() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("bff.ini");
    std::fs::write(&path, "[Bff]\nSessionIdle = 45\n").expect("seed");
    let idle = bff_ini_idle(path.clone());
    assert_eq!(idle(), minutes(45), "the line");
    std::fs::remove_file(&path).expect("remove");
    assert_eq!(idle(), minutes(45), "missing");
    std::fs::create_dir(&path).expect("a directory where the file was");
    assert_eq!(idle(), minutes(45), "unreadable");
}
