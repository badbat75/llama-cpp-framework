//! The profile name keys and rules per kind, the render's name-key strip, and
//! the apply of the rekey map `rekey-map.ini` (`ARCHITECTURE.md`, "Amendment:
//! generated ids for every profile", UR1). Pure code: texts in, texts out, no
//! path read. The ids themselves are drawn by `ids::generate_id` (UL1a),
//! reused unchanged.

use crate::checks::{self, Refusal};
use crate::ini;

/// The key of a server profile's name, in the `[Server]` section of
/// `server@<id>.ini`.
pub const SERVER_PROFILE_NAME_KEY: &str = "Name";

/// The key of a model profile's name, in its section of `models.ini`. It is
/// not a llama-server argument, so the render leaves it out and writes the
/// section's header as its value.
pub const MODEL_NAME_KEY: &str = "display-name";

/// The key of an instance profile's name, in its section of
/// `instance-profiles.ini`.
pub const INSTANCE_PROFILE_NAME_KEY: &str = "Name";

/// The key of an instance's instance profile, in its section of
/// `instances.ini`: a reference, so it holds an id.
pub const INSTANCE_PROFILE_KEY: &str = "InstanceProfile";

/// The key of an instance profile's server profile, in its section of
/// `instance-profiles.ini`: a reference, so it holds an id.
pub const SERVER_PROFILE_KEY: &str = "ServerProfile";

/// Every key that holds a name or a reference, so a name: the keys the render
/// of a file an engine reads leaves out, so an engine never sees a profile id
/// (`ARCHITECTURE.md`, "Invariant: an engine never sees a profile id").
pub const NAME_KEYS: [&str; 4] = [
    MODEL_NAME_KEY,
    SERVER_PROFILE_NAME_KEY,
    SERVER_PROFILE_KEY,
    INSTANCE_PROFILE_KEY,
];

/// A profile kind, as the amendment's table names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Server,
    Model,
    InstanceProfile,
}

/// The key that holds `kind`'s name.
pub fn name_key(kind: Kind) -> &'static str {
    match kind {
        Kind::Server => SERVER_PROFILE_NAME_KEY,
        Kind::Model => MODEL_NAME_KEY,
        Kind::InstanceProfile => INSTANCE_PROFILE_NAME_KEY,
    }
}

