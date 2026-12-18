//! `GET /api/profiles/model`: the model-profile list of the web UI's Models page, read
//! through the manager as the signed-in user.
//!
//! The list is the engine's two model profile files, read over one connect made for
//! the session's user, so the manager re-checks their membership of `pai` at
//! every call: the sections of `models.ini` (switched on, the file
//! llama-server reads) then the sections of `models.ini.disabled` (switched
//! off), each group in its file order, and an id present in both files listed
//! once, as enabled, with the copy `models.ini` holds: the id matched without
//! case, as the configurator's list does. A file the manager says is not there
//! is an empty group, so a machine with no model profile file answers an empty list
//! and not an error. Under the manager the disabled file is retired (IP7f,
//! 1724495d): its sections went into `models.ini` at the manager's start and no
//! write serves its name, so the second group is empty there; the pair is live
//! only where the configurator runs llama-server itself (macOS).
//!
//! llama-server's global `[*]` section is not a model profile: it is the defaults
//! every model profile starts from, so it is never a row: moved to the disabled
//! file it would stop applying to every model, with no row left in the list to
//! bring it back.
//!
//! Every row carries the fields the web UI reads: `{"id", "engine",
//! "engineAvailable", "enabled", "model", "usedBy"}`. `id` is the section as the file
//! spells it, `model` the section's `model` key as the file holds it (the
//! inline comment ended by the file's parser, `""` when the section has no
//! such key), `engine` the engine whose model profile file holds the section and
//! `engineAvailable` literal true on a llama.cpp row. Strata's pool rows follow, `engine`
//! strata, every one enabled, `engineAvailable` false when Strata is not
//! installed (98.10, `strata_rows`), `model` the section's `native`. Each row also
//! carries `engines` (NB7), one `{"id", "available"}` per form of the profile; on a
//! migrated node a profile is one row (`model_document::join_rows`).
//! `usedBy` is the ids of the instance profiles whose entries list that model,
//! in the pool's order (the design's IP4, "Model profiles"): the Models page's
//! Used by cell and its delete minus read it. The instances are read with the
//! same connect, so a machine whose records are unreachable fails the list
//! rather than answering rows with an empty `usedBy`.
//!
//! Every failure is `{"key": <strings key>, "args": []}`, never the manager's
//! detail: 401 `session-required` with no session (the manager is not even
//! connected to), 403 `session-not-administrator` when the manager refused the
//! signed-in user, which ends that session with the right that authorized it
//! as the server read's refusal does (`server.rs`), 503 `client-unavailable`
//! when there is no manager or it answers later than `timeout`, and 502
//! `client-other` for anything else.
//!
//! `PUT /api/profiles/model/{id}` is the save of one model profile, the body
//! `{"revision", "values"}`: the section's keys are rewritten in place in the
//! file that holds it; see [`save`].
//! `GET /api/profiles/model/{id}/model-info` is the layer facts of one model
//! profile's model, relayed from the manager's `ModelInfoAs`; see
//! [`model_info`].
//! `POST /api/profiles/model` creates one model profile, a copy of one the pool
//! holds or a new one from a pick: its section lands in `models.ini`, listed by
//! no instance profile, so it renders nowhere; see [`create`].
//! `DELETE /api/profiles/model/{id}` removes one
//! the pool holds and no instance profile lists; see [`remove`].
//! `PUT /api/profiles/model/{id}/tags` sets the list of one profile's tags in
//! the manager's `model-tags.ini`; see [`set_tags`].

use crate::control;
use crate::instance_pool::affected_of;
use crate::names;
use crate::origin::body_refusal;
use crate::server::{sha256_hex, timeout_answer, WriteState};
use crate::session::{error, json_body, Sessions};
use crate::strata_profiles;
use crate::{Client, Connect};
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use pai_core::client::{
    pool_shadows, pool_with_texts, role_of_word, role_word, shadow_owners, Affected, ClientError,
    DeletedFiles, InstanceProfileInfo, LinkedFileRow, ManagerClient, ManagerFile, ModelInfoReply,
    ModelOrigin, ModelProfileSource,
};
use pai_core::linked_files::Role;
use pai_core::{checks, ini, model_tags};
use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The engine's file of switched-on model profiles, the one llama-server reads.
pub(crate) const MODELS: &str = "models.ini";

/// The engine's file of switched-off model profiles, never read by llama-server.
pub(crate) const MODELS_DISABLED: &str = "models.ini.disabled";

/// The manager's record of the model profiles' tags (MT1, `ARCHITECTURE.md`
/// "Tags on model profiles"): one section per profile id, read whole.
pub(crate) const MODEL_TAGS: &str = "model-tags.ini";

/// The answer to `GET /api/profiles/model`: the list as a JSON array, or
/// `{"key", "args": []}`. The two pool files and the instance list are read over
/// one connect, as the session's user, inside one blocking task, so a refusal on
/// the first read stops the list.
pub(crate) async fn list(
    connect: Connect,
    timeout: Duration,
    versions_dir: Vec<std::path::PathBuf>,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let user = identity.user;
    let strata_on = strata_profiles::listed(&crate::node::installed_engines(versions_dir).await);
    let read = names::with_names(
        connect,
        timeout,
        user,
        move |client| {
            let on = client.read_file(MODELS)?;
            let off = client.read_file(MODELS_DISABLED)?;
            // The record of the tags: a record that cannot be read fails the list
            // (`tags`, MT2), as the instances do.
            let record = client.read_file(MODEL_TAGS)?;
            // The instances back the rows' `usedBy`, which reads each instance
            // profile's entries: a read of them that fails fails the list, so no row
            // answers an empty `usedBy` on a machine whose records are unreachable.
            client.instances()?;
            let mut listed = rows(client, &on, &off, &record)?;
            let strata = strata_rows(client, &record, strata_on)?;
            match crate::model_document::record(client)? {
                Some(profiles) => crate::model_document::join_rows(
                    client,
                    &mut listed,
                    strata,
                    &profiles,
                    &record,
                )?,
                None => listed.extend(strata),
            }
            Ok(Value::Array(listed))
        },
        |_| true,
    );
    match read.await {
        Ok((mut rows, names)) => {
            names::put_rows(&mut rows, "model", &names);
            axum::Json(rows).into_response()
        }
        Err(failure) => read_failed(&sessions, &session, failure),
    }
}

/// The manager refused the signed-in user: 403 `session-not-administrator`, and
/// the session ends, so the page goes back to the sign-in page. Every route that
/// acts as the signed-in user gives the refusal here: [`read_answer`] does.
pub(crate) fn not_administrator(sessions: &Sessions, session: &str) -> Response {
    sessions.end(session);
    error(StatusCode::FORBIDDEN, "session-not-administrator", &[])
}

/// The answer of a read through the manager that failed: 403
/// `session-not-administrator` for a refusal of the signed-in user (the session
/// ends), 503 `client-unavailable` for an unreachable or late manager, 502
/// `client-other` for anything else, which keeps the session.
pub(crate) fn read_failed(
    sessions: &Arc<Sessions>,
    session: &str,
    failure: ClientError,
) -> Response {
    match failure {
        ClientError::NotAuthorized => not_administrator(sessions, session),
        other => crate::manager_errors::manager_failure(other, false),
    }
}

/// The answer of a read through the manager: `outcome` is the blocking task
/// under the deadline, and `answer` is what the page gets from the value the
/// task read. The list and the section read answer their failures here, on the
/// same rule as the server read (`server.rs`):
/// 503 `client-unavailable` when there is no manager, it went away, or it
/// answers later than the deadline; 403 `session-not-administrator` when the
/// manager refused the signed-in user, ending that session ([`not_administrator`]);
/// 502 `client-other` for anything else, which keeps the session. The manager's
/// detail stays out of the body.
pub(crate) fn read_answer<T>(
    sessions: &Arc<Sessions>,
    session: &str,
    outcome: Result<
        Result<Result<T, ClientError>, tokio::task::JoinError>,
        tokio::time::error::Elapsed,
    >,
    answer: impl FnOnce(T) -> Response,
) -> Response {
    match outcome {
        Ok(Ok(Ok(value))) => answer(value),
        Ok(Ok(Err(failure))) => read_failed(sessions, session, failure),
        Err(_) => read_failed(sessions, session, ClientError::Unavailable),
        Ok(Err(_)) => read_failed(
            sessions,
            session,
            ClientError::Other("the read stopped".into()),
        ),
    }
}

/// One model profile of the pool, as the two files hold it: the `id` as the
/// first file that holds it spells it, its `model` key, and whether it sits in
/// the file llama-server reads.
pub(crate) struct PoolRow {
    pub(crate) id: String,
    pub(crate) model: String,
    pub(crate) enabled: bool,
}

/// The pool's model profiles in the two files: the switched-on sections in their
/// order, then the switched-off ones in theirs, each id of `models.ini.disabled`
/// that `models.ini` also holds left out, and llama-server's global section left
/// out of both.
pub(crate) fn pool(on: &Option<ManagerFile>, off: &Option<ManagerFile>) -> Vec<PoolRow> {
    let on: Vec<ini::Section> = sections(on)
        .into_iter()
        .filter(|s| !is_global(&s.id))
        .collect();
    let off: Vec<ini::Section> = sections(off)
        .into_iter()
        .filter(|s| !is_global(&s.id))
        .filter(|s| !on.iter().any(|q| q.id.eq_ignore_ascii_case(&s.id)))
        .collect();
    on.into_iter()
        .map(|section| PoolRow {
            model: model_of(&section),
            id: section.id,
            enabled: true,
        })
        .chain(off.into_iter().map(|section| PoolRow {
            model: model_of(&section),
            id: section.id,
            enabled: false,
        }))
        .collect()
}

/// The `model` key of a section, as the file holds it (`""` when it has none).
fn model_of(section: &ini::Section) -> String {
    section.keys.get("model").cloned().unwrap_or_default()
}

