//! The re-key of the node's profile ids (`ARCHITECTURE.md`, "Amendment: generated
//! ids for every profile", the migration's steps 1 to 3 and the map): the backups,
//! the map of old names to new ids, the fill of `manager.ini`'s models folder and
//! the apply of the map to the files. The manager's start runs the steps in order
//! (`manager/service.rs`, `rekey_files`).
//!
//! Every file this module writes is written whole: a temporary file beside it,
//! flushed to the disk, renamed over the old one, and the directory flushed (unix).
//! A crash leaves the old file or the new one, never a part of either. The
//! temporary file is removed when a step fails; a stale one a crash left is
//! overwritten by the next write.

use super::service::{create_as, ensure_backup, sync_dir, FileGroup, INSTANCE_GROUP};
use pai_core::ids::{generate_id, is_generated_id};
use pai_core::ini::{self, Section};
use pai_core::node_config::{fill_folder, models_dir_setting, Fill, ServerProfileFolder};
use pai_core::paths::valid_instance_id;
use pai_core::profile_ids::{
    apply_map_instance_profiles, apply_map_instances, apply_map_models, apply_map_server_file,
    parse_rekey_map, RekeyMap, INSTANCE_PROFILE_KEY, MODEL_NAME_KEY, SERVER_PROFILE_KEY,
    SERVER_PROFILE_NAME_KEY,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The map's file name, in the pools' directory.
const MAP_FILE: &str = "rekey-map.ini";
/// The suffix of the backups the re-key writes (`ARCHITECTURE.md`, step 1).
const PRE_UUID: &str = ".pre-uuid";
const MODELS_FILE: &str = "models.ini";
const INSTANCE_PROFILES_FILE: &str = "instance-profiles.ini";
const INSTANCES_FILE: &str = "instances.ini";
/// The mode of a new server profile (`file_mode`, `ConfigFile::ServerProfile`).
const SERVER_MODE: u32 = 0o640;
/// The mode of a new pool or map file (`file_mode`, `ConfigFile::Models`).
pub(super) const POOL_MODE: u32 = 0o644;

/// Why the map could not be drawn or read back: the file it failed on, and why.
#[derive(Debug)]
pub struct RekeyError {
    pub path: PathBuf,
    pub cause: Cause,
}

/// What failed on [`RekeyError::path`].
#[derive(Debug)]
pub enum Cause {
    Io(io::Error),
    /// The map on disk holds a value that cannot be an id, or names a profile
    /// twice, or two profiles of a kind share one id.
    Malformed(String),
    /// The random source ran out before every profile had an id.
    NoIds,
}

impl RekeyError {
    /// The line the log gets: the file, then the cause.
    pub fn log_line(&self) -> String {
        let cause = match &self.cause {
            Cause::Io(e) => e.to_string(),
            Cause::Malformed(reason) => reason.clone(),
            Cause::NoIds => "the random source ran out of ids".to_string(),
        };
        format!("rekey: {}: {cause}", self.path.display())
    }
}

/// M1: the map `rekey-map.ini` of the pools in `dir`, extended from an existing one.
/// Every profile of the pools that is not a generated id, and that the map does
/// not name yet, gets a new id of its kind, drawn from `random` against the ids
/// of the kind on the node and the ids the map holds. Profiles whose names clash
/// ignoring case stay unmapped and are logged. The map is written only when it
/// gained an entry; a pool that cannot be read, or a map that is malformed,
/// refuses and writes nothing.
pub fn draw_map(
    dir: &Path,
    strata: &Path,
    random: &mut dyn Iterator<Item = [u8; 4]>,
) -> Result<RekeyMap, RekeyError> {
    let path = dir.join(MAP_FILE);
    let failed = |at: &Path| {
        let at = at.to_path_buf();
        move |e: io::Error| RekeyError {
            path: at.clone(),
            cause: Cause::Io(e),
        }
    };
    let map_text = read_text(&path).map_err(failed(&path))?;
    let mut map = parse_rekey_map(&map_text);
    check_map(&map).map_err(|reason| RekeyError {
        path: path.clone(),
        cause: Cause::Malformed(reason),
    })?;

    let models_path = dir.join(MODELS_FILE);
    let models = read_text(&models_path).map_err(failed(&models_path))?;
    let profiles_path = dir.join(INSTANCE_PROFILES_FILE);
    let profiles = read_text(&profiles_path).map_err(failed(&profiles_path))?;
    let server = server_names(dir).map_err(failed(dir))?;
    for name in &server {
        let file = dir.join(format!("server@{name}.ini"));
        read_text(&file).map_err(failed(&file))?;
    }
    let model = section_names(&models, |id| id != "*");
    let instance = section_names(&profiles, |id| !id.contains('/'));
    // The ids Strata's folder holds are taken too (ARCHITECTURE.md, "Strata as the second engine",
    // (8) decision 2): no re-key draw gives one of them.
    let strata_models_path = strata.join(MODELS_FILE);
    let strata_models = read_text(&strata_models_path).map_err(failed(&strata_models_path))?;
    let strata_profiles_path = strata.join(INSTANCE_PROFILES_FILE);
    let strata_profiles =
        read_text(&strata_profiles_path).map_err(failed(&strata_profiles_path))?;
    let strata_server = server_names(strata).map_err(failed(strata))?;
    let strata_model = section_names(&strata_models, |id| id != "*");
    let strata_instance = section_names(&strata_profiles, |id| !id.contains('/'));

    let before = map.clone();
    let drawn = |cause: Cause| RekeyError {
        path: path.clone(),
        cause,
    };
    extend(&mut map.server, &server, "server", random, &strata_server).map_err(drawn)?;
    extend(&mut map.model, &model, "model", random, &strata_model).map_err(drawn)?;
    extend(
        &mut map.instance,
        &instance,
        "instance",
        random,
        &strata_instance,
    )
    .map_err(drawn)?;
    if map != before {
        write_whole(&path, &render_map(&map), None, POOL_MODE).map_err(failed(&path))?;
        eprintln!(
            "rekey: map written to {}: {} server, {} model, {} instance profiles",
            path.display(),
            map.server.len(),
            map.model.len(),
            map.instance.len()
        );
    }
    Ok(map)
}

/// Whether the re-key has anything to do in `dir`: a map on disk to finish, or a
/// profile whose name is not a generated id. A tree of ids with no map answers
/// `false`, so a start over it writes nothing.
pub fn pending(dir: &Path) -> io::Result<bool> {
    if dir.join(MAP_FILE).exists() {
        return Ok(true);
    }
    if server_names(dir)?.iter().any(|name| !is_generated_id(name)) {
        return Ok(true);
    }
    let models = read_text(&dir.join(MODELS_FILE))?;
    let profiles = read_text(&dir.join(INSTANCE_PROFILES_FILE))?;
    let kinds = [
        section_names(&models, |id| id != "*"),
        section_names(&profiles, |id| !id.contains('/')),
    ];
    Ok(kinds.iter().flatten().any(|name| !is_generated_id(name)))
}

/// Whether the fill of `manager.ini`'s `ModelsDir` is due in `dir`: the node file
/// has no such key and a server profile of `dir` names a folder. A tree that
/// has no profile with a folder gets no fill.
pub fn fill_due(dir: &Path, node_file: &Path, old: &Path, default: &Path) -> io::Result<bool> {
    if models_dir_setting(&read_text(node_file)?).is_some() {
        return Ok(false);
    }
    for name in server_names(dir)? {
        let file = dir.join(format!("server@{name}.ini"));
        if server_models_dir(&read_text(&file)?).is_some() {
            return Ok(true);
        }
    }
    old_folder_fills(old, default)
}

/// Whether the old folder is the fill when no profile names one (M3): it holds
/// something and the default folder holds nothing (empty or missing).
fn old_folder_fills(old: &Path, default: &Path) -> io::Result<bool> {
    Ok(folder_has_entries(old)? && !folder_has_entries(default)?)
}

/// Whether the map `rekey-map.ini` is on disk in `dir`: the re-key is unfinished.
pub fn map_exists(dir: &Path) -> bool {
    dir.join(MAP_FILE).exists()
}

/// The error of a failed step on `path`: the file the step reads or writes.
pub(super) fn io_at(path: &Path) -> impl Fn(io::Error) -> RekeyError + '_ {
    move |e| RekeyError {
        path: path.to_path_buf(),
        cause: Cause::Io(e),
    }
}

