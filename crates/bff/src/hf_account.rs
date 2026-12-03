//! The bff's Hugging Face account (ARCHITECTURE.md "(9) M5", slice M5c):
//! `GET` and `DELETE /api/hf/account`, the refresh task, and the access token
//! the listing sends (`hf.rs`). The record is the manager's: the bff reads it
//! with `HfCredentials`, replaces its tokens with `RefreshHfToken` and clears it
//! with `ClearHfTokenAs`. The bff's own calls to Hugging Face go through its
//! runner, the body on stdin and the fixed endpoint. No token is in a reply, a
//! log, an error or an argv.

use crate::control;
use crate::hf::{self, Hf, TokenOf};
use crate::server::{timeout_answer, TimedOut, WriteState};
use crate::session::{Clock, Sessions};
use crate::{Connect, HF_TIMEOUT};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use pai_core::client::ClientError;
use pai_core::hf::{Fetch, HfError, Token};
use pai_core::hf_account::{
    is_client_id, parse_device, parse_refresh_tokens, parse_tokens, parse_whoami, poll_step,
    refresh_due, AnswerError, Record, Step, Tokens,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

/// The app's client id as the account reads it at each request: `bff.ini`'s
/// `[Hf] ClientId` when set, else the default (ARCHITECTURE.md "(9) M5").
pub(crate) type ClientIdOf = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// The gap between two refresh ticks, after the one at start.
pub const TICK: Duration = Duration::from_secs(5 * 60);

/// The media type of the token refresh's form body.
const FORM: &str = "application/x-www-form-urlencoded";

/// The media type of the revoke body.
const JSON: &str = "application/json";

/// The bff's own outbound POST (the refresh of `oauth/token`, the revoke of
/// `api/credentials/revoke`): a seam so the tests fake Hugging Face. `body` is
/// the request body as sent (form-encoded or JSON), `content_type` its type.
pub trait Post: Send + Sync {
    fn post(&self, url: &str, body: &str, content_type: &str) -> Result<(u16, String), HfError>;
}

/// The wait of the device poll between two requests: the service sleeps, a
/// test advances a fake clock by the asked time.
pub type Sleep = Arc<dyn Fn(Duration) + Send + Sync>;

/// The wall clock the record's `IssuedAt` and `ExpiresAt` (Unix seconds) are
/// read against: the service reads the system clock, a test a fixed value.
pub type UnixClock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// The system's wall clock, Unix seconds.
pub fn system_wall() -> UnixClock {
    Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_secs()).ok())
            .unwrap_or(0)
    })
}

/// The production [`Post`]: the bff's own runner (`hf::Runner`) with the body
/// on its stdin, never on an argv.
pub struct CurlPost;

impl Post for CurlPost {
    fn post(&self, url: &str, body: &str, content_type: &str) -> Result<(u16, String), HfError> {
        let config = pai_core::hf::bff_curl_post_body(url, body, content_type);
        let out = hf::Runner::run(config, None)?;
        pai_core::hf::parse_curl_output(&String::from_utf8_lossy(&out))
    }
}

/// A refreshed pair the manager did not take (ARCHITECTURE.md, "Refresh"): the
/// new pair and the refresh token it replaces. Held in `record_lock` until it
/// settles.
#[derive(Clone)]
struct Pending {
    next: Record,
    replaced: Token,
}

/// What the table of the rulings does with a pending pair.
enum Judged {
    /// Settled: the pair is held, or dropped without a revoke.
    Done,
    /// Settled by revoking this refresh token.
    Revoke(Token),
    /// Not settled: the pair stays pending.
    Keep,
}

/// Where a delete stopped the handler from answering: a read of the bff's own
/// account, or the write of the signed-in user's (with whether it was asked).
enum Failed {
    Read(ClientError),
    Write(ClientError, bool),
}

/// The device flow's lifetime cap in seconds: the code's `expires_in` is taken
/// up to this (ARCHITECTURE.md, "The flow").
const FLOW_CAP: u64 = 900;

/// The shortest wait of the poll, in seconds, whatever the interval asks.
const MIN_INTERVAL: u64 = 5;

/// The longest wait the poll backs off to after a failed request, in seconds.
const BACKOFF_MAX: u64 = 300;

/// The grant of the token exchange (RFC 8628 3.4).
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";

/// The one device flow of this process, in memory (ARCHITECTURE.md, "The flow").
struct Flow {
    id: u64,
    /// The session that started it: the only one that sees its code.
    owner: String,
    /// The user the account is connected for.
    user: String,
    /// The client id the code was asked with: the record takes it.
    client_id: String,
    /// When the flow started (Unix seconds): a Starting flow lapses after `HF_TIMEOUT`.
    since: i64,
    state: FlowState,
}

enum FlowState {
    /// The device code is being asked for: no code is shown yet.
    Starting,
    /// The code is shown and the poll runs.
    Pending(Code),
    /// The tokens are being written: a cancel is refused now.
    Writing(Code),
    /// Ended: the state and the key the page shows.
    Ended {
        state: &'static str,
        key: &'static str,
    },
}

/// The code a pending flow shows and polls with.
struct Code {
    device: Token,
    user_code: String,
    verification_uri: String,
    /// The wait before each poll, in seconds (at least [`MIN_INTERVAL`]).
    interval: u64,
    /// The Unix second the code expires at.
    deadline: i64,
}