/// The rows of the two files, in [`pool`]'s order, each with the instance
/// profiles holding a Shadow of it ([`shadow_owners`]). The instance pool is
/// read once per list request (one `InstanceProfiles`, plus one
/// `GetInstanceProfile` per profile with entries when the list carries no
/// text), not once per row, and not at all when the list has no model row.
fn rows(
    client: &dyn ManagerClient,
    on: &Option<ManagerFile>,
    off: &Option<ManagerFile>,
    record: &Option<ManagerFile>,
) -> Result<Vec<Value>, ClientError> {
    let rows = pool(on, off);
    let instance_pool = if rows.is_empty() {
        Vec::new()
    } else {
        pool_with_texts(client)?
    };
    rows.into_iter()
        .map(|row| {
            Ok(json!({
                "id": row.id,
                "engine": crate::ENGINE_LLAMA_CPP,
                "engineAvailable": true,
                "enabled": row.enabled,
                "model": row.model,
                "usedBy": shadow_owners(&instance_pool, &row.id),
                "tags": tags_in(record, &row.id),
                "engines": [{ "id": crate::ENGINE_LLAMA_CPP, "available": true }],
            }))
        })
        .collect()
}

/// The rows of Strata's model pool (98.10), after llama.cpp's: every section is
/// enabled, as the Strata document says, `engineAvailable` whether Strata is
/// installed, `usedBy` as the Strata document computes it. A pool that cannot be
/// read (an older manager, no file) leaves the Strata rows out; the
/// manager's refusal of the user is still the list's failure.
fn strata_rows(
    client: &dyn ManagerClient,
    record: &Option<ManagerFile>,
    strata_on: bool,
) -> Result<Vec<Value>, ClientError> {
    let pool = match strata_pool(client) {
        Ok(Some(pool)) => pool,
        Err(ClientError::NotAuthorized) => return Err(ClientError::NotAuthorized),
        _ => return Ok(Vec::new()),
    };
    ini::parse_sections(&pool.text)
        .into_iter()
        .filter(|section| !is_global(&section.id))
        .map(|section| {
            Ok(json!({
                "id": section.id,
                "engine": strata_profiles::ENGINE_STRATA,
                "engineAvailable": strata_on,
                "enabled": true,
                "model": section.keys.get("native").cloned().unwrap_or_default(),
                "usedBy": client.used_by(&section.id)?,
                "tags": tags_in(record, &section.id),
                "engines": [{ "id": strata_profiles::ENGINE_STRATA, "available": strata_on }],
            }))
        })
        .collect()
}

/// The tags of the profile `id` in the record `record` (the manager's answer
/// to a read of [`MODEL_TAGS`]): none when the manager says the record is not
/// there, and the section's list as `pai_core::model_tags` reads it.
pub(crate) fn tags_in(record: &Option<ManagerFile>, id: &str) -> Vec<String> {
    model_tags::tags_of(record.as_ref().map_or("", |file| file.text.as_str()), id)
}

/// Whether a section id is llama-server's global `[*]`, the defaults every
/// model profile starts from. It is not a model profile: the list has no row for
/// it.
fn is_global(id: &str) -> bool {
    id == "*"
}

/// The sections of a file the manager answered: none when it says the file is
/// not there.
fn sections(file: &Option<ManagerFile>) -> Vec<ini::Section> {
    match file {
        Some(file) => ini::parse_sections(&file.text),
        None => Vec::new(),
    }
}

/// The answer to a model profile write the manager could not do, `write_asked` the
/// shared state's: a write sent, so a stream that died there leaves its outcome
/// unknown, is 504 `client-timeout`, and not 503 `client-unavailable`. The
/// compare and swap found its file changed: 409 `model-profile-changed-elsewhere`. The
/// manager's check of the section it was asked to write is 422 with its key, its
/// values and the field to mark ([`field_of`]); the manager's detail stays out of
/// the body. The manager
/// refused the signed-in user: 403 `session-not-administrator` (the sign-in's
/// key for the same fact) and the session ends with the right that authorized
/// it. The other answers are the bff's news, not a refusal of the user, so the
/// session lives on.
pub(crate) fn switch_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    failure: ClientError,
    write_asked: bool,
) -> Response {
    match failure {
        ClientError::Changed => error(StatusCode::CONFLICT, "model-profile-changed-elsewhere", &[]),
        ClientError::Invalid(refusal) => refused(
            refusal.key,
            &refusal.values,
            field_of(refusal.key, &refusal.values).as_deref(),
        ),
        ClientError::NotAuthorized => {
            sessions.end(session);
            error(StatusCode::FORBIDDEN, "session-not-administrator", &[])
        }
        other => crate::manager_errors::manager_failure(other, write_asked),
    }
}

/// The field of a 422: the model profile key the form marks, beside the check's key and
/// values. One rule per check, so a refusal names the card's field whoever asks.
/// A check that names the key it is about marks it, as its `args[0]`. The checks
/// that name a VALUE and not a key, the load-on-startup pair (its `args` are the
/// total and `ModelsMax`) and `model-profile-no-model` and `model-profile-model-missing`
/// (their `args` are the model profile's name, the latter's with the instance and
/// the file), name the key their value belongs to: `load-on-startup` and `model`.
/// So does the `override-*` quartet (`override-no-pattern`, `override-no-device`,
/// `override-tensor-space` and `override-bad-device`: their `args[0]` is the
/// position of the rule inside the value), and
/// `moe-cache-with-tensor-split`, which carries no args, and
/// `tensor-split-format`, whose `args[0]` is the whole value: each marks the
/// key of its own value. `model-profile-device-outside` names the model profile,
/// the instance, the key and the device, so it marks `args[2]`, the key.
/// A refusal about the model profile's name (`invalid-model-profile-id`,
/// `model-profile-name-taken`), and the memory check (its `args` are the model
/// profile, an instance and two memory figures), have no key of the section to
/// mark, so the answer carries no field at all.
pub(crate) fn field_of(key: &str, args: &[String]) -> Option<String> {
    match key {
        "load-on-startup-over-max" | "load-on-startup-unlimited" => {
            Some("load-on-startup".to_string())
        }
        "model-profile-no-model" | "model-profile-model-missing" => Some("model".to_string()),
        "fit-target-format" => Some("fit-target".to_string()),
        "override-no-pattern"
        | "override-no-device"
        | "override-tensor-space"
        | "override-bad-device" => Some("override-tensor".to_string()),
        "tensor-split-format" => Some("tensor-split".to_string()),
        "model-profile-device-outside" => args.get(2).cloned(),
        "moe-cache-with-tensor-split" => Some("moe-cache-mib".to_string()),
        "invalid-model-profile-id" | "model-profile-name-taken" | "model-profile-over-memory" => {
            None
        }
        _ => args.first().cloned(),
    }
}

/// The 422 answer: the check's key, its values, and `field` when there is a key
/// to mark.
fn refused(key: &str, args: &[String], field: Option<&str>) -> Response {
    let mut doc = json!({ "key": key, "args": args });
    if let Some(field) = field {
        doc["field"] = json!(field);
    }
    (StatusCode::UNPROCESSABLE_ENTITY, axum::Json(doc)).into_response()
}

/// The 404 answer: no model profile file has a section named `id`. The id comes back as
/// the only arg when it is a name a model profile can carry at all; a name that cannot
/// be a section header (a newline, a bracket, a path) is echoed nowhere, as the
/// id check refuses it. A run of dots is the one name the check allows and no
/// model profile carries, `.` and `..` naming no model profile, so it is not echoed either.
pub(crate) fn not_found(id: &str) -> Response {
    let echo = checks::model_profile_id(id).is_ok() && !id.chars().all(|c| c == '.');
    let args: Vec<&str> = if echo { vec![id] } else { Vec::new() };
    (
        StatusCode::NOT_FOUND,
        axum::Json(json!({ "key": "no-model-profile-named", "args": args })),
    )
        .into_response()
}

/// `POST /api/profiles/model` `{"id", "from"}`, a copy of the pool's model
/// profile `from`, or `{"id", "values"}`, a new one from a pick ([`pick`]): the
/// answer is 201 `{"id"}` once the manager wrote it. The session is read first,
/// so with no session the manager is not even connected to, and the body's shape
/// answers next, as on the server profile's create: a body
/// nothing can be made of is 400 `model-profiles-malformed` ([`requested`]) and
/// reaches no manager at all.
///
/// The write is then one call of one connect made for the session's user, under
/// `write_timeout`, the write's own limit: the manager is the one that checks
/// the name, the values and the pool, being the one that writes, and its
/// refusals are answered by [`create_failure`]. It writes the section at the end
/// of `models.ini`: the list's row for the new model profile is `enabled: true`
/// with an empty `usedBy` (no instance profile lists it, so it renders in no
/// launch), and a create never overwrites a name the pool holds, which is what
/// makes a retried create answer 409.
///
/// The time limit's answer turns on one fact, the server file's save's rule:
/// while the call was never handed over the manager it is 503
/// `client-unavailable`, the manager not reached; from the moment it was, the
/// write's outcome is unknown and the answer is 504 `client-timeout`, the
/// session kept. A create whose write landed while the reply stayed blind
/// answers its own 201.
pub(crate) async fn create(
    connect: Connect,
    write_timeout: Duration,
    versions_dir: Vec<std::path::PathBuf>,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let body = match body {
        Ok(body) => body,
        Err(rejection) => return body_refusal(&rejection, "model-profiles-malformed"),
    };
    let Some(requested) = requested(&headers, &body) else {
        return error(StatusCode::BAD_REQUEST, "model-profiles-malformed", &[]);
    };
    // An engine the node does not list (98.B2) is refused before the manager is asked.
    if let Some(engine) = &requested.engine {
        let listed = crate::node::installed_engines(versions_dir).await;
        if !listed.iter().any(|installed| &installed.engine == engine) {
            return refused(
                "unknown-engine",
                std::slice::from_ref(engine),
                Some("engine"),
            );
        }
    }
    let user = identity.user;
    let Requested {
        id,
        name,
        engine,
        source,
    } = requested;
    let named = id.is_none();
    // The answer's id: the body's for a create by id, which is set here; the
    // manager's draw for a create by name, which the task sets before it marks
    // the write landed (V1bc).
    let answered = Arc::new(Mutex::new(id.clone().unwrap_or_default()));
    let picked = answered.clone();
    // The write's state, shared with the task: from the moment the call is
    // handed over the manager its outcome is unknown, so every answer that
    // cannot see it is 504, never the 503 that tells the page nothing changed.
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let ask = tokio::task::spawn_blocking(move || -> Result<(), ClientError> {
        let client = connect(Some(user.as_str()))?;
        // Lost to a handler that already ran out of time, no call is sent: the
        // 503 it answered stands and the pool is what it was.
        if !mine.may_write() {
            return Ok(());
        }
        match id {
            Some(id) => client.create_model_profile(&id, &source)?,
            None => {
                let (from, values) = source.as_source();
                let drawn = match engine.as_deref() {
                    Some(strata_profiles::ENGINE_STRATA) => client.create_model_profile_in_engine(
                        strata_profiles::ENGINE_STRATA,
                        &name,
                        &from,
                        &values,
                    )?,
                    _ => client.create_model_profile_named(&name, &from, &values)?,
                };
                *picked.lock().unwrap_or_else(|e| e.into_inner()) = drawn;
            }
        }
        mine.landed();
        Ok(())
    });
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(()))) => names::created_drawn(&answered),
        Ok(Ok(Err(failure))) => match names::name_refusal(&failure) {
            Some(answer) if named => answer,
            _ => create_failure(&sessions, &session, failure, state.sent()),
        },
        // The answer cannot see the write and the task keeps running: 503 while
        // the call was never handed over, 504 once it was. A create that landed
        // answers its own 201: the section is there, only the reply's journey
        // ran out.
        Err(_) => timeout_answer(state.timed_out(), names::created_drawn(&answered)),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// `PUT /api/profiles/model/{id}/name` `{"name"}` (V1bc): the model profile's