impl RekeyError {
    /// The error as the `io::Error` the apply's callers answer.
    fn into_io(self) -> io::Error {
        match self.cause {
            Cause::Io(e) => e,
            Cause::Malformed(reason) => io::Error::new(io::ErrorKind::InvalidData, reason),
            Cause::NoIds => io::Error::other("the random source ran out of ids"),
        }
    }
}

/// A backup of `file` that is not a file (a directory in its place) fails the
/// backup: `ensure_backup` keeps whatever sits at the backup's name.
fn check_backup(file: &Path) -> Result<(), RekeyError> {
    let mut name = file.as_os_str().to_owned();
    name.push(PRE_UUID);
    let backup = PathBuf::from(name);
    if backup.exists() && !backup.is_file() {
        return Err(RekeyError {
            path: backup,
            cause: Cause::Io(io::Error::other("the backup is not a file")),
        });
    }
    Ok(())
}

/// M2: the `<name>.pre-uuid` backups of the files the migration rewrites: the
/// pools, the instance record and every `server@<id>.ini` of `dir` (a valid id),
/// and the node file `node_file` in its own directory. A backup that is already
/// there is kept; a file that does not exist gets none. A failed copy stops with
/// its error. One log line names the backed-up set. Nothing is done when the map
/// `rekey-map.ini` is already in `dir`: the backups were taken before it was drawn.
pub fn back_up(dir: &Path, node_file: &Path) -> Result<(), RekeyError> {
    if dir.join(MAP_FILE).exists() {
        return Ok(());
    }
    let mut names = vec![
        MODELS_FILE.to_string(),
        INSTANCE_PROFILES_FILE.to_string(),
        INSTANCES_FILE.to_string(),
    ];
    names.extend(
        server_names(dir)
            .map_err(io_at(dir))?
            .into_iter()
            .map(|name| format!("server@{name}.ini")),
    );
    for name in &names {
        let file = dir.join(name);
        check_backup(&file)?;
        ensure_backup(dir, name, None, PRE_UUID).map_err(io_at(&file))?;
    }
    if let (Some(parent), Some(name)) = (node_file.parent(), node_file.file_name()) {
        check_backup(node_file)?;
        ensure_backup(parent, &name.to_string_lossy(), None, PRE_UUID).map_err(io_at(node_file))?;
    }
    let present: Vec<&str> = names
        .iter()
        .filter(|name| dir.join(name).exists())
        .map(String::as_str)
        .collect();
    eprintln!(
        "rekey: backups of {} in {PRE_UUID}: {}",
        dir.display(),
        present.join(", ")
    );
    Ok(())
}

