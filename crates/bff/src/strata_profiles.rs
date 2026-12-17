//! The Strata server and model profile documents and saves (98b.B1 and 98c.B1,
//! `fe/briefs/98b-strata-server-profile.md` and `98c-strata-model-profile.md`).
//! A profile in Strata's pool is read from and written to Strata's own files,
//! `strata/server@<id>.ini` and `strata/models.ini`, through the manager's
//! `ReadFile` and `WriteFileIf`. This module holds the pure parts: the names of
//! those files, the keys the bff checks before the manager writes (the manager
//! checks the values), the text an edit makes, and the documents the pages read.

use pai_core::checks::Refusal;
use pai_core::{ini, strata_cfg};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The engine name of Strata's profiles, the one `GET /api/engines` lists it by.
pub(crate) const ENGINE_STRATA: &str = pai_core::engine::Engine::Strata.name();

/// Whether the engines the node installed include Strata. Every Strata read and
/// write of a route is made only then, so a node without Strata makes the calls
/// it always made.
pub(crate) fn listed(engines: &[pai_core::versions::Engine]) -> bool {
    engines.iter().any(|engine| engine.engine == ENGINE_STRATA)
}

/// The manager's name of Strata's model profile pool.
pub(crate) const MODELS: &str = "strata/models.ini";

/// The manager's name of Strata's server profile `id`.
pub(crate) fn server_file(id: &str) -> String {
    format!("strata/server@{id}.ini")
}

/// The values a Strata `[Server]` section shows for a key the file does not name
/// (98b section 1).
fn server_defaults() -> Value {
    json!({ "ShutdownTimeout": "30", "AnswerRoom": "on", "ReasoningCloseRetry": "off" })
}

/// Whether `text` holds a section `id`, in any letter case of the name.
pub(crate) fn holds(text: &str, id: &str) -> bool {
    ini::parse_sections(text)
        .iter()
        .any(|section| section.id.eq_ignore_ascii_case(id))
}

/// The keys of section `id` of `text` as the file spells them; none when the
/// section is not there.
fn keys_of(text: &str, id: &str) -> BTreeMap<String, String> {
    ini::parse_sections(text)
        .into_iter()
        .find(|section| section.id.eq_ignore_ascii_case(id))
        .map(|section| section.keys)
        .unwrap_or_default()
}

/// The document of a Strata server profile (98b section 1): its `values`, the
/// installed `backends` by name and whether the engine is `available`, the
/// revision the save sends back. The caller adds the instance and the `usedBy`.
pub(crate) fn server_document(
    text: &str,
    revision: &str,
    backends: &[String],
    available: bool,
) -> Value {
    json!({
        "engine": ENGINE_STRATA,
        "engineAvailable": available,
        "values": keys_of(text, "Server"),
        "defaults": server_defaults(),
        "backends": backends,
        "revision": revision,
    })
}

/// The document of a Strata model profile (98c section 1): the envelope of the
/// llama.cpp model document, with Strata's `engine` and its keys as `values`; its
/// `id` is the section's own spelling of the name.
pub(crate) fn model_document(text: &str, id: &str, revision: &str, available: bool) -> Value {
    let section_id = ini::parse_sections(text)
        .into_iter()
        .find(|section| section.id.eq_ignore_ascii_case(id))
        .map_or_else(|| id.to_string(), |section| section.id);
    json!({
        "id": section_id,
        "engine": ENGINE_STRATA,
        "engineAvailable": available,
        "enabled": true,
        "values": keys_of(text, id),
        "projectUrl": Value::Null,
        "revision": revision,
    })
}

/// The `values` of a save's body: each key to its text, or to `None` for a `null`
/// (the key is removed). An absent `values` is none. `None` when the body's
/// `values` is not an object or holds a value that is neither text nor `null`, or
/// a text that carries a line break or another control character.
pub(crate) fn body_values(body: &Value) -> Option<Vec<(String, Option<String>)>> {
    let Some(values) = body.get("values") else {
        return Some(Vec::new());
    };
    values
        .as_object()?
        .iter()
        .map(|(key, value)| match value {
            Value::Null => Some((key.clone(), None)),
            Value::String(text) if !text.chars().any(char::is_control) => {
                Some((key.clone(), Some(text.clone())))
            }
            _ => None,
        })
        .collect()
}

/// The text of a Strata server profile after a save (98b.B1): each key a Strata
/// server key (`server-unknown-key` names the first that is not) set in the
/// `[Server]` section of `current`, or removed for `null`. The values are checked
/// by the manager's `server_from_ini` when it writes the file.
pub(crate) fn server_text(
    current: &str,
    values: &[(String, Option<String>)],
) -> Result<String, Refusal> {
    apply(current, "Server", values, strata_cfg::check_server_key)
}

/// The text of Strata's model profile `id` after a save (98c.B1), as
/// [`server_text`] with the model keys (`model-profile-unknown-key`).
pub(crate) fn model_text(
    current: &str,
    id: &str,
    values: &[(String, Option<String>)],
) -> Result<String, Refusal> {
    apply(current, id, values, strata_cfg::check_model_key)
}

/// `current` with each pair written into section `section`, after its key passes
/// `check`. The first refused key stops the edit: nothing is written.
fn apply(
    current: &str,
    section: &str,
    values: &[(String, Option<String>)],
    check: fn(&str) -> Result<(), Refusal>,
) -> Result<String, Refusal> {
    let mut text = current.to_string();
    for (key, value) in values {
        check(key)?;
        text = match value {
            Some(value) => ini::text::set_key(&text, section, key, value),
            None => ini::text::remove_key(&text, section, key),
        };
    }
    Ok(text)
}
