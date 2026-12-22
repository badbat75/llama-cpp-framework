//! The model files a model profile links, and deleting them together with the model profile.
//! Moved here from `pai-app` by CM2 (ARCHITECTURE.md "An instance serves only its own
//! model profiles", decision 8): a model profile is its raw INI section (`ini::Section`,
//! the keys `model`, `mmproj` and `model-draft`, plus `hf-repo-draft`), so the manager
//! reads the same rules while it deletes a profile. What stays in `pai-app`: every line
//! of presentation (a row's label and detail, the delete confirmation) and the adapter
//! that maps a `ModelProfile` onto a section.
//!
//! A model profile names its files: `model` (every shard of a split model),
//! `mmproj`, `model-draft` (an MTP head, a DFlash or a DSpark drafter) and `ple`
//! (a comma list of shards, each listed as its own row).
//! Deleting the model profile can take them too (`model-profile delete
//! --delete-files`, `cli.rs`). Deleting gigabytes is not undoable, so the rules are:
//!
//! - **Keep is the default.** Nothing here runs unless the user picked the
//!   files: every tick starts cleared, the CLI needs the flag.
//! - **A file another model profile references is never deleted**, whichever INI file
//!   that model profile sits in (`models.ini` or `models.ini.disabled`: callers pass
//!   both). `users` names those model profiles, the caller shows the file as in use
//!   and cannot pick it, and `delete` keeps it unless the CLI's `--even-if-shared`
//!   asks otherwise. Paths are compared with separators and ASCII case folded,
//!   which can only err toward "in use", the safe side.
//! - **A split model is ONE entry.** `shard_set` derives every shard's name from
//!   the `-NNNNN-of-NNNNN` suffix (the shard the model profile names may be any of
//!   them), the entry deletes every shard that exists, and the in-use check
//!   expands the OTHER model profiles' paths the same way, so a model profile naming shard 2
//!   of the set still holds it.
//! - **Empty folders go, and only inside ModelsDir's four subfolders.** A
//!   Hugging Face download lands in `<ModelsDir>\<sub>\<org>\<repo>\`
//!   (`hf_download`), so deleting its files leaves that folder (and maybe the org's)
//!   empty. `remove_empty_dirs` walks up from each deleted file's folder, removing it
//!   while it is empty, and stops at the first one with content, at a link, and
//!   in every case BELOW the subfolder (`models`, `mmprojs`, `mtps`, `dflashs`),
//!   which is never removed itself. The bound is lexical (component by
//!   component, a `..` anywhere refuses the walk), and `fs::remove_dir` is the
//!   second guard: it fails on a folder that is not empty. A file outside those
//!   subfolders can still be deleted when the model profile links it there; nothing
//!   around it is touched.
//!
//! Everything but `linked_files` (which stats the files), `delete` and
//! `remove_empty_dirs` is pure; the three filesystem ones are tested on a
//! tempdir.

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::gguf_shape;
use crate::hf_download::Category;
use crate::ini::Section;
use crate::profile_ids;
use crate::strings;

/// Which key of the model profile links the file.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Role {
    Model,
    Mmproj,
    Draft,
    /// One shard of a comma list (`ple`, llama.cpp's `--ple`): each path its own row.
    Ple,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Model, Role::Mmproj, Role::Draft, Role::Ple];

    /// The model profile key this role reads its path from.
    fn key(self) -> &'static str {
        match self {
            Role::Model => "model",
            Role::Mmproj => "mmproj",
            Role::Draft => "model-draft",
            Role::Ple => "ple",
        }
    }
}

/// One file (or one split model) a model profile links that exists on disk.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkedFile {
    pub role: Role,
    /// The path as the model profile writes it.
    pub path: PathBuf,
    /// What deleting the entry removes: the shards of a split model that
    /// exist, else the one file. Never empty.
    pub files: Vec<PathBuf>,
    /// Bytes on disk, every file of `files` together.
    pub size: u64,
    /// The OTHER model profiles referencing any of `files`, by name (its id
    /// where it has none): non-empty means in use, so the caller cannot pick
    /// it and `delete` keeps it.
    pub used_by: Vec<String>,
}

impl LinkedFile {
    pub fn in_use(&self) -> bool {
        !self.used_by.is_empty()
    }

    /// `name.gguf`, or `name-00001-of-00003.gguf (3 shards)`.
    pub fn name(&self) -> String {
        let name = file_name(&self.path);
        if self.files.len() > 1 {
            strings::fill("file-with-shards", &[&name, &self.files.len()])
        } else {
            name
        }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string_lossy().into_owned())
}

