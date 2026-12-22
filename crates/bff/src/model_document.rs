//! One model profile for every engine (NB7, `fe/briefs/api-contract.md` "NB7: one model profile
//! for every engine"): the document that joins a profile's record and its engine forms, its save
//! through the manager's `UpdateModelProfileAs` (one call per form), the removal of one form, and
//! the list rows of a migrated node, one per profile. A node not yet migrated (no
//! `model-profiles.ini`) answers the same shapes from the engine pools alone.

use crate::model_profiles::{
    apply, field_of, not_found, origin_json, parse_body, read_failed, section_body,
    shadows_of_model, source_checks, strata_pool, switch_failure, tags_in, BodyError, Edits,
    MODELS, MODEL_TAGS,
};
use crate::names;
use crate::origin::body_refusal;
use crate::server::{sha256_hex, timeout_answer, WriteState};
use crate::session::{error, json_body, Sessions};
use crate::strata_profiles;
use crate::Connect;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::Router;
use pai_core::client::{
    pool_with_texts, shadow_owners, Affected, ClientError, ManagerClient, ManagerFile,
};
use pai_core::engine::Engine;
use pai_core::model_pool::{neutral_key, NEUTRAL_KEYS};
use pai_core::{ini, strata_cfg};
use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The manager's name of the model profile record (NB3).
const RECORD: &str = "model-profiles.ini";

/// The engines in the order their forms are listed, read and saved.
const ENGINES: [Engine; 2] = [Engine::LlamaCpp, Engine::Strata];

/// The name key of a model profile, never a value of the document.
const NAME_KEY: &str = "display-name";

/// The routes: the document, its save, and the removal of one form.
pub(crate) fn routes(
    connect: Connect,
    timeout: Duration,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    versions_dir: Vec<std::path::PathBuf>,
) -> Router {
    let read_document = {
        let (connect, sessions, versions_dir) =
            (connect.clone(), sessions.clone(), versions_dir.clone());
        move |Path(id): Path<String>, headers: HeaderMap| {
            read(
                connect.clone(),
                timeout,
                versions_dir.clone(),
                sessions.clone(),
                id,
                headers,
            )
        }
    };
    let save_document = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>, headers: HeaderMap, body: Result<Bytes, BytesRejection>| {
            save(
                connect.clone(),
                timeout,
                write_timeout,
                sessions.clone(),
                id,
                headers,
                body,
            )
        }
    };
    let remove = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path((id, engine)): Path<(String, String)>, headers: HeaderMap| {
            remove_form(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                id,
                engine,
                headers,
            )
        }
    };
    Router::new()
        .route(
            "/api/profiles/model/{id}/document",
            get(read_document).put(save_document),
        )
        .route("/api/profiles/model/{id}/forms/{engine}", delete(remove))
}

/// The record's text, `None` on a node not migrated (no record, or a manager that does not
/// serve it).
pub(crate) fn record(client: &dyn ManagerClient) -> Result<Option<String>, ClientError> {
    match client.read_file(RECORD) {
        Ok(file) => Ok(file.map(|file| file.text)),
        Err(ClientError::BadFileName) => Ok(None),
        Err(failure) => Err(failure),
    }
}

/// The list of a migrated node, one row per profile: a Strata row of an id llama.cpp's rows
/// already hold joins that row (its engine entry, its `usedBy`, its `native` when the row has
/// no `model`), and each profile of the record with no form is a row with no engine.
pub(crate) fn join_rows(
    client: &dyn ManagerClient,
    rows: &mut Vec<Value>,
    strata: Vec<Value>,
    profiles: &str,
    tags: &Option<ManagerFile>,
) -> Result<(), ClientError> {
    for row in strata {
        let id = row["id"].as_str().unwrap_or_default();
        let Some(held) = rows.iter_mut().find(|held| {
            held["id"]
                .as_str()
                .is_some_and(|h| h.eq_ignore_ascii_case(id))
        }) else {
            rows.push(row);
            continue;
        };
        if let Some(engines) = held["engines"].as_array_mut() {
            engines.extend(row["engines"].as_array().cloned().unwrap_or_default());
        }
        for owner in row["usedBy"].as_array().cloned().unwrap_or_default() {
            if let Some(used) = held["usedBy"].as_array_mut() {
                if !used.contains(&owner) {
                    used.push(owner);
                }
            }
        }
        if held["model"] == "" {
            held["model"] = row["model"].clone();
        }
    }
    for section in ini::parse_sections(profiles) {
        let id = section.id;
        if id == "*"
            || rows.iter().any(|row| {
                row["id"]
                    .as_str()
                    .is_some_and(|h| h.eq_ignore_ascii_case(&id))
            })
        {
            continue;
        }
        rows.push(json!({
            "id": id,
            "model": "",
            "usedBy": client.used_by(&id)?,
            "tags": tags_in(tags, &id),
            "engines": [],
        }));
    }
    Ok(())
}

