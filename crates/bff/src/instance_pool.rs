//! The instance profile pool: `GET`/`POST /api/profiles/instance`,
//! `GET`/`DELETE /api/profiles/instance/{p}`, `PUT .../{p}/server`,
//! `POST .../{p}/models` and `GET`/`PUT`/`DELETE .../{p}/models/{m}`
//! (`ARCHITECTURE.md` IP4, copied by `fe/briefs/api-contract.md`).
//!
//! The name of a profile is `PUT .../{p}/name` `{"name"}` (V1bc), and a create
//! by name, `POST /api/profiles/instance` with `name` and no `id`, answers the
//! id the manager drew.
//!
//! One instance profile is one `[<p>]` section of `instance-profiles.ini`, with
//! one `[<p>/<m>]` entry per model profile it is given. The file is the
//! manager's: every read and every write here is one of the manager's `As`
//! methods asked as the signed-in user, so the manager checks their membership
//! of `pai` at every call and a refusal is 403 `session-not-administrator`,
//! ending that session. Nothing here reads a file: the page's entry key counts
//! and the profile's revision come from the pool text `GetInstanceProfile`
//! answers, read with `pai_core::instance_profiles::parse`.
//!
//! `usedBy`, on the list's rows and on the page, is computed by the bff from
//! the instance rows' `instanceProfile` ([`used_by`]): no verb answers it, and
//! `Instances()` answers to any caller, so the row read rides the same connect
//! as the pool's read.
//!
//! Every write that re-renders answers the affected answer, read off the
//! manager's `Affected`: `{"running": [<instance id>], "notConverged":
//! [{"instance", "key", "args"}]}`, the running instances the write left
//! drifting from the pair they launched with and the instances it leaves not
//! yet fitted. The create answers 201 `{"id"}` (no instance runs a new profile,
//! so it renders nowhere) and the profile removal 204. The create takes ONE
//! source: `server` names the engine's server profile for the new section,
//! `from` copies an existing profile, section and entries, with one verb
//! (brief 26 CP.0); the pair is 422 `instance-profile-bad-source` and asks the
//! manager nothing.
//!
//! Only the entry's save carries a revision on the wire: [`revision`], a
//! SHA-256 hex of the profile's OWN sections, so an edit of another profile
//! leaves it alone. The save reads the pool text, looks the profile and its
//! entry up in it (a missing one is the read's own 404, with no write asked),
//! compares the hash it was sent (a stale one is 409 `stale-revision`, with no
//! write asked), hands the manager the text it read, so the manager's own
//! compare closes the window between the read and the write, and answers the
//! NEW hash, hashed from the text the write leaves as the manager left it, so
//! a second save needs no re-read.
//!
//! The writes are bound by `write_timeout`, the reads by `timeout`, and a write
//! answers 503 `client-unavailable` while its call was never handed over the
//! manager and 504 `client-timeout` once it was sent, its outcome unknown (as
//! on the server profile pool, `server_profiles.rs`).
//!
//! Every failure is `{"key": <key>, "args": [...]}`, with `field` for the
//! refusals of a body's value, never the manager's detail. Most of the keys are
//! the manager's own; the five the contract renames are mapped by
//! [`write_failure`] ([`refused_of`]). A body nothing can be made of
//! is 400 `instance-profile-malformed`, and the entry save's body is 400
//! `model-profiles-malformed` for bytes and 422 `model-profiles-malformed` when
//! it carries no revision.

use crate::model_profiles::not_administrator;
use crate::names;
use crate::origin::body_refusal;
use crate::server::{sha256_hex, timeout_answer, TimedOut, WriteState};
use crate::session::{error, json_body, Sessions};
use crate::strata_profiles;
use crate::Connect;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Router;
use pai_core::checks::Refusal;
use pai_core::client::{Affected, ClientError, InstanceInfo, InstanceProfileInfo, ManagerClient};
use pai_core::instance_profiles::{self, Entry, Profile};
use pai_core::strata_cfg;
use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The pool's routes, over the same seams as the server profile pool's: the
/// list and the create, the page, the removal, the server switch, the entry
/// add, read, save and removal. A body is capped by the one layer in front of
/// the whole router (`lib.rs`).
pub(crate) fn routes(
    connect: Connect,
    timeout: Duration,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    versions_dir: Vec<std::path::PathBuf>,
) -> Router {
    let list = {
        let (connect, sessions, versions_dir) =
            (connect.clone(), sessions.clone(), versions_dir.clone());
        move |headers: HeaderMap| {
            list(
                connect.clone(),
                timeout,
                sessions.clone(),
                versions_dir.clone(),
                headers,
            )
        }
    };
    let create = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap, body: Result<Bytes, BytesRejection>| {
            create(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                headers,
                body,
            )
        }
    };
    let page = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>, headers: HeaderMap| {
            page(connect.clone(), timeout, sessions.clone(), id, headers)
        }
    };
    let remove = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>, headers: HeaderMap| {
            remove(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                id,
                headers,
            )
        }
    };
    let set_server = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>, headers: HeaderMap, body: Result<Bytes, BytesRejection>| {
            set_server(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                id,
                headers,
                body,
            )
        }
    };
    let add_model = {
        let (connect, sessions, versions_dir) =
            (connect.clone(), sessions.clone(), versions_dir.clone());
        move |Path(id): Path<String>, headers: HeaderMap, body: Result<Bytes, BytesRejection>| {
            add_model(
                connect.clone(),
                write_timeout,
                versions_dir.clone(),
                sessions.clone(),
                id,
                headers,
                body,
            )
        }
    };
    let entry = {
        let (connect, sessions, versions_dir) =
            (connect.clone(), sessions.clone(), versions_dir.clone());
        move |Path((id, model)): Path<(String, String)>, headers: HeaderMap| {
            entry(
                connect.clone(),
                timeout,
                versions_dir.clone(),
                sessions.clone(),
                id,
                model,
                headers,
            )
        }
    };
    let save_entry = {
        let (connect, sessions, versions_dir) =
            (connect.clone(), sessions.clone(), versions_dir.clone());
        move |Path((id, model)): Path<(String, String)>,
              headers: HeaderMap,
              body: Result<Bytes, BytesRejection>| {
            save_entry(
                connect.clone(),
                write_timeout,
                versions_dir.clone(),
                sessions.clone(),
                id,
                model,
                headers,
                body,
            )
        }
    };
    let delete_entry = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path((id, model)): Path<(String, String)>, headers: HeaderMap| {
            delete_entry(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                id,
                model,
                headers,
            )
        }
    };
    let rename = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>, headers: HeaderMap, body: Result<Bytes, BytesRejection>| {
            rename(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                id,
                headers,
                body,
            )
        }
    };
    let switch_entry = {
        let (connect, sessions, versions_dir) =
            (connect.clone(), sessions.clone(), versions_dir.clone());
        move |Path((id, model)): Path<(String, String)>,
              headers: HeaderMap,
              body: Result<Bytes, BytesRejection>| {
            switch_entry(
                connect.clone(),
                write_timeout,
                versions_dir.clone(),
                sessions.clone(),
                id,
                model,
                headers,
                body,
            )
        }
    };
    Router::new()
        .route(
            "/api/profiles/instance",
            axum::routing::get(list).post(create),
        )
        .route(
            "/api/profiles/instance/{p}",
            axum::routing::get(page).delete(remove),
        )
        .route(
            "/api/profiles/instance/{p}/name",
            axum::routing::put(rename),
        )
        .route(
            "/api/profiles/instance/{p}/server",
            axum::routing::put(set_server),
        )
        .route(
            "/api/profiles/instance/{p}/models",
            axum::routing::post(add_model),
        )
        .route(
            "/api/profiles/instance/{p}/models/{m}",
            axum::routing::get(entry)
                .put(save_entry)
                .delete(delete_entry),
        )
        .route(
            "/api/profiles/instance/{p}/models/{m}/enabled",
            axum::routing::put(switch_entry),
        )
}