/// What the poll needs of a pending flow, copied out of the slot.
struct Snap {
    owner: String,
    user: String,
    client_id: String,
    device: Token,
    interval: u64,
}

/// How a write of the new pair ended (ARCHITECTURE.md, "The flow").
enum Landing {
    Landed,
    UserRefused,
    Failed,
    /// The flow was not claimed (cancelled, signed out of, expired): nothing written.
    Unclaimed,
}

/// The account of this bff: the reads of the record, the refresh task's tick
/// and the revoke. Built by [`wire`], served by [`routes`].
pub struct Account {
    connect: Connect,
    timeout: Duration,
    write_timeout: Duration,
    wall: UnixClock,
    post: Arc<dyn Post>,
    client_id: ClientIdOf,
    hf: Arc<Hf>,
    /// Held by one refresh tick at a time. A delete does not wait for it.
    turn: Mutex<()>,
    /// Held around each manager write of the record and the reads that decide
    /// it, never across a call to Hugging Face. It holds the pending pair too:
    /// the record and the pair change under it together.
    record_lock: Mutex<Option<Pending>>,
    /// The digest of the refresh token whose refresh Hugging Face refused with
    /// `invalid_grant`, or whose answer had a wider scope: it is never asked again.
    refused: Mutex<Option<String>>,
    /// The listing of the account's whoami reads (the flow's name).
    fetch: Arc<dyn Fetch + Send + Sync>,
    /// The poll's wait.
    sleep: Sleep,
    /// The device flow of this process (M5d). Taken under its own lock, which
    /// the sessions' lock may be taken under, never the other way round.
    flow: Mutex<Option<Flow>>,
    /// The id of the next flow.
    next_flow: AtomicU64,
}

