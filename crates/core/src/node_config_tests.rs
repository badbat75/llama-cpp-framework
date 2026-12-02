use super::{fill_folder, models_dir_setting, parse_models_dir, ServerProfileFolder};
use crate::paths::{self, default_models_dir};
use crate::strings;
use std::path::PathBuf;

/// A server profile's folder, as the fill's input names it.
fn profile(id: &str, dir: Option<&str>) -> ServerProfileFolder {
    ServerProfileFolder {
        id: id.to_string(),
        models_dir: dir.map(PathBuf::from),
    }
}

/// An absolute folder on this OS: `/mnt/data/llama.cpp` is not absolute on
/// Windows, so the value the parse must accept is built per OS.
#[cfg(windows)]
fn absolute_folder() -> PathBuf {
    PathBuf::from(r"C:\llama.cpp")
}

#[cfg(not(windows))]
fn absolute_folder() -> PathBuf {
    PathBuf::from("/mnt/data/llama.cpp")
}

/// The reason's cli.toml key names the INI key `ModelsDir`: the key lives in
/// the file, and its filled text names the key it refused.
fn reason_names_the_key(reason: &super::ModelsDirReason) {
    assert_ne!(
        strings::t(reason.key),
        reason.key,
        "the reason's key {} is not in cli.toml",
        reason.key
    );
    let text = strings::fill(reason.key, &[&reason.value]);
    assert!(
        text.contains("ModelsDir"),
        "the reason must name the key ModelsDir: {}",
        text
    );
}

// ── 1. The `manager.ini` `[Node] ModelsDir` parse ──────────────────────

#[test]
fn an_unset_models_dir_is_the_default_with_no_reason() {
    for text in [
        "[Bff]\nListen = 127.0.0.1:8590\n",
        "[Node]\n",
        "[Bff]\nListen = 127.0.0.1:8590\n[Node]\nNodeName = edge\n",
    ] {
        let setting = parse_models_dir(text);
        assert_eq!(setting.dir, default_models_dir(), "{text}");
        assert!(setting.reason.is_none(), "{text}");
    }
}

#[test]
fn an_absolute_models_dir_is_used_with_no_reason() {
    let dir = absolute_folder();
    let text = format!("[Node]\nModelsDir = {}\n", dir.display());
    let setting = parse_models_dir(&text);
    assert_eq!(setting.dir, dir, "{text}");
    assert!(setting.reason.is_none(), "{:?}", setting.reason);
}

#[test]
fn a_relative_models_dir_is_the_default_with_a_reason() {
    let setting = parse_models_dir("[Node]\nModelsDir = models\n");
    let reason = setting.reason.expect("a relative path is refused");
    reason_names_the_key(&reason);
    assert_eq!(setting.dir, default_models_dir());
}

#[test]
fn an_empty_models_dir_is_the_default_with_a_reason() {
    let setting = parse_models_dir("[Node]\nModelsDir =\n");
    let reason = setting.reason.expect("an empty value is refused");
    reason_names_the_key(&reason);
    assert_eq!(setting.dir, default_models_dir());
}

#[test]
fn a_semicolon_in_models_dir_is_the_default_with_a_reason() {
    let dir = absolute_folder();
    let text = format!("[Node]\nModelsDir = {};other\n", dir.display());
    let setting = parse_models_dir(&text);
    let reason = setting.reason.expect("a value holding ; is refused");
    reason_names_the_key(&reason);
    assert_eq!(setting.dir, default_models_dir());
}

#[test]
fn parse_ignores_a_semicolon_or_hash_comment_line() {
    let dir = absolute_folder();
    for comment in [';', '#'] {
        let text = format!(
            "[Node]\n{comment} ModelsDir = models\nModelsDir = {}\n",
            dir.display()
        );
        let setting = parse_models_dir(&text);
        assert_eq!(setting.dir, dir, "{text}");
        assert!(setting.reason.is_none(), "{text}: {:?}", setting.reason);
    }
}

#[test]
fn parse_finds_a_lowercase_node_section() {
    let dir = absolute_folder();
    let text = format!("[node]\nModelsDir = {}\n", dir.display());
    let setting = parse_models_dir(&text);
    assert_eq!(setting.dir, dir, "{text}");
    assert!(setting.reason.is_none(), "{:?}", setting.reason);
}

#[test]
fn parse_finds_models_dir_after_another_section() {
    let dir = absolute_folder();
    let text = format!(
        "[Bff]\nModelsDir = models\n[Node]\nModelsDir = {}\n",
        dir.display()
    );
    let setting = parse_models_dir(&text);
    assert_eq!(setting.dir, dir, "the Node section's value, not the Bff's");
    assert!(setting.reason.is_none(), "{:?}", setting.reason);
}

// ── 1b. The setting form: `None` when the key is absent ────────────────

/// The setting's form answers `None` for every text with no `[Node] ModelsDir`
/// key, so the caller falls back to the engine's folder rather than the default.
#[test]
fn an_absent_models_dir_setting_is_none() {
    for text in [
        "",
        "[Bff]\nListen = 127.0.0.1:8590\n",
        "[Node]\n",
        "[Node]\nNodeName = edge\n",
        "[Bff]\nModelsDir = /mnt/data/llama.cpp\n",
    ] {
        assert_eq!(models_dir_setting(text), None, "{text:?}");
    }
}

