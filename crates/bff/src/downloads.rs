//! The node's Hugging Face download jobs (brief 48 section 4, CM6):
//! `POST /api/downloads` starts one, `GET /api/downloads` lists them and
//! `DELETE /api/downloads/{job}` cancels one, or with `?discard=1` drops the
//! stopped jobs' partials. Every route sits behind a session and acts as the
//! signed-in user through the manager's download verbs; see [`routes`].
//!
//! Every failure is `{"key", "args"}` (with `field` where a form field is named),
//! never the manager's detail. A manager refusal keeps its key; the statuses are
//! those of the contract: 409 for a taken name and a busy node, 404 for an
//! unknown job, 422 for the rest. On Windows the manager answers `not-on-this-os`:
//! the list reads as no jobs, the other two routes answer it as 422.

use crate::model_profiles::{not_administrator, read_answer};
use crate::origin::body_refusal;
use crate::server::{timeout_answer, WriteState};
use crate::session::{error, json_body, Sessions};
use crate::Connect;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path, RawQuery};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::Router;
use pai_core::checks::Refusal;
use pai_core::client::{ClientError, DownloadJob, DownloadState};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

/// The Hugging Face speculator kinds a job may take at most one of.
const SPECULATORS: [&str; 3] = ["mtp", "dflash", "dspark"];

/// The sidecar words a start may name, case-insensitive.
const SIDECARS: [&str; 4] = ["mmproj", "mtp", "dflash", "dspark"];

/// The download routes: the start, the list and the job's cancel or discard.
/// The writes run under `write_timeout`, the list under `timeout`.
pub(crate) fn routes(
    connect: Connect,
    timeout: Duration,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
) -> Router {
    let start = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap, body: Result<Bytes, BytesRejection>| {
            start_job(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                headers,
                body,
            )
        }
    };
    let list = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap| list_jobs(connect.clone(), timeout, sessions.clone(), headers)
    };
    let cancel = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(job): Path<String>, RawQuery(query): RawQuery, headers: HeaderMap| {
            cancel_job(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                job,
                query,
                headers,
            )
        }
    };
    Router::new()
        .route("/api/downloads", get(list).post(start))
        .route("/api/downloads/{job}", delete(cancel))
}

/// `POST /api/downloads` `{"repo", "file", "sidecars", "name"}`: the answer is
/// 202 `{"job"}` once the manager started the job, as the signed-in user. The
/// body is shaped here ([`start_request`]); its names are the manager's to check.
async fn start_job(
    connect: Connect,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let body = match body {
        Ok(body) => body,
        Err(rejection) => return body_refusal(&rejection, "downloads-malformed"),
    };
    let Some(request) = json_body(&headers, &body).as_ref().and_then(start_request) else {
        return error(StatusCode::BAD_REQUEST, "downloads-malformed", &[]);
    };
    let user = identity.user;
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let ask = tokio::task::spawn_blocking(move || -> Result<String, ClientError> {
        let client = connect(Some(user.as_str()))?;
        // The handler already answered the limit: nothing is sent, nobody reads this.
        if !mine.may_write() {
            return Err(ClientError::Unavailable);
        }
        let job = client.start_download(
            &request.repo,
            &request.file,
            &request.sidecars,
            &request.name,
        )?;
        mine.landed();
        Ok(job)
    });
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(job))) => {
            (StatusCode::ACCEPTED, axum::Json(json!({ "job": job }))).into_response()
        }
        Ok(Ok(Err(failure))) => write_failure(&sessions, &session, failure, state.sent()),
        // The job id is the answer, and a write that landed without one is unknown too.
        Err(_) => timeout_answer(
            state.timed_out(),
            error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[]),
        ),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// `GET /api/downloads`: `{"jobs"}` in start order, read as the signed-in user.
/// A poll: the session is read without moving its idle deadline.
async fn list_jobs(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.peeked(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let user = identity.user;
    let outcome = tokio::time::timeout(
        timeout,
        tokio::task::spawn_blocking(move || -> Result<Vec<DownloadJob>, ClientError> {
            let client = connect(Some(user.as_str()))?;
            client.downloads()
        }),
    )
    .await;
    match outcome {
        // On Windows there are no jobs: the list reads the same on every OS.
        Ok(Ok(Err(ClientError::Invalid(refusal)))) if refusal.key == "not-on-this-os" => {
            axum::Json(json!({ "jobs": [] })).into_response()
        }
        other => read_answer(&sessions, &session, other, |jobs| {
            let jobs: Vec<Value> = jobs.iter().map(job_json).collect();
            axum::Json(json!({ "jobs": jobs })).into_response()
        }),
    }
}

/// `DELETE /api/downloads/{job}`: without a query the job is cancelled (its
/// partial kept), with `?discard=1` its partials are dropped. Any other query is
/// 400 `downloads-malformed`, the manager not asked. The answer is 204.
async fn cancel_job(
    connect: Connect,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    job: String,
    query: Option<String>,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let discard = match query.as_deref() {
        None => false,
        Some("discard=1") => true,
        Some(_) => return error(StatusCode::BAD_REQUEST, "downloads-malformed", &[]),
    };
    let user = identity.user;
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let ask = tokio::task::spawn_blocking(move || -> Result<(), ClientError> {
        let client = connect(Some(user.as_str()))?;
        if !mine.may_write() {
            return Err(ClientError::Unavailable);
        }
        if discard {
            client.discard_download(&job)?;
        } else {
            client.cancel_download(&job)?;
        }
        mine.landed();
        Ok(())
    });
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(()))) => StatusCode::NO_CONTENT.into_response(),
        Ok(Ok(Err(failure))) => write_failure(&sessions, &session, failure, state.sent()),
        Err(_) => timeout_answer(
            state.timed_out(),
            error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[]),
        ),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// A start's or a cancel's request, shaped: the four fields and no other, the
