//! The one-time migration from the names of release 2.4 and earlier, run by
//! `main` before anything reads or writes the user's tree: the old trees moved
//! by `pai_core::migrate`, then the old login entry replaced by the new one
//! (`startup::migrate_old_entry`). Nothing here prints: `main` reports each
//! failure through a strings key.

use crate::server_control::{read_user_file, Backend, ConfigFile};
use pai_core::engine::Engine;
use pai_core::neutral::{NoFreeName, Note};
use std::io;
use std::path::Path;

/// What the migration did.
#[derive(Debug)]
pub struct Migration {
    /// Every old tree, its new place and what happened to it.
    pub trees: Vec<pai_core::migrate::TreeMove>,
    /// `Ok(true)` when an old login entry was found and replaced.
    pub login_entry: io::Result<bool>,
    /// What the split of the per-user model profiles renamed or kept, or why
    /// it stopped.
    pub split: Result<Vec<Note>, SplitError>,
}

/// Why the split stopped.
#[derive(Debug)]
pub enum SplitError {
    /// A file that could not be read or written, with its path.
    File(String),
    NoFreeName(NoFreeName),
}

/// Run the migration (see the module header).
pub fn run() -> Migration {
    let trees = pai_core::migrate::migrate_old_trees();
    let login_entry = crate::startup::migrate_old_entry();
    // A tree that did not move is tried again next start: nothing is written
    // into the new one before it.
    let split = if trees.iter().all(|t| t.result.is_ok()) {
        split_model_profiles()
    } else {
        Ok(Vec::new())
    };
    Migration {
        trees,
        login_entry,
        split,
    }
}

/// Where there is no manager, `pai` splits its two model profile files into the
/// record and the forms itself, by the manager's plan, both files being
/// llama.cpp's (`ARCHITECTURE.md`, "Engine-neutral model profiles", point 12).
/// The record is written first, then each form, so a stop between two writes is
/// finished by the next start; it is there even when empty, so that later
/// writes split.
fn split_model_profiles() -> Result<Vec<Note>, SplitError> {
    if !matches!(crate::server_control::backend(), Backend::Direct) {
        return Ok(Vec::new());
    }
    let failed = |path: &Path, e: io::Error| SplitError::File(format!("{}: {e}", path.display()));
    let read = |path: &Path| read_user_file(path).map_err(|e| failed(path, e));
    let write = |path: &Path, text: &str| {
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| pai_core::ini::atomic_write(path, text))
            .map_err(|e| failed(path, e))
    };
    let record_path = crate::paths::user_model_profiles_ini();
    let files = [
        crate::paths::models_ini(),
        crate::paths::models_disabled_ini(),
    ];
    let held = read(&record_path)?;
    let pools = [read(&files[0])?, read(&files[1])?].map(Option::unwrap_or_default);
    let plan = pai_core::neutral::plan(
        held.as_deref().unwrap_or_default(),
        [(Engine::LlamaCpp, &pools[0]), (Engine::LlamaCpp, &pools[1])],
        ["", ""],
    )
    .map_err(SplitError::NoFreeName)?;
    // Each pool as it was, once: a backup already there is an earlier run's.
    for (path, (pool, form)) in files.iter().zip(pools.iter().zip(&plan.forms)) {
        let mut backup = path.clone().into_os_string();
        backup.push(".pre-neutral");
        let backup = std::path::PathBuf::from(backup);
        if form.is_some() && !backup.exists() {
            write(&backup, pool)?;
        }
    }
    match &plan.record {
        Some(record) => write(&record_path, record)?,
        None if held.is_none() => write(&record_path, "")?,
        None => {}
    }
    for (path, form) in files.iter().zip(&plan.forms) {
        if let Some(form) = form {
            write(path, form)?;
        }
    }
    // A kept conflict is answered at every start, until one of its two goes.
    Ok(plan.log)
}