/// The lock of one of the account's mutexes, a poisoned one read through.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Account {
    /// One tick of the refresh task (the task runs it at start and every
    /// [`TICK`]): a pending pair settles first and nothing is asked of Hugging
    /// Face meanwhile; then, when the record is due, the refresh is asked and
    /// the new pair written with `RefreshHfToken`.
    pub fn refresh_tick(&self) {
        let _turn = lock(&self.turn);
        if let Some(token) = self.settle(None, true) {
            self.revoke(&token);
        }
        if lock(&self.record_lock).is_some() {
            return;
        }
        let Ok(Some(record)) = self.read_record() else {
            return;
        };
        let now = (self.wall)();
        if !refresh_due(now, record.issued_at, record.expires_at) {
            return;
        }
        let old = digest(record.refresh.secret());
        if self.refused_is(&old) {
            return;
        }
        let form = pai_core::hf::form_body(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", record.refresh.secret()),
            ("client_id", record.client_id.as_str()),
        ]);
        let tokens = match self.post.post(&hf_url("oauth/token"), &form, FORM) {
            Ok((200, body)) => match parse_refresh_tokens(&body, &record.refresh) {
                Ok(tokens) => tokens,
                // The token to revoke came with a wider scope: the held pair is
                // left as it is, and the held refresh token is refused.
                Err(AnswerError::ScopeTooWide(carried)) => {
                    self.revoke(&carried);
                    self.refuse(old);
                    return;
                }
                Err(AnswerError::Bad(_)) => return,
            },
            Ok((400, body)) if is_invalid_grant(&body) => {
                self.refuse(old);
                return;
            }
            _ => return,
        };
        let next = Record {
            access: tokens.access,
            refresh: tokens.refresh,
            issued_at: now,
            expires_at: now.saturating_add(i64::try_from(tokens.expires_in).unwrap_or(i64::MAX)),
            scopes: tokens.scopes,
            account: record.account,
            client_id: record.client_id,
        };
        self.land(Pending {
            next,
            replaced: record.refresh,
        });
    }

    /// Writes a refreshed pair and re-reads the record, under one hold of
    /// `record_lock`, compare-and-swap against the token it replaces. Any answer
    /// but `Ok` leaves the pair pending, judged at once.
    fn land(&self, pending: Pending) {
        let mut slot = lock(&self.record_lock);
        if self
            .write(&digest(pending.replaced.secret()), &pending.next)
            .is_ok()
        {
            *lock(&self.refused) = None;
            return;
        }
        let revoke = self.keep_or_settle(&mut slot, pending, false);
        drop(slot);
        if let Some(token) = revoke {
            self.revoke(&token);
        }
    }

    /// Settles the pending pair under `record_lock`: `incoming` is a pair just
    /// given up on, else the pending pair a tick takes up. A pair that stands
    /// stays pending. Returns the refresh token to revoke, once settled.
    fn settle(&self, incoming: Option<Pending>, cas: bool) -> Option<Token> {
        let mut slot = lock(&self.record_lock);
        let pending = incoming.or_else(|| slot.take())?;
        self.keep_or_settle(&mut slot, pending, cas)
    }

    /// Judges `pending` ([`Account::judge`]) and stores it in `slot` when it
    /// stands. The caller holds `record_lock`, the guard `slot` is.
    fn keep_or_settle(
        &self,
        slot: &mut Option<Pending>,
        pending: Pending,
        cas: bool,
    ) -> Option<Token> {
        match self.judge(&pending, cas) {
            Judged::Keep => {
                *slot = Some(pending);
                None
            }
            Judged::Revoke(token) => Some(token),
            Judged::Done => None,
        }
    }

    /// The rulings' table (ARCHITECTURE.md, "Refresh"), judging `pending` against
    /// the record held now. The caller holds `record_lock`. With `cas`, a held
    /// refresh token that is the one written or the one replaced is compare-and-
    /// swapped now; without, the pair waits for the next tick.
    fn judge(&self, pending: &Pending, cas: bool) -> Judged {
        let Ok(held) = self.read_record() else {
            return Judged::Keep;
        };
        let Some(held) = held else {
            return Judged::Revoke(pending.next.refresh.clone());
        };
        if held.access == pending.next.access && held.refresh == pending.next.refresh {
            return Judged::Done;
        }
        if held.refresh == pending.next.refresh || held.refresh == pending.replaced {
            if !cas {
                return Judged::Keep;
            }
            return match self.write(&digest(held.refresh.secret()), &pending.next) {
                Ok(()) => Judged::Done,
                Err(_) => self.judge(pending, false),
            };
        }
        if held.account != pending.next.account || held.client_id != pending.next.client_id {
            return Judged::Revoke(pending.next.refresh.clone());
        }
        Judged::Done
    }

    /// `RefreshHfToken` for `next`, compare-and-swap against the refresh token
    /// whose SHA-256 hex is `expected`. The caller holds `record_lock`.
    fn write(&self, expected: &str, next: &Record) -> Result<(), ClientError> {
        (self.connect)(None)?.refresh_hf_token(expected, next)
    }

    /// The record the manager holds, read as the bff's own account.
    fn read_record(&self) -> Result<Option<Record>, ClientError> {
        (self.connect)(None)?.hf_credentials()
    }

    /// The whole of a delete, on one blocking task (ARCHITECTURE.md,
    /// "Disconnect"): the record read, the clear as the signed-in user, the
    /// cache emptied, and the revokes. A request that is dropped or gives up
    /// does not stop it. The record's own revoke is the answer; the pending
    /// pair's is made after it.
    fn disconnect(&self, user: &str, state: &WriteState) -> Result<bool, Failed> {
        let mut slot = lock(&self.record_lock);
        let before = match self.read_record() {
            Ok(before) => before,
            // An unreadable record is cleared all the same, and nothing is revoked.
            Err(ClientError::Io(_)) => None,
            Err(error) => return Err(Failed::Read(error)),
        };
        let client = (self.connect)(Some(user)).map_err(|e| Failed::Write(e, false))?;
        if !state.may_write() {
            return Err(Failed::Write(ClientError::Unavailable, false));
        }
        match client.clear_hf_token(user) {
            Ok(()) => {}
            // The clear's answer may have been lost: the record decides.
            Err(
                error @ (ClientError::Io(_) | ClientError::Unavailable | ClientError::Other(_)),
            ) => {
                if !matches!(self.read_record(), Ok(None)) {
                    return Err(Failed::Write(error, true));
                }
            }
            Err(error) => return Err(Failed::Write(error, true)),
        }
        state.landed();
        self.end_by_disconnect();
        self.hf.clear();
        *lock(&self.refused) = None;
        let pending = slot.take();
        drop(slot);
        let held = before.map(|r| r.refresh);
        let revoked = held.as_ref().is_some_and(|refresh| self.revoke(refresh));
        if let Some(pending) = pending {
            if held.as_ref() != Some(&pending.next.refresh) {
                self.revoke(&pending.next.refresh);
            }
        }
        Ok(revoked)
    }

    /// Revokes the refresh token, which takes its access tokens along: best
    /// effort, `true` when Hugging Face answered 2xx.
    fn revoke(&self, refresh: &Token) -> bool {
        let body = json!({ "credentials": [refresh.secret()] }).to_string();
        matches!(
            self.post
                .post(&hf_url("api/credentials/revoke"), &body, JSON),
            Ok((200..=299, _))
        )
    }

    fn refused_is(&self, digest: &str) -> bool {
        lock(&self.refused).as_deref() == Some(digest)
    }

    fn refuse(&self, digest: String) {
        *lock(&self.refused) = Some(digest);
    }

    /// The record's view, read as the bff's own account: the manager's read and
    /// the bff.ini read both block, so the caller runs this on a blocking task.
    fn read_view(&self, caller: &str, sessions: &Sessions) -> Result<Value, ClientError> {
        let record = self.read_record()?;
        let mut view = self.view(record.as_ref());
        view["flow"] = self.flow_view(caller, sessions);
        Ok(view)
    }

    /// The answer of `GET /api/hf/account`: `state` is `none`, `ok`,
    /// `refresh-failed` (refused in memory) or `expired`. `flow` is null until
    /// the device flow (M5d). Never a token.
    fn view(&self, record: Option<&Record>) -> Value {
        let configured = (self.client_id)().is_some() || record.is_some();
        let Some(record) = record else {
            return json!({
                "configured": configured,
                "connected": false,
                "account": null,
                "scopes": [],
                "expiresAt": null,
                "state": "none",
                "flow": null,
            });
        };
        let expired = (self.wall)() >= record.expires_at;
        let state = if expired {
            "expired"
        } else if self.refused_is(&digest(record.refresh.secret())) {
            "refresh-failed"
        } else {
            "ok"
        };
        json!({
            "configured": configured,
            "connected": !expired,
            "account": (!record.account.is_empty()).then_some(record.account.as_str()),
            "scopes": record.scopes,
            "expiresAt": record.expires_at,
            "state": state,
            "flow": null,
        })
    }
}