/// display name, answering 200 with the affected answer the model save gives,
/// `{running, notConverged}`. The answers are the model's creates' own
/// ([`rename_failure`]).
pub(crate) async fn rename(
    connect: Connect,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    id: String,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    names::rename(
        connect,
        write_timeout,
        sessions,
        headers,
        body,
        "model-profiles-malformed",
        move |client, name| client.set_model_profile_name(&id, &name),
        |touched: Affected| (StatusCode::OK, axum::Json(affected_of(&touched))).into_response(),
        rename_failure,
    )
    .await
}

/// The answer to a rename the manager refused: a model profile neither pool
/// file holds is 404 `no-model-profile-named` naming it; the rest are the
/// create's ([`create_failure`]), a taken name its 409.
fn rename_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    failure: ClientError,
    write_asked: bool,
) -> Response {
    match failure {
        ClientError::Invalid(refusal) if refusal.key == "no-model-profile-named" => {
            let args = refusal
                .values
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            keyed(StatusCode::NOT_FOUND, "no-model-profile-named", &args)
        }
        other => create_failure(sessions, session, other, write_asked),
    }
}

/// `PUT /api/profiles/model/{id}/tags` `{"tags": [<string>, ...]}` (MT2,
/// `ARCHITECTURE.md` "Tags on model profiles", (9)): 204 with no body once the
/// manager wrote the list of the profile's section in `model-tags.ini`. The
/// body and the session answer as the instance tags route's do
/// ([`control::tag_list`]: no session is 401 with the manager not asked, a body
/// nothing can be made of is 400 `tags-malformed`). The manager judges the list
/// and the profile: a refused list is 422 with `field` "tags", a profile it does
/// not hold is 404 `no-model-profile-named` ([`tags_failure`]). No revision is
/// involved: the record is not the section, so a save leaves the page's form
/// valid. The write runs under the write's limit, as the delete does.
pub(crate) async fn set_tags(
    connect: Connect,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    id: String,
    headers: HeaderMap,
    body: Result<axum::body::Bytes, BytesRejection>,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let body = match body {
        Ok(body) => body,
        Err(rejection) => return body_refusal(&rejection, "tags-malformed"),
    };
    let Some(tags) = control::tag_list(&headers, &body) else {
        return error(StatusCode::BAD_REQUEST, "tags-malformed", &[]);
    };
    let user = identity.user;
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let target = id.clone();
    let ask = tokio::task::spawn_blocking(move || -> Result<(), ClientError> {
        let client = connect(Some(user.as_str()))?;
        if !mine.may_write() {
            return Ok(());
        }
        client.set_model_profile_tags(&target, &tags)?;
        mine.landed();
        Ok(())
    });
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(()))) => StatusCode::NO_CONTENT.into_response(),
        Ok(Ok(Err(failure))) => tags_failure(&sessions, &session, &id, failure, state.sent()),
        Err(_) => timeout_answer(state.timed_out(), StatusCode::NO_CONTENT.into_response()),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// The answer to a tags write that failed: the manager's no-profile refusal is
/// the 404 of the page's read ([`not_found`]), its refusal of the list is 422
/// with its key, its values and `field` "tags", and the rest is the save's and
/// the switch's failures ([`switch_failure`]), the session of the writer kept
/// unless the manager refused the user.
fn tags_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    id: &str,
    failure: ClientError,
    write_asked: bool,
) -> Response {
    match failure {
        ClientError::Invalid(refusal) if refusal.key == "no-model-profile-named" => not_found(id),
        ClientError::Invalid(refusal) => refused(refusal.key, &refusal.values, Some("tags")),
        other => switch_failure(sessions, session, other, write_asked),
    }
}

/// `DELETE /api/profiles/model/{id}`: 204 with no body once the manager removed
/// the section. The session is read first, so with no session the manager is not
/// even connected to, as on every route behind the sign-in page. The manager
/// judges the delete on the state under its own lock, and its refusal is the
/// answer ([`delete_failure`]): a name no section of the pool holds is 404
/// `no-model-profile-named`, and one an instance profile's entry lists is 409
/// `model-profile-assigned` naming the instance profiles. IP4 dropped the 409
/// of a switched-on profile: the page has no switch, so the guard is the
/// entry alone. A page that lists a model profile the pool no longer
/// holds is that 404; the rule is the manager's, so a stale row cannot delete
/// what it does not see. A limit that runs out is 503 `client-unavailable`
/// while the call was never handed over the manager, and 504
/// `client-timeout` once it was, as on the create.
pub(crate) async fn remove(
    connect: Connect,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    id: String,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let user = identity.user;
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let ask = tokio::task::spawn_blocking(move || -> Result<(), ClientError> {
        let client = connect(Some(user.as_str()))?;
        if !mine.may_write() {
            return Ok(());
        }
        client.delete_model_profile(&id)?;
        mine.landed();
        Ok(())
    });
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(()))) => StatusCode::NO_CONTENT.into_response(),
        Ok(Ok(Err(failure))) => delete_failure(&sessions, &session, failure, state.sent()),
        Err(_) => timeout_answer(state.timed_out(), StatusCode::NO_CONTENT.into_response()),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// `DELETE /api/profiles/model/{id}?files=<roles>` (CM6): the delete of the profile
/// with the files of the asked roles, `even_if_shared` always false, so a file
/// another profile still links stops the delete with 409 `model-profile-file-shared`.
/// The answer is 200 `{running, notConverged, removed, kept, failed, outside, strataKept}`,
/// the lists of what the manager's delete reported (`strataKept`: the paths a Strata model
/// profile names, kept, S8d8). `query` is the raw query
/// text: [`files_query`] takes its roles, and any other parameter is 400
/// `model-profiles-malformed` with no manager asked. A limit that runs out once
/// the delete was sent is 504 `client-timeout`, its outcome unknown.
pub(crate) async fn remove_files(
    connect: Connect,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    id: String,
    query: &str,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let Some(roles) = files_query(query) else {
        return error(StatusCode::BAD_REQUEST, "model-profiles-malformed", &[]);
    };
    let user = identity.user;
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let ask = tokio::task::spawn_blocking(move || -> Result<DeletedFiles, ClientError> {
        let client = connect(Some(user.as_str()))?;
        if !mine.may_write() {
            return Err(ClientError::Unavailable);
        }
        let deleted = client.delete_model_profile_with_files(&id, &roles, false)?;
        mine.landed();
        Ok(deleted)
    });
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(deleted))) => axum::Json(deleted_json(&deleted)).into_response(),
        Ok(Ok(Err(failure))) => delete_failure(&sessions, &session, failure, state.sent()),
        Err(_) => timeout_answer(
            state.timed_out(),
            error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[]),
        ),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// The roles of a `files` query: exactly one parameter, `files`, of one or more
/// different words, each `model`, `mmproj`, `draft` or `ple`. Anything else is `None`.
fn files_query(query: &str) -> Option<Vec<Role>> {
    let words = query.strip_prefix("files=")?;
    if words.contains('&') {
        return None;
    }
    let mut roles: Vec<Role> = Vec::new();
    for word in words.split(',') {
        let role = role_of_word(word)?;
        if roles.contains(&role) {
            return None;
        }
        roles.push(role);
    }
    Some(roles)
}

/// The answer of a delete with files: what the manager removed, kept, failed and
/// left outside. The affected lists are empty: a profile no instance lists is
/// deleted, so no running instance is named.
fn deleted_json(deleted: &DeletedFiles) -> Value {
    let outcome = &deleted.outcome;
    json!({
        "running": [],
        "notConverged": [],
        "removed": outcome
            .removed
            .iter()
            .map(|(path, size)| json!({ "path": path.display().to_string(), "size": size }))
            .collect::<Vec<_>>(),
        "kept": outcome
            .kept
            .iter()
            .map(|(path, used_by)| json!({ "path": path, "usedBy": used_by }))
            .collect::<Vec<_>>(),
        "failed": outcome
            .failed
            .iter()
            .map(|(path, _)| json!({ "path": path.display().to_string() }))
            .collect::<Vec<_>>(),
        "outside": deleted.outside,
        "strataKept": deleted.kept,
    })
}

/// `GET /api/profiles/model/{id}/files` (CM6): the files a model profile links that
/// exist, in the role order model, mmproj, draft, read as the signed-in user with
/// the read's limit. An unknown profile is 404 `no-model-profile-named`; the
/// manager's other keyed refusals (on Windows `not-on-this-os`) are 422, and the
/// rest is [`read_answer`]'s.
pub(crate) async fn linked_files(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    id: String,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let user = identity.user;
    let outcome = tokio::time::timeout(
        timeout,
        tokio::task::spawn_blocking(move || -> Result<Vec<LinkedFileRow>, ClientError> {
            let client = connect(Some(user.as_str()))?;
            client.linked_files(&id)
        }),
    )
    .await;
    match outcome {
        Ok(Ok(Err(ClientError::Invalid(refusal)))) => {
            let args = refusal
                .values
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            let status = match refusal.key {
                "no-model-profile-named" => StatusCode::NOT_FOUND,
                _ => StatusCode::UNPROCESSABLE_ENTITY,
            };
            keyed(status, refusal.key, &args)
        }
        other => read_answer(&sessions, &session, other, |rows| {
            axum::Json(linked_files_json(rows)).into_response()
        }),
    }
}

