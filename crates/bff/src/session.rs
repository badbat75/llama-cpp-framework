//! Signing in to the web UI: the authenticator seam the session routes call
//! (`POST`, `GET`, `DELETE /api/session`).

use crate::origin::body_refusal;
use crate::Connect;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use pai_core::bff_cfg;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Who signed in, as the authenticator names them: the account name it
/// canonicalised. Every session is a member of the administrators' group,
/// so there is nothing else to keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub user: String,
}

/// Why a sign-in was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// No such account, or the wrong password: the two are not told apart.
    BadCredentials,
    /// The password was right, but the account is not one the web UI is
    /// for: not a member of the administrators' group. The routes answer
    /// 403. The refusal confirms the password, so guessing has nothing to
    /// gain: it is no credential failure and joins the lockout only
    /// through the refusals' own counter, never the failures'.
    NotAdministrator,
    /// The system could not check the credentials at all.
    Unavailable,
}

/// Checks an account's name and password against the operating system.
pub trait Authenticator: Send + Sync {
    fn authenticate(&self, user: &str, password: &str) -> Result<Identity, AuthError>;
}

/// The time the session routes read: `Instant::now` in the service, a
/// clock the test moves in the tests.
pub type Clock = std::sync::Arc<dyn Fn() -> std::time::Instant + Send + Sync>;

/// The session cookie's name.
const COOKIE: &str = "pai_session";

/// A session ends after this long without a request that uses it: the idle
/// limit of the moment.
pub(crate) type IdleLimit = Arc<dyn Fn() -> Duration + Send + Sync>;

fn minutes(n: u32) -> Duration {
    Duration::from_secs(u64::from(n) * 60)
}

/// The default limit, whatever any file says.
pub(crate) fn fixed_idle() -> IdleLimit {
    Arc::new(|| minutes(bff_cfg::SESSION_IDLE))
}

/// The idle limit `bff.ini` at `path` gives, read at each call. A line that is
/// refused gives the default, with one note in the journal each time the line
/// changes; a file that cannot be read keeps the last figure.
pub(crate) fn bff_ini_idle(path: std::path::PathBuf) -> IdleLimit {
    // The last figure, and the refused value already noted.
    let last = Mutex::new((minutes(bff_cfg::SESSION_IDLE), None::<String>));
    Arc::new(move || {
        let text = std::fs::read_to_string(&path);
        let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(text) = text else {
            return last.0;
        };
        match bff_cfg::session_idle(&text) {
            Ok(n) => *last = (minutes(n), None),
            Err(value) => {
                if last.1.as_ref() != Some(&value) {
                    eprintln!(
                        "{}",
                        pai_core::strings::fill(
                            "not-whole-number-in-range",
                            &[
                                &"SessionIdle",
                                &value,
                                &bff_cfg::SESSION_IDLE_MIN,
                                &bff_cfg::SESSION_IDLE_MAX,
                            ],
                        )
                    );
                }
                *last = (minutes(bff_cfg::SESSION_IDLE), Some(value));
            }
        }
        last.0
    })
}

/// Whether a session last used at `used` has been idle past `limit` at `now`.
fn expired(used: Instant, now: Instant, limit: Duration) -> bool {
    now.saturating_duration_since(used) > limit
}

/// This many failed sign-ins, or this many 403 refusals, for one user from
/// one client address within [`WINDOW`] keep that pair's next sign-in out
/// for [`WINDOW`]. The two are counted apart and never added together.
const MAX_FAILURES: usize = 5;
const WINDOW: Duration = Duration::from_secs(60);

/// Failed sign-ins, refusals and checks in flight one client address may hold
/// within [`WINDOW`], over every user name: the next request is 429 whatever
/// the name, until the oldest of them leaves.
const ADDRESS_MAX: usize = 10;

/// Checks the authenticator may run at once: each one holds a thread of the
/// blocking pool until the manager answers. A request waiting for one is held
/// inside its [`SIGN_IN_TIMEOUT`], then 503.
const CHECKS: usize = 8;