impl Migration {
    /// Every failure, and what the split renamed or kept, each as one line
    /// through the strings file, for `main` to print once the strings reader
    /// is set.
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
        match &self.split {
            Ok(notes) => lines.extend(notes.iter().map(|note| match note {
                Note::Renamed { id, old, new } => {
                    crate::strings::fill("migration-split-renamed", &[id, old, new])
                }
                Note::Kept {
                    id,
                    key,
                    neutral,
                    held,
                } => crate::strings::fill("migration-split-kept", &[id, key, neutral, held]),
            })),
            Err(e) => {
                let why = match e {
                    SplitError::File(why) => why.clone(),
                    SplitError::NoFreeName(NoFreeName(id)) => {
                        crate::strings::fill("migration-split-no-name", &[id])
                    }
                };
                lines.push(crate::strings::fill("migration-split-failed", &[&why]));
            }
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
        // A section the pool holds by its display-name is no entry (V4d).
        .filter(|s| {
            pai_core::migrate_model::held_as(manager_pool, &s.id)
                .is_none_or(|h| h.eq_ignore_ascii_case(&s.id))
        })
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
                // The write of a node with the record changes two files: a
                // refused models.ini puts the record's old text back.
                let record = match b.record() {
                    Ok(record) => record,
                    Err(e) => {
                        done.refused = Some((file, e.text()));
                        break;
                    }
                };
                if let Err(e) = b.write_config(file, &merged) {
                    if let Some(old) = record {
                        if b.record().is_ok_and(|now| now.as_ref() != Some(&old)) {
                            // The refusal of models.ini is the one to report.
                            let _ = b.write_record(&old);
                        }
                    }
                    done.refused = Some((file, e));
                    break;
                }
            }
            // The entries and the marker only before the marker: after it a
            // listed entry is the user's and a deleted one is not offered.
            if !marked(user_dir, &texts) {
                if let Err(e) = move_placement_keys(b, &user_pool, &moved, &held) {
                    done.refused = Some((file, e));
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
) -> Result<(), String> {
    let unassigned = pai_core::migrate_model::UNASSIGNED;
    let wanted = entry_sections(manager_pool, user_pool, moved);
    if wanted.is_empty() {
        return Ok(());
    }
    let refused = |e: pai_core::client::ClientError| e.text();
    let profiles = b.instance_profile_list().map_err(refused)?;
    let names = b.profile_names().map_err(refused)?;
    let rows = b.server_profiles().map_err(refused)?;
    // The manager draws the id of a profile it creates (M7), so the profile is
    // found by its display name, or by the id `unassigned` an older tree wrote.
    let found = names
        .iter()
        .find(|n| n.kind == "instance" && n.name == unassigned)
        .map(|n| n.id.clone())
        .or_else(|| {
            profiles
                .iter()
                .find(|p| p.id == unassigned)
                .map(|p| p.id.clone())
        });
    let id = match found {
        Some(id) => id,
        None => {
            let server = default_server(&names, &rows)
                .ok_or_else(|| crate::strings::t("import-no-server-profile"))?;
            b.create_instance_profile_named(unassigned, &server, "")
                .map_err(refused)?
        }
    };
    for (model, keys) in wanted {
        // The model's Shadow in this profile is found by its `same-as`, not by
        // its entry id (the manager draws the id). A rerun skips the add, and
        // skips the keys too when the Shadow already holds some (the user's own
        // edits); an empty one gets them.
        let pool = b.instance_profile_pool(&id).map_err(refused)?;
        let existing = pai_core::instance_profiles::shadows_of(&pool, &model)
            .into_iter()
            .find(|(profile, _)| profile == &id)
            .map(|(_, shadow)| shadow);
        let shadow = match existing {
            Some(shadow) => {
                // The Shadow's own lines (`same-as`, its name) are not keys the
                // user set: a Shadow holding none gets the moved ones.
                let holds_keys = pai_core::ini::section_keys(&pool, &format!("{id}/{shadow}"))
                    .iter()
                    .any(|(key, _)| {
                        !(key.eq_ignore_ascii_case(pai_core::instance_profiles::SAME_AS)
                            || pai_core::profile_ids::is_name_key(key))
                    });
                if holds_keys {
                    continue;
                }
                shadow
            }
            None => {
                b.add_instance_profile_model(&id, &model)
                    .map_err(refused)?
                    .0
            }
        };
        let pool = b.instance_profile_pool(&id).map_err(refused)?;
        b.set_instance_profile_model(&id, &shadow, &keys, &pool)
            .map_err(refused)?;
    }
    Ok(())
}

/// The server profile a new `unassigned` runs on: the one named `default`, else
/// the one whose id is `default`, else the first listed (M7). A profile of another
/// engine is no choice (S7m2: until the Strata pages exist, S7w, the rows of llama.cpp only).
fn default_server(
    names: &[pai_core::client::ProfileName],
    rows: &[pai_core::client::ServerProfileInfo],
) -> Option<String> {
    let llama = pai_core::engine::Engine::LlamaCpp.name();
    let servers: Vec<&pai_core::client::ProfileName> = names
        .iter()
        .filter(|n| n.kind == "server")
        .filter(|n| !rows.iter().any(|row| row.id == n.id && row.engine != llama))
        .collect();
    servers
        .iter()
        .find(|n| n.name == "default")
        .or_else(|| servers.iter().find(|n| n.id == "default"))
        .or(servers.first())
        .map(|n| n.id.clone())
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
        "the old entry was found and removed"
    );
    assert!(!old_entry.exists(), "the old entry is removed");
    // GR7a round 2: with no GUI there is nothing to start at login, so the
    // entry is not carried over. Nothing is written in its place: the entry the
    // migration used to write launched `pai gui`, a command this release does
    // not have.
    assert!(!new_entry.exists(), "no new entry is written");
    assert_eq!(
        std::fs::read_dir(&autostart)
            .expect("autostart dir")
            .count(),
        0,
        "no entry left to run at login"
    );
    assert_eq!(
        std::fs::read_to_string(paths::server_ini()).expect("moved config"),
        "[Server]\nPort = 8080\n"
    );
    assert!(!old_config.exists());

    // Idempotent: a second run changes nothing.
    let m = run();
    assert!(!m.login_entry.expect("no error"));
    assert!(!old_entry.exists() && !new_entry.exists());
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