/// three names non-empty text without control characters, and the sidecars a
/// list of the [`SIDECARS`] words with at most one speculator. `None` is the
/// 400 `downloads-malformed`.
struct StartRequest {
    repo: String,
    file: String,
    sidecars: Vec<String>,
    name: String,
}

fn start_request(body: &Value) -> Option<StartRequest> {
    let object = body.as_object()?;
    if object.len() != 4 {
        return None;
    }
    let text = |key: &str| {
        object
            .get(key)?
            .as_str()
            .filter(|t| !t.is_empty() && !t.chars().any(char::is_control))
            .map(str::to_string)
    };
    let sidecars = object
        .get("sidecars")?
        .as_array()?
        .iter()
        .map(|word| word.as_str().map(str::to_string))
        .collect::<Option<Vec<String>>>()?;
    let lower: Vec<String> = sidecars.iter().map(|w| w.to_ascii_lowercase()).collect();
    let known = lower.iter().all(|w| SIDECARS.contains(&w.as_str()));
    let speculators = lower
        .iter()
        .filter(|w| SPECULATORS.contains(&w.as_str()))
        .count();
    if !known || speculators > 1 {
        return None;
    }
    Some(StartRequest {
        repo: text("repo")?,
        file: text("file")?,
        sidecars,
        name: text("name")?,
    })
}

/// One job of the list: `state` as the contract's word, `profile` the model
/// profile a done job created, `error` the refusal its failure carries or the
/// manager's text as `download-failed`, `engine` the engine the job prepares for,
/// `phase` and `shadow` a Strata job's step and Shadow (S8d5), null for llama.cpp; `source` the
/// llama.cpp profile a Strata prepare started from (S8d8a), null for none; `shadowName` the name the
/// Shadow took (SD107), null for none.
fn job_json(job: &DownloadJob) -> Value {
    json!({
        "job": job.job,
        "state": state_word(job.state),
        "name": job.name,
        "repo": job.repo,
        "done": job.done,
        "total": job.total,
        "profile": job.profile,
        "error": job.error.as_deref().map(error_json),
        "engine": job.engine,
        "phase": job.phase,
        "shadow": job.shadow,
        "source": job.source,
        "shadowName": job.shadow_name,
    })
}

fn state_word(state: DownloadState) -> &'static str {
    match state {
        DownloadState::Running => "running",
        DownloadState::Done => "done",
        DownloadState::Failed => "failed",
        DownloadState::Cancelled => "cancelled",
    }
}

/// A failed job's error text: a refusal the manager encoded, decoded to its key
/// and args; any other text is `download-failed` with the text as its arg.
fn error_json(text: &str) -> Value {
    match Refusal::decode(text) {
        Some(refusal) => json!({ "key": refusal.key, "args": refusal.values }),
        None => json!({ "key": "download-failed", "args": [text] }),
    }
}

/// The answer of a write that failed: a refusal keeps its key, the refusal of
/// the signed-in user ends the session, the rest is [`crate::manager_errors`]'s.
pub(crate) fn write_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    failure: ClientError,
    write_asked: bool,
) -> Response {
    match failure {
        ClientError::Invalid(refusal) => refused(&refusal),
        ClientError::NotAuthorized => not_administrator(sessions, session),
        other => crate::manager_errors::manager_failure(other, write_asked),
    }
}

/// The manager's keyed refusal: its status, its key and args, and `field` for
/// the start's name, the one form field a download refusal is about.
pub(crate) fn refused(refusal: &Refusal) -> Response {
    let status = match refusal.key {
        "download-unknown" => StatusCode::NOT_FOUND,
        "model-profile-name-taken" | "download-busy" | "download-running" => StatusCode::CONFLICT,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    };
    let mut doc = json!({ "key": refusal.key, "args": refusal.values });
    if matches!(
        refusal.key,
        "model-profile-name-taken" | "invalid-model-profile-id"
    ) {
        doc["field"] = json!("name");
    }
    (status, axum::Json(doc)).into_response()
}