/// The three files a profile lives in, as the manager read them: the record (`None` on a node
/// not migrated) and each engine's form.
#[derive(Clone)]
struct Files {
    record: Option<String>,
    llama: String,
    strata: String,
}

fn read_files(client: &dyn ManagerClient) -> Result<Files, ClientError> {
    Ok(Files {
        record: record(client)?,
        llama: client
            .read_file(MODELS)?
            .map(|file| file.text)
            .unwrap_or_default(),
        strata: strata_pool(client)?
            .map(|file| file.text)
            .unwrap_or_default(),
    })
}

impl Files {
    fn form(&self, engine: Engine) -> &str {
        match engine {
            Engine::LlamaCpp => &self.llama,
            Engine::Strata => &self.strata,
        }
    }

    /// Whether `engine` has a form of profile `id`.
    fn has(&self, engine: Engine, id: &str) -> bool {
        id != "*" && ini::text::section_text(self.form(engine), id).is_some()
    }

    /// Profile `id`, matched in any letter case, as the section of the first file holding it
    /// spells it (the record, then the forms); `None` when no file does, and for `*`.
    fn spelled(&self, id: &str) -> Option<String> {
        self.record
            .iter()
            .chain([&self.llama, &self.strata])
            .flat_map(|text| ini::parse_sections(text))
            .map(|section| section.id)
            .find(|held| held != "*" && held.eq_ignore_ascii_case(id))
    }

    /// The document's revision: an unkeyed SHA-256 over the record's section, then each
    /// form's section in engine order, each preceded by its file's name.
    fn revision(&self, id: &str) -> String {
        let mut text = String::new();
        for (file, body) in [
            (RECORD, self.record.as_deref().unwrap_or_default()),
            (MODELS, &self.llama),
            (strata_profiles::MODELS, &self.strata),
        ] {
            text.push_str(&format!("{file}\n{}\n", section_body(body, id)));
        }
        sha256_hex(text.as_bytes())
    }

    /// The neutral values of profile `id`, in the neutral spelling and the file's order: the
    /// record's section, or on a node not migrated the neutral keys of its first form; of two
    /// lines of one key the later value, in the first one's place. Never the name.
    fn values(&self, id: &str) -> Vec<(String, String)> {
        let pairs: Vec<(String, String)> = match &self.record {
            Some(record) => ini::section_keys(record, id)
                .into_iter()
                .filter(|(key, _)| NEUTRAL_KEYS.contains(&key.as_str()))
                .collect(),
            None => ENGINES
                .iter()
                .find(|engine| self.has(**engine, id))
                .map(|engine| {
                    ini::section_keys(self.form(*engine), id)
                        .into_iter()
                        .filter_map(|(key, value)| {
                            neutral_of(*engine, &key).map(|key| (key.to_string(), value))
                        })
                        .collect()
                })
                .unwrap_or_default(),
        };
        let mut out: Vec<(String, String)> = Vec::new();
        for (key, value) in pairs {
            if key != NAME_KEY {
                put(&mut out, key, Some(value));
            }
        }
        out
    }

    /// The keys of `engine`'s form of `id` in the file's order: no name key and no neutral key.
    fn form_values(&self, engine: Engine, id: &str) -> Vec<(String, String)> {
        form_keys(engine, self.form(engine), id)
    }
}

/// The keys of section `id` of `text`, `engine`'s form, in the file's order, the name keys and
/// the neutral keys left out.
fn form_keys(engine: Engine, text: &str, id: &str) -> Vec<(String, String)> {
    ini::section_keys(text, id)
        .into_iter()
        .filter(|(key, _)| {
            !pai_core::profile_ids::is_name_key(key) && neutral_of(engine, key).is_none()
        })
        .collect()
}