/// The files answer: `{"files"}` in the role order, each row's role word, its
/// first path, its shard count, its bytes, the other profiles that use it and
/// whether the delete may take it.
fn linked_files_json(mut rows: Vec<LinkedFileRow>) -> Value {
    rows.sort_by_key(|row| match row.file.role {
        Role::Model => 0,
        Role::Mmproj => 1,
        Role::Draft => 2,
        Role::Ple => 3,
    });
    let files: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({
                "role": role_word(row.file.role),
                "path": row.file.path.display().to_string(),
                "shards": row.file.files.len(),
                "size": row.file.size,
                "usedBy": row.file.used_by,
                "deletable": row.deletable,
            })
        })
        .collect();
    json!({ "files": files })
}

/// The `origin` of a profile's model file as the read carries it (CM6):
/// `{repo, tag, commit}`, or `null` when the file has no row.
pub(crate) fn origin_json(origin: Option<ModelOrigin>) -> Value {
    match origin {
        Some(origin) => json!({ "repo": origin.repo, "tag": origin.tag, "commit": origin.commit }),
        None => Value::Null,
    }
}

/// What a create asks for: the new model profile's name, the engine it is for
/// when the body names one, and the source the manager writes it from. `id` is
/// the name of a create by id; a create by name (V1bc) has none, the manager
/// draws its id. A Strata create with neither `from` nor `values` has the empty
/// source (`From` of no text), which the manager reads as no source.
struct Requested {
    id: Option<String>,
    name: String,
    engine: Option<String>,
    source: ModelProfileSource,
}

/// The body of `POST /api/profiles/model`, as JSON of the right content type
/// ([`json_body`]) shaped as a create: an object whose only fields are one name
/// (`id`, or `name` for a create by name, V1bc, with no `id`) and exactly one of
/// `from` and `values`; the name and `from` text ([`text`]); `values` the pick
/// of a new model profile ([`pick`]). `None` is the 400
/// `model-profiles-malformed`, and it is the whole of the shape rule: no name
/// and no value is judged here, the manager checks those and refuses, being the
/// one that writes. So a create of a name that is taken, `*`, or `a b` reaches
/// the manager and answers 409 or 422, never a 400 of the bff's own.
fn requested(headers: &HeaderMap, body: &[u8]) -> Option<Requested> {
    let binding = json_body(headers, body)?;
    let top = binding.as_object()?;
    let named = top.contains_key("name");
    let field = if named { "name" } else { "id" };
    // An engine is named by a create by name only (98.B2): a create by id has none.
    if !top
        .keys()
        .all(|key| key == field || key == "from" || key == "values" || (key == "engine" && named))
    {
        return None;
    }
    let name = text(top.get(field)?)?;
    let engine = match top.get("engine") {
        Some(engine) => Some(text(engine)?),
        None => None,
    };
    // A Strata create is by name, takes a `from` or nothing, and never `values`.
    let strata = engine.as_deref() == Some(strata_profiles::ENGINE_STRATA);
    if strata && !named {
        return None;
    }
    // An engine other than llama.cpp that names no source is the empty create; an
    // unknown one is refused by the engine check, not by this shape.
    let other_engine = engine
        .as_deref()
        .is_some_and(|engine| engine != "llama.cpp");
    let source = match (top.get("from"), top.get("values")) {
        (Some(from), None) => ModelProfileSource::From(text(from)?),
        (None, Some(values)) if !strata => pick(values)?,
        (None, None) if other_engine => ModelProfileSource::From(String::new()),
        _ => return None,
    };
    Some(Requested {
        id: (!named).then(|| name.clone()),
        name,
        engine,
        source,
    })
}

/// The pick that starts a new model profile, the `values` of a create: one
/// `model` file, or a Hugging Face `hf-repo` with its optional `hf-file`. Every
/// key of the object is one of these three in their exact spelling, and every
/// value is text ([`text`]): a value that is not refuses the whole pick, it does
/// not drop its key, so an `hf-file` with a line break in it is no create and
/// not a source of two keys. The three go in no other combination: `model`
/// beside `hf-repo`, `hf-file` alone, an empty pick, and a key of the save's
/// list (`ctx-size`, or `Model` in another letter case) name no source the
/// manager can write, so the body is no create.
fn pick(values: &Value) -> Option<ModelProfileSource> {
    let map = values.as_object()?;
    let (mut model, mut repo, mut file) = (None, None, None);
    for (key, value) in map {
        let text = text(value)?;
        match key.as_str() {
            "model" => model = Some(text),
            "hf-repo" => repo = Some(text),
            "hf-file" => file = Some(text),
            _ => return None,
        }
    }
    match (model, repo, file) {
        (Some(model), None, None) => Some(ModelProfileSource::Model(model)),
        (None, Some(repo), None) => Some(ModelProfileSource::Hf { repo, file: None }),
        (None, Some(repo), Some(file)) => Some(ModelProfileSource::Hf {
            repo,
            file: Some(file),
        }),
        _ => None,
    }
}

/// The text a create carries: a string, its spaces and tabs trimmed off the ends
/// and not empty once trimmed, holding no control character beyond a tab. A line
/// break, a NUL or a DEL would end the line the manager builds from it, the same
/// rule the save's values have ([`parse_body`]), and no reader of the file keeps
/// a space or a tab at the ends of a value, so they are trimmed here as the save
/// trims them. The name is text on the same rule: its own check, the manager's,
/// is the one that refuses a `*`, a space in the middle, a name too long.
fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    if text.chars().any(|c| c.is_control() && c != '\t') {
        return None;
    }
    let text = text.trim_matches([' ', '\t']);
    (!text.is_empty()).then(|| text.to_string())
}

/// The answer to a create the manager refused. Its name is taken, by both pool
/// files: 409 `model-profile-name-taken` naming it, with no field, and the
/// session lives on. A content check is 422 with its key, its values and the
/// field the form marks ([`create_field`]). The manager refused the signed-in
/// user: 403 and the session ends ([`not_administrator`]). `Unavailable` (the
/// pipe and the bus answer a broken stream or a missing reply with it) is 504
/// `client-timeout` when `write_asked` says the shared state reached
/// `WRITE_ASKED`, the create sent and its outcome unknown, and 503
/// `client-unavailable` when it stayed Idle: the connect never handed anything
/// over, so a retried create of the same name is the 409 that shows what
/// happened. Anything else is 502, the manager's detail left out.
fn create_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    failure: ClientError,
    write_asked: bool,
) -> Response {
    match failure {
        ClientError::Invalid(refusal) if refusal.key == "model-profile-name-taken" => {
            let args = refusal
                .values
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            keyed(StatusCode::CONFLICT, "model-profile-name-taken", &args)
        }
        ClientError::Invalid(refusal) => refused(
            refusal.key,
            &refusal.values,
            Some(&create_field(refusal.key, &refusal.values)),
        ),
        ClientError::NotAuthorized => not_administrator(sessions, session),
        other => crate::manager_errors::manager_failure(other, write_asked),
    }
}

/// The answer to a delete the manager refused. Every refusal of the delete names
/// the model profile it is about and has no field to mark: a name neither pool
/// file holds is 404, and one an instance profile's entry lists is 409, naming
/// the instance profiles in its values. IP4 dropped the 409 of a switched-on
/// profile: the page has no switch, so a profile of either file is deleted, and
/// a manager that answers that key is answered like any other check it runs on
/// the way there, 422 with its key and its values. Any other check the manager
/// runs is 422 with its key and its values,
/// as a model info refusal is ([`model_info_refused`]). The refusal of the
/// signed-in user ends that session; the other answers keep it. `Unavailable` is
/// 504 `client-timeout` when `write_asked` says the delete was sent, its outcome
/// unknown, and 503 `client-unavailable` when it was not, as on the create.
fn delete_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    failure: ClientError,
    write_asked: bool,
) -> Response {
    match failure {
        ClientError::Invalid(refusal) => {
            let args = refusal
                .values
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            keyed(
                match refusal.key {
                    "no-model-profile-named" => StatusCode::NOT_FOUND,
                    "model-profile-assigned" | "model-profile-file-shared" => StatusCode::CONFLICT,
                    _ => StatusCode::UNPROCESSABLE_ENTITY,
                },
                refusal.key,
                &args,
            )
        }
        ClientError::NotAuthorized => not_administrator(sessions, session),
        other => crate::manager_errors::manager_failure(other, write_asked),
    }
}

/// The field a create refusal marks: the control the form highlights. The
/// checks of a create are about the form's three fields, not about the keys of a
/// section, so this is not the save's [`field_of`]: the name's check marks `id`,
/// the copy source that is not there marks `from`, and the two rules about a
/// pick mark `values`. A check that names the key it is about,
/// `comment-markers`, marks that key, as its `args[0]`.
fn create_field(key: &str, args: &[String]) -> String {
    match key {
        "invalid-model-profile-id" => String::from("id"),
        "no-model-profile-named" => String::from("from"),
        "model-profile-no-model" | "model-profile-bad-source" => String::from("values"),
        _ => args.first().cloned().unwrap_or_default(),
    }
}