/// A set, absolute value answers its folder with no reason.
#[test]
fn a_set_models_dir_setting_is_the_folder() {
    let dir = absolute_folder();
    let text = format!("[Node]\nModelsDir = {}\n", dir.display());
    let setting = models_dir_setting(&text).expect("a set value answers Some");
    assert_eq!(setting.dir, dir, "{text}");
    assert!(setting.reason.is_none(), "{:?}", setting.reason);
}

/// A refused value is not absent: it answers `Some`, the default folder and the
/// reason, so the caller does not fall through to the server profile's folder.
#[test]
fn a_refused_models_dir_setting_is_some_with_the_default() {
    let setting = models_dir_setting("[Node]\nModelsDir = models\n")
        .expect("a refused value is Some, not None");
    let reason = setting.reason.expect("a relative path is refused");
    reason_names_the_key(&reason);
    assert_eq!(setting.dir, default_models_dir());
}

// ── 2. The per-OS default ──────────────────────────────────────────────

#[cfg(target_os = "linux")]
#[test]
fn default_models_dir_is_the_shared_folder_on_linux() {
    assert_eq!(
        default_models_dir(),
        PathBuf::from("/var/lib/private-ai/models")
    );
}

#[cfg(windows)]
#[test]
fn default_models_dir_is_the_framework_s_folder_on_windows() {
    let program_data = std::env::var_os("ProgramData").expect("ProgramData");
    assert_eq!(
        default_models_dir(),
        PathBuf::from(program_data)
            .join("private-ai")
            .join("models")
    );
}

// ── 3. The pure fill ───────────────────────────────────────────────────

#[test]
fn fill_agrees_on_the_folder_every_profile_names() {
    let old = PathBuf::from("/old");
    let profiles = [profile("edge", Some("/x")), profile("lan", Some("/x"))];
    let fill = fill_folder(&profiles, "edge", &old).expect("something to fill");
    assert_eq!(fill.dir, PathBuf::from("/x"));
    assert!(fill.conflicts.is_empty(), "{:?}", fill.conflicts);
}

#[test]
fn fill_takes_the_default_profile_s_folder_on_a_conflict() {
    let old = PathBuf::from("/old");
    let profiles = [
        profile("edge", Some("/x")),
        profile("lan", Some("/x")),
        profile("box", Some("/y")),
    ];
    let fill = fill_folder(&profiles, "edge", &old).expect("something to fill");
    assert_eq!(fill.dir, PathBuf::from("/x"), "the default profile's");
    assert_eq!(
        fill.conflicts.len(),
        1,
        "every profile whose folder differs from the chosen one: {:?}",
        fill.conflicts
    );
    assert_eq!(fill.conflicts[0], ("box".to_string(), PathBuf::from("/y")));
}

#[test]
fn fill_on_a_conflict_names_both_sides() {
    let old = PathBuf::from("/old");
    let profiles = [profile("box", Some("/y")), profile("edge", Some("/x"))];
    let fill = fill_folder(&profiles, "edge", &old).expect("something to fill");
    assert_eq!(fill.dir, PathBuf::from("/x"), "the default profile's");
    assert_eq!(
        fill.conflicts,
        vec![("box".to_string(), PathBuf::from("/y"))],
        "the caller can name the /y profile beside the chosen /x"
    );
}

#[test]
fn fill_counts_a_profile_with_no_line_as_the_old_folder() {
    let old = PathBuf::from("/old");
    let profiles = [
        profile("edge", None),
        ServerProfileFolder {
            id: "lan".to_string(),
            models_dir: Some(old.clone()),
        },
    ];
    let fill = fill_folder(&profiles, "edge", &old).expect("something to fill");
    assert_eq!(fill.dir, old, "an unset profile agrees with the old folder");
    assert!(fill.conflicts.is_empty(), "{:?}", fill.conflicts);
}

#[test]
fn fill_conflicts_an_unset_default_profile_against_a_named_folder() {
    let old = PathBuf::from("/old");
    let profiles = [profile("edge", None), profile("lan", Some("/x"))];
    let fill = fill_folder(&profiles, "edge", &old).expect("something to fill");
    assert_eq!(fill.dir, old);
    assert_eq!(fill.conflicts.len(), 1, "{:?}", fill.conflicts);
    assert_eq!(fill.conflicts[0], ("lan".to_string(), PathBuf::from("/x")));
}

#[test]
fn fill_treats_an_absent_default_profile_as_the_old_folder() {
    let old = PathBuf::from("/old");
    let profiles = [profile("lan", Some("/x")), profile("box", Some("/y"))];
    let fill = fill_folder(&profiles, "edge", &old).expect("something to fill");
    assert_eq!(fill.dir, old, "the absent default counts as the old folder");
    assert_eq!(
        fill.conflicts,
        vec![
            ("lan".to_string(), PathBuf::from("/x")),
            ("box".to_string(), PathBuf::from("/y")),
        ],
        "{:?}",
        fill.conflicts
    );
}

#[test]
fn fill_is_none_when_no_profile_has_a_line() {
    let old = PathBuf::from("/old");
    let profiles = [profile("edge", None), profile("lan", None)];
    assert_eq!(fill_folder(&profiles, "edge", &old), None);
}

/// Review ruling 3: the old folder is the one the caller gives, never the engine's
/// own default, even when a profile has no line and the caller's folder differs.
#[test]
fn fill_uses_the_given_old_folder_not_the_engine_default() {
    let old = PathBuf::from("/given-old");
    let profiles = [profile("edge", None), profile("lan", Some("/x"))];
    let fill = fill_folder(&profiles, "edge", &old).expect("something to fill");
    assert_eq!(fill.dir, old);
    assert_ne!(fill.dir, paths::instance_models_dir());
}