/// The value of `key` in `keys`, trimmed; `None` when the key is absent or its
/// value is blank.
fn named_value(keys: &[(String, String)], key: &str) -> Option<String> {
    keys.iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// The name of a profile of `kind` with the keys `keys` of its section: the
/// trimmed value of the kind's name key, else `id`; a value holding a control
/// character is no name.
pub fn display_name(keys: &[(String, String)], kind: Kind, id: &str) -> String {
    match named_value(keys, name_key(kind)) {
        Some(name) if !name.chars().any(char::is_control) => name,
        _ => id.to_string(),
    }
}

/// `text` with `name` set as `key` of `section`, unless the section already
/// names itself: a name set before the map is kept, a blank one is no name.
/// A missing section changes nothing.
fn name_if_none(text: &str, section: &str, key: &str, name: &str) -> String {
    if named_value(&ini::section_keys(text, section), key).is_some() {
        return text.to_string();
    }
    ini::text::set_key(text, section, key, name)
}

/// True when `key` names one of [`NAME_KEYS`], in any letter case. A longer
/// key that starts with one (`Named`, `display-name-alt`) is not one.
pub fn is_name_key(key: &str) -> bool {
    NAME_KEYS.iter().any(|name| name.eq_ignore_ascii_case(key))
}

/// A profile name of `kind`. A model's name is the model name clients send, so
/// it keeps the model profile id rule ([`checks::model_profile_id`]); a server
/// and an instance profile name follows the label text rule: 1 to
/// [`checks::LABEL_MAX`] characters, no control character, no `;` or `#`.
pub fn check_name(kind: Kind, name: &str) -> Result<(), Refusal> {
    match kind {
        Kind::Model => checks::model_profile_id(name),
        Kind::Server | Kind::InstanceProfile => {
            checks::comment_markers(name_key(kind), name)?;
            if name.is_empty()
                || name.chars().count() > checks::LABEL_MAX
                || name.chars().any(char::is_control)
            {
                return Err(Refusal {
                    key: "profile-bad-name",
                    values: vec![name.to_string()],
                });
            }
            Ok(())
        }
    }
}

/// A name unique among `existing`, the names of the same kind the node holds:
/// the compare ignores the letter case, as the names are looked up.
pub fn check_names_unique(
    name: &str,
    existing: impl IntoIterator<Item = impl AsRef<str>>,
) -> Result<(), Refusal> {
    if existing
        .into_iter()
        .any(|other| other.as_ref().eq_ignore_ascii_case(name))
    {
        return Err(Refusal {
            key: "profile-name-taken",
            values: vec![name.to_string()],
        });
    }
    Ok(())
}

/// `text` as an engine reads it: every line of a name key dropped from every
/// section, every other byte kept (a comment, a longer key that starts with a
/// name key, the section headers).
pub fn strip_name_keys(text: &str) -> String {
    text.split_inclusive('\n')
        .filter(|line| !ini::key_of_line(line).is_some_and(|(key, _)| is_name_key(&key)))
        .collect()
}

/// `text` with the lines of `kind`'s name key dropped, every other byte kept:
/// a copy carries no name, so the profile it makes is named by its id.
pub fn drop_name_key(text: &str, kind: Kind) -> String {
    let key = name_key(kind);
    text.split_inclusive('\n')
        .filter(|line| !ini::key_of_line(line).is_some_and(|(k, _)| k.eq_ignore_ascii_case(key)))
        .collect()
}

/// `text` with the name key of `kind` in each section of `held` set as `held`
/// has it: `held`'s value, or no line when `held` names none (absent or
/// blank). A section `held` lacks is left as `text` has it, so a section the
/// save adds keeps its own name and one the save removed stays removed.
pub fn keep_names(text: &str, held: &str, kind: Kind) -> String {
    let key = name_key(kind);
    ini::parse_sections(held)
        .into_iter()
        .fold(text.to_string(), |text, section| {
            match named_value(&ini::section_keys(held, &section.id), key) {
                Some(value) => ini::text::set_key(&text, &section.id, key, &value),
                None => ini::text::remove_key(&text, &section.id, key),
            }
        })
}

/// The rekey map `rekey-map.ini` (the amendment's migration step 2): one
/// section per kind, `old = <new id>` lines, every new id chosen once.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RekeyMap {
    pub server: Vec<(String, String)>,
    pub model: Vec<(String, String)>,
    pub instance: Vec<(String, String)>,
}

/// The text of `rekey-map.ini` as the map: one section per kind, each line
/// `old = <new id>`, in the file's order. A section the file does not have is
/// empty.
pub fn parse_rekey_map(text: &str) -> RekeyMap {
    RekeyMap {
        server: ini::section_keys(text, "server"),
        model: ini::section_keys(text, "model"),
        instance: ini::section_keys(text, "instance"),
    }
}

/// The id `old` maps to in `names`, by the spelling the section lookups use:
/// the letter case is ignored.
fn mapped<'a>(names: &'a [(String, String)], old: &str) -> Option<&'a str> {
    names
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(old))
        .map(|(_, id)| id.as_str())
}

/// The section ids of `text`, in the file's own order.
fn section_ids(text: &str) -> Vec<String> {
    ini::parse_sections(text)
        .into_iter()
        .map(|section| section.id)
        .collect()
}

/// `text` with the value of every line of `key` that names one of `names`
/// replaced by the id it maps to, in every section. Every other byte kept.
fn map_values(text: &str, key: &str, names: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for id in section_ids(text) {
        for (line_key, value) in ini::section_keys(text, &id) {
            if line_key.eq_ignore_ascii_case(key) {
                if let Some(new) = mapped(names, &value) {
                    out = ini::text::set_key(&out, &id, key, new);
                }
            }
        }
    }
    out
}