/// M3: the fill of `manager.ini`'s `[Node] ModelsDir` from the server profiles in
/// `dir`: the folder of the server profile the instance `default` runs, else the
/// first instance in record order that runs an existing one, else the first
/// server profile by id. Nothing is written when the node file has the key
/// already, or when no profile has a folder and the old folder is missing or
/// empty; with no profile line, the old folder `old_folder` is written when it
/// holds something and the default folder is empty or missing. The other
/// sections of the node file are kept. One log line names the folder chosen
/// and its conflicts.
pub fn fill_models_dir(
    dir: &Path,
    node_file: &Path,
    old_folder: &Path,
    default: &Path,
) -> Result<Option<Fill>, RekeyError> {
    let node_text = read_text(node_file).map_err(io_at(node_file))?;
    if models_dir_setting(&node_text).is_some() {
        return Ok(None);
    }
    let names = server_names(dir).map_err(io_at(dir))?;
    let mut profiles = Vec::new();
    for name in &names {
        let file = dir.join(format!("server@{name}.ini"));
        let text = read_text(&file).map_err(io_at(&file))?;
        profiles.push(ServerProfileFolder {
            id: name.clone(),
            models_dir: server_models_dir(&text),
        });
    }
    let chosen = match default_server(dir, &names).map_err(io_at(dir))? {
        Some(id) => id,
        None => names.iter().next().cloned().unwrap_or_default(),
    };
    let fill = match fill_folder(&profiles, &chosen, old_folder) {
        Some(fill) => fill,
        None if old_folder_fills(old_folder, default).map_err(io_at(old_folder))? => Fill {
            dir: old_folder.to_path_buf(),
            conflicts: Vec::new(),
        },
        None => return Ok(None),
    };
    write_whole(
        node_file,
        &with_models_dir(&node_text, &fill.dir),
        None,
        POOL_MODE,
    )
    .map_err(io_at(node_file))?;
    let conflicts: Vec<String> = fill
        .conflicts
        .iter()
        .map(|(id, folder)| format!("{id} {}", folder.display()))
        .collect();
    eprintln!(
        "rekey: ModelsDir of {} set to {}; conflicts: {}",
        node_file.display(),
        fill.dir.display(),
        conflicts.join(", ")
    );
    Ok(Some(fill))
}