/// The account's parts a router is built with: the account, and the listing
/// state it shares with the router, whose token is the record's access token
/// while it is fresh (read through `connect`). Reads are bounded by `timeout`,
/// the delete's write by `write_timeout`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wire(
    connect: Connect,
    timeout: Duration,
    write_timeout: Duration,
    wall: UnixClock,
    post: Arc<dyn Post>,
    client_id: ClientIdOf,
    fetch: Arc<dyn Fetch + Send + Sync>,
    clock: Clock,
    sleep: Sleep,
) -> (Arc<Hf>, Arc<Account>) {
    let hf = hf::state(
        Arc::clone(&fetch),
        clock,
        token_source(connect.clone(), wall.clone()),
    );
    let account = Arc::new(Account {
        connect,
        timeout,
        write_timeout,
        wall,
        post,
        client_id,
        hf: Arc::clone(&hf),
        turn: Mutex::new(()),
        record_lock: Mutex::new(None),
        refused: Mutex::new(None),
        fetch,
        sleep,
        flow: Mutex::new(None),
        next_flow: AtomicU64::new(0),
    });
    (hf, account)
}

/// The listing's token: the record's access token while `now < ExpiresAt`.
/// A manager that answers no record, or none at all, gives no token.
fn token_source(connect: Connect, wall: UnixClock) -> TokenOf {
    Arc::new(move || {
        let record = connect(None).ok()?.hf_credentials().ok()??;
        (wall() < record.expires_at).then_some(record.access)
    })
}

/// Settles the flow in `slot` by the clock and its owner (ARCHITECTURE.md, "The
/// press"): a Starting flow lapses when its owner has left or it is `HF_TIMEOUT`
/// old; a pending one when its owner has left, and it expires at its deadline.
/// The caller holds the flow's lock.
fn lapse(slot: &mut Option<Flow>, now: i64, sessions: &Sessions) {
    let Some(flow) = slot.as_ref() else { return };
    let lapsed = match &flow.state {
        FlowState::Starting => {
            now.saturating_sub(flow.since) >= hf_timeout_secs() || !sessions.alive(&flow.owner)
        }
        FlowState::Pending(_) => !sessions.alive(&flow.owner),
        FlowState::Writing(_) | FlowState::Ended { .. } => false,
    };
    if lapsed {
        *slot = None;
        return;
    }
    let due = matches!(
        slot.as_ref().map(|flow| &flow.state),
        Some(FlowState::Pending(code)) if now >= code.deadline
    );
    if due {
        if let Some(flow) = slot.as_mut() {
            flow.state = FlowState::Ended {
                state: "expired",
                key: "hf-flow-expired",
            };
        }
    }
}

/// [`HF_TIMEOUT`] in whole seconds, as the clock counts.
fn hf_timeout_secs() -> i64 {
    i64::try_from(HF_TIMEOUT.as_secs()).unwrap_or(i64::MAX)
}

/// The owner's view of a pending flow: the code, the page and the seconds left.
fn pending_json(code: &Code, now: i64) -> Value {
    json!({
        "state": "pending",
        "key": null,
        "userCode": code.user_code,
        "verificationUri": code.verification_uri,
        "expiresIn": code.deadline.saturating_sub(now).max(0),
    })
}

/// The owner's view of an ended flow: its state and key, no code.
fn ended_json(state: &str, key: &str) -> Value {
    json!({
        "state": state,
        "key": key,
        "userCode": null,
        "verificationUri": null,
        "expiresIn": null,
    })
}

/// A 202 with the flow's view.
fn accepted(view: Value) -> Response {
    (StatusCode::ACCEPTED, axum::Json(view)).into_response()
}

/// The answer of a key that ended a press: the tool missing is 503, Hugging Face
/// not reached 504, a flow ended under the press 409, a refusal or a bad answer 502.
fn hf_failure(key: &str) -> Response {
    let status = match key {
        "hf-tool-missing" => StatusCode::SERVICE_UNAVAILABLE,
        "hf-unreachable" => StatusCode::GATEWAY_TIMEOUT,
        "hf-flow-ended" => StatusCode::CONFLICT,
        _ => StatusCode::BAD_GATEWAY,
    };
    crate::session::error(status, key, &[])
}

/// The `error` of an OAuth answer, `None` when the body names none.
fn oauth_error(body: &str) -> Option<String> {
    serde_json::from_str::<Value>(body)
        .ok()?
        .get("error")?
        .as_str()
        .map(str::to_string)
}