// ── The reads ────────────────────────────────────────────────────────────

/// `GET /api/profiles/instance`: the pool's rows in the pool's own order, each
/// `{id, server, models, shadowCount, usedBy}`, `models` the entry model ids in
/// the file's order, `shadowCount` the number of its entries (89.1) and `usedBy`
/// the instances whose record runs the profile.
async fn list(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    versions_dir: Vec<std::path::PathBuf>,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let strata_on = strata_profiles::listed(&crate::node::installed_engines(versions_dir).await);
    read_named(
        connect,
        timeout,
        &sessions,
        &session,
        identity.user,
        move |client| {
            // A transport of an older manager cannot list the server profiles: its rows
            // carry no `engine`. Any other failure of the list is the read's failure.
            let servers = match client.server_profiles() {
                Ok(servers) => Some(servers),
                Err(failure @ ClientError::NotAuthorized) => return Err(failure),
                Err(_) => None,
            };
            let mut profiles: Vec<(InstanceProfileInfo, usize, Option<String>)> = Vec::new();
            for mut profile in client.instance_profiles()? {
                match client.instance_profile(&profile.id) {
                    Ok(info) => {
                        let (originals, shadows) = entries_of(&info.revision, &profile.id);
                        profile.entries = originals;
                        let engine = servers
                            .as_ref()
                            .and_then(|servers| {
                                servers
                                    .iter()
                                    .find(|server| server.id == profile.server_profile)
                                    .map(|server| server.engine.clone())
                            })
                            .or_else(|| {
                                (!strata_on)
                                    .then(|| pai_core::engine::Engine::LlamaCpp.name().to_string())
                            });
                        profiles.push((profile, shadows, engine));
                    }
                    // Gone between the list and its read: the rest of the list stands.
                    Err(ClientError::NoInstanceProfile(_)) => {}
                    Err(failure) => return Err(failure),
                }
            }
            Ok(rows_json(&profiles, &client.instances()?, strata_on))
        },
        |doc, names| names::put_rows(&mut doc["rows"], "instance", names),
    )
    .await
}

/// The models a profile's list names and the number of its entries, from one
/// read of its section. The models (STEP 31): each entry's original, its
/// `same-as` when it is a Shadow, the entry's own id otherwise, each once in the
/// file's order; `GET /api/profiles/instance` keeps them as `models`. The count
/// (89.1) is the entries (Shadows, each once): two Shadows of one model count 2.
fn entries_of(text: &str, profile: &str) -> (Vec<String>, usize) {
    let entries = own_profile(text, profile)
        .map(|found| found.entries)
        .unwrap_or_default();
    let mut originals: Vec<String> = Vec::new();
    for entry in &entries {
        let original = entry.same_as.clone().unwrap_or_else(|| entry.model.clone());
        if !originals.contains(&original) {
            originals.push(original);
        }
    }
    (originals, entries.len())
}

/// The pool's rows as the web UI's list, each profile with its entry count and,
/// when the manager says it, the engine of its server profile (98.B3).
fn rows_json(
    profiles: &[(InstanceProfileInfo, usize, Option<String>)],
    rows: &[InstanceInfo],
    strata_on: bool,
) -> Value {
    json!({
        "rows": profiles
            .iter()
            .map(|(profile, shadows, engine)| {
                let mut row = json!({
                    "id": profile.id,
                    "server": profile.server_profile,
                    "models": profile.entries,
                    "shadowCount": shadows,
                    "usedBy": used_by(rows, &profile.id),
                });
                if let Some(engine) = engine {
                    if engine == strata_profiles::ENGINE_STRATA {
                        row["engineAvailable"] = json!(strata_on);
                    }
                    row["engine"] = json!(engine);
                }
                row
            })
            .collect::<Vec<_>>()
    })
}

/// The instances that run the profile `id`: the record's rows whose
/// `instanceProfile` names it, in the record's own order. No verb answers
/// `usedBy`, the bff computes it (IP4).
fn used_by(rows: &[InstanceInfo], id: &str) -> Vec<String> {
    rows.iter()
        .filter(|row| {
            row.instance_profile
                .as_deref()
                .is_some_and(|held| held.eq_ignore_ascii_case(id))
        })
        .map(|row| row.id.clone())
        .collect()
}

/// `GET /api/profiles/instance/{p}`: the profile's page, `{id, server, models,
/// usedBy, revision}`. `models` is one row per entry with the count of its
/// keys, so the page says "llama.cpp's defaults" for 0, and `revision` the
/// hash of the profile's own sections: both read out of the pool text
/// `GetInstanceProfile` answers, the record read on the same connect for
/// `usedBy`. A profile the text has no section for is 404
/// `no-instance-profile-named`, answered from that text before the record is
/// asked, so a record failure cannot turn a missing profile into a bad gateway.
async fn page(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    id: String,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    read_named(
        connect,
        timeout,
        &sessions,
        &session,
        identity.user,
        move |client| {
            let info = client.instance_profile(&id)?;
            let found = own_profile(&info.revision, &id).ok_or_else(|| not_there(&id))?;
            let rows = client.instances()?;
            Ok(json!({
                "id": found.id,
                "server": found.server_profile.clone().unwrap_or_default(),
                "models": found
                    .entries
                    .iter()
                    .map(|entry| {
                        let mut row = json!({
                            "id": entry.model,
                            "keys": entry.keys.len(),
                            "values": entry_values(entry),
                            "enabled": entry.enabled,
                        });
                        shadow_fields(&mut row, entry);
                        row
                    })
                    .collect::<Vec<_>>(),
                "usedBy": used_by(&rows, &found.id),
                "revision": revision(&info.revision, &id),
            }))
        },
        |doc, names| {
            names::put_own_name(doc, "instance", names);
            put_shadow_names(doc, names);
        },
    )
    .await
}

/// `GET /api/profiles/instance/{p}/models/{m}`: the entry's page, `{profile,
/// server, model, values, revision}`, the entry's keys as the file holds them
/// and the entry's own revision ([`entry_revision`]), both read out of one text.
/// `m` names the entry (STEP 31): a Shadow's id or name, or the model of its one
/// Shadow ([`entry_id_of`]); a Shadow adds `name` and `shadowOf`. An entry the
/// profile lists nowhere is 404 `no-instance-profile-model`, the manager's key of
/// the same fact.
async fn entry(
    connect: Connect,
    timeout: Duration,
    versions_dir: Vec<std::path::PathBuf>,
    sessions: Arc<Sessions>,
    id: String,
    model: String,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    // A Strata entry says so and whether its engine is installed (98d.B1).
    let available = crate::node::installed_engines(versions_dir)
        .await
        .iter()
        .any(|engine| engine.engine == strata_profiles::ENGINE_STRATA);
    read_named(
        connect,
        timeout,
        &sessions,
        &session,
        identity.user,
        move |client| {
            let info = client.instance_profile(&id)?;
            let found = own_profile(&info.revision, &id).ok_or_else(|| not_there(&id))?;
            let entry_id = entry_id_of(&info.revision, &id, &model)?;
            let held = found
                .entries
                .iter()
                .find(|entry| entry.model == entry_id)
                .ok_or_else(|| no_entry(&id, &model))?;
            let mut doc = json!({
                "profile": found.id,
                "server": found.server_profile.clone().unwrap_or_default(),
                "model": held.model,
                "values": entry_values(held),
                "enabled": held.enabled,
                "revision": entry_revision(&found.id, held),
            });
            shadow_fields(&mut doc, held);
            if is_strata(client, &info.server_profile)? {
                doc["engine"] = json!(strata_profiles::ENGINE_STRATA);
                doc["engineAvailable"] = json!(available);
            }
            Ok(doc)
        },
        put_shadow_names,
    )
    .await
}