/// How long one sign-in is given to answer: the wait for a permit, and the
/// check if it got one. A sign-in not answered by the bound is 503
/// `session-unavailable`. A check that has started keeps its slots and
/// counts its answer when it ends; one that never got a permit by the bound
/// never starts and frees its slots uncounted.
pub const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(10);

/// The random bytes of a session id.
const ID_BYTES: usize = 32;

/// The longest user name accepted, in bytes.
const MAX_USER_BYTES: usize = 256;

/// The session routes' state: the signed-in sessions and the failed
/// sign-ins, in memory only (a restart signs everyone out).
pub(crate) struct Sessions {
    auth: Arc<dyn Authenticator>,
    clock: Clock,
    /// The idle limit of the moment, asked before `state` is locked.
    idle: IdleLimit,
    /// How long one sign-in is given, [`SIGN_IN_TIMEOUT`] in the service.
    sign_in_timeout: Duration,
    /// One permit per check that may run at once.
    permits: Arc<tokio::sync::Semaphore>,
    state: Mutex<Store>,
}

#[derive(Default)]
struct Store {
    /// By session id: who, and when the session was last used.
    sessions: HashMap<String, (Identity, Instant)>,
    /// The idle limit the sessions were last judged by.
    idle: Option<Duration>,
    /// By (user name in lowercase, client address): the recent failures and
    /// refusals, the end of the lock they caused and the sign-ins still
    /// being checked.
    attempts: HashMap<(String, IpAddr), Attempts>,
    /// By client address, over every user name: see [`Address`].
    addresses: HashMap<IpAddr, Address>,
}

#[derive(Default)]
struct Attempts {
    failures: Vec<Instant>,
    /// The 403 refusals, counted apart from the failures: a refusal
    /// confirms the password, so it never joins `failures`.
    refusals: Vec<Instant>,
    locked_until: Option<Instant>,
    /// Sign-ins the authenticator has not answered yet: each counts toward
    /// both limits until it answers, so guesses sent at once cannot overrun
    /// the lock.
    in_flight: usize,
}

impl Attempts {
    /// Whether the entry still holds anything at `now`.
    fn live(&self, now: Instant) -> bool {
        let kept = |list: &[Instant]| {
            list.iter()
                .any(|t| now.saturating_duration_since(*t) < WINDOW)
        };
        self.in_flight > 0
            || self.locked_until.is_some_and(|until| until > now)
            || kept(&self.failures)
            || kept(&self.refusals)
    }
}

/// What one client address has done over every user name.
#[derive(Default)]
struct Address {
    /// The 401 and 403 answers within [`WINDOW`], when they were given.
    counted: Vec<Instant>,
    /// Sign-ins the authenticator has not answered yet.
    in_flight: usize,
}

impl Address {
    /// Whether the entry still holds anything at `now`.
    fn live(&self, now: Instant) -> bool {
        self.in_flight > 0
            || self
                .counted
                .iter()
                .any(|t| now.saturating_duration_since(*t) < WINDOW)
    }
}

/// The time left before `address` may try again, when its answers within
/// [`WINDOW`] and its checks in flight fill [`ADDRESS_MAX`]: until the oldest
/// answer leaves, or a whole window when only checks in flight fill it.
fn address_hold(address: Option<&Address>, now: Instant) -> Option<Duration> {
    let address = address?;
    let kept: Vec<Instant> = address
        .counted
        .iter()
        .copied()
        .filter(|t| now.saturating_duration_since(*t) < WINDOW)
        .collect();
    if kept.len() + address.in_flight < ADDRESS_MAX {
        return None;
    }
    let until = match kept.iter().min() {
        Some(oldest) => *oldest + WINDOW,
        None => now + WINDOW,
    };
    Some(until - now)
}