/// `POST /api/hf/account`: starts the device flow for the signed-in user. The
/// device request and the move to Pending run in a task that outlives the
/// request (ARCHITECTURE.md, "The press"); the handler waits `HF_TIMEOUT` for it.
async fn press_flow(
    account: Arc<Account>,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    // The client id is read from bff.ini: a file, so off the runtime.
    let reader = Arc::clone(&account);
    let Ok(client_id) = tokio::task::spawn_blocking(move || (reader.client_id)()).await else {
        return crate::session::error(StatusCode::BAD_GATEWAY, "client-other", &[]);
    };
    let Some(client_id) = client_id else {
        return crate::session::error(StatusCode::CONFLICT, "hf-client-id-missing", &[]);
    };
    if !is_client_id(&client_id) {
        return crate::session::error(StatusCode::CONFLICT, "hf-client-id-invalid", &[]);
    }
    let id = account.next_flow.fetch_add(1, Ordering::SeqCst);
    {
        let now = (account.wall)();
        let mut slot = lock(&account.flow);
        lapse(&mut slot, now, &sessions);
        let answer = match slot.as_ref() {
            None => None,
            Some(flow) => match &flow.state {
                FlowState::Ended { .. } => None,
                FlowState::Pending(code) if flow.owner == session => {
                    Some(accepted(pending_json(code, now)))
                }
                _ => Some(crate::session::error(
                    StatusCode::CONFLICT,
                    "hf-flow-running",
                    &[],
                )),
            },
        };
        if let Some(answer) = answer {
            return answer;
        }
        // Reserved before the request, so a second press cannot ask a code too.
        *slot = Some(Flow {
            id,
            owner: session.clone(),
            user: identity.user.clone(),
            client_id: client_id.clone(),
            since: now,
            state: FlowState::Starting,
        });
    }
    let (sent, answered) = tokio::sync::oneshot::channel();
    let task = Arc::clone(&account);
    tokio::spawn(async move {
        let _ = sent.send(start_flow(task, sessions, id, client_id).await);
    });
    match tokio::time::timeout(HF_TIMEOUT, answered).await {
        Ok(Ok(Ok(view))) => accepted(view),
        Ok(Ok(Err(key))) => hf_failure(key),
        Ok(Err(_)) => hf_failure("hf-flow-ended"),
        Err(_) => hf_failure("hf-unreachable"),
    }
}

/// The task of a press (ARCHITECTURE.md, "The press"): asks the device code, then
/// moves flow `id` from Starting to Pending and starts its poll. A flow no
/// longer Starting (cancelled, lapsed, ended by a disconnect) drops the code:
/// nobody polls it, and the press answers 409 `hf-flow-ended`.
async fn start_flow(
    account: Arc<Account>,
    sessions: Arc<Sessions>,
    id: u64,
    client_id: String,
) -> Result<Value, &'static str> {
    let form = pai_core::hf::form_body(&[("client_id", &client_id), ("scope", "gated-repos")]);
    let post = Arc::clone(&account.post);
    let asked =
        tokio::task::spawn_blocking(move || post.post(&hf_url("oauth/device"), &form, FORM)).await;
    let device = match asked {
        Ok(Ok((200, body))) => parse_device(&body).map_err(|_| "hf-bad-answer"),
        Ok(Ok((400 | 401, body))) if oauth_error(&body).as_deref() == Some("invalid_client") => {
            Err("hf-client-rejected")
        }
        Ok(Ok((429 | 500..=599, _))) => Err("hf-unreachable"),
        Ok(Ok(_)) => Err("hf-bad-answer"),
        Ok(Err(HfError::MissingTool(_))) => Err("hf-tool-missing"),
        _ => Err("hf-unreachable"),
    };
    let device = match device {
        Ok(device) => device,
        Err(key) => {
            drop_starting(&account, id);
            return Err(key);
        }
    };
    let now = (account.wall)();
    let lifetime = i64::try_from(device.expires_in.min(FLOW_CAP)).unwrap_or(i64::MAX);
    let code = Code {
        device: device.device_code,
        user_code: device.user_code,
        verification_uri: device.verification_uri,
        interval: device.interval.max(MIN_INTERVAL),
        deadline: now.saturating_add(lifetime),
    };
    let view = pending_json(&code, now);
    {
        let mut slot = lock(&account.flow);
        lapse(&mut slot, now, &sessions);
        match slot.as_mut() {
            Some(flow) if flow.id == id && matches!(flow.state, FlowState::Starting) => {
                flow.state = FlowState::Pending(code);
            }
            _ => return Err("hf-flow-ended"),
        }
    }
    let weak = Arc::downgrade(&account);
    std::thread::spawn(move || poll(weak, sessions, id));
    Ok(view)
}

/// Drops flow `id` if it is still Starting (a press that failed).
fn drop_starting(account: &Account, id: u64) {
    let mut slot = lock(&account.flow);
    if slot
        .as_ref()
        .is_some_and(|flow| flow.id == id && matches!(flow.state, FlowState::Starting))
    {
        *slot = None;
    }
}

