//! The Strata model scan and prepare (S8d5, ARCHITECTURE.md "Strata as the second engine" (7), the contract in
//! `fe/briefs/api-contract.md`): `GET /api/strata/scan?profile=<id>` answers the manager's scan of a llama.cpp
//! model profile's GGUF files, `POST /api/strata/prepare` starts the prepare of one build as a download job.
//! Both sit behind a session and act as the signed-in user through the manager's `StrataScanAs` and
//! `StartStrataPrepareAs`; see [`routes`].
//!
//! The failures follow the downloads': a keyed refusal keeps its key (422, or 409 for a busy node), the
//! signed-in user's refusal is 403 and ends the session, an unnamed failure is 502 without the manager's detail.

use crate::downloads::write_failure;
use crate::origin::body_refusal;
use crate::server::{timeout_answer, WriteState};
use crate::session::{error, json_body, Sessions};
use crate::Connect;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::Query;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use pai_core::client::ClientError;
use pai_core::ids::is_generated_id;
use pai_core::strata_prepare::{ScanAnswer, ScanBuild, ScanMissing};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// The Strata routes: the scan of a profile and the start of a prepare. The scan reads under `timeout`, the
/// prepare's write under `write_timeout`.
pub(crate) fn routes(
    connect: Connect,
    timeout: Duration,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
) -> Router {
    let scan = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap, uri: Uri| {
            scan_profile(connect.clone(), timeout, sessions.clone(), headers, uri)
        }
    };
    let prepare = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap, body: Result<Bytes, BytesRejection>| {
            start_prepare(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                headers,
                body,
            )
        }
    };
    Router::new()
        .route("/api/strata/scan", get(scan))
        .route("/api/strata/prepare", post(prepare))
}

/// The prepare's own refusals on a migrated node (NB7): a profile that already has a Strata form
/// is 409 `strata-form-exists`, and a neutral value Strata refuses is 422 under Strata's key with
/// `field` the neutral key it names. `None` for every other refusal, answered as a download's.
fn prepare_refused(refusal: &pai_core::checks::Refusal) -> Option<Response> {
    let mut doc = json!({ "key": refusal.key, "args": refusal.values });
    if refusal.key == "strata-form-exists" {
        return Some((StatusCode::CONFLICT, axum::Json(doc)).into_response());
    }
    let field = refusal
        .values
        .first()
        .filter(|key| pai_core::model_pool::NEUTRAL_KEYS.contains(&key.as_str()))?;
    doc["field"] = json!(field);
    Some((StatusCode::UNPROCESSABLE_ENTITY, axum::Json(doc)).into_response())
}