/// A sign-in's slots in [`Attempts::in_flight`] and [`Address::in_flight`],
/// held by the task that runs its check. [`InFlight::finish`] counts the
/// answer and frees them; a task that ends without finishing (a panic, a
/// runtime shutdown) frees them uncounted in `Drop`.
struct InFlight {
    sessions: Arc<Sessions>,
    key: (String, IpAddr),
    /// False once the slots were given back, so `Drop` does not give them
    /// a second time.
    held: bool,
}

impl InFlight {
    /// Gives the slots back and prunes each entry when nothing is left of it,
    /// under the caller's lock.
    fn release_in(&mut self, store: &mut Store, now: Instant) {
        if !self.held {
            return;
        }
        self.held = false;
        if let Some(attempts) = store.attempts.get_mut(&self.key) {
            attempts.in_flight = attempts.in_flight.saturating_sub(1);
            if !attempts.live(now) {
                store.attempts.remove(&self.key);
            }
        }
        let ip = self.key.1;
        if let Some(address) = store.addresses.get_mut(&ip) {
            address.in_flight = address.in_flight.saturating_sub(1);
            if !address.live(now) {
                store.addresses.remove(&ip);
            }
        }
    }

    /// Counts the answer (a 401 or a 403, to the pair and the address, under
    /// the same lock) and frees the slots. Any other answer is uncounted.
    fn finish(mut self, answer: &Result<Identity, AuthError>) {
        let sessions = self.sessions.clone();
        let now = (sessions.clock)();
        let mut guard = sessions.store();
        let store = &mut *guard;
        match answer {
            Err(AuthError::BadCredentials) => {
                record_failure(store, &self.key, now);
                count_for_address(store, self.key.1, now);
            }
            Err(AuthError::NotAdministrator) => {
                record_refusal(store, &self.key, now);
                count_for_address(store, self.key.1, now);
            }
            Ok(_) | Err(AuthError::Unavailable) => {}
        }
        self.release_in(store, now);
    }

    fn release(&mut self) {
        if !self.held {
            return;
        }
        let sessions = self.sessions.clone();
        let now = (sessions.clock)();
        let mut store = sessions.store();
        self.release_in(&mut store, now);
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        self.release();
    }
}

/// Counts one 401 for the pair `key` at `now`; the fifth one within
/// [`WINDOW`] sets the lock.
fn record_failure(store: &mut Store, key: &(String, IpAddr), now: Instant) {
    let attempts = store.attempts.entry(key.clone()).or_default();
    attempts
        .failures
        .retain(|t| now.saturating_duration_since(*t) < WINDOW);
    attempts.failures.push(now);
    if attempts.failures.len() >= MAX_FAILURES {
        attempts.failures.clear();
        attempts.locked_until = Some(now + WINDOW);
    }
}

/// Counts one 403 for the pair `key` at `now`, on the refusals' own counter.
fn record_refusal(store: &mut Store, key: &(String, IpAddr), now: Instant) {
    let attempts = store.attempts.entry(key.clone()).or_default();
    attempts
        .refusals
        .retain(|t| now.saturating_duration_since(*t) < WINDOW);
    attempts.refusals.push(now);
}

impl Sessions {
    /// A poisoned lock is taken over: every write leaves the store whole.
    fn store(&self) -> std::sync::MutexGuard<'_, Store> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The store, the time and the idle limit to judge a session by. The limit
    /// is read before the lock. When it has changed, the sessions already past
    /// the old one are dropped first, so a longer one revives none.
    fn judging(&self) -> (std::sync::MutexGuard<'_, Store>, Instant, Duration) {
        let idle = (self.idle)();
        let now = (self.clock)();
        let mut store = self.store();
        if let Some(old) = store.idle.replace(idle).filter(|old| *old != idle) {
            store
                .sessions
                .retain(|_, (_, used)| !expired(*used, now, old));
        }
        (store, now, idle)
    }