/// The entry of the profile `profile` in the pool text `text` that `given`
/// names (STEP 31, [`instance_profiles::resolve_entry`]): its id, or the
/// refusal the resolution makes, `no-instance-profile-model` for none and
/// `instance-profile-model-several` naming the Shadows for several.
fn entry_id_of(text: &str, profile: &str, given: &str) -> Result<String, ClientError> {
    match instance_profiles::resolve_entry(text, profile, given) {
        instance_profiles::EntryMatch::One(id) => Ok(id),
        instance_profiles::EntryMatch::None => Err(no_entry(profile, given)),
        instance_profiles::EntryMatch::Several(ids) => Err(ClientError::Invalid(Refusal {
            key: "instance-profile-model-several",
            values: ids,
        })),
    }
}

/// A Shadow's `name` (its display name) and `shadowOf` (its original's id; the
/// name is set by [`put_shadow_names`]). A plain entry gets neither.
fn shadow_fields(object: &mut Value, entry: &Entry) {
    if let Some(original) = &entry.same_as {
        object["name"] = json!(entry.name);
        object["shadowOf"] = json!({ "id": original, "name": Value::Null });
    }
}

/// Sets the served name of the original of each Shadow the answer holds, the
/// answer itself and each of its `models` rows, from the names read on the same
/// connect (STEP 31 3.3).
fn put_shadow_names(doc: &mut Value, names: &names::Names) {
    put_original_name(doc, names);
    for row in doc
        .get_mut("models")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        put_original_name(row, names);
    }
}

/// [`put_shadow_names`] on one object with a `shadowOf`.
fn put_original_name(object: &mut Value, names: &names::Names) {
    if let Some(shadow) = object.get_mut("shadowOf").filter(|s| s.is_object()) {
        let original = shadow["id"].as_str().unwrap_or_default().to_owned();
        names::put_name(shadow, "model", &original, names);
    }
}

/// The list and the page read: the names are read on the same connect
/// ([`names::with_names`]), and `shape` sets them on the answer.
async fn read_named(
    connect: Connect,
    timeout: Duration,
    sessions: &Arc<Sessions>,
    session: &str,
    user: String,
    ask: impl FnOnce(&dyn ManagerClient) -> Result<Value, ClientError> + Send + 'static,
    shape: impl FnOnce(&mut Value, &names::Names),
) -> Response {
    match names::with_names(connect, timeout, user, ask, |_| true).await {
        Ok((mut doc, names)) => {
            shape(&mut doc, &names);
            json_response(&doc)
        }
        Err(failure) => read_failure(sessions, session, failure),
    }
}

// ── The writes ───────────────────────────────────────────────────────────

/// `POST /api/profiles/instance` `{"id", "server"}`: a new profile, answering
/// 201 `{"id"}`. The bff reads the body's shape first (400
/// `instance-profile-malformed` for a body nothing can be made of, the manager
/// not connected to); every rule of the name and of the server profile is the
/// manager's, its refusal keeping its key and its args, the keys the contract
/// renames mapped ([`refused_of`]).
///
/// With `from` (brief 26 CP.0) the new profile is a copy of `[<from>]` and of
/// every `[<from>/<m>]` entry, in the source's order: one
/// `CopyInstanceProfile` verb that reads nothing at the bff, answering the
/// create's 201 `{"id"}` of the NEW name, with no affected answer (no instance
/// runs a new profile, so it renders nowhere). `server` and `from` together name
/// two sources for one create: 422 `instance-profile-bad-source`, and neither
/// verb is asked (the form never sends the pair).
///
/// With `from`, an optional `carry` (S20b-3) names the source's entries the new
/// profile carries, the list as given: the copy rides
/// `CopyInstanceProfileCarrying` instead. A carry that is not a non-empty array
/// of strings, or a carry with no `from`, is 400 `instance-profile-malformed`,
/// the manager not connected to.
async fn create(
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
        Err(rejection) => return body_refusal(&rejection, "instance-profile-malformed"),
    };
    let Some(body) = json_body(&headers, &body) else {
        return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    };
    if names(&body, "server") && names(&body, "from") {
        return reply(
            StatusCode::UNPROCESSABLE_ENTITY,
            "instance-profile-bad-source",
            &[],
            Some("values"),
        );
    }
    let Some(carry) = carry_of(&body) else {
        return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    };
    if matches!(carry, Carry::List(_)) && !names(&body, "from") {
        return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    }
    if body.get("name").is_some() {
        return create_named(
            connect,
            write_timeout,
            &sessions,
            &session,
            identity.user,
            &body,
            carry,
        )
        .await;
    }
    let Some((id, source)) = profile_of(&body) else {
        return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    };
    let (ask, answer) = (id.clone(), id);
    match source {
        Source::Server(server) => {
            write(
                connect,
                write_timeout,
                identity.user,
                move |client| client.create_instance_profile(&ask, &server),
                created(answer),
                |failure, sent| write_failure(&sessions, &session, failure, sent),
            )
            .await
        }
        Source::Copy(from) => match carry {
            Carry::None => {
                write(
                    connect,
                    write_timeout,
                    identity.user,
                    move |client| client.copy_instance_profile(&from, &ask),
                    created(answer),
                    |failure, sent| copy_failure(&sessions, &session, failure, sent),
                )
                .await
            }
            Carry::List(carry) => {
                write(
                    connect,
                    write_timeout,
                    identity.user,
                    move |client| {
                        let carry = carry.iter().map(String::as_str).collect::<Vec<_>>();
                        client.copy_instance_profile_carrying(&from, &ask, &carry)
                    },
                    created(answer),
                    |failure, sent| copy_failure(&sessions, &session, failure, sent),
                )
                .await
            }
        },
    }
}

/// The create's answer, for either source: 201 with the new profile's `id`.
fn created(id: String) -> impl FnOnce((), bool) -> Response {
    move |_, _| (StatusCode::CREATED, axum::Json(json!({ "id": id }))).into_response()
}

/// `POST /api/profiles/instance` `{"name", "server"}` or `{"name", "from"}` with
/// no `id` (V1bc): the manager draws the id and the answer is 201 `{"id"}` of
/// it. The source rules are the id create's ([`create`]), `carry` included
/// (S20b-3): a carry list rides `CreateInstanceProfileNamedCarrying`, the
/// answer the drawn id. An `id` beside the `name`, or a `name` that is not
/// text, is 400 `instance-profile-malformed`.
async fn create_named(
    connect: Connect,
    write_timeout: Duration,
    sessions: &Arc<Sessions>,
    session: &str,
    user: String,
    body: &Value,
    carry: Carry,
) -> Response {
    let Some((name, server, from)) = named_of(body) else {
        return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    };
    let copy = !from.is_empty();
    let drawn = Arc::new(Mutex::new(String::new()));
    let (cell, answer) = (drawn.clone(), drawn);
    write(
        connect,
        write_timeout,
        user,
        move |client| {
            let id = match &carry {
                Carry::None => client.create_instance_profile_named(&name, &server, &from)?,
                Carry::List(carry) => {
                    let carry = carry.iter().map(String::as_str).collect::<Vec<_>>();
                    client.create_instance_profile_named_carrying(&name, &server, &from, &carry)?
                }
            };
            *cell.lock().unwrap_or_else(|e| e.into_inner()) = id;
            Ok(())
        },
        move |(), _| names::created_drawn(&answer),
        |failure, sent| match names::name_refusal(&failure) {
            Some(answer) => answer,
            None if copy => copy_failure(sessions, session, failure, sent),
            None => write_failure(sessions, session, failure, sent),
        },
    )
    .await
}

