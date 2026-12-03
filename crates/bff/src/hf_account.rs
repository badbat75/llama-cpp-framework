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
use pai_core::hf_account::{parse_refresh_tokens, refresh_due, AnswerError, Record};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex, MutexGuard};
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
                Err(AnswerError::Bad) => return,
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
    fn read_view(&self) -> Result<Value, ClientError> {
        let record = self.read_record()?;
        Ok(self.view(record.as_ref()))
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
) -> (Arc<Hf>, Arc<Account>) {
    let hf = hf::state(fetch, clock, token_source(connect.clone(), wall.clone()));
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
    use axum::routing::get;
    let read = {
        let (account, sessions) = (account.clone(), sessions.clone());
        move |headers: HeaderMap| read_account(account.clone(), sessions.clone(), headers)
    };
    let clear = move |headers: HeaderMap| clear_account(account.clone(), sessions.clone(), headers);
    axum::Router::new().route("/api/hf/account", get(read).delete(clear))
}

/// `GET /api/hf/account`: 401 `session-required` with no session and the
/// manager not asked; the record's view otherwise. A manager that does not
/// answer in time is 503 `client-unavailable`, as the other reads.
async fn read_account(
    account: Arc<Account>,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
) -> Response {
    if sessions.peek(&headers).is_none() {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    }
    let asker = Arc::clone(&account);
    let ask = tokio::task::spawn_blocking(move || asker.read_view());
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