/// The neutral key a form's key stands for: the engine's own spelling or the neutral one.
fn neutral_of(engine: Engine, key: &str) -> Option<&'static str> {
    neutral_key(engine, key).or_else(|| NEUTRAL_KEYS.iter().find(|n| **n == key).copied())
}

/// `list` with `key` set to `value` where it stands (appended when new), or removed for `None`.
fn put(list: &mut Vec<(String, String)>, key: String, value: Option<String>) {
    let at = list.iter().position(|(held, _)| *held == key);
    match (at, value) {
        (Some(at), Some(value)) => list[at].1 = value,
        (None, Some(value)) => list.push((key, value)),
        (Some(at), None) => {
            list.remove(at);
        }
        (None, None) => {}
    }
}

fn object(pairs: Vec<(String, String)>) -> Value {
    Value::Object(
        pairs
            .into_iter()
            .map(|(key, value)| (key, json!(value)))
            .collect::<Map<_, _>>(),
    )
}

/// `GET /api/profiles/model/{id}/document`: the record and both forms of one profile, read as
/// the signed-in user over one connect. 404 `no-model-profile-named` for an id no file holds and
/// for `*`; the failures are [`read_failed`]'s.
async fn read(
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
    let strata_on = strata_profiles::listed(&crate::node::installed_engines(versions_dir).await);
    let name = id.clone();
    let read = names::with_names(
        connect,
        timeout,
        identity.user,
        move |client| document(client, &name, strata_on),
        Option::is_some,
    );
    match read.await {
        Ok((None, _)) => not_found(&id),
        Ok((Some(mut document), names)) => {
            names::put_own_name(&mut document, "model", &names);
            for shadow in document["shadows"].as_array_mut().into_iter().flatten() {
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

/// The document of profile `id`, `None` when no file holds it.
fn document(
    client: &dyn ManagerClient,
    id: &str,
    strata_on: bool,
) -> Result<Option<Value>, ClientError> {
    let files = read_files(client)?;
    let Some(id) = files.spelled(id) else {
        return Ok(None);
    };
    let id = id.as_str();
    let pool = pool_with_texts(client)?;
    let mut used_by = shadow_owners(&pool, id);
    if files.has(Engine::Strata, id) {
        for owner in client.used_by(id)? {
            if !used_by.contains(&owner) {
                used_by.push(owner);
            }
        }
    }
    let mut shadows = shadows_of_model(&pool, id);
    if !shadows.is_empty() {
        // The engine of each Shadow's instance profile is its server profile's.
        let servers = match client.server_profiles() {
            Ok(servers) => servers,
            Err(ClientError::NotAuthorized) => return Err(ClientError::NotAuthorized),
            Err(_) => Vec::new(),
        };
        for shadow in &mut shadows {
            let engine = pool
                .iter()
                .find(|profile| shadow["profile"] == profile.id.as_str())
                .and_then(|profile| {
                    servers
                        .iter()
                        .find(|server| server.id == profile.server_profile)
                })
                .map_or(crate::ENGINE_LLAMA_CPP, |server| server.engine.as_str());
            shadow["engine"] = json!(engine);
        }
    }
    let llama = if files.has(Engine::LlamaCpp, id) {
        let comments = ini::parse_sections(&files.llama)
            .into_iter()
            .find(|section| section.id.eq_ignore_ascii_case(id))
            .map(|section| section.comments)
            .unwrap_or_default();
        let origin = match client.model_origin(id) {
            Ok(origin) => origin_json(origin),
            Err(ClientError::Invalid(_) | ClientError::Other(_)) => Value::Null,
            Err(failure) => return Err(failure),
        };
        json!({
            "available": true,
            "values": object(files.form_values(Engine::LlamaCpp, id)),
            "projectUrl": ini::project_url_of(&comments),
            "origin": origin,
        })
    } else {
        Value::Null
    };
    let strata = if files.has(Engine::Strata, id) {
        json!({
            "available": strata_on,
            "values": object(files.form_values(Engine::Strata, id)),
        })
    } else {
        Value::Null
    };
    Ok(Some(json!({
        "id": id,
        "values": object(files.values(id)),
        "tags": tags_in(&client.read_file(MODEL_TAGS)?, id),
        "revision": files.revision(id),
        "usedBy": used_by,
        "shadows": shadows,
        "forms": { "llama.cpp": llama, "strata": strata },
    })))
}

/// The body of a save: the revision it started from, the changes of the neutral values, and
/// the changes of each form it names, in engine order.
struct SaveBody {
    revision: String,
    values: Edits,
    forms: Vec<(Engine, Edits)>,
}

/// The body of `PUT .../document`, checked with no manager call: 400 `model-profiles-malformed`
/// for a key outside its list or a value that is no text (or `null`); 422 `comment-markers` on
/// the llama.cpp form ([`parse_body`]).
fn parse_save(body: &Value) -> Result<SaveBody, BodyError> {
    let revision = body
        .get("revision")
        .and_then(Value::as_str)
        .ok_or(BodyError::Malformed)?
        .to_string();
    let values = strata_profiles::body_values(body).ok_or(BodyError::Malformed)?;
    let mut checked: Edits = Vec::with_capacity(values.len());
    for (key, value) in values {
        if key == NAME_KEY || !NEUTRAL_KEYS.contains(&key.as_str()) {
            return Err(BodyError::Malformed);
        }
        let value = match value {
            Some(text) => {
                let text = text.trim_matches([' ', '\t']);
                if text.is_empty() {
                    return Err(BodyError::Malformed);
                }
                Some(text.to_string())
            }
            None => None,
        };
        checked.push((key, value));
    }
    let mut forms: Vec<(Engine, Edits)> = Vec::new();
    if let Some(sent) = body.get("forms") {
        let sent = sent.as_object().ok_or(BodyError::Malformed)?;
        for (name, changes) in sent {
            let engine = Engine::from_name(name).ok_or(BodyError::Malformed)?;
            let keys = changes.as_object().ok_or(BodyError::Malformed)?;
            let edits = match engine {
                Engine::LlamaCpp => {
                    if keys.keys().any(|key| neutral_key(engine, key).is_some()) {
                        return Err(BodyError::Malformed);
                    }
                    parse_body(&json!({ "revision": revision, "values": changes }))?.1
                }
                Engine::Strata => {
                    if !keys.keys().all(|key| {
                        strata_cfg::MODEL_KEYS.contains(&key.as_str())
                            && key != NAME_KEY
                            && !NEUTRAL_KEYS.contains(&key.as_str())
                    }) {
                        return Err(BodyError::Malformed);
                    }
                    strata_profiles::body_values(&json!({ "values": changes }))
                        .ok_or(BodyError::Malformed)?
                }
            };
            forms.push((engine, edits));
        }
    }
    forms.sort_by_key(|(engine, _)| ENGINES.iter().position(|e| e == engine));
    Ok(SaveBody {
        revision,
        values: checked,
        forms,
    })
}

/// Why a save's write failed: the failure and the engine of the call it came from (`None` for a
/// read).
struct Failed {
    engine: Option<Engine>,
    failure: ClientError,
}

/// `answer` with `saved` added to its JSON body when a call had written: every failure after a
/// partial write says so, so the page reads the document again.
async fn carrying_saved(answer: Response, saved: &[&'static str]) -> Response {
    if saved.is_empty() || answer.status().is_success() {
        return answer;
    }
    let (parts, body) = answer.into_parts();
    let bytes = axum::body::to_bytes(body, usize::MAX)
        .await
        .unwrap_or_default();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({}));
    doc["saved"] = json!(saved);
    (parts.status, axum::Json(doc)).into_response()
}

/// `PUT /api/profiles/model/{id}/document`: the save of one profile, as the signed-in user. The
/// body is checked first ([`parse_save`]), then the three files are read: a profile no form
/// holds is 404, a stale revision 409 `model-profile-changed-elsewhere`, a form the profile
/// lacks 400. The llama.cpp form passes the model source checks ([`source_checks`]). Each form
/// in the body is one `UpdateModelProfileAs`, llama.cpp first, each with the whole neutral
/// values and the whole form; a body of values alone is one call on the first form. Before
/// each later call the files are read again, and a change by another writer (that form's
/// section, or the record's neutral values) stops the save with 409. The answer is
/// `{"revision", "running", "notConverged"}`; a keyed refusal is 422 with `part` and `saved`,
/// and every failure after a call wrote carries `saved` too; on a 504 it is a lower bound, the
/// call in flight being unknown.
async fn save(
    connect: Connect,
    timeout: Duration,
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
        Err(rejection) => return body_refusal(&rejection, "model-profiles-malformed"),
    };
    let Some(body) = json_body(&headers, &body) else {
        return error(StatusCode::BAD_REQUEST, "model-profiles-malformed", &[]);
    };
    let request = match parse_save(&body) {
        Ok(request) => request,
        Err(BodyError::Malformed) => {
            return error(StatusCode::BAD_REQUEST, "model-profiles-malformed", &[])
        }
        Err(BodyError::Refused { key, args, field }) => {
            let doc = json!({ "key": key, "args": args, "field": field });
            return (StatusCode::UNPROCESSABLE_ENTITY, axum::Json(doc)).into_response();
        }
    };
    let started = Instant::now();
    let user = identity.user;
    let ask = tokio::task::spawn_blocking(move || -> Result<_, ClientError> {
        let client = connect(Some(user.as_str()))?;
        let files = read_files(&*client)?;
        Ok((Arc::new(client), files))
    });
    let (client, files) = match tokio::time::timeout(timeout, ask).await {
        Err(_) => return error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]),
        Ok(Err(_)) => return error(StatusCode::BAD_GATEWAY, "client-other", &[]),
        Ok(Ok(Err(failure))) => return switch_failure(&sessions, &session, failure, false),
        Ok(Ok(Ok(read))) => read,
    };
    let Some(id) = files.spelled(&id) else {
        return not_found(&id);
    };
    if files.revision(&id) != request.revision {
        return error(StatusCode::CONFLICT, "model-profile-changed-elsewhere", &[]);
    }
    let Some(first) = ENGINES.into_iter().find(|engine| files.has(*engine, &id)) else {
        return not_found(&id);
    };
    if request
        .forms
        .iter()
        .any(|(engine, _)| !files.has(*engine, &id))
    {
        return error(StatusCode::BAD_REQUEST, "model-profiles-malformed", &[]);
    }
    let mut values = files.values(&id);
    for (key, value) in &request.values {
        put(&mut values, key.clone(), value.clone());
    }
    let mut calls: Vec<(Engine, Vec<(String, String)>)> = Vec::new();
    if request.forms.is_empty() {
        calls.push((first, files.form_values(first, &id)));
    }
    for (engine, edits) in &request.forms {
        let text = match engine {
            Engine::LlamaCpp => {
                match source_checks(
                    &sessions,
                    &session,
                    Arc::clone(&client),
                    timeout,
                    &files.llama,
                    &id,
                    edits,
                )
                .await
                {
                    Ok(text) => text,
                    Err(answer) => return *answer,
                }
            }
            Engine::Strata => apply(edits, &files.strata, &id),
        };
        calls.push((*engine, form_keys(*engine, &text, &id)));
    }
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let answered = Arc::new(Mutex::new(String::new()));
    let landed_as = answered.clone();
    let profile = id.clone();
    let saved = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let written = saved.clone();
    let ask = tokio::task::spawn_blocking(move || -> Result<Affected, Failed> {
        let mut touched = Affected::default();
        let first = files;
        let mut files = first.clone();
        let sorted = |mut list: Vec<(String, String)>| {
            list.sort();
            list
        };
        for (at, (engine, form)) in calls.iter().enumerate() {
            if at > 0 {
                files = read_files(&**client).map_err(|failure| Failed {
                    engine: None,
                    failure,
                })?;
                // Another writer between the calls: this form's section is no longer the one
                // first read, or the record's neutral values are not the ones the first call
                // sent. The save stops before writing over it.
                let moved = section_body(files.form(*engine), &profile)
                    != section_body(first.form(*engine), &profile)
                    || (files.record.is_some()
                        && sorted(files.values(&profile)) != sorted(values.clone()));
                if moved {
                    return Err(Failed {
                        engine: None,
                        failure: ClientError::Changed,
                    });
                }
            }
            let view = pai_core::model_pool::view(
                *engine,
                files.record.as_deref().unwrap_or_default(),
                files.form(*engine),
            );
            let revision = ini::text::section_text(&view, &profile).unwrap_or_default();
            if !mine.may_write() {
                return Ok(Affected::default());
            }
            let got = client
                .update_model_profile(&profile, engine.name(), &values, form, &revision)
                .map_err(|failure| Failed {
                    engine: Some(*engine),
                    failure,
                })?;
            written
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(engine.name());
            for running in got.running {
                if !touched.running.contains(&running) {
                    touched.running.push(running);
                }
            }
            touched.not_converged.extend(got.not_converged);
        }
        mine.landed();
        if let Ok(files) = read_files(&**client) {
            *landed_as.lock().unwrap_or_else(|e| e.into_inner()) = files.revision(&profile);
        }
        Ok(touched)
    });
    let left = write_timeout.saturating_sub(started.elapsed());
    let snapshot =
        |saved: &Mutex<Vec<&'static str>>| saved.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let answer = match tokio::time::timeout(left, ask).await {
        Ok(Ok(Ok(touched))) => axum::Json(crate::instance_pool::save_answer(
            &names::answered(&answered),
            &touched,
        ))
        .into_response(),
        Ok(Ok(Err(Failed {
            engine: Some(engine),
            failure: ClientError::Invalid(refusal),
        }))) => {
            let field = field_of(refusal.key, &refusal.values);
            let neutral = field
                .as_deref()
                .and_then(|field| neutral_of(Engine::LlamaCpp, field));
            let part = match neutral {
                Some(key) if request.values.iter().any(|(sent, _)| sent == key) => "model",
                _ => engine.name(),
            };
            let mut doc = json!({
                "key": refusal.key, "args": refusal.values, "part": part, "saved": snapshot(&saved),
            });
            if let Some(field) = field {
                doc["field"] = json!(field);
            }
            (StatusCode::UNPROCESSABLE_ENTITY, axum::Json(doc)).into_response()
        }
        Ok(Ok(Err(failed))) => switch_failure(&sessions, &session, failed.failure, state.sent()),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
        Err(_) => timeout_answer(
            state.timed_out(),
            axum::Json(crate::instance_pool::save_answer(
                &names::answered(&answered),
                &Affected::default(),
            ))
            .into_response(),
        ),
    };
    // Read after `timed_out()`, which bars any further write: no call that wrote is left out.
    carrying_saved(answer, &snapshot(&saved)).await
}