/// `PUT /api/profiles/instance/{p}/name` `{"name"}` (V1bc): the profile's
/// display name, answering 204 with no body. The answers are the pool's own
/// ([`write_failure`]).
async fn rename(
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
        "instance-profile-malformed",
        move |client, name| client.set_instance_profile_name(&id, &name),
        |()| StatusCode::NO_CONTENT.into_response(),
        write_failure,
    )
    .await
}

/// `DELETE /api/profiles/instance/{p}`: 204 with no body once the manager
/// removed the profile. A profile an instance runs is 409
/// `instance-profile-in-use` naming the instance. A profile the pool has no
/// section for is 404 `no-instance-profile-named`, answered from the pool text
/// the removal reads first, with no write asked.
async fn remove(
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
    let task = tokio::task::spawn_blocking(move || -> Result<(), ClientError> {
        let client = connect(Some(user.as_str()))?;
        let text = client.instance_profile(&id)?.revision;
        if own_profile(&text, &id).is_none() {
            return Err(not_there(&id));
        }
        // Lost to a handler that already ran out of time, no call is sent.
        if !mine.may_write() {
            return Ok(());
        }
        client.delete_instance_profile(&id)?;
        mine.landed();
        Ok(())
    });
    match tokio::time::timeout(write_timeout, task).await {
        Ok(Ok(Ok(()))) => StatusCode::NO_CONTENT.into_response(),
        Ok(Ok(Err(failure))) => write_failure(&sessions, &session, failure, state.sent()),
        Err(_) => timeout_answer(state.timed_out(), StatusCode::NO_CONTENT.into_response()),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// `PUT /api/profiles/instance/{p}/server` `{"server"}`: the profile's server
/// profile, answering the affected answer. The switch is one set-like change,
/// so it carries no revision: the manager refuses it on its own. The instances
/// the new profile does not fit are no refusal: they are rows of
/// `notConverged`.
async fn set_server(
    connect: Connect,
    write_timeout: Duration,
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
        Err(rejection) => return body_refusal(&rejection, "instance-profile-malformed"),
    };
    let Some(server) = json_body(&headers, &body)
        .as_ref()
        .and_then(|body| one_string(body, "server"))
    else {
        return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    };
    write(
        connect,
        write_timeout,
        identity.user,
        move |client| client.set_instance_profile_server(&id, &server),
        |touched, _| json_response(&affected_of(&touched)),
        |failure, sent| write_failure(&sessions, &session, failure, sent),
    )
    .await
}

/// `POST /api/profiles/instance/{p}/models` `{"model"}`, with `fromProfile`
/// and `fromModel` (both, or neither; one of the two is 400
/// `instance-profile-malformed`): an empty entry giving the profile the model
/// profile, or one holding exactly the settings of the source entry
/// `[<fromProfile>/<fromModel>]` (PLAN.md step 17), answering 201 with the
/// affected answer. The add is a create, not a replace: the entry's keys
/// belong to its save, which is why the two are two routes. The copy's source
/// refusals mark the `from` field ([`copy_entry_failure`]).
async fn add_model(
    connect: Connect,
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
        Err(rejection) => return body_refusal(&rejection, "instance-profile-malformed"),
    };
    let Some(body) = json_body(&headers, &body) else {
        return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    };
    let Some(model) = one_string(&body, "model") else {
        return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    };
    // The Shadow's name (STEP 31): absent takes the default; present, it is
    // text, which the manager judges (a blank name is its 422).
    let given = if names(&body, "name") {
        match one_string(&body, "name") {
            Some(name) => Some(name),
            None => return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]),
        }
    } else {
        None
    };
    // The source is both fields or neither, each a string: one side named, or
    // a source that is not text, reaches no manager.
    let source = if names(&body, "fromProfile") != names(&body, "fromModel") {
        return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    } else if names(&body, "fromProfile") {
        match (
            one_string(&body, "fromProfile"),
            one_string(&body, "fromModel"),
        ) {
            (Some(from_profile), Some(from_model)) => Some((from_profile, from_model)),
            _ => return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]),
        }
    } else {
        None
    };
    let copy = source.is_some();
    let (from_profile, from_model) = source.unwrap_or_default();
    let target = id.clone();
    let strata_on = strata_profiles::listed(&crate::node::installed_engines(versions_dir).await);
    write(
        connect,
        write_timeout,
        identity.user,
        move |client| {
            let (name, shadow, touched) = match given {
                Some(name) => client
                    .add_instance_profile_shadow(&id, &model, &name, &from_profile, &from_model)
                    .map(|(shadow, affected)| (name, shadow, affected))?,
                None => {
                    let base = served_default(client, &model)?;
                    pai_core::client::add_shadow_first_free(
                        client,
                        &id,
                        &model,
                        &base,
                        &from_profile,
                        &from_model,
                    )?
                }
            };
            let enabled = if strata_on {
                added_enabled(client, &id, &shadow)?
            } else {
                true
            };
            Ok((name, shadow, touched, enabled))
        },
        |(name, shadow, touched, enabled), _| {
            let mut doc = affected_of(&touched);
            doc["id"] = json!(shadow);
            doc["name"] = json!(name);
            doc["enabled"] = json!(enabled);
            (StatusCode::CREATED, axum::Json(doc)).into_response()
        },
        |failure, sent| add_failure(&sessions, &session, &target, copy, failure, sent),
    )
    .await
}

/// Whether the server profile `server` is Strata's, as the manager lists the
/// profiles; false when the transport cannot list them (an older manager's).
fn is_strata(client: &dyn ManagerClient, server: &str) -> Result<bool, ClientError> {
    match client.server_profiles() {
        Ok(rows) => Ok(rows
            .iter()
            .any(|row| row.id == server && row.engine == strata_profiles::ENGINE_STRATA)),
        Err(ClientError::Other(_)) => Ok(false),
        Err(failure) => Err(failure),
    }
}

/// Whether the Shadow `shadow` the add of profile `profile` made is switched on,
/// as the manager left it (98d.B1): a Strata profile's add writes a configuration
/// off when another is on, and the pool text is read back for it. A llama.cpp
/// entry is always on, and its pool is not read.
fn added_enabled(
    client: &dyn ManagerClient,
    profile: &str,
    shadow: &str,
) -> Result<bool, ClientError> {
    let server = client
        .instance_profiles()?
        .into_iter()
        .find(|row| row.id == profile)
        .map(|row| row.server_profile)
        .unwrap_or_default();
    if !is_strata(client, &server)? {
        return Ok(true);
    }
    let info = client.instance_profile(profile)?;
    let found = own_profile(&info.revision, profile);
    // An entry the pool text does not hold is no entry the manager switched off, so
    // it is on: only a read-back `enabled = false` writes a configuration off.
    Ok(
        match found.and_then(|found| {
            found
                .entries
                .into_iter()
                .find(|entry| entry.model == shadow)
        }) {
            Some(entry) => entry.enabled,
            None => true,
        },
    )
}