/// M4 on a tree with the model profile record: `record`'s sections and the node's tags file
/// `tags` take the ids, before the pools of `dir` do, the record backed up first. An old name
/// goes into the record where neither it nor the pool's section holds a name. Answers
/// None for a tree without the record, which is left alone; else the renames refused because
/// the id has a section already, both sections kept: no failure of the re-key. Running it again
/// changes nothing.
pub fn rekey_record(
    record: &Path,
    tags: &Path,
    dir: &Path,
    map: &RekeyMap,
) -> Result<Option<Vec<(String, String)>>, RekeyError> {
    if !record.try_exists().map_err(io_at(record))? {
        return Ok(None);
    }
    check_map(map).map_err(|reason| RekeyError {
        path: dir.join(MAP_FILE),
        cause: Cause::Malformed(reason),
    })?;
    let text = read_text(record).map_err(io_at(record))?;
    let models_path = dir.join(MODELS_FILE);
    let models = read_text(&models_path).map_err(io_at(&models_path))?;
    let (mut next, mut refused) = rename_model_sections(&text, map);
    for (old, id) in &map.model {
        let pooled = [old, id]
            .into_iter()
            .find(|name| ini::text::section_text(&models, name).is_some());
        let Some(pooled) = pooled else {
            continue;
        };
        if holds_model_name(&models, pooled) || holds_model_name(&next, id) {
            continue;
        }
        if ini::text::section_text(&next, id).is_none() {
            let eol = ini::detect_eol(&next);
            if !next.is_empty() {
                if !next.ends_with('\n') {
                    next.push_str(eol);
                }
                next.push_str(eol);
            }
            next.push_str(&format!("[{id}]{eol}"));
        }
        next = ini::text::set_key(&next, id, MODEL_NAME_KEY, old);
    }
    if next != text {
        check_backup(record)?;
        let parent = record.parent().unwrap_or_else(|| Path::new("."));
        let name = record.file_name().unwrap_or_default().to_string_lossy();
        ensure_backup(parent, &name, None, PRE_UUID).map_err(io_at(record))?;
        write_whole(record, &next, None, POOL_MODE).map_err(io_at(record))?;
    }
    let held = read_text(tags).map_err(io_at(tags))?;
    refused.extend(rename_model_sections(&held, map).1);
    rewrite_if_changed(
        tags,
        &mut |path, text| write_whole(path, text, None, POOL_MODE),
        |text| rename_model_sections(text, map).0,
    )
    .map_err(io_at(tags))?;
    refused.sort();
    refused.dedup();
    Ok(Some(refused))
}

/// `text` with the sections of the map's model profiles renamed to their ids, nothing else, and
/// the (old, id) pairs refused because the id has a section already.
fn rename_model_sections(text: &str, map: &RekeyMap) -> (String, Vec<(String, String)>) {
    let mut text = text.to_string();
    let mut refused = Vec::new();
    for (old, id) in &map.model {
        match ini::text::rename_section(&text, old, id) {
            Ok(renamed) => text = renamed,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                refused.push((old.clone(), id.clone()));
            }
            // No section under the old name: nothing to rename.
            Err(_) => {}
        }
    }
    (text, refused)
}

/// True when section `id` of `text` holds a model name that is not blank.
fn holds_model_name(text: &str, id: &str) -> bool {
    ini::section_keys(text, id)
        .iter()
        .any(|(key, value)| key.eq_ignore_ascii_case(MODEL_NAME_KEY) && !value.trim().is_empty())
}

/// M4: the map applied to the pools, the instance record and the server
/// profiles. The map is checked first, before any write. Each file is handed to
/// `write` in the design's order (the server profiles, the pools, the record),
/// each only when the map changes it; then the old server files and the map are
/// removed. An old server file is removed only when its new file has a `Name`
/// key; otherwise it is kept and logged, and the rest proceeds. A removal that
/// fails leaves the map, so the next start retries. Running it again changes
/// nothing, so a crash at any write ends, on the next run, in the bytes of an
/// uninterrupted run. `write_rekeyed` is the production writer.
pub fn apply_map(
    dir: &Path,
    map: &RekeyMap,
    write: &mut dyn FnMut(&Path, &str) -> io::Result<()>,
) -> io::Result<()> {
    apply_map_at(dir, map, true, write).map_err(RekeyError::into_io)
}

