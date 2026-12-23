//! The node's models folder: `manager.ini`'s `[Node] ModelsDir` and the
//! migration that fills it, the pure halves of ARCHITECTURE.md's "One models
//! folder for every engine" amendment (6) (slice F1a).
//!
//! The parsing of a text, the per-OS default and the fill that decides what
//! the migration writes: each answers without touching a file, so the caller
//! (the manager, in slice F2) owns the read, the write and the log. The fill's
//! conflict list is the log's: every server profile whose folder differs from
//! the chosen one, with its folder.

use std::path::PathBuf;

/// A server profile's `ModelsDir`, as the pool holds it: the profile's id and
/// the folder its line names, or none when the profile has no line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerProfileFolder {
    pub id: String,
    pub models_dir: Option<PathBuf>,
}

/// What the migration writes into `manager.ini`'s `[Node] ModelsDir`: the
/// folder, and on a conflict every server profile whose folder differs from
/// it, with that profile's folder. `conflicts` never holds the default profile,
/// whose folder is `dir`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fill {
    pub dir: PathBuf,
    pub conflicts: Vec<(String, PathBuf)>,
}

/// A `[Node] ModelsDir` text, resolved: the folder every engine on this node
/// uses, and, when the file's value was refused, the reason the default is
/// used instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeModelsDir {
    pub dir: PathBuf,
    pub reason: Option<ModelsDirReason>,
}

/// Why a `[Node] ModelsDir` value was refused: the key of its text in
/// `cli.toml` (whose `{0}` is `value`) and the value as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelsDirReason {
    pub key: &'static str,
    pub value: String,
}

/// The trimmed value of `key` in `manager.ini`'s `[Node]` section, the first
/// such line, or `None` when the section or the key is missing.
pub fn node_key<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut in_node = false;
    for line in crate::ini::split_bom(text).1.lines() {
        let line = line.trim();
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            in_node = name.trim().eq_ignore_ascii_case("Node");
            continue;
        }
        if !in_node || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some((k, rest)) = line.split_once('=') {
            if k.trim().eq_ignore_ascii_case(key) {
                return Some(rest.trim());
            }
        }
    }
    None
}

/// Resolve `manager.ini`'s text: the `[Node] ModelsDir` value when it is an
/// absolute path, refused (and the default answered) when it is relative, empty
/// or holds a `;`, and the default with no reason when the section or key is
/// missing.
pub fn parse_models_dir(text: &str) -> NodeModelsDir {
    models_dir_setting(text).unwrap_or_else(|| NodeModelsDir {
        dir: crate::paths::default_models_dir(),
        reason: None,
    })
}

/// The form of `parse_models_dir` that answers `None` when the text has no
/// `[Node] ModelsDir` key (a missing section or key), and the resolved value
/// otherwise, a refused one included.
pub fn models_dir_setting(text: &str) -> Option<NodeModelsDir> {
    let value = node_key(text, "ModelsDir")?.to_string();
    if value.is_empty() || value.contains(';') || !PathBuf::from(&value).is_absolute() {
        return Some(NodeModelsDir {
            dir: crate::paths::default_models_dir(),
            reason: Some(ModelsDirReason {
                key: "node-models-dir-refused",
                value,
            }),
        });
    }
    Some(NodeModelsDir {
        dir: PathBuf::from(value),
        reason: None,
    })
}

/// The range of the engines' instances when `manager.ini` names none.
pub const DEFAULT_ENGINE_PORTS: std::ops::RangeInclusive<u16> = 23620..=23699;

/// `[Node] EnginePorts` of `manager.ini`: the range the engines' instances take
/// their ports from (ARCHITECTURE.md "Default TCP ports"). No key, the default
/// range; a value that is not two ports from 1024 up joined by `-`, the first
/// not above the last, is refused with `engine-ports-invalid` and the value.
pub fn engine_ports(text: &str) -> Result<std::ops::RangeInclusive<u16>, crate::checks::Refusal> {
    let value = node_key(text, "EnginePorts");
    let Some(value) = value else {
        return Ok(DEFAULT_ENGINE_PORTS);
    };
    let port = |part: &str| {
        let part = part.trim();
        let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        part.parse::<u16>().ok().filter(|p| digits && *p >= 1024)
    };
    match value.split_once('-') {
        Some((first, last)) => match (port(first), port(last)) {
            (Some(first), Some(last)) if first <= last => Ok(first..=last),
            _ => Err(engine_ports_invalid(value)),
        },
        None => Err(engine_ports_invalid(value)),
    }
}

fn engine_ports_invalid(value: &str) -> crate::checks::Refusal {
    crate::checks::Refusal {
        key: "engine-ports-invalid",
        values: vec![value.to_string()],
    }
}

/// The fill of UL0's migration, over the server profiles' folders and the id of
/// the server profile the instance `default` runs: the folder they agree on, or
/// the default profile's folder and every profile that conflicts with it, or
/// `None` when no profile has a `ModelsDir` line (nothing to fill). A profile
/// with no line, and an absent default profile, count as `old_folder`, the
/// folder the caller names (the engine's old folder in production).
pub fn fill_folder(
    profiles: &[ServerProfileFolder],
    default_profile: &str,
    old_folder: &std::path::Path,
) -> Option<Fill> {
    if profiles.iter().all(|p| p.models_dir.is_none()) {
        return None;
    }
    let folder = |p: &ServerProfileFolder| {
        p.models_dir
            .clone()
            .unwrap_or_else(|| old_folder.to_path_buf())
    };
    let dir = profiles
        .iter()
        .find(|p| p.id == default_profile)
        .and_then(|p| p.models_dir.clone())
        .unwrap_or_else(|| old_folder.to_path_buf());
    let conflicts = profiles
        .iter()
        .map(|p| (p.id.clone(), folder(p)))
        .filter(|(_, f)| *f != dir)
        .collect();
    Some(Fill { dir, conflicts })
}

/// E2E phase for [`crate::paths::default_models_dir`], for this crate's e2e test
/// to call: it sets the process-wide `PRIVATE_AI_DATA_ROOT` redirect
/// (`src/tests/mod.rs`) and pins `<override>/models`, distinct from the engine's
/// old folder `<override>/engine-models`.
#[cfg(test)]
pub(crate) fn default_models_dir_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let models = dir.path().join("models");
    assert_eq!(crate::paths::default_models_dir(), models);
    assert_ne!(
        crate::paths::default_models_dir(),
        crate::paths::instance_models_dir()
    );
    assert!(!models.exists(), "asking creates nothing");
}

#[cfg(test)]
#[path = "node_config_tests.rs"]
mod tests;