/// The section's name with the map applied: a profile's `[<p>]` header and an
/// entry's `[<p>/<m>]` header, each half mapped on its own when the map names
/// it and kept otherwise. `None` when nothing maps, so a section already at its
/// ids is left alone.
fn map_profile_header(id: &str, map: &RekeyMap) -> Option<String> {
    match id.split_once('/') {
        Some((profile, model)) => {
            let new_profile = mapped(&map.instance, profile).unwrap_or(profile);
            let new_model = mapped(&map.model, model).unwrap_or(model);
            if new_profile == profile && new_model == model {
                None
            } else {
                Some(format!("{new_profile}/{new_model}"))
            }
        }
        None => mapped(&map.instance, id).map(str::to_string),
    }
}

/// `models.ini` with the map applied (the amendment's step 3): each model's
/// section header becomes its id and the old name goes in as
/// [`MODEL_NAME_KEY`]. The `[*]` section and every key are left as they are.
/// Idempotent: a section already at its id, and its name line, are untouched.
pub fn apply_map_models(models: &str, map: &RekeyMap) -> String {
    let mut out = models.to_string();
    for (old, id) in &map.model {
        // A section already at its id takes its old name too, unless a name is
        // set: a resumed apply keeps a display-name the user renamed (UR1
        // review gap 1).
        let renamed = rename_section(&out, old, id);
        out = name_if_none(&renamed, id, MODEL_NAME_KEY, old);
    }
    out
}

/// `instance-profiles.ini` with the map applied: the `[<p>]` headers, the
/// `[<p>/<m>]` entry prefixes and halves, and the [`SERVER_PROFILE_KEY`]
/// values become ids, each profile section takes its old name as
/// [`INSTANCE_PROFILE_NAME_KEY`], and each Shadow's `same-as` follows its
/// original's rename. Idempotent, as every other apply.
pub fn apply_map_instance_profiles(profiles: &str, map: &RekeyMap) -> String {
    let mut out = profiles.to_string();
    for id in section_ids(profiles) {
        let Some(new) = map_profile_header(&id, map) else {
            continue;
        };
        out = rename_section(&out, &id, &new);
        // An entry names no profile of its own, so it takes no name.
        if !id.contains('/') {
            out = name_if_none(&out, &new, INSTANCE_PROFILE_NAME_KEY, &id);
        }
    }
    // A profile already at its id takes its old name too, unless a name is set.
    for (old, new) in &map.instance {
        out = name_if_none(&out, new, INSTANCE_PROFILE_NAME_KEY, old);
    }
    // A Shadow names its original by `same-as`: the original's section may have
    // been renamed to its id, so the name it points at follows (STEP 31).
    let out = map_values(&out, crate::instance_profiles::SAME_AS, &map.model);
    map_values(&out, SERVER_PROFILE_KEY, &map.server)
}

/// `instances.ini` with the map applied: every [`INSTANCE_PROFILE_KEY`] value
/// becomes the id of the instance profile it names. Every section header and
/// every other key is kept: an instance's own id is the instance re-key's work
/// (UL0).
pub fn apply_map_instances(instances: &str, map: &RekeyMap) -> String {
    map_values(instances, INSTANCE_PROFILE_KEY, &map.instance)
}

/// A `server@<old>.ini`'s text as `server@<id>.ini`: the old name goes into
/// `[Server]` as [`SERVER_PROFILE_NAME_KEY`] unless a name is set already, every
/// other key kept. Idempotent: a file that has its `Name` comes back byte for
/// byte.
pub fn apply_map_server_file(text: &str, old_name: &str) -> String {
    name_if_none(text, "Server", SERVER_PROFILE_NAME_KEY, old_name)
}

/// `text` with the section `old` renamed to `new`, unchanged when the rename is
/// refused: `old` is gone (the file is migrated) or `new` is taken (a clash,
/// which the map is built to avoid).
fn rename_section(text: &str, old: &str, new: &str) -> String {
    ini::text::rename_section(text, old, new).unwrap_or_else(|_| text.to_string())
}

#[cfg(test)]
#[path = "profile_ids_tests.rs"]
mod tests;