/// [`apply_map`], answering the file the apply failed on. With `names` false the model pool's
/// sections are renamed and take no name.
pub fn apply_map_at(
    dir: &Path,
    map: &RekeyMap,
    names: bool,
    write: &mut dyn FnMut(&Path, &str) -> io::Result<()>,
) -> Result<(), RekeyError> {
    check_map(map).map_err(|reason| RekeyError {
        path: dir.join(MAP_FILE),
        cause: Cause::Malformed(reason),
    })?;
    for (old, new) in &map.server {
        let old_file = dir.join(format!("server@{old}.ini"));
        let new_file = dir.join(format!("server@{new}.ini"));
        if new_file.exists() || !old_file.exists() {
            continue;
        }
        let text = read_text(&old_file).map_err(io_at(&old_file))?;
        write(&new_file, &apply_map_server_file(&text, old)).map_err(io_at(&new_file))?;
    }
    let profiles = dir.join(INSTANCE_PROFILES_FILE);
    rewrite_if_changed(&profiles, write, |text| {
        apply_map_instance_profiles(text, map)
    })
    .map_err(io_at(&profiles))?;
    let models = dir.join(MODELS_FILE);
    rewrite_if_changed(&models, write, |text| {
        if names {
            apply_map_models(text, map)
        } else {
            rename_model_sections(text, map).0
        }
    })
    .map_err(io_at(&models))?;
    let record = dir.join(INSTANCES_FILE);
    rewrite_if_changed(&record, write, |text| apply_map_instances(text, map))
        .map_err(io_at(&record))?;
    for (old, new) in &map.server {
        let old_file = dir.join(format!("server@{old}.ini"));
        let new_file = dir.join(format!("server@{new}.ini"));
        if !old_file.exists() || !new_file.exists() {
            continue;
        }
        if !has_name(&read_text(&new_file).map_err(io_at(&new_file))?) {
            eprintln!(
                "rekey: {} kept: {} has no Name key",
                old_file.display(),
                new_file.display()
            );
            continue;
        }
        fs::remove_file(&old_file).map_err(io_at(&old_file))?;
        eprintln!(
            "rekey: removed old server profile file {}",
            old_file.display()
        );
    }
    sync_dir(dir).map_err(io_at(dir))?;
    let map_file = dir.join(MAP_FILE);
    match fs::remove_file(&map_file) {
        Ok(()) => {
            eprintln!("rekey: map {} removed", map_file.display());
            sync_dir(dir).map_err(io_at(dir))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_at(&map_file)(e)),
    }
}

/// True when a server profile's text holds a `Name` key in `[Server]` with a
/// value that is not blank.
fn has_name(text: &str) -> bool {
    ini::section_keys(text, "Server")
        .iter()
        .any(|(key, value)| {
            key.eq_ignore_ascii_case(SERVER_PROFILE_NAME_KEY) && !value.trim().is_empty()
        })
}

/// Rewrites the file at `path` with `apply(text)` through `write` when that
/// changes it. A file that is missing is left missing (its text is empty and so
/// is the apply's).
fn rewrite_if_changed(
    path: &Path,
    write: &mut dyn FnMut(&Path, &str) -> io::Result<()>,
    apply: impl Fn(&str) -> String,
) -> io::Result<()> {
    let text = read_text(path)?;
    let applied = apply(&text);
    if applied != text {
        write(path, &applied)?;
    }
    Ok(())
}

/// M4: one rekeyed file written whole, through `group` only when it is a server
/// profile (the pools keep their own owner and group). The mode and owner of the
/// file it replaces are kept; a new file gets `SERVER_MODE` or `POOL_MODE`.
pub fn write_rekeyed(path: &Path, contents: &str, group: &dyn FileGroup) -> io::Result<()> {
    let server = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("server@") && name.ends_with(".ini"));
    let (group, mode) = if server {
        (Some(group), SERVER_MODE)
    } else {
        (None, POOL_MODE)
    };
    write_whole(path, contents, group, mode)
}