/// The default name of a Shadow of `model` (STEP 31): the model profile's
/// served name, each character outside the model id charset replaced by `-`;
/// the model's id when the names hold no such profile.
fn served_default(client: &dyn ManagerClient, model: &str) -> Result<String, ClientError> {
    Ok(instance_profiles::default_shadow_name_of(
        &client.profile_names()?,
        model,
    ))
}

/// The answer to a refused Shadow add (STEP 31): a name the manager refuses
/// marks the `name` field (an invalid one 422, one another Shadow holds 409), a
/// copy's refusals are [`copy_entry_failure`]'s, and any other is the write's.
fn add_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    target: &str,
    copy: bool,
    failure: ClientError,
    write_asked: bool,
) -> Response {
    match failure {
        ClientError::Invalid(refusal) if refusal.key == "invalid-model-profile-id" => {
            let args: Vec<&str> = refusal.values.iter().map(String::as_str).collect();
            reply(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid-model-profile-id",
                &args,
                Some("name"),
            )
        }
        ClientError::Invalid(refusal) if refusal.key == "profile-name-taken" => {
            let args: Vec<&str> = refusal.values.iter().map(String::as_str).collect();
            reply(
                StatusCode::CONFLICT,
                "profile-name-taken",
                &args,
                Some("name"),
            )
        }
        other if copy => copy_entry_failure(sessions, session, target, other, write_asked),
        other => write_failure(sessions, session, other, write_asked),
    }
}

/// `DELETE /api/profiles/instance/{p}/models/{m}`: the entry taken away,
/// answering the affected answer. An entry the profile lists nowhere is 404
/// `no-instance-profile-model`.
async fn delete_entry(
    connect: Connect,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    id: String,
    model: String,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    write(
        connect,
        write_timeout,
        identity.user,
        move |client| client.remove_instance_profile_model(&id, &model),
        |touched, _| json_response(&affected_of(&touched)),
        |failure, sent| write_failure(&sessions, &session, failure, sent),
    )
    .await
}

/// `PUT /api/profiles/instance/{p}/models/{m}/enabled` `{"enabled"}` (35c): the
/// Shadow switched on or off, answering the affected answer. `m` resolves as the
/// entry routes do ([`entry_id_of`]: an entry id or a Shadow's name); an original
/// entry answers 404 `no-instance-profile-model` with
/// no write asked. The session and the body answer first: a body that is not
/// JSON, or whose `enabled` is not a boolean, is 400 `instance-profile-malformed`
/// and reaches no manager. The pool text is read on the connect of the write, the
/// profile and the entry looked up in it (a missing one is the same 404, with no
/// write asked).
#[allow(clippy::too_many_arguments)]
async fn switch_entry(
    connect: Connect,
    write_timeout: Duration,
    versions_dir: Vec<std::path::PathBuf>,
    sessions: Arc<Sessions>,
    id: String,
    model: String,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let body = match body {
        Ok(body) => body,
        Err(rejection) => return body_refusal(&rejection, "instance-profile-malformed"),
    };
    let enabled =
        json_body(&headers, &body).and_then(|body| body.get("enabled").and_then(Value::as_bool));
    let Some(enabled) = enabled else {
        return error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    };
    let strata_on = strata_profiles::listed(&crate::node::installed_engines(versions_dir).await);
    write(
        connect,
        write_timeout,
        identity.user,
        move |client| {
            let info = client.instance_profile(&id)?;
            let text = info.revision;
            let found = own_profile(&text, &id).ok_or_else(|| not_there(&id))?;
            let entry_id = entry_id_of(&text, &id, &model)?;
            // A Strata profile's entries are judged by the manager alone: its one-on rule
            // is the refusal `strata-one-model` (98d.B1).
            let strata = strata_on && is_strata(client, &info.server_profile)?;
            let shadow = found
                .entries
                .iter()
                .find(|entry| entry.model == entry_id && (strata || entry.same_as.is_some()))
                .ok_or_else(|| no_entry(&id, &model))?;
            client.set_instance_profile_shadow_enabled(&id, &shadow.model, enabled)
        },
        |touched, _| json_response(&affected_of(&touched)),
        |failure, sent| write_failure(&sessions, &session, failure, sent),
    )
    .await
}