/// Every shard of the split model `path` belongs to, by name only (no disk
/// read): `m-00002-of-00003.gguf` gives `m-00001-of-00003.gguf` through
/// `m-00003-of-00003.gguf`, in the folder of `path` and with its extension's
/// spelling. Anything that is not a `-NNNNN-of-NNNNN` shard is a set of one.
pub use crate::gguf_shape::shard_set;

/// Two model profile paths name the same file: separators and ASCII case
/// folded, the rule the pickers hold (core reads sections, the app scans
/// folders, and both must agree on what "the same file" means).
fn paths_eq(a: &str, b: &str) -> bool {
    fn norm(s: &str) -> String {
        s.trim().replace('\\', "/").to_ascii_lowercase()
    }
    norm(a) == norm(b)
}

fn same_path(a: &Path, b: &Path) -> bool {
    paths_eq(&a.to_string_lossy(), &b.to_string_lossy())
}

/// The paths one key of a model profile names: a `ple` value is a comma list of
/// shards, every other key one path. Empty items are dropped.
fn paths_of(role: Role, raw: &str) -> Vec<&str> {
    let raw = raw.trim();
    if role == Role::Ple {
        raw.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect()
    } else if raw.is_empty() {
        Vec::new()
    } else {
        vec![raw]
    }
}

/// Every path a model profile section references, split models expanded to all their shards.
fn referenced(p: &Section) -> Vec<PathBuf> {
    Role::ALL
        .iter()
        .filter_map(|r| p.keys.get(r.key()).map(|v| (*r, v.as_str())))
        .flat_map(|(r, v)| paths_of(r, v))
        .flat_map(|s| gguf_shape::shard_set(Path::new(s)))
        .collect()
}

/// The name a section shows as: its `display-name`, else its id
/// (`profile_ids::display_name`, the rule every other row reads).
fn shown_name(p: &Section) -> String {
    let keys: Vec<(String, String)> = p.keys.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    profile_ids::display_name(&keys, profile_ids::Kind::Model, &p.id)
}

/// The model profiles other than `target_id` (compared ignoring ASCII case, like the
/// INI layer) that reference any of `files`, in the order of `all`, each named
/// by its name (its id where it has none).
pub fn users(files: &[PathBuf], target_id: &str, all: &[Section]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in all.iter().filter(|p| !p.id.eq_ignore_ascii_case(target_id)) {
        let hit = referenced(p)
            .iter()
            .any(|r| files.iter().any(|f| same_path(f, r)));
        // A user is named by its name (its id where it has none, V4b).
        let shown = shown_name(p);
        if hit && !out.iter().any(|n| n.eq_ignore_ascii_case(&shown)) {
            out.push(shown);
        }
    }
    out
}

/// The files `target` links that exist on disk, model first, then the mmproj,
/// then the drafter; a path linked under two keys is listed once. `all` is
/// every model profile of both INI files (it may include `target` itself, which is
/// skipped by id), for the in-use check.
pub fn linked_files(target: &Section, all: &[Section]) -> Vec<LinkedFile> {
    let mut out: Vec<LinkedFile> = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    for role in Role::ALL {
        let raw = target
            .keys
            .get(role.key())
            .map(String::as_str)
            .unwrap_or("");
        // A repo draft's file is the engine's download, not a node file (ARCHITECTURE.md (11)(e)).
        if role == Role::Draft
            && target
                .keys
                .get("hf-repo-draft")
                .is_some_and(|v| !v.trim().is_empty())
        {
            continue;
        }
        for raw in paths_of(role, raw) {
            let path = PathBuf::from(raw);
            let set = shard_set(&path);
            if set.iter().any(|s| seen.iter().any(|x| same_path(x, s))) {
                continue;
            }
            seen.extend(set.iter().cloned());
            let files: Vec<PathBuf> = set.into_iter().filter(|f| f.is_file()).collect();
            if files.is_empty() {
                continue;
            }
            let size = files
                .iter()
                .filter_map(|f| fs::metadata(f).ok())
                .map(|m| m.len())
                .sum();
            let used_by = users(&files, &target.id, all);
            out.push(LinkedFile {
                role,
                path,
                files,
                size,
                used_by,
            });
        }
    }
    out
}