/// `DELETE /api/hf/account/flow`: the owner cancels its flow, Starting or pending
/// (204, as is no flow or an ended one). A flow being written, or another
/// session's Starting or pending one, is 409 `hf-flow-running`.
async fn cancel_flow(
    account: Arc<Account>,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
) -> Response {
    let Some((session, _)) = sessions.current(&headers) else {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let now = (account.wall)();
    let mut slot = lock(&account.flow);
    lapse(&mut slot, now, &sessions);
    let (running, mine) = match slot.as_ref() {
        None => (false, false),
        Some(flow) => {
            let running = match &flow.state {
                FlowState::Writing(_) => true,
                FlowState::Starting | FlowState::Pending(_) => flow.owner != session,
                FlowState::Ended { .. } => false,
            };
            (running, flow.owner == session)
        }
    };
    if running {
        return crate::session::error(StatusCode::CONFLICT, "hf-flow-running", &[]);
    }
    if mine {
        *slot = None;
    }
    StatusCode::NO_CONTENT.into_response()
}

/// What a poll answer does next (ARCHITECTURE.md, "Poll answers").
enum Answered {
    /// Wait this many seconds (`pending`, `slow_down`).
    Again(u64),
    /// Back off, never below the interval.
    Backoff,
    /// End the flow with this state and key.
    End(&'static str, &'static str),
}

/// The poll's table for an answer that is not tokens: a well-formed OAuth error
/// on a 4xx, else a transport failure, 429 or 5xx backs off, and every other
/// answer ends the flow as failed.
fn poll_answer(code: u16, body: &str, interval: u64) -> Answered {
    if (400..500).contains(&code) {
        if let Some(error) = oauth_error(body) {
            return match poll_step(Some(&error), interval) {
                Step::Again(next) => Answered::Again(next),
                Step::Denied => Answered::End("denied", "hf-flow-denied"),
                Step::Expired => Answered::End("expired", "hf-flow-expired"),
                Step::Failed if error == "invalid_client" => {
                    Answered::End("failed", "hf-client-rejected")
                }
                Step::Failed => Answered::End("failed", "hf-flow-failed"),
            };
        }
    }
    match code {
        429 | 500..=599 => Answered::Backoff,
        _ => Answered::End("failed", "hf-flow-failed"),
    }
}

impl Account {
    /// The owner's view of the flow in the slot (`GET`): its code while pending
    /// or being written, its state once ended, `other` for another session's
    /// pending or written flow, null otherwise (a Starting flow shows nothing).
    fn flow_view(&self, caller: &str, sessions: &Sessions) -> Value {
        let now = (self.wall)();
        let mut slot = lock(&self.flow);
        lapse(&mut slot, now, sessions);
        let Some(flow) = slot.as_ref() else {
            return Value::Null;
        };
        match &flow.state {
            FlowState::Starting => Value::Null,
            FlowState::Pending(code) | FlowState::Writing(code) if flow.owner == caller => {
                pending_json(code, now)
            }
            FlowState::Pending(_) | FlowState::Writing(_) => json!({ "state": "other" }),
            FlowState::Ended { state, key } if flow.owner == caller => ended_json(state, key),
            FlowState::Ended { .. } => Value::Null,
        }
    }

    /// The flow's inputs while it is pending, copied out. The poll stops when
    /// this is `None`: cancelled, replaced, lapsed, expired or ended.
    fn snapshot(&self, id: u64, sessions: &Sessions) -> Option<Snap> {
        let now = (self.wall)();
        let mut slot = lock(&self.flow);
        lapse(&mut slot, now, sessions);
        let flow = slot.as_ref().filter(|flow| flow.id == id)?;
        match &flow.state {
            FlowState::Pending(code) => Some(Snap {
                owner: flow.owner.clone(),
                user: flow.user.clone(),
                client_id: flow.client_id.clone(),
                device: code.device.clone(),
                interval: code.interval,
            }),
            _ => None,
        }
    }

    /// The seconds flow `id` has left at the wall clock, 0 once it is past or gone.
    fn deadline_left(&self, id: u64) -> u64 {
        let now = (self.wall)();
        let slot = lock(&self.flow);
        let left = slot
            .as_ref()
            .filter(|flow| flow.id == id)
            .and_then(|flow| match &flow.state {
                FlowState::Pending(code) => Some(code.deadline.saturating_sub(now)),
                _ => None,
            })
            .unwrap_or(0);
        u64::try_from(left.max(0)).unwrap_or(0)
    }

    /// Ends flow `id` with `state` and `key`, if it is still held and not yet
    /// ended. A flow cancelled meanwhile is left as it is.
    fn end(&self, id: u64, state: &'static str, key: &'static str) {
        let mut slot = lock(&self.flow);
        if let Some(flow) = slot.as_mut().filter(|flow| flow.id == id) {
            if matches!(flow.state, FlowState::Pending(_) | FlowState::Writing(_)) {
                flow.state = FlowState::Ended { state, key };
            }
        }
    }

    /// Ends a Starting or pending flow of any owner, as a disconnect does once its
    /// clear landed (ARCHITECTURE.md, "Disconnect"). The caller holds `record_lock`.
    fn end_by_disconnect(&self) {
        let mut slot = lock(&self.flow);
        if let Some(flow) = slot.as_mut() {
            if matches!(flow.state, FlowState::Starting | FlowState::Pending(_)) {
                flow.state = FlowState::Ended {
                    state: "failed",
                    key: "hf-flow-ended",
                };
            }
        }
    }

    /// The answer of a poll that got tokens (ARCHITECTURE.md, "Finish"): the name
    /// is read while the flow is still pending; then, under `record_lock`, the
    /// flow is claimed (id, owner alive, deadline, Pending to Writing) and the pair
    /// written. The flow ends before any revoke; a pair not written is revoked.
    fn finish(&self, id: u64, sessions: &Sessions, snap: &Snap, tokens: Tokens) {
        let name = self.account_name(&tokens.access);
        let now = (self.wall)();
        let next = Record {
            access: tokens.access,
            refresh: tokens.refresh,
            issued_at: now,
            expires_at: now.saturating_add(i64::try_from(tokens.expires_in).unwrap_or(i64::MAX)),
            scopes: tokens.scopes,
            account: name,
            client_id: snap.client_id.clone(),
        };
        let record = lock(&self.record_lock);
        let now = (self.wall)();
        let claimed = {
            let mut slot = lock(&self.flow);
            lapse(&mut slot, now, sessions);
            match slot.as_mut() {
                Some(flow) if flow.id == id => {
                    match std::mem::replace(&mut flow.state, FlowState::Starting) {
                        FlowState::Pending(code) => {
                            flow.state = FlowState::Writing(code);
                            true
                        }
                        other => {
                            flow.state = other;
                            false
                        }
                    }
                }
                _ => false,
            }
        };
        let landing = if claimed {
            self.land_new(&snap.user, &next)
        } else {
            Landing::Unclaimed
        };
        match landing {
            Landing::Landed => {
                self.hf.clear();
                self.clear_flow(id);
                *lock(&self.refused) = None;
            }
            Landing::UserRefused => self.clear_flow(id),
            Landing::Failed => self.end(id, "failed", "hf-flow-failed"),
            Landing::Unclaimed => {}
        }
        drop(record);
        match landing {
            Landing::Landed => {}
            Landing::Unclaimed | Landing::Failed => {
                self.revoke(&next.refresh);
            }
            Landing::UserRefused => {
                self.revoke(&next.refresh);
                sessions.end(&snap.owner);
            }
        }
    }

    /// Clears flow `id` from the slot, if it is still the one held.
    fn clear_flow(&self, id: u64) {
        let mut slot = lock(&self.flow);
        if slot.as_ref().is_some_and(|flow| flow.id == id) {
            *slot = None;
        }
    }

    /// The account's name from `whoami-v2`, empty when it names none.
    fn account_name(&self, access: &Token) -> String {
        match self.fetch.get(&hf_url("api/whoami-v2"), Some(access)) {
            Ok((200, body)) => parse_whoami(&body).unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// Writes the new pair as `user`, `SetHfTokenAs`, and on an error the re-read
    /// decides (ARCHITECTURE.md, "The flow"): the pair held is landed; an older
    /// record is written back with its own digest, none is cleared; a failed
    /// re-read or repair is a failure. The manager's refusal of the user is the
    /// user's. The caller holds `record_lock`; no call to Hugging Face is made here.
    fn land_new(&self, user: &str, next: &Record) -> Landing {
        let set = (self.connect)(Some(user)).and_then(|client| client.set_hf_token(user, next));
        match set {
            Ok(()) => return Landing::Landed,
            Err(ClientError::NotAuthorized) => return Landing::UserRefused,
            Err(_) => {}
        }
        match self.read_record() {
            Ok(Some(held)) if held.access == next.access && held.refresh == next.refresh => {
                Landing::Landed
            }
            Ok(Some(held)) => {
                let _repaired = self.write(&digest(held.refresh.secret()), &held);
                Landing::Failed
            }
            Ok(None) => match (self.connect)(Some(user)).and_then(|c| c.clear_hf_token(user)) {
                Ok(()) => Landing::Failed,
                Err(ClientError::NotAuthorized) => Landing::UserRefused,
                Err(_) => Landing::Failed,
            },
            Err(_) => Landing::Failed,
        }
    }
}

/// The poll of flow `id`, on its own thread (ARCHITECTURE.md, "The flow"). It
/// holds the account only while it works, not while it waits, so a cancelled
/// flow does not keep the account. It waits the interval (at least
/// [`MIN_INTERVAL`]) before each request, and stops when the flow is no longer
/// pending.
fn poll(weak: Weak<Account>, sessions: Arc<Sessions>, id: u64) {
    let Some(first) = weak.upgrade().and_then(|me| me.snapshot(id, &sessions)) else {
        return;
    };
    let mut interval = first.interval;
    let mut wait = interval;
    loop {
        let Some((sleep, left)) = weak
            .upgrade()
            .map(|me| (Arc::clone(&me.sleep), me.deadline_left(id)))
        else {
            return;
        };
        sleep(Duration::from_secs(wait.min(left)));
        let Some(me) = weak.upgrade() else { return };
        let Some(snap) = me.snapshot(id, &sessions) else {
            return;
        };
        let form = pai_core::hf::form_body(&[
            ("grant_type", DEVICE_GRANT),
            ("device_code", snap.device.secret()),
            ("client_id", snap.client_id.as_str()),
        ]);
        match me.post.post(&hf_url("oauth/token"), &form, FORM) {
            Ok((200, body)) => match parse_tokens(&body) {
                Ok(tokens) => return me.finish(id, &sessions, &snap, tokens),
                Err(AnswerError::ScopeTooWide(carried)) => {
                    me.end(id, "failed", "hf-scope-too-wide");
                    me.revoke(&carried);
                    return;
                }
                Err(AnswerError::Bad(carried)) => {
                    me.end(id, "failed", "hf-bad-answer");
                    if let Some(carried) = carried {
                        me.revoke(&carried);
                    }
                    return;
                }
            },
            Ok((code, body)) => match poll_answer(code, &body, interval) {
                Answered::Again(next) => {
                    interval = next;
                    wait = next;
                }
                Answered::Backoff => wait = wait.saturating_mul(2).min(BACKOFF_MAX).max(interval),
                Answered::End(state, key) => {
                    me.end(id, state, key);
                    return;
                }
            },
            Err(_) => wait = wait.saturating_mul(2).min(BACKOFF_MAX).max(interval),
        }
    }
}

/// Starts the refresh task: one tick now and one every [`TICK`], on its own
/// thread, for as long as the process runs.
pub fn spawn_refresh(account: Arc<Account>) {
    std::thread::spawn(move || loop {
        account.refresh_tick();
        std::thread::sleep(TICK);
    });
}

/// The account's routes: `GET` (the read, no idle deadline moved) and `DELETE`
/// (the clear and the revoke, as the signed-in user), behind a session.
pub(crate) fn routes(account: Arc<Account>, sessions: Arc<Sessions>) -> axum::Router {
    use axum::routing::{delete, get};
    let read = {
        let (account, sessions) = (account.clone(), sessions.clone());
        move |headers: HeaderMap| read_account(account.clone(), sessions.clone(), headers)
    };
    let press = {
        let (account, sessions) = (account.clone(), sessions.clone());
        move |headers: HeaderMap| press_flow(account.clone(), sessions.clone(), headers)
    };
    let cancel = {
        let (account, sessions) = (account.clone(), sessions.clone());
        move |headers: HeaderMap| cancel_flow(account.clone(), sessions.clone(), headers)
    };
    let clear = move |headers: HeaderMap| clear_account(account.clone(), sessions.clone(), headers);
    axum::Router::new()
        .route("/api/hf/account", get(read).delete(clear).post(press))
        .route("/api/hf/account/flow", delete(cancel))
}

/// `GET /api/hf/account`: 401 `session-required` with no session and the
/// manager not asked; the record's view otherwise. A manager that does not
/// answer in time is 503 `client-unavailable`, as the other reads.
async fn read_account(
    account: Arc<Account>,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
) -> Response {
    let Some((session, _)) = sessions.peeked(&headers) else {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let asker = Arc::clone(&account);
    let seen = Arc::clone(&sessions);
    let ask = tokio::task::spawn_blocking(move || asker.read_view(&session, &seen));
    match tokio::time::timeout(account.timeout, ask).await {
        Ok(Ok(Ok(view))) => axum::Json(view).into_response(),
        Ok(Ok(Err(failure))) => control::read_failure(failure),
        Err(_) => crate::session::error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]),
        Ok(Err(_)) => crate::session::error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// `DELETE /api/hf/account`: the listing's cache is emptied, the record cleared
/// as the signed-in user, and the refresh token revoked best-effort. 200
/// `{"revoked"}`: the local clear stands either way. The handler waits the
/// write bound: a clear not yet asked is 503 and the task clears nothing, one
/// asked is 504 and the task goes on, and one landed waits `HF_TIMEOUT` more
/// for the revoke, then answers `revoked: false`.
async fn clear_account(
    account: Arc<Account>,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    account.hf.clear();
    let state = Arc::new(WriteState::new());
    let asker = Arc::clone(&account);
    let user = identity.user;
    let task_state = Arc::clone(&state);
    let mut ask = tokio::task::spawn_blocking(move || asker.disconnect(&user, &task_state));
    let outcome = match tokio::time::timeout(account.write_timeout, &mut ask).await {
        Ok(joined) => joined,
        Err(_) => match state.timed_out() {
            // Every write landed: only the revoke is left, and it gets its own bound.
            TimedOut::Done => match tokio::time::timeout(HF_TIMEOUT, &mut ask).await {
                Ok(joined) => joined,
                Err(_) => return axum::Json(json!({ "revoked": false })).into_response(),
            },
            timed => {
                return timeout_answer(
                    timed,
                    axum::Json(json!({ "revoked": false })).into_response(),
                )
            }
        },
    };
    match outcome {
        Ok(Ok(revoked)) => axum::Json(json!({ "revoked": revoked })).into_response(),
        Ok(Err(Failed::Read(failure))) => control::read_failure(failure),
        Ok(Err(Failed::Write(failure, asked))) => {
            control::action_failure(&sessions, &session, failure, asked)
        }
        Err(_) => crate::session::error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// The digest of `text`, SHA-256 in hex: the form `RefreshHfToken` takes.
fn digest(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The URL of `path` under the fixed Hugging Face endpoint.
fn hf_url(path: &str) -> String {
    format!("{}{path}", pai_core::hf::bff_endpoint())
}

/// Whether a token answer's body is `invalid_grant`.
fn is_invalid_grant(body: &str) -> bool {
    serde_json::from_str::<Value>(body).is_ok_and(|v| v["error"] == "invalid_grant")
}