/// `PUT /api/profiles/instance/{p}/models/{m}` `{"values", "revision"}`: the
/// entry whole, as the page sent it, answering `{revision, running,
/// notConverged}`. The session and the body answer first, so a body nothing can
/// be made of (400 `model-profiles-malformed`) and a body with no revision (422
/// `model-profiles-malformed`) reach no manager. The pool text is read on the
/// connect of the write: the profile and its entry are looked up in it first (a
/// missing one is the same 404 the read of it answers, with no write asked),
/// then the revision of the entry's own bytes is compared with the one sent: a
/// stale edit is 409 `stale-revision` with no write asked. The manager is handed
/// that same text, so the manager's own compare answers `Changed` for a pool
/// that moved between the two. On `Changed` the pool is read again once, within
/// the write limit, and the entry's revision is checked on that fresh text: an
/// entry that did not change is written again on top of it, a second `Changed`
/// or an entry that moved is 409 `stale-revision`. The save answers the
/// revision of the entry in the text the write LEFT, read back off the manager:
/// the manager rewrites the entry where it sits, and the page hashes that same
/// text, so the page can save again without reading again.
#[allow(clippy::too_many_arguments)]
async fn save_entry(
    connect: Connect,
    write_timeout: Duration,
    versions_dir: Vec<std::path::PathBuf>,
    sessions: Arc<Sessions>,
    id: String,
    model: String,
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
    let Some(sent) = body.get("revision").and_then(Value::as_str) else {
        return error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "model-profiles-malformed",
            &[],
        );
    };
    let Some(values) = values_of(&body) else {
        return error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "model-profiles-malformed",
            &[],
        );
    };
    let removed = nulls_of(&body);
    let user = identity.user;
    let sent = sent.to_string();
    let strata_on = strata_profiles::listed(&crate::node::installed_engines(versions_dir).await);
    // The hash of the text the write left, carried out of the task so a limit
    // that runs out once the write landed answers the revision of that text.
    let answered = Arc::new(Mutex::new(String::new()));
    let shared = answered.clone();
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let task = tokio::task::spawn_blocking(move || -> Result<Value, ClientError> {
        let client = connect(Some(user.as_str()))?;
        let info = client.instance_profile(&id)?;
        let mut text = info.revision;
        // A Strata entry's keys are judged here, before any write (98d.B1).
        let strata = strata_on && is_strata(&*client, &info.server_profile)?;
        if strata {
            // `same-as` is the save's own, judged by the manager.
            let map: std::collections::BTreeMap<String, String> = values
                .iter()
                .filter(|(key, _)| !key.eq_ignore_ascii_case(instance_profiles::SAME_AS))
                .cloned()
                .collect();
            strata_cfg::entry_values(&map).map_err(ClientError::Invalid)?;
        }
        let mut retried = false;
        // The entry the argument names in the text, resolved as the GET does
        // (STEP 31): an entry id or a Shadow's name.
        let mut resolved: String;
        let touched = loop {
            // The profile and its entry are looked up in the text read, before the
            // revision is compared: the revision guards a write to an entry there
            // IS one, so a missing one stays missing whatever revision is sent.
            own_profile(&text, &id).ok_or_else(|| not_there(&id))?;
            resolved = entry_id_of(&text, &id, &model)?;
            if entry_revision_in(&text, &id, &resolved) != sent {
                return Err(ClientError::Changed);
            }
            // Lost to a handler that already ran out of time, no call is sent: the
            // 503 it answered stands, and this value is never read.
            if !mine.may_write() {
                return Ok(save_answer("", &Affected::default()));
            }
            // The page sends a Strata entry's changed rows alone and the manager
            // writes an entry whole: the entry's current keys are kept under the
            // sent ones, and a key sent as null is removed.
            let whole = if strata {
                merged_keys(&text, &id, &resolved, &values, &removed)
            } else {
                values.clone()
            };
            match client.set_instance_profile_model(&id, &resolved, &whole, &text) {
                // Nothing was written: the pool is read again once and the entry's
                // revision checked on the fresh text by the loop's top.
                Err(ClientError::Changed) if !retried => {
                    retried = true;
                    // The write was refused with nothing written: the state goes
                    // back to not asked, so a limit or a failure of the re-read
                    // answers 503 and not 504.
                    mine.unsent();
                    text = client.instance_profile(&id)?.revision;
                }
                landed => break landed?,
            }
        };
        mine.landed();
        // The revision is hashed from the text the write left, read back: the
        // manager rewrites the entry where it sits, which is not the text the
        // bff's own writer leaves.
        let after = entry_revision_in(&client.instance_profile(&id)?.revision, &id, &resolved);
        *shared.lock().unwrap_or_else(|e| e.into_inner()) = after.clone();
        Ok(save_answer(&after, &touched))
    });
    match tokio::time::timeout(write_timeout, task).await {
        Ok(Ok(Ok(doc))) => json_response(&doc),
        Ok(Ok(Err(failure))) => match names::name_refusal(&failure) {
            Some(answer) => answer,
            None => write_failure(&sessions, &session, failure, state.sent()),
        },
        Err(_) => timeout_answer(
            state.timed_out(),
            json_response(&save_answer(
                &answered.lock().unwrap_or_else(|e| e.into_inner()),
                &Affected::default(),
            )),
        ),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// The entry save's answer: the revision it answers with, beside the affected
/// answer. The model and server profile saves answer the same shape (IP4e).
pub(crate) fn save_answer(revision: &str, touched: &Affected) -> Value {
    json!({
        "revision": revision,
        "running": touched.running,
        "notConverged": rows_of(touched),
    })
}

/// The affected answer, read off the manager's `Affected`: `running` the
/// running instances the write left drifting, `notConverged` the instances it
/// leaves not yet fitted, each with the manager's key and args. Every
/// re-rendering write answers this shape, the instance's own writes included
/// (`instances.rs`).
pub(crate) fn affected_of(touched: &Affected) -> Value {
    json!({
        "running": touched.running,
        "notConverged": rows_of(touched),
    })
}

/// The `notConverged` rows of an affected answer.
fn rows_of(touched: &Affected) -> Vec<Value> {
    touched
        .not_converged
        .iter()
        .map(|row| json!({ "instance": row.instance, "key": row.key, "args": row.args }))
        .collect()
}

/// One write of the pool, as the signed-in user: `ask` is the manager's call,
/// made on one connect under `write_timeout`. The shared [`WriteState`] settles
/// with the task whether the call was ever sent: a limit that runs out first
/// leaves the task sending nothing and answers 503, and a limit that runs out
/// once the call is sent answers 504, its outcome unknown. A limit that runs out
/// once the call landed answers `success` with `true`, built from what the route
/// asked for and never from a read it can no longer make. A refusal is `failure`
/// of the manager's failure and whether the call was sent: [`write_failure`] for
/// the routes whose refusals are the pool's, [`copy_failure`] for the create
/// that names a source, [`copy_entry_failure`] for the entry add as a copy.
pub(crate) async fn write<T, S>(
    connect: Connect,
    write_timeout: Duration,
    user: String,
    ask: S,
    success: impl FnOnce(T, bool) -> Response,
    failure: impl Fn(ClientError, bool) -> Response,
) -> Response
where
    T: Send + Default + 'static,
    S: FnOnce(&dyn ManagerClient) -> Result<T, ClientError> + Send + 'static,
{
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let task = tokio::task::spawn_blocking(move || -> Result<T, ClientError> {
        let client = connect(Some(user.as_str()))?;
        if !mine.may_write() {
            return Ok(T::default());
        }
        let answer = ask(client.as_ref())?;
        mine.landed();
        Ok(answer)
    });
    match tokio::time::timeout(write_timeout, task).await {
        Ok(Ok(Ok(answer))) => success(answer, true),
        Ok(Ok(Err(refused))) => failure(refused, state.sent()),
        Err(_) => {
            let timed = state.timed_out();
            let landed = matches!(timed, TimedOut::Done);
            timeout_answer(timed, success(T::default(), landed))
        }
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

// ── The pool's text ──────────────────────────────────────────────────────

/// The profile `profile` in the pool text `text`, by its id in any letter case
/// (the pool's own rule, `pai_core::instance_profiles::parse`).
fn own_profile(text: &str, profile: &str) -> Option<Profile> {
    instance_profiles::parse(text)
        .into_iter()
        .find(|found| found.id.eq_ignore_ascii_case(profile))
}

/// The profile's revision (the profile page's): SHA-256 in lowercase hex of its
/// OWN sections, the `[<p>]` and the `[<p>/*]` of it, so an edit of another
/// profile of the same file leaves the hash alone. The bytes are the parsed
/// profile as the manager's own parser reads it.
fn revision(text: &str, profile: &str) -> String {
    let bytes = own_profile(text, profile)
        .map(|found| own_bytes(&found))
        .unwrap_or_default();
    sha256_hex(bytes.as_bytes())
}

/// The entry's keys as the page and the entry route show them: its keys in the
/// file's order, the name keys left out (`pai_core::profile_ids::is_name_key`).
fn entry_values(entry: &Entry) -> Map<String, Value> {
    entry
        .keys
        .iter()
        .filter(|(key, _)| !pai_core::profile_ids::is_name_key(key))
        .map(|(key, value)| (key.clone(), json!(value)))
        .collect()
}

/// The entry's revision: SHA-256 in lowercase hex of the entry's OWN bytes, the
/// profile's id and the entry (see [`entry_bytes`]), so a sibling entry's save, a
/// server switch of the profile and an added entry leave it alone. The entry
/// save answers it of the text its write left, so the page's next save is current.
fn entry_revision(profile: &str, entry: &Entry) -> String {
    sha256_hex(format!("{profile}\n{}", entry_bytes(entry)).as_bytes())
}

/// The entry's revision of the text `text` for the entry `model` of `profile`,
/// or `""` when the text holds no such entry.
fn entry_revision_in(text: &str, profile: &str, model: &str) -> String {
    own_profile(text, profile)
        .and_then(|found| {
            found
                .entries
                .iter()
                .find(|entry| entry.model.eq_ignore_ascii_case(model))
                .map(|entry| entry_revision(&found.id, entry))
        })
        .unwrap_or_default()
}

/// The bytes a profile's revision covers: its id, its server profile, and each
/// entry with its keys, in the file's own order, one line each.
fn own_bytes(profile: &Profile) -> String {
    let mut text = String::new();
    text.push_str(&profile.id);
    text.push('\n');
    text.push_str(profile.server_profile.as_deref().unwrap_or_default());
    text.push('\n');
    for entry in &profile.entries {
        text.push_str(&entry_bytes(entry));
    }
    text
}

/// The bytes of one entry: its model, its Shadow's `same-as` and name when it
/// has them, then its keys, one line each, in the file's own order.
fn entry_bytes(entry: &Entry) -> String {
    let mut text = String::new();
    text.push_str(&entry.model);
    text.push('\n');
    if let Some(same) = &entry.same_as {
        text.push_str("same-as=");
        text.push_str(same);
        text.push('\n');
    }
    if let Some(name) = &entry.name {
        text.push_str("display-name=");
        text.push_str(name);
        text.push('\n');
    }
    for (key, value) in &entry.keys {
        text.push_str(key);
        text.push('=');
        text.push_str(value);
        text.push('\n');
    }
    text
}

// ── The bodies ───────────────────────────────────────────────────────────

/// The create's body: `{"id", "server"}` for a new profile reading the engine's
/// server profile, `{"id", "from"}` for a copy of the instance profile `from`
/// (brief 26 CP.0), and `null` for either is the key left out. Any other shape
/// is none, so a source of another type reaches no manager.
fn profile_of(body: &Value) -> Option<(String, Source)> {
    let id = one_string(body, "id")?;
    let from = match body.get("from") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_str()?.to_string()),
    };
    Some((
        id,
        match from {
            Some(from) => Source::Copy(from),
            None => Source::Server(one_string(body, "server")?),
        },
    ))
}

/// The named create's body (V1bc): `name` text, `server` or `from` text or
/// absent (`""`), and no `id`. `None` for any other shape.
fn named_of(body: &Value) -> Option<(String, String, String)> {
    if body.get("id").is_some() {
        return None;
    }
    let text = |key: &str| match body.get(key) {
        None | Some(Value::Null) => Some(String::new()),
        Some(value) => value.as_str().map(str::to_string),
    };
    Some((one_string(body, "name")?, text("server")?, text("from")?))
}

/// The create body's `carry` (S20b-3): the model profile ids the new profile
/// carries, as the body gave them, the body's own order kept. Absent (no key,
/// or null) is no list; a present one that is not a non-empty array of strings
/// is none, the malformed body.
enum Carry {
    /// No `carry`: the create's plain call.
    None,
    /// The list as given, at least one string.
    List(Vec<String>),
}

fn carry_of(body: &Value) -> Option<Carry> {
    match body.get("carry") {
        None | Some(Value::Null) => Some(Carry::None),
        Some(Value::Array(items)) if !items.is_empty() => {
            let mut carry = Vec::with_capacity(items.len());
            for item in items {
                carry.push(item.as_str()?.to_string());
            }
            Some(Carry::List(carry))
        }
        _ => None,
    }
}

/// Where the create's new profile comes from: the engine's server profile, named
/// in the new section's `ServerProfile`, or a copy of another instance profile,
/// its section and its entries.
enum Source {
    Server(String),
    Copy(String),
}

/// `true` when the body's `key` is there with a value that is not `null`: a
/// source named, of whichever type (its type answers the malformed body, its
/// presence the pair of sources).
fn names(body: &Value, key: &str) -> bool {
    matches!(body.get(key), Some(value) if !value.is_null())
}

/// The entry save's `values`: an object whose every value is a string, as
/// `(key, value)` pairs in the body's own order. A `null` value reads as the
/// key the entry is not to hold, so its pair is dropped from the list the
/// manager is handed, an empty entry included: the cleared select the web UI
/// sends, read as the model profile save's `parse_body` reads it. Any other
/// value is none, so the body is refused as malformed.
fn values_of(body: &Value) -> Option<Vec<(String, String)>> {
    let map = body.get("values")?.as_object()?;
    let mut values = Vec::with_capacity(map.len());
    for (key, value) in map {
        match value {
            Value::Null => {}
            Value::String(text) => values.push((key.clone(), text.clone())),
            _ => return None,
        }
    }
    Some(values)
}

/// The keys a body's `values` sends as null.
fn nulls_of(body: &Value) -> Vec<String> {
    body.get("values")
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter(|(_, value)| value.is_null())
                .map(|(key, _)| key.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// The keys of the entry `model` of `profile` in `text` (the name keys left
/// out), the sent ones laid over them and the removed ones dropped.
fn merged_keys(
    text: &str,
    profile: &str,
    model: &str,
    sent: &[(String, String)],
    removed: &[String],
) -> Vec<(String, String)> {
    let current = own_profile(text, profile)
        .and_then(|found| {
            found
                .entries
                .into_iter()
                .find(|entry| entry.model.eq_ignore_ascii_case(model))
        })
        .map(|entry| entry.keys)
        .unwrap_or_default();
    let mut keys: Vec<(String, String)> = current
        .into_iter()
        .filter(|(key, _)| {
            !pai_core::profile_ids::is_name_key(key)
                && !removed.iter().any(|gone| gone.eq_ignore_ascii_case(key))
                && !sent.iter().any(|(sent_key, _)| sent_key == key)
        })
        .collect();
    keys.extend(sent.iter().cloned());
    keys
}

/// The string of a body under `key`: a body that is not an object, a missing
/// key and a value that is not a string are all none.
fn one_string(body: &Value, key: &str) -> Option<String> {
    body.get(key).and_then(Value::as_str).map(str::to_string)
}

// ── The answers ──────────────────────────────────────────────────────────

/// The answer to a read of the pool: the refusal of the signed-in user ends the
/// session (403 `session-not-administrator`); a profile the pool has not got is
/// 404 `no-instance-profile-named`, and an entry the profile lists nowhere 404
/// `no-instance-profile-model`, the manager's key; no manager, 503
/// `client-unavailable`; anything else 502 `client-other`, the session living
/// on.
fn read_failure(sessions: &Arc<Sessions>, session: &str, failure: ClientError) -> Response {
    use ClientError::*;
    match failure {
        NotAuthorized => not_administrator(sessions, session),
        NoInstanceProfile(profile) => reply(
            StatusCode::NOT_FOUND,
            "no-instance-profile-named",
            &[profile.as_str()],
            None,
        ),
        Invalid(refusal) if refusal.key == "no-instance-profile-model" => {
            refused_of(StatusCode::NOT_FOUND, &refusal)
        }
        // An entry the argument names several ways (STEP 31): 409, its Shadows named.
        Invalid(refusal) if refusal.key == "instance-profile-model-several" => {
            refused_of(StatusCode::CONFLICT, &refusal)
        }
        other => crate::manager_errors::manager_failure(other, false),
    }
}

/// The answer to a write the manager could not do. A name taken is 409
/// `instance-profile-name-taken`, marking the `id` field; a profile an instance
/// runs is 409 `instance-profile-in-use` naming the instance; a profile the pool
/// has not got is 404 `no-instance-profile-named`; a server profile the node has
/// not got is 422 `no-server-profile-named`, marking the `server` field; the
/// compare of the entry save found its file moved, 409 `stale-revision`. Every
/// other keyed refusal keeps the manager's key and args ([`refused_of`]). The
/// manager refused the signed-in user: 403, and the session ends with the right
/// that authorized it. `Unavailable` is 504 `client-timeout` when `write_asked`
/// says the call was sent, its outcome unknown, and 503 `client-unavailable`
/// when it stayed unsent. The rest are the bff's news and leave the session
/// alive.
fn write_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    failure: ClientError,
    write_asked: bool,
) -> Response {
    use ClientError::*;
    match failure {
        InstanceProfileExists(profile) => reply(
            StatusCode::CONFLICT,
            "instance-profile-name-taken",
            &[profile.as_str()],
            Some("id"),
        ),
        Invalid(refusal) if refusal.key == "strata-one-model" => {
            error(StatusCode::CONFLICT, "strata-one-model", &[])
        }
        InstanceProfileInUse(_profile, instance) => reply(
            StatusCode::CONFLICT,
            "instance-profile-in-use",
            &[instance.as_str()],
            None,
        ),
        NoInstanceProfile(profile) => reply(
            StatusCode::NOT_FOUND,
            "no-instance-profile-named",
            &[profile.as_str()],
            None,
        ),
        NoServerProfile(server) => reply(
            StatusCode::UNPROCESSABLE_ENTITY,
            "no-server-profile-named",
            &[server.as_str()],
            Some("server"),
        ),
        Changed => reply(StatusCode::CONFLICT, "stale-revision", &[], None),
        Invalid(refusal) => refused_of(status_of(refusal.key), &refusal),
        NotAuthorized => not_administrator(sessions, session),
        other => crate::manager_errors::manager_failure(other, write_asked),
    }
}

/// 422 with the check's key, its values and `field` (IP4's table): the manager's
/// `instance-profile-bad-id` answers as the contract's
/// `invalid-instance-profile-id`, marking the `id` field; `no-instance-profile-model`
/// is the entry's 404; a model profile the pool has not got marks the `model`
/// field; a model the profile lists already is a conflict. Every other key keeps
/// the manager's, 422, and marks a field only when its first value IS the key
/// the form holds ([`KEY_IS_FIELD`]); the exceptions are
/// `model-profile-device-outside`, whose first value is the model's label and
/// whose entry key is the third value, so it marks that, and
/// `moe-cache-with-tensor-split`, which has no value and marks the cache field.
fn refused_of(status: StatusCode, refusal: &Refusal) -> Response {
    let key = if refusal.key == "instance-profile-bad-id" {
        "invalid-instance-profile-id"
    } else {
        refusal.key
    };
    let args = refusal
        .values
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let field = match status {
        StatusCode::UNPROCESSABLE_ENTITY => match refusal.key {
            "instance-profile-bad-id" => Some("id"),
            "no-model-profile-named" => Some("model"),
            "model-profile-device-outside" => refusal.values.get(2).map(String::as_str),
            "moe-cache-with-tensor-split" | "moe-cache-below-floor" => Some("moe-cache-mib"),
            key if KEY_IS_FIELD.contains(&key) => refusal.values.first().map(String::as_str),
            _ => None,
        },
        _ => None,
    };
    reply(status, key, &args, field)
}

/// The answer to a copy the manager refused: a source the pool has no section
/// for is 422 `no-instance-profile-named` naming it and marking the `from`
/// field, the copy's control. The 404 [`write_failure`] answers for that key
/// names a profile of the path's name, which is not what is missing here. A
/// carry id the source lists nowhere (S20b-3) is 422 `no-instance-profile-model`
/// marking the `carry` field, the create's selection control. A name the pool
/// has is the create's 409 `instance-profile-name-taken` marking `id`, and the
/// rest are the pool's write failures ([`write_failure`]).
fn copy_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    failure: ClientError,
    write_asked: bool,
) -> Response {
    match failure {
        ClientError::NoInstanceProfile(source) => reply(
            StatusCode::UNPROCESSABLE_ENTITY,
            "no-instance-profile-named",
            &[source.as_str()],
            Some("from"),
        ),
        ClientError::Invalid(refusal) if refusal.key == "no-instance-profile-model" => {
            let args = refusal
                .values
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            reply(
                StatusCode::UNPROCESSABLE_ENTITY,
                "no-instance-profile-model",
                &args,
                Some("carry"),
            )
        }
        other => write_failure(sessions, session, other, write_asked),
    }
}

/// The answer to an entry add as a copy the manager refused. The manager
/// answers `NoInstanceProfile` for the missing TARGET too, the path's `id`
/// (its check runs before the source's, which then succeeds when the source
/// IS the target, so an equal name is the target's): the plain add's 404,
/// [`write_failure`]'s, with no field. A source the pool has no section for,
/// its profile (the variant with another name) or its entry (the
/// `no-instance-profile-model` refusal), is 422 naming it and marking the
/// `from` field, the add form's source control: the entry's 404 ([`status_of`])
/// is not what the copy's source answers. Every other failure is
/// [`copy_failure`]'s, its check keys keeping their own status and field.
fn copy_entry_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    id: &str,
    failure: ClientError,
    write_asked: bool,
) -> Response {
    match failure {
        ClientError::Invalid(refusal) if refusal.key == "no-instance-profile-model" => {
            let args = refusal
                .values
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            reply(
                StatusCode::UNPROCESSABLE_ENTITY,
                "no-instance-profile-model",
                &args,
                Some("from"),
            )
        }
        ClientError::NoInstanceProfile(source) if source == id => write_failure(
            sessions,
            session,
            ClientError::NoInstanceProfile(source),
            write_asked,
        ),
        ClientError::NoInstanceProfile(source) => reply(
            StatusCode::UNPROCESSABLE_ENTITY,
            "no-instance-profile-named",
            &[source.as_str()],
            Some("from"),
        ),
        other => copy_failure(sessions, session, other, write_asked),
    }
}