/// What `delete` did.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// Each file removed, with its size.
    pub removed: Vec<(PathBuf, u64)>,
    /// Entries skipped because another model profile uses them: (name, model profile names).
    pub kept: Vec<(String, Vec<String>)>,
    /// Files that could not be removed, with the error.
    pub failed: Vec<(PathBuf, String)>,
    /// The empty folders removed after the files (`remove_empty_dirs`).
    pub dirs_removed: Vec<PathBuf>,
}

/// Delete every file of `chosen`, then the folders that left empty. An entry in
/// use (`used_by`, which the caller computes against the model profiles as they stand
/// NOW) is kept unless `even_if_shared`. A file that fails is reported and the
/// rest still go: nothing here is all-or-nothing, since what was removed cannot
/// be put back anyway.
pub fn delete(chosen: &[LinkedFile], models_dir: &str, even_if_shared: bool) -> Outcome {
    let mut out = Outcome::default();
    for lf in chosen {
        if lf.in_use() && !even_if_shared {
            out.kept.push((lf.name(), lf.used_by.clone()));
            continue;
        }
        for f in &lf.files {
            let size = fs::metadata(f).map(|m| m.len()).unwrap_or(0);
            match fs::remove_file(f) {
                Ok(()) => out.removed.push((f.clone(), size)),
                Err(e) => out.failed.push((f.clone(), e.to_string())),
            }
        }
    }
    // After every file: two shards share one folder, and the folder is empty
    // only once both are gone.
    let removed: Vec<PathBuf> = out.removed.iter().map(|(f, _)| f.clone()).collect();
    for f in removed {
        for d in remove_empty_dirs(&f, models_dir) {
            if !out.dirs_removed.contains(&d) {
                out.dirs_removed.push(d);
            }
        }
    }
    out
}

/// Remove the folders `file` sat in while they are empty, innermost first,
/// strictly inside one of ModelsDir's four subfolders (see the module header).
/// Returns the folders removed.
pub fn remove_empty_dirs(file: &Path, models_dir: &str) -> Vec<PathBuf> {
    let mut removed = Vec::new();
    for dir in folders_to_prune(file, models_dir) {
        if !is_plain_empty_dir(&dir) || fs::remove_dir(&dir).is_err() {
            break;
        }
        removed.push(dir);
    }
    removed
}

/// The folders above `file` a delete may prune once empty, innermost first,
/// strictly below one of ModelsDir's four subfolders (see the module header).
pub fn folders_to_prune(file: &Path, models_dir: &str) -> Vec<PathBuf> {
    let models_dir = models_dir.trim();
    if models_dir.is_empty() {
        return Vec::new();
    }
    let Some(start) = file.parent() else {
        return Vec::new();
    };
    let levels = depth_inside_subfolder(start, Path::new(models_dir)).unwrap_or(0);
    std::iter::successors(Some(start), |dir| dir.parent())
        .take(levels)
        .map(Path::to_path_buf)
        .collect()
}

/// A real folder (not a link: removing a junction or a symlink would not even
/// look at what it points to) with nothing in it.
pub fn is_plain_empty_dir(dir: &Path) -> bool {
    let is_dir = fs::symlink_metadata(dir)
        .map(|m| m.is_dir() && !m.file_type().is_symlink())
        .unwrap_or(false);
    is_dir
        && fs::read_dir(dir)
            .map(|mut it| it.next().is_none())
            .unwrap_or(false)
}

/// How many levels `dir` lies below one of `<models_dir>\models`, `mmprojs`,
/// `mtps`, `dflashs` (1 for a folder directly in it), compared component by
/// component; `None` for the subfolder itself, anything outside them, and any
/// path with a `..` in it.
fn depth_inside_subfolder(dir: &Path, models_dir: &Path) -> Option<usize> {
    let parts = |p: &Path| -> Option<Vec<String>> {
        let mut out = Vec::new();
        for c in p.components() {
            match c {
                Component::CurDir => {}
                Component::ParentDir => return None,
                other => out.push(other.as_os_str().to_string_lossy().into_owned()),
            }
        }
        Some(out)
    };
    let d = parts(dir)?;
    for cat in [
        Category::Model,
        Category::Mmproj,
        Category::Mtp,
        Category::Dflash,
    ] {
        let r = parts(&models_dir.join(cat.subdir()))?;
        if d.len() > r.len() && r.iter().zip(&d).all(|(a, b)| component_eq(a, b)) {
            return Some(d.len() - r.len());
        }
    }
    None
}

#[cfg(windows)]
fn component_eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

#[cfg(not(windows))]
fn component_eq(a: &str, b: &str) -> bool {
    a == b
}

#[cfg(test)]
#[path = "linked_files_tests.rs"]
mod tests;