    /// The identity of the session the request's cookie names, its idle
    /// deadline moved; an expired session is removed.
    pub(crate) fn current(&self, headers: &HeaderMap) -> Option<(String, Identity)> {
        let id = cookie_value(headers)?;
        let (mut store, now, idle) = self.judging();
        let (identity, used) = store.sessions.get_mut(&id)?;
        if expired(*used, now, idle) {
            store.sessions.remove(&id);
            return None;
        }
        *used = now;
        let identity = identity.clone();
        Some((id, identity))
    }

    /// The identity of the session the request's cookie names, the idle
    /// deadline LEFT where it was: the reads a page polls (the version, the
    /// instances, an instance's boot flag) are gated by a session and are no
    /// sign of a user at the keyboard, so a session used only through them
    /// still ends at its idle timeout. An expired session is removed, as in
    /// [`Sessions::current`].
    pub(crate) fn peek(&self, headers: &HeaderMap) -> Option<Identity> {
        self.peeked(headers).map(|(_, identity)| identity)
    }

    /// [`Sessions::peek`] with the session's own id beside the identity: a
    /// polled read that acts as the signed-in user and must be able to end the
    /// session the manager refused ([`Sessions::end`]). The deadline is left
    /// where it was here too, so reading the id costs a poll nothing.
    pub(crate) fn peeked(&self, headers: &HeaderMap) -> Option<(String, Identity)> {
        let id = cookie_value(headers)?;
        let (mut store, now, idle) = self.judging();
        let (identity, used) = store.sessions.get(&id).cloned()?;
        if expired(used, now, idle) {
            store.sessions.remove(&id);
            return None;
        }
        Some((id, identity))
    }

    /// Whether the session `id` is still signed in, its idle deadline LEFT where
    /// it was: a device flow checks its owner before each answer and write, and
    /// the check moves nothing. An expired session is removed, as in
    /// [`Sessions::peeked`].
    pub(crate) fn alive(&self, id: &str) -> bool {
        let (mut store, now, idle) = self.judging();
        let used = store.sessions.get(id).map(|(_, used)| *used);
        match used {
            Some(used) if !expired(used, now, idle) => true,
            Some(_) => {
                store.sessions.remove(id);
                false
            }
            None => false,
        }
    }

    /// Ends the session `id`: sign-out's removal, which the manager's
    /// refusal of the signed-in user shares, so a session that lost its
    /// right is gone at once and the page returns to the sign-in form.
    pub(crate) fn end(&self, id: &str) {
        self.store().sessions.remove(id);
    }
}

/// No session yet, signing in through `auth`, reading the time from `clock`
/// and the idle limit from `idle`, one sign-in given [`SIGN_IN_TIMEOUT`].
pub(crate) fn sessions_with_idle(
    auth: Arc<dyn Authenticator>,
    clock: Clock,
    idle: IdleLimit,
) -> Arc<Sessions> {
    build(auth, clock, SIGN_IN_TIMEOUT, idle)
}

/// The same with `sign_in_timeout` as the bound on one sign-in and the default
/// idle limit.
fn sessions_with(
    auth: Arc<dyn Authenticator>,
    clock: Clock,
    sign_in_timeout: Duration,
) -> Arc<Sessions> {
    build(auth, clock, sign_in_timeout, fixed_idle())
}

fn build(
    auth: Arc<dyn Authenticator>,
    clock: Clock,
    sign_in_timeout: Duration,
    idle: IdleLimit,
) -> Arc<Sessions> {
    Arc::new(Sessions {
        auth,
        clock,
        idle,
        sign_in_timeout,
        permits: Arc::new(tokio::sync::Semaphore::new(CHECKS)),
        state: Mutex::new(Store::default()),
    })
}

/// The session routes, with one sign-in bounded by `sign_in_timeout`: not
/// answered by the bound, it is 503 `session-unavailable`. A check started
/// before the bound keeps its slots and counts its answer when it ends; one
/// that never got a permit by the bound frees its slots uncounted.
pub fn routes_with_sign_in_timeout(
    auth: Arc<dyn Authenticator>,
    clock: Clock,
    sign_in_timeout: Duration,
) -> axum::Router {
    routes(sessions_with(auth, clock, sign_in_timeout))
}

