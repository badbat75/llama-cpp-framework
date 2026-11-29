//! The one-time migration from the names of release 2.4 and earlier, run by
//! `main` before anything reads or writes the user's tree: the old trees moved
//! by `pai_core::migrate`, then the old login entry replaced by the new one
//! (`startup::migrate_old_entry`). Nothing here prints: `main` reports each
//! failure through a strings key.

use crate::server_control::{Backend, ConfigFile};
use std::io;
use std::path::Path;

/// What the migration did.
#[derive(Debug)]
pub struct Migration {
    /// Every old tree, its new place and what happened to it.
    pub trees: Vec<pai_core::migrate::TreeMove>,
    /// `Ok(true)` when an old login entry was found and replaced.
    pub login_entry: io::Result<bool>,
}

/// Run the migration (see the module header).
pub fn run() -> Migration {
    Migration {
        trees: pai_core::migrate::migrate_old_trees(),
        login_entry: crate::startup::migrate_old_entry(),
    }
}

impl Migration {
    /// Every failure, each as one line through the strings file, for `main`
    /// to print once the strings reader is set.
    pub fn errors(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .trees
            .iter()
            .filter_map(|t| {
                let e = t.result.as_ref().err()?;
                Some(crate::strings::fill(
                    "migration-tree-failed",
                    &[
                        &t.old.display().to_string(),
                        &t.new.display().to_string(),
                        &e.to_string(),
                    ],
                ))
            })
            .collect();
        if let Err(e) = &self.login_entry {
            lines.push(crate::strings::fill(
                "migration-login-failed",
                &[&e.to_string()],
            ));
        }
        lines
    }
}

/// What handing the per-user configuration to the manager did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Import {
    /// The files written, in the order they were written.
    pub written: Vec<ConfigFile>,
    /// The file the hand-over stopped at and the text to show: the manager's
    /// refusal, or why the file could not be read.
    pub refused: Option<(ConfigFile, String)>,
}

/// The per-user files in the order they are handed over, each with the names
/// an earlier install wrote it under in the per-user directory
/// (`pai_core::migrate` moves the tree and never renames a file, so the
/// hand-over reads THOSE names); the name the manager knows the content under
/// is `ConfigFile::manager_name`. The server file first, since the manager
/// checks models.ini against the instances' `ModelsMax`.
///
/// The model profile pool is the user's TWO files as one (IP7f): the switched-off
/// sections are appended after the switched-on ones and their moved keys go to
/// the `unassigned` instance profile, exactly as the manager's migration of a
/// pool does (`pai_core::migrate_model`). The manager has no switched-off file,
/// so `models.ini.disabled` is never written.
const USER_FILES: [(ConfigFile, &[&str]); 2] = [
    (ConfigFile::Server, &["server.ini"]),
    (ConfigFile::Models, &["presets.ini", "presets.ini.disabled"]),
];

/// Whether to offer handing the per-user configuration in `user_dir` to the
/// manager: on the manager only, with a per-user server.ini, every manager
/// read succeeding and at least one per-user file the manager does not have.
/// The pool row asks for the PROFILES, not for the file: the engine's package
/// installs `models.ini` beside the manager, so the manager has a pool on
/// every node, and a pool that does not hold one of the user's model profiles
/// has something to take (IP7f review D1).
pub fn import_offered(b: &Backend, user_dir: &Path) -> bool {
    if matches!(b, Backend::Direct) || !user_dir.join("server.ini").exists() {
        return false;
    }
    let mut missing = false;
    for (file, names) in USER_FILES {
        let texts = match user_texts(user_dir, names) {
            Ok(texts) => texts,
            Err(_) => return false,
        };
        if texts.is_empty() {
            continue;
        }
        match b.read_config(file) {
            Ok(None) => missing = true,
            Ok(Some(held)) => {
                if file == ConfigFile::Models
                    && (!pool_holds(&held, &user_pool_texts(&texts).0) || !marked(user_dir, &texts))
                {
                    missing = true;
                }
            }
            Err(_) => return false,
        }
    }
    missing
}

/// True when the manager's pool `manager` holds every model profile of the
/// user's merged pool `user`.
fn pool_holds(manager: &str, user: &str) -> bool {
    let held: Vec<String> = pai_core::ini::parse_sections(manager)
        .into_iter()
        .map(|s| s.id)
        .collect();
    pai_core::ini::parse_sections(user)
        .into_iter()
        .filter(|s| s.id != "*")
        .all(|s| held.contains(&s.id))
}