/// Checks a map read back from disk: every value is a generated id, no profile of
/// a kind is named twice, and no two profiles of a kind share one id.
fn check_map(map: &RekeyMap) -> Result<(), String> {
    for (kind, listed) in [
        ("server", &map.server),
        ("model", &map.model),
        ("instance", &map.instance),
    ] {
        let mut names = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for (old, id) in listed {
            if !is_generated_id(id) {
                return Err(format!("{kind} profile {old} is mapped to {id}, no id"));
            }
            if !names.insert(old) {
                return Err(format!("{kind} profile {old} is mapped twice"));
            }
            if !ids.insert(id) {
                return Err(format!("two {kind} profiles are mapped to {id}"));
            }
        }
        if let Some((_, id)) = listed.iter().find(|(_, id)| names.contains(id)) {
            return Err(format!(
                "a {kind} profile is mapped to {id}, an old {kind} name"
            ));
        }
    }
    Ok(())
}

/// Gives every name of `names` that the map does not hold yet a new id of its
/// kind. Generated ids are no old names; a name that clashes ignoring case with
/// another of the kind is left unmapped and logged.
fn extend(
    listed: &mut Vec<(String, String)>,
    names: &BTreeSet<String>,
    kind: &str,
    random: &mut dyn Iterator<Item = [u8; 4]>,
    elsewhere: &BTreeSet<String>,
) -> Result<(), Cause> {
    let mut folded: BTreeMap<String, usize> = BTreeMap::new();
    for name in names {
        *folded.entry(name.to_ascii_lowercase()).or_default() += 1;
    }
    let mut taken: BTreeSet<String> = names.iter().cloned().collect();
    taken.extend(elsewhere.iter().cloned());
    taken.extend(listed.iter().map(|(old, _)| old.clone()));
    taken.extend(listed.iter().map(|(_, id)| id.clone()));
    for name in names {
        if is_generated_id(name) || listed.iter().any(|(old, _)| old == name) {
            continue;
        }
        if folded[&name.to_ascii_lowercase()] > 1 {
            eprintln!("rekey: {kind} profile {name} clashes with another name ignoring case: left unmapped");
            continue;
        }
        let id = generate_id(|id| taken.contains(id), random).ok_or(Cause::NoIds)?;
        taken.insert(id.clone());
        listed.push((name.clone(), id));
    }
    Ok(())
}

/// The text of `rekey-map.ini`: one section per kind, `old = <id>` lines.
fn render_map(map: &RekeyMap) -> String {
    let mut out = String::new();
    for (section, listed) in [
        ("server", &map.server),
        ("model", &map.model),
        ("instance", &map.instance),
    ] {
        out.push_str(&format!("[{section}]\n"));
        for (old, id) in listed {
            out.push_str(&format!("{old} = {id}\n"));
        }
    }
    out
}

/// The names of the `server@<name>.ini` files of `dir` whose name is a valid
/// profile id (`paths::valid_instance_id`), sorted. A directory that does not
/// exist has none.
fn server_names(dir: &Path) -> io::Result<BTreeSet<String>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(e) => return Err(e),
    };
    let mut names = BTreeSet::new();
    for entry in entries {
        let file = entry?.file_name().to_string_lossy().into_owned();
        if let Some(name) = file
            .strip_prefix("server@")
            .and_then(|rest| rest.strip_suffix(".ini"))
            .filter(|name| valid_instance_id(name))
        {
            names.insert(name.to_string());
        }
    }
    Ok(names)
}

/// The section ids of `text` that `keep` accepts, sorted.
fn section_names(text: &str, keep: impl Fn(&str) -> bool) -> BTreeSet<String> {
    ini::parse_sections(text)
        .into_iter()
        .map(|section| section.id)
        .filter(|id| keep(id))
        .collect()
}

/// The text of `path`, empty when the file does not exist. A byte order mark at
/// its start refuses: the manager reads these files as the text it writes, and a
/// BOM would be read as part of the first key.
fn read_text(path: &Path) -> io::Result<String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e),
    };
    if text.starts_with('\u{feff}') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a byte order mark at the start of the file",
        ));
    }
    Ok(text)
}

