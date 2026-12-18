//! The display names of the profile pools (V1a): `name` on each row of the
//! three lists and on each profile's page, read from the manager's
//! `ProfileNames` as the signed-in user.
//!
//! [`with_names`] is the route's read and the names read, on one connect and
//! under one deadline: the names are asked after the route's own answer, on the
//! same connection, and whatever is left of the bound is all they get. A late
//! or failing names read leaves every name `null`; it never takes the route's
//! answer down. A refusal of the signed-in user is the one failure that is not
//! best effort: it comes back as the route's failure, and the route answers it
//! as every `As` refusal (403 `session-not-administrator`, the session ends).

use crate::instance_pool::write;
use crate::origin::body_refusal;
use crate::session::{error, json_body, Sessions};
use crate::Connect;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use pai_core::client::{ClientError, ManagerClient, ProfileName};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

/// What `ProfileNames` answered: `None` when the read failed or ran past the
/// deadline, so every name is `null`.
pub(crate) type Names = Option<Vec<ProfileName>>;

/// The route's read `ask`, on a connect as `user`, then the names on the same
/// connect, all within `timeout`. The names are read only when `named` says the
/// answer shows a profile (a page of a missing section is a 404 with no names
/// asked). Answers the read's value with the names, or the failure of the read:
/// an unreachable manager or a read past the bound is
/// [`ClientError::Unavailable`], a refusal of `user` is `NotAuthorized` (from
/// either read), and any other failure of the read is what it was.
pub(crate) async fn with_names<T: Send + 'static>(
    connect: Connect,
    timeout: Duration,
    user: String,
    ask: impl FnOnce(&dyn ManagerClient) -> Result<T, ClientError> + Send + 'static,
    named: fn(&T) -> bool,
) -> Result<(T, Names), ClientError> {
    let deadline = Instant::now() + timeout;
    let task = tokio::task::spawn_blocking(move || -> Result<(T, crate::Client), ClientError> {
        let client = connect(Some(user.as_str()))?;
        let value = ask(&*client)?;
        Ok((value, client))
    });
    let (value, client) = match tokio::time::timeout_at(deadline, task).await {
        Ok(Ok(answer)) => answer?,
        Ok(Err(_)) => return Err(ClientError::Other("the read stopped".into())),
        Err(_) => return Err(ClientError::Unavailable),
    };
    if !named(&value) {
        return Ok((value, None));
    }
    let names = match tokio::time::timeout_at(deadline, names_of(client)).await {
        Ok(Ok(Ok(names))) => Some(names),
        Ok(Ok(Err(ClientError::NotAuthorized))) => return Err(ClientError::NotAuthorized),
        _ => None,
    };
    Ok((value, names))
}

/// `ProfileNames` on the connect the route holds, as a blocking task of its own
/// so the deadline can stop waiting for it.
fn names_of(
    client: crate::Client,
) -> tokio::task::JoinHandle<Result<Vec<ProfileName>, ClientError>> {
    tokio::task::spawn_blocking(move || client.profile_names())
}

/// Sets `name` on the object of the profile `id` of `kind`: its display name,
/// or its id when the answer does not hold it, `null` when no answer came.
pub(crate) fn put_name(object: &mut Value, kind: &str, id: &str, names: &Names) {
    object["name"] = match names {
        None => Value::Null,
        Some(held) => held
            .iter()
            .find(|profile| profile.kind == kind && profile.id.eq_ignore_ascii_case(id))
            .map_or_else(|| json!(id), |profile| json!(profile.name)),
    };
}

/// [`put_name`] on the object itself, read by its own `id`: the spelling the
/// file holds, so a page asked in another letter case names the same profile.
pub(crate) fn put_own_name(object: &mut Value, kind: &str, names: &Names) {
    let id = object["id"].as_str().unwrap_or_default().to_owned();
    put_name(object, kind, &id, names);
}

/// [`put_own_name`] on each object of the array `rows`.
pub(crate) fn put_rows(rows: &mut Value, kind: &str, names: &Names) {
    for row in rows.as_array_mut().into_iter().flatten() {
        put_own_name(row, kind, names);
    }
}