/// `POST`, `GET` and `DELETE /api/session` over `state`. The sign-in's body is
/// capped by the one layer in front of the whole router (`lib.rs`): it is the
/// one body an anonymous caller may send.
pub(crate) fn routes(state: Arc<Sessions>) -> axum::Router {
    axum::Router::new()
        .route(
            "/api/session",
            axum::routing::post(sign_in).get(read).delete(sign_out),
        )
        .with_state(state)
}

/// `POST /api/session` `{"username", "password"}`. This route reads no session:
/// the body is its first step, so a body over `origin::MAX_BODY` is the
/// extractor's 413, answered before the body's shape, the sign-in gate and the
/// manager.
async fn sign_in(
    State(s): State<Arc<Sessions>>,
    ConnectInfo(client): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<axum::body::Bytes, BytesRejection>,
) -> Response {
    let body = match body {
        Ok(body) => body,
        Err(rejection) => return body_refusal(&rejection, "session-malformed"),
    };
    let Some((user, password)) = credentials(&headers, &body) else {
        return error(StatusCode::BAD_REQUEST, "session-malformed", &[]);
    };
    // The folded name keys the pair, is checked and names the session.
    #[cfg(windows)]
    let user = account_name(&user, std::env::var("COMPUTERNAME").ok().as_deref());
    let ip = client.ip();
    let key = (user.to_lowercase(), ip);
    let now = (s.clock)();
    // The sign-in's whole wait, the permit included, is bounded from here.
    let deadline = tokio::time::Instant::now() + s.sign_in_timeout;
    {
        // The limits and the reservation share this one lock: no await
        // happens while it is held.
        let mut guard = s.store();
        let store = &mut *guard;
        if !store.attempts.contains_key(&key) || !store.addresses.contains_key(&ip) {
            store.attempts.retain(|_, a| a.live(now));
            store.addresses.retain(|_, a| a.live(now));
        }
        // The address first, over every name: refused before any pair entry
        // is made, so the map stays bounded.
        if let Some(left) = address_hold(store.addresses.get(&ip), now) {
            return too_many_attempts(left);
        }
        let attempts = store.attempts.entry(key.clone()).or_default();
        attempts
            .failures
            .retain(|t| now.saturating_duration_since(*t) < WINDOW);
        attempts
            .refusals
            .retain(|t| now.saturating_duration_since(*t) < WINDOW);
        // Locked, or as many checks pending as would fill either counter:
        // the end of the lock, or of the one the pending checks would cause.
        let until = match attempts.locked_until.filter(|until| *until > now) {
            Some(until) => Some(until),
            None if attempts.failures.len() + attempts.in_flight >= MAX_FAILURES => {
                Some(now + WINDOW)
            }
            None if attempts.refusals.len() + attempts.in_flight >= MAX_FAILURES => {
                Some(now + WINDOW)
            }
            None => None,
        };
        if let Some(until) = until {
            return too_many_attempts(until - now);
        }
        attempts.in_flight += 1;
        store.addresses.entry(ip).or_default().in_flight += 1;
    }
    // The task owns the slots from here: an abort of this request changes
    // nothing it does.
    let slot = InFlight {
        sessions: s.clone(),
        key: key.clone(),
        held: true,
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(run_check(slot, user, password, deadline, tx));
    let answer = match tokio::time::timeout_at(deadline, rx).await {
        Ok(Ok(answer)) => answer,
        // Late, or the task ended without answering: the bff's own failure.
        Ok(Err(_)) | Err(_) => Err(AuthError::Unavailable),
    };
    match answer {
        Ok(identity) => {
            let mut bytes = [0u8; ID_BYTES];
            if getrandom::fill(&mut bytes).is_err() {
                return error(StatusCode::SERVICE_UNAVAILABLE, "session-unavailable", &[]);
            }
            let id: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            let body = identity_json(&identity);
            let (mut store, now, idle) = s.judging();
            if let Some(attempts) = store.attempts.get_mut(&key) {
                // A right password ends the pair's counters, the refusals
                // included: whoever holds it has nothing to guess. The
                // address's count is not cleared.
                attempts.failures.clear();
                attempts.refusals.clear();
                attempts.locked_until = None;
            }
            store
                .sessions
                .retain(|_, (_, used)| !expired(*used, now, idle));
            store.sessions.insert(id.clone(), (identity, now));
            drop(store);
            (
                [(
                    header::SET_COOKIE,
                    format!("{COOKIE}={id}; HttpOnly; SameSite=Strict; Path=/"),
                )],
                body,
            )
                .into_response()
        }
        Err(AuthError::BadCredentials) => {
            error(StatusCode::UNAUTHORIZED, "session-bad-credentials", &[])
        }
        Err(AuthError::NotAdministrator) => {
            error(StatusCode::FORBIDDEN, "session-not-administrator", &[])
        }
        Err(AuthError::Unavailable) => {
            error(StatusCode::SERVICE_UNAVAILABLE, "session-unavailable", &[])
        }
    }
}

/// The task of one sign-in, spawned once its slots are reserved: waits for a
/// permit until `deadline`, runs the check, counts a 401 or 403, frees the
/// slots, and only then sends the answer to the handler, which may be gone.
/// A check that never got a permit by the deadline is `Unavailable`, uncounted.
async fn run_check(
    slot: InFlight,
    user: String,
    password: String,
    deadline: tokio::time::Instant,
    tx: tokio::sync::oneshot::Sender<Result<Identity, AuthError>>,
) {
    let answer = if password.is_empty() {
        Err(AuthError::BadCredentials)
    } else {
        check_once(&slot.sessions, &user, password, deadline).await
    };
    slot.finish(&answer);
    let _ = tx.send(answer);
}

/// One check: a permit, waited for until `deadline`, then the authenticator on
/// a blocking thread that holds the permit until it returns. A check that has
/// started runs to its end, its answer counts even when nobody waits; a panic
/// is `Unavailable`.
async fn check_once(
    s: &Sessions,
    user: &str,
    password: String,
    deadline: tokio::time::Instant,
) -> Result<Identity, AuthError> {
    let Ok(Ok(permit)) = tokio::time::timeout_at(deadline, s.permits.clone().acquire_owned()).await
    else {
        return Err(AuthError::Unavailable);
    };
    let auth = s.auth.clone();
    let typed = user.to_string();
    match tokio::task::spawn_blocking(move || {
        let _permit = permit;
        auth.authenticate(&typed, &password)
    })
    .await
    {
        Ok(answer) => answer,
        Err(_panicked) => Err(AuthError::Unavailable),
    }
}

/// Records one answer (a 401 or a 403) for `ip` at `now`, over every name.
fn count_for_address(store: &mut Store, ip: IpAddr, now: Instant) {
    let address = store.addresses.entry(ip).or_default();
    address
        .counted
        .retain(|t| now.saturating_duration_since(*t) < WINDOW);
    address.counted.push(now);
}

/// The 429 that names the seconds left, rounded up.
fn too_many_attempts(left: Duration) -> Response {
    let secs = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    error(
        StatusCode::TOO_MANY_REQUESTS,
        "session-too-many-attempts",
        &[secs],
    )
}

/// `GET /api/session`: who is signed in.
async fn read(State(s): State<Arc<Sessions>>, headers: HeaderMap) -> Response {
    match s.current(&headers) {
        Some((_, identity)) => identity_json(&identity).into_response(),
        None => error(StatusCode::UNAUTHORIZED, "session-required", &[]),
    }
}

/// `DELETE /api/session`: the session ended and its cookie cleared.
async fn sign_out(State(s): State<Arc<Sessions>>, headers: HeaderMap) -> Response {
    match s.current(&headers) {
        Some((id, _)) => {
            s.end(&id);
            (
                StatusCode::NO_CONTENT,
                [(
                    header::SET_COOKIE,
                    format!("{COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0"),
                )],
            )
                .into_response()
        }
        None => error(StatusCode::UNAUTHORIZED, "session-required", &[]),
    }
}

/// The JSON value of a body whose content type is JSON, or None: the routes
/// read the body themselves, so they answer a body they cannot read with a
/// key of their own instead of the manager's.
pub(crate) fn json_body(headers: &HeaderMap, body: &[u8]) -> Option<serde_json::Value> {
    let content_type = headers.get(header::CONTENT_TYPE)?.to_str().ok()?;
    let essence = content_type.split(';').next().unwrap_or("").trim();
    if !essence.eq_ignore_ascii_case("application/json") {
        return None;
    }
    serde_json::from_slice(body).ok()
}

/// The user name and password of a JSON body `{"username": <non-empty
/// text>, "password": <text>}`, or None.
fn credentials(headers: &HeaderMap, body: &[u8]) -> Option<(String, String)> {
    let value = json_body(headers, body)?;
    let user = value.get("username")?.as_str()?;
    let password = value.get("password")?.as_str()?;
    if user.is_empty() || user.len() > MAX_USER_BYTES {
        return None;
    }
    Some((user.to_string(), password.to_string()))
}

/// The value of the session cookie among the request's cookies.
fn cookie_value(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value.to_string())
}