/// The marker of a finished import (IP7f review 4): `settings.ini` of the
/// per-user directory holds `[Settings] ImportedDisabled` = the SHA-256 of the
/// two pool files the import took, joined in order (an edit of either offers
/// it again).
fn marked(user_dir: &Path, texts: &[String]) -> bool {
    pai_core::ini::read_section(&user_dir.join("settings.ini"), "Settings")
        .get(MARKER_KEY)
        .is_some_and(|h| *h == pool_hash(texts))
}

fn pool_hash(texts: &[String]) -> String {
    crate::sha256::hex(texts.concat().as_bytes())
}

const MARKER_KEY: &str = "ImportedDisabled";

/// The user's sections with moved keys that get an `unassigned` entry: the
/// ones the manager's pool does not hold with another text. A name the pool
/// holds differently kept the manager's section in the merge, so an entry of
/// that id would carry the keys of the copy the merge dropped.
fn entry_sections(
    manager_pool: &str,
    user_pool: &str,
    moved: &pai_core::migrate_model::MovedKeys,
) -> Vec<(String, Vec<(String, String)>)> {
    pai_core::ini::parse_sections(user_pool)
        .into_iter()
        .filter(|s| s.id != "*")
        .filter(|s| {
            pai_core::ini::parse_sections(manager_pool)
                .iter()
                .find(|m| m.id == s.id)
                .is_none_or(|m| m.keys == s.keys)
        })
        .filter_map(|s| {
            let keys = moved.iter().find(|(id, _)| *id == s.id)?.1.clone();
            Some((s.id, keys))
        })
        .collect()
}

/// The user's pool files as the migration merges them: the switched-on text
/// first, the switched-off one appended after it, every moved key out of it,
/// beside the moved keys of each section that carries any
/// (`pai_core::migrate_model::merged_pool`).
fn user_pool_texts(texts: &[String]) -> (String, pai_core::migrate_model::MovedKeys) {
    let on = texts.first().map(String::as_str).unwrap_or_default();
    let off = texts.get(1).map(String::as_str).unwrap_or_default();
    pai_core::migrate_model::merged_pool(on, off)
}

/// Hand the per-user configuration in `user_dir` to the manager: each file
/// the user has and the manager does not, with the user's bytes, stopping at
/// the first refusal. The per-user files are left as they are. The pool row is
/// the exception (IP7f review D1): the manager has a pool on every node, so
/// the user's profiles JOIN it, and a pool that already holds them is left
/// byte for byte.
pub fn import_user_config(b: &Backend, user_dir: &Path) -> Import {
    let mut done = Import::default();
    if matches!(b, Backend::Direct) {
        return done;
    }
    for (file, names) in USER_FILES {
        let texts = match user_texts(user_dir, names) {
            Ok(texts) => texts,
            Err(e) => {
                done.refused = Some((file, e.to_string()));
                break;
            }
        };
        if texts.is_empty() {
            continue;
        }
        let held = match b.read_config(file) {
            Ok(held) => held,
            Err(e) => {
                done.refused = Some((file, e));
                break;
            }
        };
        // The pool row is the migration's merge with the manager's pool as the
        // switched-on file and the user's as the switched-off one: the manager
        // keeps every profile it has, the user's are appended after them, and
        // the moved keys stay the user's sections'. The server row goes over as
        // the user wrote it, where the manager has none. The pool row keeps the
        // manager's pool text too: the entries skip the names it already holds.
        if file == ConfigFile::Models {
            let (user_pool, moved) = user_pool_texts(&texts);
            let held = held.unwrap_or_default();
            let (merged, _) = pai_core::migrate_model::merged_pool(&held, &user_pool);
            // models.ini first, when the merge changes it: the manager's add of
            // an entry reads it. A refused entry then leaves the row unwritten
            // and the offer standing; the rerun finds the pool merged and lands
            // the entries (IP7f review 3).
            let changed = merged != held;
            if changed {
                if let Err(e) = b.write_config(file, &merged) {
                    done.refused = Some((file, e));
                    break;
                }
            }
            // The entries and the marker only before the marker: after it a
            // listed entry is the user's and a deleted one is not offered.
            if !marked(user_dir, &texts) {
                if let Err(e) = move_placement_keys(b, &user_pool, &moved, &held) {
                    done.refused = Some((file, e.text()));
                    break;
                }
                let settings = user_dir.join("settings.ini");
                let hash = pool_hash(&texts);
                if let Err(e) = pai_core::ini::replace_key(&settings, "Settings", MARKER_KEY, &hash)
                {
                    done.refused = Some((file, e.to_string()));
                    break;
                }
            }
            if changed {
                done.written.push(file);
            }
        } else if held.is_none() {
            match b.write_config(file, &texts[0]) {
                Ok(()) => done.written.push(file),
                Err(e) => {
                    done.refused = Some((file, e));
                    break;
                }
            }
        }
    }
    done
}