/// `GET /api/strata/scan?profile=<id>`: the manager's scan of the llama.cpp model profile `id`, read as the
/// signed-in user, answered as `{"builds", "problems"}`. A missing or malformed `profile` is 400
/// `model-profiles-malformed`, the manager not asked.
async fn scan_profile(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    // A query string always parses into a map (invalid escapes decode lossily), so no
    // parse error is reachable here; an empty map is answered as a missing profile below.
    let query: HashMap<String, String> = Query::try_from_uri(&uri)
        .map(|Query(query)| query)
        .unwrap_or_default();
    let Some(profile) = query
        .get("profile")
        .filter(|id| is_generated_id(id))
        .cloned()
    else {
        return error(StatusCode::BAD_REQUEST, "model-profiles-malformed", &[]);
    };
    let user = identity.user;
    let outcome = tokio::time::timeout(
        timeout,
        tokio::task::spawn_blocking(move || -> Result<ScanAnswer, ClientError> {
            let client = connect(Some(user.as_str()))?;
            client.strata_scan(&profile)
        }),
    )
    .await;
    match outcome {
        Ok(Ok(Ok(scan))) => axum::Json(scan_json(&scan)).into_response(),
        Ok(Ok(Err(failure))) => write_failure(&sessions, &session, failure, false),
        Err(_) => error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// `POST /api/strata/prepare` `{"profile", "build", "mtp", "vision", "instanceProfile"?}`: starts the
/// prepare of build `build` of the scan of `profile`, as the signed-in user. A `name` is still accepted
/// (an earlier web UI sends one) and ignored: the model is named after the profile (NB6).
/// The answer is 202 `{"job"}`. A body that is not that shape is 400 `downloads-malformed`, the manager not
/// asked.
async fn start_prepare(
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
    let Some(request) = json_body(&headers, &body)
        .as_ref()
        .and_then(prepare_request)
    else {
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
        let job = client.start_strata_prepare(
            &request.profile,
            request.build,
            request.instance_profile.as_deref(),
            request.mtp,
            request.vision,
        )?;
        mine.landed();
        Ok(job)
    });
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(job))) => {
            (StatusCode::ACCEPTED, axum::Json(json!({ "job": job }))).into_response()
        }
        Ok(Ok(Err(ClientError::Invalid(refusal)))) => {
            prepare_refused(&refusal).unwrap_or_else(|| {
                write_failure(
                    &sessions,
                    &session,
                    ClientError::Invalid(refusal),
                    state.sent(),
                )
            })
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

/// A prepare's request, shaped: the keys of [`prepare_request`] and no other, the profile a generated id, the
/// build a whole number, the flags booleans, and the instance profile, when given, non-empty text without
/// control characters. A `name` is allowed, checked as before when given (non-empty text without
/// control characters) and not used.
struct PrepareRequest {
    profile: String,
    build: u32,
    instance_profile: Option<String>,
    mtp: bool,
    vision: bool,
}

fn prepare_request(body: &Value) -> Option<PrepareRequest> {
    let object = body.as_object()?;
    const KEYS: [&str; 6] = [
        "profile",
        "build",
        "name",
        "mtp",
        "vision",
        "instanceProfile",
    ];
    if object.keys().any(|key| !KEYS.contains(&key.as_str())) {
        return None;
    }
    let text = |key: &str| {
        object
            .get(key)?
            .as_str()
            .filter(|t| !t.is_empty() && !t.chars().any(char::is_control))
            .map(str::to_string)
    };
    if object.contains_key("name") {
        text("name")?;
    }
    let profile = object
        .get("profile")?
        .as_str()
        .filter(|id| is_generated_id(id))?
        .to_string();
    let build = u32::try_from(object.get("build")?.as_u64()?).ok()?;
    let instance_profile = match object.get("instanceProfile") {
        None => None,
        Some(_) => Some(text("instanceProfile")?),
    };
    Some(PrepareRequest {
        profile,
        build,
        instance_profile,
        mtp: object.get("mtp")?.as_bool()?,
        vision: object.get("vision")?.as_bool()?,
    })
}

/// The scan as the bff answers it: the manager's builds, problems and the catalog's titles, each field under its name in core's
/// `ScanAnswer`, the multi-word ones in camelCase (`canStart`, `optionalMissing`).
fn scan_json(scan: &ScanAnswer) -> Value {
    let builds: Vec<Value> = scan.builds.iter().map(build_json).collect();
    json!({ "builds": builds, "problems": scan.problems, "catalog": scan.catalog })
}

fn build_json(build: &ScanBuild) -> Value {
    let files: Vec<Value> = build
        .files
        .iter()
        .map(|f| json!({ "role": f.role, "name": f.name, "path": f.path, "bytes": f.bytes }))
        .collect();
    let prepared: Vec<Value> = build
        .prepared
        .iter()
        .map(|p| json!({ "what": p.what, "name": p.name, "bytes": p.bytes }))
        .collect();
    json!({
        "family": build.family,
        "model": build.model,
        "title": build.title,
        "custom": build.custom,
        "canStart": build.can_start,
        "files": files,
        "missing": build.missing.iter().map(missing_json).collect::<Vec<Value>>(),
        "optionalMissing": build.optional_missing.iter().map(missing_json).collect::<Vec<Value>>(),
        "prepared": prepared,
    })
}

fn missing_json(missing: &ScanMissing) -> Value {
    json!({ "name": missing.name, "role": missing.role, "bytes": missing.bytes })
}