/// `GET /api/profiles/model/{id}`: the document of one model profile, the entry of the
/// contract (`fe/briefs/api-contract.md`, "the model profile page"). The page shows
/// the keys and the values as the file holds them and runs no check of its own,
/// so this only reads, over one connect made for the session's user:
/// `models.ini` first, then `models.ini.disabled`, as the list reads them.
///
/// A section is matched in any letter case, as the list's ids are, and
/// llama-server's global `[*]` is never an answer: nothing in either file of
/// that name is 404 `no-model-profile-named` ([`not_found`]), the id echoed only when
/// it is a name a model profile can carry. The failures are the list's, on the same
/// rule as the server read: 401 `session-required` with the manager not even
/// connected to, 403 `session-not-administrator` when the manager refuses the
/// signed-in user, which ends that session and stops the read, 503
/// `client-unavailable` when there is no manager, it goes away, or it answers
/// later than `timeout`, and 502 `client-other` for anything else, which keeps
/// the session.
pub(crate) async fn read(
    connect: Connect,
    timeout: Duration,
    versions_dir: Vec<std::path::PathBuf>,
    sessions: Arc<Sessions>,
    id: String,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let user = identity.user;
    let name = id.clone();
    // Strata's availability is the node's version files (98c.B1).
    let listed = crate::node::installed_engines(versions_dir).await;
    let available = listed
        .iter()
        .any(|engine| engine.engine == strata_profiles::ENGINE_STRATA);
    let read = names::with_names(
        connect,
        timeout,
        user,
        move |client| {
            // A profile Strata's pool holds is Strata's document (98c.B1), whether or not
            // Strata is installed (98.10); `engineAvailable` says which. With Strata
            // installed its pool is read first; without it, only after llama.cpp's
            // files hold no such section.
            let strata_document =
                |client: &dyn ManagerClient| -> Result<Option<Value>, ClientError> {
                    let Some(pool) =
                        strata_pool(client)?.filter(|f| strata_profiles::holds(&f.text, &name))
                    else {
                        return Ok(None);
                    };
                    let revision = section_revision(strata_profiles::MODELS, &pool.text, &name);
                    let mut document =
                        strata_profiles::model_document(&pool.text, &name, &revision, available);
                    document["usedBy"] = json!(client.used_by(&name)?);
                    document["tags"] = json!(tags_in(&client.read_file(MODEL_TAGS)?, &name));
                    Ok(Some(document))
                };
            if available {
                if let Some(document) = strata_document(client)? {
                    return Ok(Some(document));
                }
            }
            let on = client.read_file(MODELS)?;
            let off = client.read_file(MODELS_DISABLED)?;
            let Some(mut document) = document(&on, &off, &name) else {
                // No section: the answer comes from the 404, and the pool is never
                // read for it.
                return if available {
                    Ok(None)
                } else {
                    strata_document(client)
                };
            };
            // The pool is read once for `usedBy` and the Shadows. A read that
            // fails here goes to `used_by`, whose answer (a transport's own, or
            // the same failure) the page has always had.
            let pool = pool_with_texts(client);
            document["usedBy"] = match &pool {
                Ok(pool) => json!(shadow_owners(pool, &name)),
                Err(_) => json!(client.used_by(&name)?),
            };
            // Only a model with Shadows says so: the answer of a model none of
            // the profiles holds through a Shadow is the document it always was.
            let shadows = match pool {
                Ok(pool) => shadows_of_model(&pool, &name),
                Err(ClientError::Other(_) | ClientError::Invalid(_)) => Vec::new(),
                Err(failure) => return Err(failure),
            };
            if !shadows.is_empty() {
                document["shadows"] = json!(shadows);
            }
            document["tags"] = json!(tags_in(&client.read_file(MODEL_TAGS)?, &name));
            // The origin is a fact beside the document: a refusal that names no
            // origin (`not-on-this-os`, `no-model-profile-named`) or a manager
            // without the verb leaves the page its document, with `null`. A
            // refusal of the user and a manager that is gone still fail the read.
            document["origin"] = match client.model_origin(&name) {
                Ok(origin) => origin_json(origin),
                Err(ClientError::Invalid(_) | ClientError::Other(_)) => Value::Null,
                Err(failure) => return Err(failure),
            };
            Ok(Some(document))
        },
        Option::is_some,
    );
    match read.await {
        // Neither file has a section of that name: no model profile, nothing to read.
        Ok((None, _)) => not_found(&id),
        Ok((Some(mut document), names)) => {
            names::put_own_name(&mut document, "model", &names);
            // Each Shadow's instance profile, named as the names give it (STEP 31).
            for shadow in document
                .get_mut("shadows")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                let profile = shadow["profile"].as_str().unwrap_or_default().to_owned();
                let mut named = json!({});
                names::put_name(&mut named, "instance", &profile, &names);
                shadow["profileName"] = named["name"].clone();
            }
            axum::Json(document).into_response()
        }
        Err(failure) => read_failed(&sessions, &session, failure),
    }
}

/// The Shadows of the model profile `model` (STEP 31): one `{profile, id, name}`
/// per entry of each instance profile of `pool` whose `same-as` names it, in the
/// pool's order. The pool is read by [`pool_with_texts`], so a manager that
/// answers no revision with the list still shows them, and a profile deleted
/// between the list and its read is left out.
pub(crate) fn shadows_of_model(pool: &[InstanceProfileInfo], model: &str) -> Vec<Value> {
    pool_shadows(pool, model)
        .into_iter()
        .map(|shadow| {
            json!({
                "profile": shadow.profile,
                "id": shadow.id,
                "name": shadow.name,
                "enabled": shadow.enabled,
            })
        })
        .collect()
}

/// The document of `id` in the two files, the enabled one first: a section in
/// both is the enabled copy, as the list answers the same id. The seven fields
/// the page reads: `id` as the file spells it, the list row's engine pair,
/// `enabled` for the file the section was found in, `values` the section's keys
/// and values as that file's parser reads them (verbatim: no canonicalization
/// and no check, so a model profile the manager would refuse today is one the page can
/// still show), `projectUrl` the section's `; url = ` comment, read by the
/// configurator's reader in `pai-core` (`ini::project_url_of`), empty when the
/// section has none, and `revision` ([`section_revision`]). The eighth,
/// `usedBy`, is empty here: the route fills it with the instance profiles that
/// list the model ([`Client::used_by`]), asking the pool only for a section it
/// found.
fn document(on: &Option<ManagerFile>, off: &Option<ManagerFile>, id: &str) -> Option<Value> {
    for (file, name, enabled) in [(on, MODELS, true), (off, MODELS_DISABLED, false)] {
        let Some(text) = file.as_ref().map(|file| file.text.as_str()) else {
            continue;
        };
        for section in sections(file) {
            if is_global(&section.id) || !section.id.eq_ignore_ascii_case(id) {
                continue;
            }
            return Some(json!({
                "id": section.id,
                "engine": crate::ENGINE_LLAMA_CPP,
                "engineAvailable": true,
                "enabled": enabled,
                "values": section
                    .keys
                    .into_iter()
                    .filter(|(key, _)| !pai_core::profile_ids::is_name_key(key))
                    .map(|(key, value)| (key, json!(value)))
                    .collect::<Map<_, _>>(),
                "projectUrl": ini::project_url_of(&section.comments),
                "revision": section_revision(name, text, &section.id),
                "usedBy": Vec::<Value>::new(),
            }));
        }
    }
    None
}

/// The answer to `GET /api/profiles/model/{id}/model-info`: the layer facts of
/// the model of one model profile (L2 of "Layers, MoE and tensor placement on
/// the web model profile page", `ARCHITECTURE.md`), relayed from the manager's
/// `ModelInfoAs`, asked as the signed-in user on one connect and one call, and
/// answered as [`model_info_document`]. A page read and not a poll: the session
/// gates it and is its principal, and the read moves the idle deadline
/// ([`Sessions::current`]), so a model profile page opened late keeps the
/// sign-in alive.
///
/// The failures are the list's and the section read's ([`read_answer`]) beside
/// one of the model profile reads: the manager's keyed refusal that no model
/// profile is named is answered by [`model_info_refused`] and keeps the session
/// (a typo is not a lost sign-in), 403 `session-not-administrator` ends the
/// session when the manager refuses the signed-in user, 503
/// `client-unavailable` is a manager that is not there or answers later than
/// `timeout`, and 502 `client-other` is anything else, the manager's detail
/// staying out of the body.
pub(crate) async fn model_info(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    id: String,
    query: Option<String>,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    // `?engine=` asks that form's facts (NB7, `ModelInfoOfAs`); without it, today's `ModelInfoAs`.
    let Ok(engine) = crate::model_document::info_engine(query.as_deref()) else {
        return error(StatusCode::BAD_REQUEST, "model-profiles-malformed", &[]);
    };
    let user = identity.user;
    let ask = tokio::task::spawn_blocking(move || -> Result<_, ClientError> {
        let client = connect(Some(user.as_str()))?;
        let reply = match engine {
            Some(engine) => client.model_info_of(&id, engine.name()),
            None => client.model_info(&id),
        };
        Ok(match reply {
            Ok(reply) => Ok(model_info_document(&reply)),
            Err(ClientError::Invalid(refusal)) => Err(model_info_refused(&refusal)),
            Err(failure) => return Err(failure),
        })
    });
    read_answer(
        &sessions,
        &session,
        tokio::time::timeout(timeout, ask).await,
        |answered| match answered {
            Ok(document) => axum::Json(document).into_response(),
            Err(answer) => answer,
        },
    )
}

/// The document of [`model_info`]: `{"model", "info", "reason"}`, the three the
/// manager answers, in camelCase: `model` the path the facts were read from,
/// resolved, `info` one `{"blockCount", "moe", "expertCount", "expertUsed",
/// "tensors", "tensorsTruncated"}` of the GGUF header's own counts and the
/// tensor list (`tensors` rows of `name` and `bytes`, in the manager's order),
/// and `reason` one `{"key", "args"}`, the why of a read that worked with no
/// facts to read. Each is `null` where the manager answered none, so the page
/// has one shape and the bff invents neither a fact nor a reason; the counts and
/// the bytes travel as numbers, `0` included. The list is relayed as the manager
/// cut it: the bff sorts, filters and caps nothing.
fn model_info_document(reply: &ModelInfoReply) -> Value {
    json!({
        "model": reply.model,
        "info": reply
            .info
            .as_ref()
            .map(|facts| {
                json!({
                    "blockCount": facts.block_count,
                    "moe": facts.moe,
                    "expertCount": facts.expert_count,
                    "expertUsed": facts.expert_used,
                    "mtpHeads": facts.mtp_heads,
                    "tensors": facts
                        .tensors
                        .iter()
                        .map(|row| json!({"name": row.name, "bytes": row.bytes}))
                        .collect::<Vec<_>>(),
                    "tensorsTruncated": facts.tensors_truncated,
                    "architecture": facts.architecture,
                    "architectureKnown": facts.architecture_known,
                })
            })
            .unwrap_or(Value::Null),
        "reason": reply
            .reason
            .as_ref()
            .map(|reason| json!({ "key": reason.key, "args": reason.args }))
            .unwrap_or(Value::Null),
    })
}