/// The `[Server] ModelsDir` of a server profile's text, `None` when the line is
/// missing or blank.
fn server_models_dir(text: &str) -> Option<PathBuf> {
    ini::section_keys(text, "Server")
        .into_iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("ModelsDir"))
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The server profile the instance `default` runs, read the way
/// `paths::instance_server_profile` reads it, over the files of `dir`: the
/// default's chain when it names an existing profile, else the first instance in
/// record order whose chain does. `None` when no instance resolves.
fn default_server(dir: &Path, servers: &BTreeSet<String>) -> io::Result<Option<String>> {
    let record = ini::parse_sections(&read_text(&dir.join(INSTANCES_FILE))?);
    let pool = ini::parse_sections(&read_text(&dir.join(INSTANCE_PROFILES_FILE))?);
    let resolves =
        |section: &Section| server_of(section, &pool).filter(|server| servers.contains(server));
    if let Some(default) = record.iter().find(|section| section.id == "default") {
        if let Some(server) = resolves(default) {
            return Ok(Some(server));
        }
    }
    Ok(record.iter().find_map(resolves))
}

/// The server profile an instance section names: through its instance profile's
/// section of the pool when it names one, else its own `ServerProfile`.
fn server_of(section: &Section, pool: &[Section]) -> Option<String> {
    let value = |keys: &BTreeMap<String, String>, key: &str| {
        keys.get(key)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    match value(&section.keys, INSTANCE_PROFILE_KEY) {
        Some(profile) => {
            let profile = pool.iter().find(|p| p.id == profile)?;
            value(&profile.keys, SERVER_PROFILE_KEY)
        }
        None => value(&section.keys, SERVER_PROFILE_KEY),
    }
}

/// True when `dir` exists and holds at least one entry. A missing folder has none.
fn folder_has_entries(dir: &Path) -> io::Result<bool> {
    match fs::read_dir(dir) {
        Ok(mut entries) => Ok(entries.next().is_some()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// `text` (the node file) with `[Node] ModelsDir` set to `dir`: the key added to
/// the `[Node]` section, or the section appended when there is none. The other
/// text is kept byte for byte.
fn with_models_dir(text: &str, dir: &Path) -> String {
    let value = dir.display().to_string();
    if ini::text::section_text(text, "Node").is_some() {
        return ini::text::set_key(text, "Node", "ModelsDir", &value);
    }
    let eol = ini::detect_eol(text);
    let mut out = text.to_string();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(eol);
    }
    out.push_str(&format!("[Node]{eol}ModelsDir = {value}{eol}"));
    out
}

/// Writes `text` to `path` whole: a temporary file beside it, created with the mode
/// and owner of the file it replaces (`new_mode` and the caller's owner for a new
/// file), flushed, passed through `group` when one is given, renamed over `path`,
/// and the directory flushed (unix). The temporary file is removed when a step fails.
pub(super) fn write_whole(
    path: &Path,
    text: &str,
    group: Option<&dyn FileGroup>,
    new_mode: u32,
) -> io::Result<()> {
    let mut tmp = OsString::from(path.as_os_str());
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let written = write_tmp(path, &tmp, text, group, new_mode)
        .and_then(|_| fs::rename(&tmp, path))
        .and_then(|_| sync_dir(parent));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// The temp file of [`write_whole`]: `text` written to `tmp` with the mode and
/// owner of `path`, flushed, and passed through `group`.
fn write_tmp(
    path: &Path,
    tmp: &Path,
    text: &str,
    group: Option<&dyn FileGroup>,
    new_mode: u32,
) -> io::Result<()> {
    let existing = match fs::metadata(path) {
        Ok(meta) => Some(meta),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut out = create_as(tmp, existing.as_ref(), new_mode)?;
    keep_owner(tmp, existing.as_ref())?;
    out.write_all(text.as_bytes())?;
    out.sync_all()?;
    drop(out);
    if let Some(group) = group {
        group.set_group(tmp, INSTANCE_GROUP)?;
    }
    Ok(())
}

/// Gives `tmp` the owner and group of `existing` (unix); a new file keeps the
/// caller's own.
#[cfg(unix)]
fn keep_owner(tmp: &Path, existing: Option<&fs::Metadata>) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    match existing {
        Some(meta) => std::os::unix::fs::chown(tmp, Some(meta.uid()), Some(meta.gid())),
        None => Ok(()),
    }
}

#[cfg(not(unix))]
fn keep_owner(_tmp: &Path, _existing: Option<&fs::Metadata>) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
#[path = "rekey_tests.rs"]
mod tests;