fn identity_json(identity: &Identity) -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({ "user": identity.user }))
}

/// `{"key": <strings key>, "args": [...]}` with `status`.
pub(crate) fn error(status: StatusCode, key: &str, args: &[u64]) -> Response {
    (
        status,
        axum::Json(serde_json::json!({ "key": key, "args": args })),
    )
        .into_response()
}

/// The account name a sign-in checks, keys and names (SI3): `.\x` and
/// `<computer>\x` (ASCII case aside for the host) become `x`; anything else is
/// unchanged, as is a rest that holds a backslash or an `@` of its own. `computer` is
/// `COMPUTERNAME`, `None` when unset: then only `.\` folds. Compiled where the
/// Windows call site is, and in the tests.
#[cfg(any(windows, test))]
pub(crate) fn account_name(typed: &str, computer: Option<&str>) -> String {
    let Some((host, rest)) = typed.split_once('\\') else {
        return typed.to_string();
    };
    let own =
        host == "." || (!host.is_empty() && computer.is_some_and(|c| host.eq_ignore_ascii_case(c)));
    if own && !rest.is_empty() && !rest.contains(['\\', '@']) {
        rest.to_string()
    } else {
        typed.to_string()
    }
}

/// The system's authenticator: asks `private-ai-manager`'s
/// `Authenticate` over a client opened through `connect`, the way the
/// bff's other routes open theirs (the manager answers only the bff's
/// account; under the test redirect (`PRIVATE_AI_DATA_ROOT`) `connect`
/// reaches no manager, so a test never asks the real system).
pub struct SystemAuthenticator {
    connect: Connect,
}

impl SystemAuthenticator {
    pub fn new(connect: Connect) -> Self {
        Self { connect }
    }
}

impl Authenticator for SystemAuthenticator {
    fn authenticate(&self, user: &str, password: &str) -> Result<Identity, AuthError> {
        // One client per check, as the bff's other routes open theirs. The
        // password travels to the manager only: `AuthError` carries no
        // text, so the manager's detail cannot ride along to the browser.
        match (self.connect)(None).and_then(|client| client.authenticate(user, password)) {
            Ok((true, true)) => Ok(Identity {
                user: user.to_string(),
            }),
            Ok((true, false)) => Err(AuthError::NotAdministrator),
            // A wrong password is never a sign-in: the group of an account
            // whose password was wrong is not consulted.
            Ok((false, _)) => Err(AuthError::BadCredentials),
            Err(_) => Err(AuthError::Unavailable),
        }
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