/// The answer to one of the manager's keyed refusals of a model info read: its
/// key and its values as the page's answer, 404 for `no-model-profile-named`
/// (the section read's own answer for a name no file holds, [`not_found`]) and
/// 422 for any other check the manager runs, [`refused`] answering the same way.
/// The session lives on: a refusal of a NAME is
/// not a refusal of the signed-in user.
fn model_info_refused(refusal: &checks::Refusal) -> Response {
    let args = refusal
        .values
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    keyed(
        if refusal.key == "no-model-profile-named" {
            StatusCode::NOT_FOUND
        } else {
            StatusCode::UNPROCESSABLE_ENTITY
        },
        refusal.key,
        &args,
    )
}

/// A keyed answer: `{"key", "args"}` at `status`.
fn keyed(status: StatusCode, key: &str, args: &[&str]) -> Response {
    (status, axum::Json(json!({ "key": key, "args": args }))).into_response()
}

/// A section's revision: the SHA-256 in lowercase hex of the file's name, a
/// newline, and the section's own text as the file holds it: from its header
/// through its last non-blank line, WITHOUT that last line's own ending (`\n`,
/// `\r\n` or a lone `\r`). The endings BETWEEN the lines are the file's.
///
/// Unkeyed, so it is the same in every bff process: a restart leaves an open page
/// current (defect 19d, ARCHITECTURE.md "Revisions that do not go stale on their
/// own", (a)). A revision is a function of the section's text alone, which the
/// signed-in user reads through the manager anyway.
///
/// The file's name is in it, so the same text in the other file, the model profile
/// switched off, is another model profile to the page. The section's text alone is in
/// it, keys, values and comments in the file's spelling and order: a neighbour
/// added to the file leaves it where it was, and a key added to the section
/// moves it at once. The blank lines and the last line's ending are cut because
/// they belong to no section: a file whose last section has no final break, the
/// same file with that break added, and that file with a section appended below,
/// all are the same model profile to the page.
pub(crate) fn section_revision(file: &str, text: &str, id: &str) -> String {
    sha256_hex(format!("{file}\n{}", section_body(text, id)).as_bytes())
}

/// The text of section `id` of `text` a revision covers ([`section_revision`]): from its header
/// through its last non-blank line, without that line's own ending; empty when there is none.
pub(crate) fn section_body(text: &str, id: &str) -> String {
    let section = ini::text::section_text(text, id).unwrap_or_default();
    let mut end = section.len();
    for line in section.split_inclusive('\n').rev() {
        if !line.trim_end().is_empty() {
            break;
        }
        end -= line.len();
    }
    let body = &section[..end];
    let body = body.strip_suffix("\r\n").unwrap_or(body);
    let body = body.strip_suffix('\n').unwrap_or(body);
    let body = body.strip_suffix('\r').unwrap_or(body);
    body.to_string()
}

/// The section a save starts from: the file that holds it, the text of that
/// file as the manager read it (the compare and swap expects it), with the
/// connect made for the signed-in user, reused for the write and for the model
/// file listing the save checks a `model` against. `NotFound` when neither
/// model profile file has a section of that name.
enum Read {
    Found {
        client: Arc<Client>,
        file: String,
        text: String,
    },
    NotFound,
}

/// The file that holds the section `id`, read as the signed-in user over one
/// connect: `models.ini` first, so a section in both files is the enabled one,
/// as the list and the section read answer the same id. A file the manager says
/// is not there holds nothing, and llama-server's global `[*]` is not a model profile.
fn read_section(connect: &Connect, user: &str, id: &str) -> Result<Read, ClientError> {
    let client = connect(Some(user))?;
    let on = client.read_file(MODELS)?.map(|file| file.text);
    let found_on =
        !is_global(id) && ini::text::section_text(on.as_deref().unwrap_or(""), id).is_some();
    let (file, text) = if found_on {
        // The section is in the file llama-server reads: that is the one the
        // save edits, and the disabled file is never opened for it.
        (MODELS.to_string(), on.unwrap_or_default())
    } else {
        let off = client.read_file(MODELS_DISABLED)?.map(|file| file.text);
        let Some(off) = off else {
            return Ok(Read::NotFound);
        };
        if is_global(id) || ini::text::section_text(&off, id).is_none() {
            return Ok(Read::NotFound);
        }
        (MODELS_DISABLED.to_string(), off)
    };
    Ok(Read::Found {
        client: Arc::new(client),
        file,
        text,
    })
}

/// The three keys of the model source of the section `id` of `text`, as
/// `ini::parse_sections` reads them, in the order of the source rule: the model
/// file, the repository, the file inside it. `None` is a key the section does
/// not carry. A key the body sets is never blank (`parse_body` refuses an empty
/// value), so a key that is there names a source.
fn source_of(text: &str, id: &str) -> (Option<String>, Option<String>, Option<String>) {
    let section = ini::text::section_text(text, id).unwrap_or_default();
    let keys = ini::parse_sections(&section)
        .into_iter()
        .next()
        .map(|section| section.keys)
        .unwrap_or_default();
    (
        keys.get("model").cloned(),
        keys.get("hf-repo").cloned(),
        keys.get("hf-file").cloned(),
    )
}

/// One key of the section `id` of `text`, as `ini::parse_sections` reads it.
fn file_key_of(text: &str, id: &str, key: &str) -> Option<String> {
    let section = ini::text::section_text(text, id).unwrap_or_default();
    ini::parse_sections(&section)
        .into_iter()
        .next()
        .and_then(|section| section.keys.get(key).cloned())
}

/// The node's model files, as the manager walks its one models folder, asked in
/// a save over the connect its section was read with (slice M3b of "Choosing the
/// model file on the web"): the paths the picker offers, the only ones a changed
/// `model` may name. A manager that refuses the signed-in user, is gone, or
/// answers later than `timeout` is answered as every other read of the save is:
/// the answer is in `Err`, boxed, as the other routes of this crate box it.
async fn list_models(
    sessions: &Arc<Sessions>,
    session: &str,
    client: Arc<Client>,
    timeout: Duration,
) -> Result<(String, Vec<String>), Box<Response>> {
    let ask = tokio::task::spawn_blocking(move || client.model_files());
    let reply = match tokio::time::timeout(timeout, ask).await {
        Err(_elapsed) => {
            return Err(Box::new(error(
                StatusCode::SERVICE_UNAVAILABLE,
                "client-unavailable",
                &[],
            )))
        }
        Ok(Err(_join)) => {
            return Err(Box::new(error(
                StatusCode::BAD_GATEWAY,
                "client-other",
                &[],
            )))
        }
        Ok(Ok(Err(failure))) => {
            return Err(Box::new(switch_failure(sessions, session, failure, false)))
        }
        Ok(Ok(Ok(reply))) => reply,
    };
    Ok((
        reply.dir,
        reply.files.into_iter().map(|row| row.path).collect(),
    ))
}