/// The refusals whose first value is the entry key the form marks: the entry's
/// checks name the key they refused, `model-profile-stay-key` the key that
/// stays in the model profile, the whole-number, device list, float, enum and
/// JSON rules the key of the value they refused, the pair rule its lower key.
/// Every other refusal of these routes values a position, a value or a count
/// (`tensor-split-format`, the `override-tensor` rules, `bind-all-with-others`),
/// so it names no field.
const KEY_IS_FIELD: &[&str] = &[
    "device-bad-name",
    "min-above-max",
    "model-profile-stay-key",
    "model-profile-unknown-key",
    "not-a-number",
    "not-json-object",
    "not-one-of",
    "share-out-of-range",
    "not-whole-number-in-range",
];

/// The status of one of the manager's keyed refusals on these routes: 404 for
/// the entry the profile lists nowhere, 409 for the model it lists already, 422
/// for a value rule.
fn status_of(key: &str) -> StatusCode {
    match key {
        "no-instance-profile-model" => StatusCode::NOT_FOUND,
        "instance-profile-model-several" => StatusCode::CONFLICT,
        "instance-profile-source-missing" => StatusCode::BAD_REQUEST,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

/// 404's failure: the pool has no section for the profile `id`.
fn not_there(id: &str) -> ClientError {
    ClientError::NoInstanceProfile(id.to_string())
}

/// 404's failure: the profile `id` lists the model `model` nowhere, said as the
/// manager says it.
fn no_entry(profile: &str, model: &str) -> ClientError {
    ClientError::Invalid(Refusal {
        key: "no-instance-profile-model",
        values: vec![profile.to_string(), model.to_string()],
    })
}

/// `{"key", "args"}` at `status`, with `"field"` when there is one to name.
fn reply(status: StatusCode, key: &str, args: &[&str], field: Option<&str>) -> Response {
    let mut doc = json!({ "key": key, "args": args });
    if let Some(field) = field {
        doc["field"] = json!(field);
    }
    (status, axum::Json(doc)).into_response()
}

/// 200 with `doc`.
fn json_response(doc: &Value) -> Response {
    (StatusCode::OK, axum::Json(doc.clone())).into_response()
}

#[cfg(test)]
#[path = "instance_pool_tests.rs"]
mod tests;