/// `DELETE /api/profiles/model/{id}/forms/{engine}`: `RemoveModelProfileFormAs`, answered
/// `{"running", "notConverged"}`. An engine that is not one is 404 `unknown-route` with the
/// manager not asked; `model-profile-assigned` is 409, `no-model-profile-named` 404, another
/// keyed refusal 422.
async fn remove_form(
    connect: Connect,
    write_timeout: Duration,
    sessions: Arc<Sessions>,
    id: String,
    engine: String,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let Some(engine) = Engine::from_name(&engine) else {
        return error(StatusCode::NOT_FOUND, "unknown-route", &[]);
    };
    let user = identity.user;
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let ask = tokio::task::spawn_blocking(move || -> Result<Affected, ClientError> {
        let client = connect(Some(user.as_str()))?;
        if !mine.may_write() {
            return Err(ClientError::Unavailable);
        }
        let touched = client.remove_model_profile_form(&id, engine.name())?;
        mine.landed();
        Ok(touched)
    });
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(touched))) => {
            axum::Json(crate::instance_pool::affected_of(&touched)).into_response()
        }
        Ok(Ok(Err(ClientError::Invalid(refusal)))) => {
            let status = match refusal.key {
                "model-profile-assigned" => StatusCode::CONFLICT,
                "no-model-profile-named" => StatusCode::NOT_FOUND,
                _ => StatusCode::UNPROCESSABLE_ENTITY,
            };
            let doc = json!({ "key": refusal.key, "args": refusal.values });
            (status, axum::Json(doc)).into_response()
        }
        Ok(Ok(Err(failure))) => switch_failure(&sessions, &session, failure, state.sent()),
        Ok(Err(_)) => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
        Err(_) => timeout_answer(
            state.timed_out(),
            axum::Json(crate::instance_pool::affected_of(&Affected::default())).into_response(),
        ),
    }
}

/// The engine the query of `GET .../model-info` names: `Ok(None)` with no query, `Ok(Some(_))`
/// for exactly `engine=llama.cpp` or `engine=strata`, `Err(())` for anything else.
pub(crate) fn info_engine(query: Option<&str>) -> Result<Option<Engine>, ()> {
    let Some(query) = query else {
        return Ok(None);
    };
    query
        .strip_prefix("engine=")
        .and_then(Engine::from_name)
        .map(Some)
        .ok_or(())
}