/// `PUT /api/profiles/model/{id}`: the save of one model profile, as the signed-in user. The
/// body is the object [`parse_body`] reads, the answer is exactly `{"revision",
/// "running", "notConverged"}`: `revision` the revision of the section as it now
/// stands in the file, so the card can go on editing, and the manager's own
/// answer of its write, the affected answer the instance's writes answer too
/// ([`crate::instance_pool::save_answer`]): `running` the instances the write
/// left running, `notConverged` the instances it did not leave fitted, each with
/// the manager's key. The bff lists no instance and asks no state of its own.
/// The session is read first, so with no session the manager is not
/// even connected to (401), and only a signed-in request sees a body over
/// `origin::MAX_BODY` refused by the extractor with a 413 (as the boot write).
///
/// The session and the body answer first, so a body nothing can be made of (400
/// `model-profiles-malformed`, bytes of another content type included: [`json_body`]
/// is the gate, as the server save's) and a value no check
/// allows (422, [`field_of`]) reach no manager. The file is read next: a name
/// no file holds, and llama-server's global `[*]`, are 404 `no-model-profile-named`
/// ([`not_found`]) with nothing written.
/// The section's revision ([`section_revision`]) is then compared with the one
/// the body carries: a card that started from an older text is 409
/// `model-profile-changed-elsewhere` with nothing written, and a body that asks for the
/// text the file already holds answers 200 and writes nothing.
///
/// The model source is checked on the section as the save leaves it (slice M3b
/// of "Choosing the model file on the web"): exactly one of `model` and
/// `hf-repo`, `hf-file` only beside a repo, else 422 `model-profile-bad-source`
/// marking `model`. A `model` the body changed is a path the manager's walk of
/// the engine's models folder names ([`list_models`], asked in this save), as
/// are a changed `mmproj` and `model-draft` file. The download keys (`hf-repo`,
/// `hf-file`, `hf-repo-draft`, `mmproj-url`) are not judged here and Hugging
/// Face is asked for nothing: the manager's `model-profile-download-key`
/// refusal reaches the caller as the usual 422 ([`field_of`]). A cleared
/// `mmproj-url` takes the `mmproj` beside it. Every refusal of the bff answers
/// before the write is asked, so the file keeps the source it had.
///
/// The write is the compare and swap, expecting the text this request read, so
/// the file is never changed under a card that read it earlier. When the file
/// moved in between, the save reads it once more and checks the section's
/// revision on the fresh text: the same, the edits are applied to that text and
/// checked and written again; another, 409 `model-profile-changed-elsewhere`. A
/// second refusal of the compare is that same 409. Neither refused compare wrote
/// anything, and the retry is inside the same write limit. The manager's
/// check of the section is 422 ([`field_of`]). A refusal of the signed-in user,
/// at the connect, the read or the write, is 403 and ends that session; the
/// other answers keep it ([`switch_failure`]).
///
/// The two limits are the server save's ([`crate::server::save`], the same
/// [`WriteState`]): the reads answer within `timeout` and a time limit that runs
/// out while no write was asked is 503 `client-unavailable`; from the moment a
/// write was sent its outcome is unknown, and the answer is 504
/// `client-timeout`, within `write_timeout`. The retry's re-read (on `Changed`)
/// is bounded by what is left of `write_timeout`, so it answers 503 at that
/// limit when it runs out, never at the read's own `timeout`. A write only
/// starts while the answer is still wanted, so a task left behind by a deadline
/// writes nothing.
/// Once the write landed the model profile is the one the body asked for, so a limit
/// that runs out on the answer that follows is the 200 with the manager's
/// answer empty: the safe answer for an answer the bff never got. A
/// body that changes nothing has no write to ask, so the state is settled as
/// done before the instances' state is asked, and a limit that runs out there
/// is that same 200, never the 503 that tells the page an edit was lost while
/// the file is the one the body asked for.
///
/// The save is handed both limits, where the server save is handed the longer
/// one alone: its reads answer within `timeout`, as every other read does.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn save(
    connect: Connect,
    timeout: Duration,
    write_timeout: Duration,
    versions_dir: Vec<std::path::PathBuf>,
    sessions: Arc<Sessions>,
    id: String,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let body = match body {
        Ok(body) => body,
        Err(rejection) => return body_refusal(&rejection, "model-profiles-malformed"),
    };
    let Some(body) = json_body(&headers, &body) else {
        return error(StatusCode::BAD_REQUEST, "model-profiles-malformed", &[]);
    };
    // A profile Strata's pool holds is saved to Strata's file (98c.B1), on a node
    // with Strata installed.
    let strata_on = strata_profiles::listed(&crate::node::installed_engines(versions_dir).await);
    if strata_on {
        if let Some(answer) = save_strata(
            connect.clone(),
            write_timeout,
            sessions.clone(),
            session.clone(),
            id.clone(),
            identity.user.clone(),
            body.clone(),
        )
        .await
        {
            return answer;
        }
    }
    let (sent, edits) = match parse_body(&body) {
        Ok(pair) => pair,
        Err(BodyError::Malformed) => {
            return error(StatusCode::BAD_REQUEST, "model-profiles-malformed", &[])
        }
        Err(BodyError::Refused { key, args, field }) => return refused(&key, &args, Some(&field)),
    };
    let user = identity.user;
    let started = Instant::now();
    let mut found = match read_within(&connect, &user, &id, timeout, &sessions, &session).await {
        Ok(found) => found,
        Err(answer) => return *answer,
    };
    let mut retried = false;
    loop {
        let Read::Found { client, file, text } = found else {
            return not_found(&id);
        };
        if section_revision(&file, &text, &id) != sent {
            return error(StatusCode::CONFLICT, "model-profile-changed-elsewhere", &[]);
        }
        let new_text = match source_checks(
            &sessions,
            &session,
            Arc::clone(&client),
            timeout,
            &text,
            &id,
            &edits,
        )
        .await
        {
            Ok(new_text) => new_text,
            Err(answer) => return *answer,
        };
        let written = section_revision(&file, &new_text, &id);
        let changed = new_text != text;
        let state = Arc::new(WriteState::new());
        let mine = state.clone();
        let ask = tokio::task::spawn_blocking(move || -> Result<Affected, ClientError> {
            let touched = if changed {
                if !mine.may_write() {
                    return Ok(Affected::default());
                }
                let touched = client.write_file_if(&file, &new_text, &text)?;
                mine.landed();
                touched
            } else {
                // Nothing to write, the text the body asked for is the text the
                // file holds: the save is settled there, so a limit that runs out
                // on what follows finds it done, as a write that landed does. The
                // manager answered no write, so it names no instance.
                mine.nothing_to_write();
                Affected::default()
            };
            // The write's own answer is all the save reports: the instances the
            // write left running, and the ones it could not bring round, are the
            // manager's knowledge, carried by its answer of the write (IP4e).
            Ok(touched)
        });
        let left = write_timeout.saturating_sub(started.elapsed());
        return match tokio::time::timeout(left, ask).await {
            Ok(Ok(Ok(touched))) => saved(&written, &touched),
            Ok(Ok(Err(ClientError::Changed))) if !retried => {
                // The compare found the file moved. Nothing was written, so the
                // save reads the file once more and checks its own section again
                // (the revision check at the top of the loop); a second `Changed`
                // is the answer below.
                retried = true;
                found = match read_within(
                    &connect,
                    &user,
                    &id,
                    write_timeout.saturating_sub(started.elapsed()),
                    &sessions,
                    &session,
                )
                .await
                {
                    Ok(fresh) => fresh,
                    Err(answer) => return *answer,
                };
                continue;
            }
            Ok(Ok(Err(failure))) => switch_failure(&sessions, &session, failure, state.sent()),
            Ok(Err(_join)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
            // A write never asked leaves the file the one that was read (503); a
            // write asked has an unknown outcome (504). A write that landed, or a
            // body that asked for the text the file already holds, leaves the model
            // profile the one the body asked for: only the manager's answer stayed
            // unknown, so the save names no instance.
            Err(_elapsed) => {
                timeout_answer(state.timed_out(), saved(&written, &Affected::default()))
            }
        };
    }
}

/// The body's `edits` applied to the section `id` of `text`, the llama.cpp file that holds it,
/// once the model source as the save leaves it passes (slice M3b): exactly one of `model` and
/// `hf-repo`, `hf-file` only beside a repo, else 422 `model-profile-bad-source`; each file key
/// the body changed a path the manager's one walk of the models folder names ([`list_models`]),
/// else 422 `model-profile-model-not-listed`. A cleared `mmproj-url` takes the `mmproj` beside
/// it, unless the body set one. The refusal is in `Err`, boxed.
pub(crate) async fn source_checks(
    sessions: &Arc<Sessions>,
    session: &str,
    client: Arc<Client>,
    timeout: Duration,
    text: &str,
    id: &str,
    edits: &Edits,
) -> Result<String, Box<Response>> {
    let new_text = apply(edits, text, id);
    let (src_model, src_repo, src_file) = source_of(&new_text, id);
    let (was_model, _, _) = source_of(text, id);
    if usize::from(src_model.is_some()) + usize::from(src_repo.is_some()) != 1
        || (src_file.is_some() && src_repo.is_none())
    {
        return Err(Box::new(refused(
            "model-profile-bad-source",
            &[id.to_string()],
            Some("model"),
        )));
    }
    // The file keys the body changed, each a path the manager's one walk names.
    // A repo draft's file is no node path. The download keys (`hf-repo`,
    // `hf-file`, `hf-repo-draft`, `mmproj-url`) are the manager's to refuse.
    let mut files: Vec<(&str, String)> = Vec::new();
    if src_model != was_model {
        if let Some(path) = src_model {
            files.push(("model", path));
        }
    }
    for key in ["mmproj", "model-draft"] {
        if key == "model-draft" && file_key_of(&new_text, id, "hf-repo-draft").is_some() {
            continue;
        }
        let now = file_key_of(&new_text, id, key);
        if now != file_key_of(text, id, key) {
            if let Some(path) = now {
                files.push((key, path));
            }
        }
    }
    if !files.is_empty() {
        let (_, listed) = list_models(sessions, session, client, timeout).await?;
        for (key, path) in files {
            if !listed.contains(&path) {
                return Err(Box::new(refused(
                    "model-profile-model-not-listed",
                    &[path],
                    Some(key),
                )));
            }
        }
    }
    // A cleared projector URL takes the `mmproj` the node wrote beside it,
    // unless the body set one.
    let mut bound: Edits = Vec::new();
    if file_key_of(&new_text, id, "mmproj-url").is_none()
        && file_key_of(text, id, "mmproj-url").is_some()
        && !edits.iter().any(|(key, _)| key == "mmproj")
    {
        bound.push(("mmproj".to_string(), None));
    }
    Ok(apply(&bound, &new_text, id))
}

/// The section's read for a save, within `timeout`: the answer of the failure
/// when there is none to read (`switch_failure`, as the first read answers it).
async fn read_within(
    connect: &Connect,
    user: &str,
    id: &str,
    timeout: Duration,
    sessions: &Arc<Sessions>,
    session: &str,
) -> Result<Read, Box<Response>> {
    let (connect, user, name) = (connect.clone(), user.to_string(), id.to_string());
    let ask = tokio::task::spawn_blocking(move || read_section(&connect, &user, &name));
    match tokio::time::timeout(timeout, ask).await {
        Err(_elapsed) => Err(Box::new(error(
            StatusCode::SERVICE_UNAVAILABLE,
            "client-unavailable",
            &[],
        ))),
        Ok(Err(_join)) => Err(Box::new(error(
            StatusCode::BAD_GATEWAY,
            "client-other",
            &[],
        ))),
        Ok(Ok(Err(failure))) => Err(Box::new(switch_failure(sessions, session, failure, false))),
        Ok(Ok(Ok(found))) => Ok(found),
    }
}

/// The 200 of a save: exactly `{"revision", "running", "notConverged"}`, the
/// section's revision as the file now holds it, beside the manager's own answer
/// of its write (the affected answer, as the instance's writes answer it).
fn saved(revision: &str, touched: &Affected) -> Response {
    (
        StatusCode::OK,
        axum::Json(crate::instance_pool::save_answer(revision, touched)),
    )
        .into_response()
}

/// The text of Strata's model pool, `None` when the manager has no such file (a
/// node with no Strata). A name the manager refuses reads as no file too.
pub(crate) fn strata_pool(client: &dyn ManagerClient) -> Result<Option<ManagerFile>, ClientError> {
    match client.read_file(strata_profiles::MODELS) {
        Err(ClientError::BadFileName) => Ok(None),
        other => other,
    }
}

/// The save of a profile Strata's pool holds (98c.B1): the section is read from
/// `strata/models.ini`, checked against the revision the page sent, its keys
/// judged by [`strata_profiles::model_text`] before anything is written, and
/// written compare-and-swap. `None` when the pool does not hold the profile: the
/// llama.cpp save runs.
async fn save_strata(
    connect: Connect,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    session: String,
    id: String,
    user: String,
    body: Value,
) -> Option<Response> {
    let sent = body.get("revision").and_then(Value::as_str)?.to_string();
    let answered = Arc::new(Mutex::new(String::new()));
    let landed_as = answered.clone();
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let ask = tokio::task::spawn_blocking(move || -> Result<Option<Affected>, ClientError> {
        let client = connect(Some(user.as_str()))?;
        let Some(pool) = strata_pool(&*client)?.filter(|f| strata_profiles::holds(&f.text, &id))
        else {
            return Ok(None);
        };
        if section_revision(strata_profiles::MODELS, &pool.text, &id) != sent {
            return Err(ClientError::Changed);
        }
        let Some(values) = strata_profiles::body_values(&body) else {
            return Err(ClientError::Invalid(pai_core::checks::Refusal {
                key: "model-profiles-malformed",
                values: Vec::new(),
            }));
        };
        let text =
            strata_profiles::model_text(&pool.text, &id, &values).map_err(ClientError::Invalid)?;
        // A body that changes nothing has no write to ask, as llama.cpp's save (98c).
        if text == pool.text {
            *landed_as.lock().unwrap_or_else(|e| e.into_inner()) =
                section_revision(strata_profiles::MODELS, &text, &id);
            mine.nothing_to_write();
            return Ok(Some(Affected::default()));
        }
        if !mine.may_write() {
            return Ok(Some(Affected::default()));
        }
        *landed_as.lock().unwrap_or_else(|e| e.into_inner()) =
            section_revision(strata_profiles::MODELS, &text, &id);
        let touched = client.write_file_if(strata_profiles::MODELS, &text, &pool.text)?;
        mine.landed();
        Ok(Some(touched))
    });
    let answer = match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(None))) => return None,
        Ok(Ok(Ok(Some(touched)))) => saved(&names::answered(&answered), &touched),
        Ok(Ok(Err(ClientError::Invalid(refusal)))) if refusal.key == "model-profiles-malformed" => {
            error(StatusCode::BAD_REQUEST, "model-profiles-malformed", &[])
        }
        Ok(Ok(Err(failure))) => switch_failure(&sessions, &session, failure, state.sent()),
        Err(_) => timeout_answer(
            state.timed_out(),
            saved(&names::answered(&answered), &Affected::default()),
        ),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    };
    Some(answer)
}