/// The body of a rename (V1bc): `{"name": <text>}` and nothing else, the text
/// as given. Any other shape is `None`, and so is a name that is not text.
pub(crate) fn name_body(body: &Value) -> Option<String> {
    let top = body.as_object()?;
    if top.len() != 1 {
        return None;
    }
    top.get("name")?.as_str().map(str::to_string)
}

/// One rename of a profile of any kind (V1bc), one shape for the three routes:
/// the session is read first, then the body, which is `{"name"}` or the kind's
/// `malformed` 400 with the manager not connected to. Then `set` is one write
/// as the signed-in user ([`write`]), answered by `answer` and failed by the
/// kind's own `failure` mapping, the same answers as the kind's other writes.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn rename<T: Send + Default + 'static>(
    connect: Connect,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
    malformed: &'static str,
    set: impl FnOnce(&dyn ManagerClient, String) -> Result<T, ClientError> + Send + 'static,
    answer: fn(T) -> Response,
    failure: fn(&Arc<Sessions>, &str, ClientError, bool) -> Response,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let name = match body {
        Ok(body) => json_body(&headers, &body).as_ref().and_then(name_body),
        Err(rejection) => return body_refusal(&rejection, malformed),
    };
    let Some(name) = name else {
        return error(StatusCode::BAD_REQUEST, malformed, &[]);
    };
    write(
        connect,
        write_timeout,
        identity.user,
        move |client| set(client, name),
        |touched, _| answer(touched),
        |refused, sent| match name_refusal(&refused) {
            Some(answer) => answer,
            None => failure(&sessions, &session, refused, sent),
        },
    )
    .await
}

/// The answer to a refusal of a profile's name, on a rename, a named create
/// (V1bc) or the save of a configuration entry (the instance pool's
/// `save_entry`, `SetInstanceProfileModel`'s route): a name another profile holds is 409 and a name the rules refuse is
/// 422, both with the manager's key and args and the `name` field the form
/// marks. `None` for any other refusal, which the kind's own mapping answers.
pub(crate) fn name_refusal(failure: &ClientError) -> Option<Response> {
    let ClientError::Invalid(refusal) = failure else {
        return None;
    };
    let status = match refusal.key {
        "profile-name-taken" | "model-profile-name-taken" => StatusCode::CONFLICT,
        "profile-bad-name" | "invalid-model-profile-id" => StatusCode::UNPROCESSABLE_ENTITY,
        _ => return None,
    };
    Some(
        (
            status,
            axum::Json(json!({
                "key": refusal.key,
                "args": refusal.values,
                "field": "name",
            })),
        )
            .into_response(),
    )
}

/// The id a named create drew (V1bc), as the task left it in `drawn`: the
/// create's 201 `{"id"}`. The task stores the id before it marks the write
/// landed, so a limit that runs out once the create landed answers the same id.
pub(crate) fn created_drawn(drawn: &Mutex<String>) -> Response {
    (
        StatusCode::CREATED,
        axum::Json(json!({ "id": answered(drawn) })),
    )
        .into_response()
}

/// The text a task left in `cell`, read for an answer.
pub(crate) fn answered(cell: &Mutex<String>) -> String {
    cell.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// `GET /api/profiles/names` (V1e): the display names of the three pools,
/// `{"server", "instance", "model"}`, each `{id: name}`, read from the
/// manager's `ProfileNames` as the signed-in user in one call. A failure is
/// answered as the pools' other reads are (`model_profiles::read_answer`).
pub(crate) async fn all(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let user = identity.user;
    let task = tokio::task::spawn_blocking(move || -> Result<Vec<ProfileName>, ClientError> {
        let client = connect(Some(user.as_str()))?;
        client.profile_names()
    });
    let outcome = tokio::time::timeout(timeout, task).await;
    crate::model_profiles::read_answer(&sessions, &session, outcome, |rows| {
        axum::Json(by_kind(&rows)).into_response()
    })
}

/// The names of `rows` by kind: each pool's object holds its profiles' names
/// keyed by id, and all three keys are there even when a pool is empty.
fn by_kind(rows: &[ProfileName]) -> Value {
    let mut out = json!({"server": {}, "instance": {}, "model": {}});
    for row in rows {
        if let Some(pool) = out.get_mut(&row.kind) {
            pool[row.id.as_str()] = json!(row.name);
        }
    }
    out
}