/// The text of each of the row's `names` that exists, in the row's order:
/// empty when the user has none of them, which is the row being skipped.
fn user_texts(user_dir: &Path, names: &[&str]) -> io::Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        match std::fs::read_to_string(user_dir.join(name)) {
            Ok(text) => out.push(text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

/// The user's model profiles of the pool that went over, each as an entry of
/// the instance profile the migration makes for a model no instance runs
/// (`pai_core::migrate_model::UNASSIGNED`), carrying the placement keys the
/// merge moved out of its section. Only a section that carries moved keys gets
/// an entry, as `migrate_model` keeps only such orphans. A section whose name the
/// manager's pool already holds is left out: the merge kept the manager's
/// section (IP7f review D1), so an entry of that id points at the manager's
/// profile and would carry the keys of the copy the merge dropped (IP7f review
/// 2 D2). The node's pool has no such profile before the migration writes it, so
/// the hand-over creates it first, of the only server profile those models could
/// have been set against, as `migrate_model` does. A call the manager refuses is
/// answered with its text: the keys that did not move are the user's to set
/// again, and losing them in silence is the data loss (IP7f review D2).
fn move_placement_keys(
    b: &Backend,
    user_pool: &str,
    moved: &pai_core::migrate_model::MovedKeys,
    manager_pool: &str,
) -> Result<(), pai_core::client::ClientError> {
    let unassigned = pai_core::migrate_model::UNASSIGNED;
    let wanted = entry_sections(manager_pool, user_pool, moved);
    if wanted.is_empty() {
        return Ok(());
    }
    let profiles = b.instance_profile_list()?;
    let listed = match profiles.iter().find(|p| p.id == unassigned) {
        Some(p) => p.entries.clone(),
        None => {
            b.create_instance_profile(unassigned, "default")?;
            Vec::new()
        }
    };
    for (id, keys) in wanted {
        // The manager refuses a model the profile lists as
        // `instance-profile-model-listed`: a rerun skips the add, and skips the
        // keys too when the listed entry already holds some (the user's own
        // edits); an empty one gets them.
        let is_listed = listed.contains(&id);
        if !is_listed {
            b.add_instance_profile_model(unassigned, &id)?;
        }
        let pool = b.instance_profile_pool(unassigned)?;
        if is_listed
            && !pai_core::ini::section_keys(&pool, &format!("{unassigned}/{id}")).is_empty()
        {
            continue;
        }
        b.set_instance_profile_model(unassigned, &id, &keys, &pool)?;
    }
    Ok(())
}

impl Import {
    /// What the hand-over did, one line each, through the strings file.
    pub fn lines(&self, b: &Backend) -> Vec<String> {
        let path = |f: ConfigFile| b.config_path(f).display().to_string();
        let mut lines: Vec<String> = self
            .written
            .iter()
            .map(|&f| crate::strings::fill("import-wrote", &[&path(f)]))
            .collect();
        if let Some((f, text)) = &self.refused {
            lines.push(crate::strings::fill("import-refused", &[&path(*f), text]));
        }
        if lines.is_empty() {
            lines.push(crate::strings::t("import-nothing"));
        }
        lines
    }
}

/// The body of the dialog offering the hand-over, naming the system directory.
pub fn import_offer_body(b: &Backend) -> String {
    let path = b.config_path(ConfigFile::Server);
    let dir = path.parent().unwrap_or(&path).display().to_string();
    crate::strings::fill("import-offer-body", &[&dir])
}

/// E2E phase for the whole migration under the `PRIVATE_AI_DATA_ROOT`
/// redirect, for the shared UI test to call: the redirect is the whole home,
/// so the 2.4 tree and login entry are built inside it. Linux only: the
/// Windows login entry is the real HKCU Run key, which no test writes.
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn migration_e2e() {
    use crate::paths;
    use pai_core::migrate::{Outcome, OLD_LOGIN_ENTRY};
    let dir = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(dir.path());
    let autostart = dir.path().join(".config").join("autostart");
    let old_entry = autostart.join(format!("{OLD_LOGIN_ENTRY}.desktop"));
    let new_entry = autostart.join("org.privateai.Config.desktop");

    // Nothing old: nothing moves, and no login entry is created.
    let m = run();
    assert!(
        m.trees
            .iter()
            .all(|t| matches!(t.result, Ok(Outcome::NoOldTree))),
        "{:?}",
        m.trees
    );
    assert!(
        !m.login_entry.expect("no error"),
        "no old entry, nothing done"
    );
    assert!(!autostart.exists(), "no login entry created");

    // A 2.4 install: its config and its login entry, set to start minimized.
    let old_config = dir.path().join(".config").join(concat!("llama", ".cpp"));
    std::fs::create_dir_all(&old_config).expect("old config");
    std::fs::write(old_config.join("server.ini"), "[Server]\nPort = 8080\n").expect("w");
    std::fs::create_dir_all(&autostart).expect("autostart");
    std::fs::write(
        &old_entry,
        format!(
            "[Desktop Entry]\nType=Application\nName={}\n\
             Comment=Configure and run llama-server and its model presets\n\
             Exec=\"/usr/bin/{OLD_LOGIN_ENTRY}\" gui --minimized\nIcon={OLD_LOGIN_ENTRY}\n\
             Terminal=false\nX-GNOME-Autostart-enabled=true\n",
            concat!("llama.cpp", " Config")
        ),
    )
    .expect("old entry");

    let m = run();
    assert!(
        m.login_entry.expect("no error"),
        "the old entry was replaced"
    );
    assert!(!old_entry.exists(), "the old entry is removed");
    assert!(new_entry.is_file(), "the new entry is written");
    // The new entry is written fresh, so it carries the current comment: the
    // product speaks of model profiles.
    let new_text = std::fs::read_to_string(&new_entry).expect("new entry");
    assert!(
        new_text.contains("Comment=Configure and run llama-server and its model profiles"),
        "{new_text}"
    );
    assert!(!new_text.contains("model presets"), "{new_text}");
    assert!(
        crate::startup::is_enabled() && crate::startup::starts_minimized(),
        "the setting survives, minimized included"
    );
    assert_eq!(
        std::fs::read_to_string(paths::server_ini()).expect("moved config"),
        "[Server]\nPort = 8080\n"
    );
    assert!(!old_config.exists());

    // Idempotent: a second run changes nothing.
    let m = run();
    assert!(!m.login_entry.expect("no error"));
    assert!(new_entry.is_file() && !old_entry.exists());
}

/// E2E phase (an isolated test of `tests/mod.rs`): what
/// the hand-over reports, named with the system paths under the redirect,
/// and the offer's body naming the system directory.
#[cfg(test)]
pub(crate) fn config_import_e2e() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::{ClientError, InstanceState};
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    let path = |f: ConfigFile| b.config_path(f).display().to_string();

    // The body names the system directory the files go to.
    let system_dir = b
        .config_path(ConfigFile::Server)
        .parent()
        .expect("system dir")
        .display()
        .to_string();
    let body = import_offer_body(&b);
    assert!(body.contains(&system_dir), "{body:?} names {system_dir}");

    // Written: one line per file, naming where it went, in order.
    let all = Import {
        written: vec![ConfigFile::Server, ConfigFile::Models],
        refused: None,
    };
    let lines = all.lines(&b);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains(&path(ConfigFile::Server)), "{lines:?}");
    assert!(lines[1].contains(&path(ConfigFile::Models)), "{lines:?}");
    assert_ne!(lines[0], lines[1]);

    // Refused: the written lines, then one naming the file and carrying the
    // refusal's own text.
    let text = ClientError::NotAuthorized.text();
    let stopped = Import {
        written: vec![ConfigFile::Server],
        refused: Some((ConfigFile::Models, text.clone())),
    };
    let lines = stopped.lines(&b);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains(&path(ConfigFile::Server)), "{lines:?}");
    assert!(
        lines[1].contains(&path(ConfigFile::Models)) && lines[1].contains(&text),
        "{lines:?}"
    );

    // Nothing: one line saying so, which is not a key left unfilled.
    let lines = Import::default().lines(&b);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        !lines[0].is_empty() && lines[0].contains(' '),
        "a sentence, not a bare key: {lines:?}"
    );
}

/// Handing the per-user configuration to the manager: offered, never done
/// on its own, since a write through the manager asks for an administrator's
/// password. The per-user directory is a tempdir of each test.
#[cfg(test)]
#[path = "migration_tests.rs"]
mod import_tests;