/// Why [`parse_body`] refuses the body of `PUT /api/profiles/model/{id}`: the two
/// answers the save gives before it reads a file, as the server save's
/// [`crate::server::BodyAnswer`] answers them.
pub(crate) enum BodyError {
    /// The body is not a model profile save at all: 400 `model-profiles-malformed`.
    Malformed,
    /// A value was refused: 422 `{key, args, field}`, the check's key and
    /// values, and the INI key the form marks (the table of one rule per key).
    Refused {
        key: String,
        args: Vec<String>,
        field: String,
    },
}

/// The edits of a body, one per key of its `values` map: a `None` value is the
/// key to remove. [`parse_body`] hands them sorted by key: the map's own order
/// is not one every build can rely on (a `BTreeMap`, so sorted by key, while
/// serde_json's `preserve_order` is off, and insertion-ordered once the
/// workspace turns it on through `pai-app`), and the bytes written must not
/// depend on it. A key the body lists twice is one edit, at its last value.
pub(crate) type Edits = Vec<(String, Option<String>)>;

/// The whole answer of a body read on its own, the file's text handed in: the
/// new text of the file and the revision the body carried, or one of
/// [`BodyError`]'s refusals. The route answers through [`parse_body`] and
/// [`apply`], with the file read between the two; this is the shape the body's
/// own tests in `src/tests/model_profile_body.rs` read.
#[cfg(test)]
#[derive(Debug)]
pub(crate) enum ModelProfileBodyAnswer {
    /// The new text of the model profile file, and the revision the body carried: the
    /// save goes to the file that still holds it, and a body that changed the
    /// revision of the card is not written at all.
    Text { text: String, revision: String },
    /// The body is not a model profile save at all: 400 `model-profiles-malformed`.
    Malformed,
    /// A value was refused: 422 `{key, args, field}`, the check's key and
    /// values, and the INI key the form marks (the table of one rule per key).
    Refused {
        key: String,
        args: Vec<String>,
        field: String,
    },
}

/// The body of `PUT /api/profiles/model/{id}`, applied to `file_text`, the text of the
/// model profile file that holds the section named by `id`: the object
/// `{"revision": <the revision of the card the edit started from>, "values":
/// {"<key>": <value>, ...}}`, a `null` value removing that key. The checks of
/// [`parse_body`] answer first, then [`apply`] writes the edits: every check
/// answers before the first edit is applied, so a refused body writes nothing.
///
/// The save calls [`parse_body`] and [`apply`] with the file's text in between,
/// so a body nothing can be made of is answered before a model profile file is read.
/// This is the whole of it, the tests' entry to it: it is built only under
/// `cfg(test)`, because no route calls it, only the body's own tests in
/// `src/tests/model_profile_body.rs` do.
#[cfg(test)]
pub(crate) fn body_to_text(body: &[u8], file_text: &str, id: &str) -> ModelProfileBodyAnswer {
    let Ok(body) = serde_json::from_slice::<Value>(body) else {
        return ModelProfileBodyAnswer::Malformed;
    };
    match parse_body(&body) {
        Ok((revision, edits)) => ModelProfileBodyAnswer::Text {
            text: apply(&edits, file_text, id),
            revision,
        },
        Err(BodyError::Malformed) => ModelProfileBodyAnswer::Malformed,
        Err(BodyError::Refused { key, args, field }) => {
            ModelProfileBodyAnswer::Refused { key, args, field }
        }
    }
}

/// The two keys the save takes with a JSON null only, the null removing the key
/// from the file: a value of any other kind for one of them is a 400. They stay
/// out of `checks::WEB_MODEL_PROFILE_KEYS`, the list `pai-core` pins.
const NULL_ONLY_KEYS: [&str; 2] = ["model-url", "docker-repo"];

/// The body of `PUT /api/profiles/model/{id}`, read and checked, the file it edits
/// looked at nowhere: the revision it carries and its edits, sorted by key
/// ([`Edits`]) whatever the order the body's `values` map came in.
///
/// Every key of `values` must be in `checks::WEB_MODEL_PROFILE_KEYS` (the list lives in
/// `pai-core`, pinned against `pai-app` `model_profiles::render_section`; this crate
/// keeps no copy of it) or one of [`NULL_ONLY_KEYS`], matched in the exact spelling
/// of the lists: a key in another letter case is as unknown as a name no reader
/// knows, because llama-server knows a key only in its own case. A
/// [`NULL_ONLY_KEYS`] key takes a JSON null and nothing else. Every set value is a string
/// that is not empty after trimming spaces and tabs, holds no control character
/// other than a tab, and starts and ends with a space the reader keeps: the
/// parser (`pai_core::ini`) reads a value with `str::trim`, which knows every
/// Unicode space, so a value that starts or ends with one beyond a space or a
/// tab would be read back shorter than it went. Every set value goes through
/// the configurator's `checks::comment_markers` for its key, a device list
/// included: the manager's device rule runs on the value the reader cuts at the
/// first marker, so a marker never reaches it, and the web's value would reload
/// in the file as less than what went. 422
/// `comment-markers` listing every key whose value holds a marker, with the
/// field the first of them. A value is written trimmed.
pub(crate) fn parse_body(body: &Value) -> Result<(String, Edits), BodyError> {
    // The shape: `{revision: string, values: object}`. The revision is only
    // carried through: this function answers no 409, the save that reads the
    // file back before it writes is the one that refuses a stale edit.
    let Some(revision) = body.get("revision").and_then(Value::as_str) else {
        return Err(BodyError::Malformed);
    };
    let Some(values) = body.get("values").and_then(Value::as_object) else {
        return Err(BodyError::Malformed);
    };
    // The keys first: one name the web may not write refuses the whole body.
    if !values.keys().all(|key| {
        checks::WEB_MODEL_PROFILE_KEYS.contains(&key.as_str())
            || NULL_ONLY_KEYS.contains(&key.as_str())
    }) {
        return Err(BodyError::Malformed);
    }
    // The values, read in full before one byte is written: a string is the text
    // to write, trimmed of the spaces and tabs no reader keeps, a `null` the key
    // to remove, and nothing else is a value at all. A control character ends
    // the line in the file, so a value holds none of them beyond a tab.
    let mut edits: Edits = Vec::with_capacity(values.len());
    let mut markers: Vec<String> = Vec::new();
    for (key, value) in values {
        // A null-only key takes the null and nothing else: a string for one of
        // them is no removal, so it is as malformed as an unknown key.
        if NULL_ONLY_KEYS.contains(&key.as_str()) && !value.is_null() {
            return Err(BodyError::Malformed);
        }
        match value {
            Value::Null => edits.push((key.clone(), None)),
            Value::String(text) => {
                let text = text.trim_matches([' ', '\t']);
                // A Unicode space beyond a space or a tab at one of the ends:
                // the writer keeps that byte in the file, while the parser's
                // `str::trim` reads the value without it, so the value would
                // come back shorter than it went.
                let space_at_end = |c: char| c.is_whitespace() && c != ' ' && c != '\t';
                if text.is_empty()
                    || text.chars().any(|c| c.is_control() && c != '\t')
                    || text.starts_with(space_at_end)
                    || text.ends_with(space_at_end)
                {
                    return Err(BodyError::Malformed);
                }
                // `;` and `#` end a value for every reader of the file, so a
                // value holding one reloads as less than what was written. A
                // device list is no exception ("As built" (a) of the GPU
                // distribution design): the manager's `checks::device_list`
                // judges the value the reader cuts at the first marker, so it
                // never sees one, and the refusal that names an entry is the
                // one about the entry's shape.
                if checks::comment_markers(key, text).is_err() {
                    markers.push(key.clone());
                }
                edits.push((key.clone(), Some(text.to_string())));
            }
            _ => return Err(BodyError::Malformed),
        }
    }
    if !markers.is_empty() {
        markers.sort();
        let field = markers.first().cloned().unwrap_or_default();
        return Err(BodyError::Refused {
            key: "comment-markers".to_string(),
            args: markers,
            field,
        });
    }
    // The edits go to the file sorted by key, so the text `apply` writes is the
    // same whatever order the body's `values` map came in ([`Edits`]).
    edits.sort_by(|a, b| a.0.cmp(&b.0));
    Ok((revision.to_string(), edits))
}

/// The edits of a body, applied to `file_text`: they go to the section named by
/// `id`, and to no other, in the key's own spelling and the section matched in
/// any letter case: `pai_core::ini::text::set_key` for a string (a line that
/// spells the key as given and already holds the value is left byte for byte, a
/// line that does not is rewritten whole, and a key the section holds twice is
/// collapsed onto the first occurrence) and `text::remove_key` for a `null`.
pub(crate) fn apply(edits: &Edits, file_text: &str, id: &str) -> String {
    let mut text = file_text.to_string();
    for (key, value) in edits {
        text = match value {
            Some(value) => ini::text::set_key(&text, id, key, value),
            None => ini::text::remove_key(&text, id, key),
        };
    }
    text
}

#[cfg(test)]
#[path = "model_profiles_tests.rs"]
mod tests;
