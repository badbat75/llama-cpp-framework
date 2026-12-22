//! CM3b (ARCHITECTURE.md "An instance serves only its own model profiles", slice
//! CM3b): the manager's linked-files read and the delete that takes a profile's files
//! with it, against a fake removal child (the `RemoveChild` seam, as CM3 fakes
//! `DownloadChild`). Every phase redirects the data root and runs through `isolated`
//! (the `#[test]`s of `mod.rs`).
//!
//! On Windows only CM3b 10 runs here (the rest are `cfg(not(windows))` in `mod.rs`), so
//! the fixtures it does not use are dead there. The delete by handle that runs there in
//! production has its own tests (`manager/windows/remove_by_handle_tests.rs`).
#![cfg_attr(windows, allow(dead_code))]

use crate::manager::download::MODEL_ORIGINS_FILE;
use crate::manager::remove_files::RemoveChild;
use crate::manager::service::fakes::{FakeAuthority, FakeGroup, FakeResolver, FakeService};
use crate::manager::service::{Caller, Manager, ManagerError};
use pai_core::checks::Refusal;
use pai_core::linked_files::{Outcome, Role};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const ALPHA: &str = "a1b2c3d4";
const BETA: &str = "b2c3d4e5";
const REPO: &str = "ggml-org/Qwen4-35B-A3B-GGUF";
const MODEL_REL: &str = "models/ggml-org/Qwen4-35B-A3B-GGUF/Qwen4-35B-A3B-Q8_0.gguf";
const MMPROJ_REL: &str = "mmprojs/ggml-org/Qwen4-35B-A3B-GGUF/mmproj-Qwen4-35B-A3B-Q8_0.gguf";
const ROOT_REL: &str = "Qwen4-35B-A3B-Q8_0.gguf";
const MMPROJ_NAME: &str = "mmproj-Qwen4-35B-A3B-Q8_0.gguf";
const MODEL_NAME: &str = "Qwen4-35B-A3B-Q8_0.gguf";
/// The bytes every fixture file holds.
const GGUF_LEN: u64 = 4;

/// The fake child: removes the files it is given as the real child would (the
/// files, then the folders they leave empty), records what it was asked, and fails
/// the file named `fail_name`.
struct Fake {
    asked: Arc<Mutex<Vec<PathBuf>>>,
    fail_name: Option<&'static str>,
}

impl RemoveChild for Fake {
    fn run(&self, models_dir: &Path, files: &[PathBuf]) -> Result<Outcome, String> {
        let mut out = Outcome::default();
        let mut asked = self.asked.lock().unwrap_or_else(|e| e.into_inner());
        for file in files {
            asked.push(file.clone());
            let fails = self
                .fail_name
                .is_some_and(|name| file.file_name().and_then(|f| f.to_str()) == Some(name));
            if fails {
                out.failed.push((file.clone(), "denied".into()));
                continue;
            }
            match std::fs::remove_file(file) {
                Ok(()) => out.removed.push((file.clone(), GGUF_LEN)),
                Err(e) => out.failed.push((file.clone(), e.to_string())),
            }
        }
        let removed: Vec<PathBuf> = out.removed.iter().map(|(f, _)| f.clone()).collect();
        for file in removed {
            let dirs =
                pai_core::linked_files::remove_empty_dirs(&file, &models_dir.display().to_string());
            out.dirs_removed.extend(dirs);
        }
        Ok(out)
    }
}

/// A started manager over a redirected tree, with the fake child wired in.
/// `_dir` keeps the temp tree alive for the whole phase.
struct Harness {
    mgr: Manager<FakeService, FakeAuthority, FakeResolver>,
    asked: Arc<Mutex<Vec<PathBuf>>>,
    models: PathBuf,
    sys: PathBuf,
    _dir: tempfile::TempDir,
}

fn harness(fail_name: Option<&'static str>) -> Harness {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let child = Fake {
        asked: asked.clone(),
        fail_name,
    };
    harness_with(child, asked)
}

/// A started manager over a redirected tree, wired with `child` in place of the
/// fake. `asked` is what the caller's child records, if it records anything.
fn harness_with(child: impl RemoveChild + 'static, asked: Arc<Mutex<Vec<PathBuf>>>) -> Harness {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let mgr = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_remove_child(child);
    mgr.start_up();
    let models = PathBuf::from(mgr.models_dir());
    std::fs::create_dir_all(&models).expect("models dir");
    Harness {
        mgr,
        asked,
        models,
        sys,
        _dir: dir,
    }
}

fn alice() -> Caller {
    Caller(":1.42".into())
}

/// The origin row of one file, keyed by its path relative to ModelsDir.
fn origin_row(h: &Harness, rel: &str) -> std::collections::BTreeMap<String, String> {
    pai_core::ini::read_section(&h.sys.join(MODEL_ORIGINS_FILE), rel)
}

/// Writes the origin rows CM3 writes for the model and the projector.
fn seed_origins(h: &Harness) {
    let row = |rel: &str| format!("[{rel}]\nrepo = {REPO}\ntag = Q8_0\n");
    std::fs::write(
        h.sys.join(MODEL_ORIGINS_FILE),
        format!("{}\n{}", row(MODEL_REL), row(MMPROJ_REL)),
    )
    .expect("the origin rows");
}

/// Places the model and its projector, writes the pool and the origin rows: `ALPHA`
/// links both, and `BETA` (when `shared`) links the same model file.
fn seed(h: &Harness, shared: bool) {
    let model = h.models.join(MODEL_REL);
    let mmproj = h.models.join(MMPROJ_REL);
    for file in [&model, &mmproj] {
        std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
        std::fs::write(file, "gguf").expect("place");
    }
    let mut text = format!(
        "[{ALPHA}]\nmodel = {}\nmmproj = {}\n",
        model.display(),
        mmproj.display()
    );
    if shared {
        text.push_str(&format!("\n[{BETA}]\nmodel = {}\n", model.display()));
    }
    std::fs::write(h.sys.join("models.ini"), text).expect("pool");
    seed_origins(h);
}

fn alpha_roles() -> [Role; 2] {
    [Role::Model, Role::Mmproj]
}

/// The pool's text as the manager wrote it.
fn pool(h: &Harness) -> String {
    std::fs::read_to_string(h.sys.join("models.ini")).expect("models.ini")
}

// ── Refusals and failures first ──────────────────────────────────────────────

/// E2E phase: CM3b 4. A shared file whose role is asked, without `even_if_shared`,
/// refuses the whole delete before anything goes: the file, the profile, its pool
/// and its origin rows stay, and the child is never asked.
pub(crate) fn cm3b_4_a_shared_file_refuses_the_whole_delete() {
    let h = harness(None);
    seed(&h, true);
    let model = h.models.join(MODEL_REL);
    let pool_before = pool(&h);
    let r = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Model], false);
    assert!(
        matches!(
            &r,
            Err(ManagerError::Invalid(Refusal { key, values }))
                if *key == "model-profile-file-shared" && values.first() == Some(&MODEL_NAME.to_string())
        ),
        "CM3b 4: a shared file asked is refused model-profile-file-shared, naming the file: {r:?}"
    );
    assert!(model.is_file(), "CM3b 4: the shared file stays");
    assert_eq!(
        pool(&h),
        pool_before,
        "CM3b 4: the profile stays: the pool is unchanged"
    );
    assert!(
        !origin_row(&h, MODEL_REL).is_empty(),
        "CM3b 4: the shared file's origin row stays"
    );
    assert!(
        h.asked.lock().expect("asked").is_empty(),
        "CM3b 4: the child is never asked"
    );
}

/// E2E phase: CM3b 5. A profile an instance profile lists is refused
/// `model-profile-assigned` before the shared check, even when its file is shared
/// too: the profile, its pool and its files stay.
pub(crate) fn cm3b_5_an_assigned_profile_is_refused_first_and_nothing_is_removed() {
    let h = harness(None);
    seed(&h, true);
    std::fs::write(
        h.sys.join("instance-profiles.ini"),
        format!("[a0b1c2d3]\nServerProfile = 5d2e3f40\n\n[a0b1c2d3/{ALPHA}]\nsame-as = {ALPHA}\n"),
    )
    .expect("the instance profile that lists the model");
    let pool_before = pool(&h);
    let r = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false);
    assert!(
        matches!(&r, Err(ManagerError::Invalid(k)) if k.key == "model-profile-assigned"),
        "CM3b 5: a listed profile is refused model-profile-assigned before the shared check: {r:?}"
    );
    assert!(
        h.models.join(MODEL_REL).is_file() && h.models.join(MMPROJ_REL).is_file(),
        "CM3b 5: the refused delete removes no file"
    );
    assert_eq!(pool(&h), pool_before, "CM3b 5: the pool is unchanged");
    assert!(
        h.asked.lock().expect("asked").is_empty(),
        "CM3b 5: the child is never asked"
    );
}

/// E2E phase: CM3b 6. A linked file outside ModelsDir's four subfolders is kept,
/// even with `even_if_shared`, is reported `outside` by name, and keeps its origin
/// row; the child is never asked for it.
pub(crate) fn cm3b_6_a_file_outside_the_subfolders_is_kept_and_reported_outside() {
    let h = harness(None);
    let root_file = h.models.join(ROOT_REL);
    std::fs::write(&root_file, "gguf").expect("the model at the folder's root");
    std::fs::write(
        h.sys.join("models.ini"),
        format!("[{ALPHA}]\nmodel = {}\n", root_file.display()),
    )
    .expect("pool");
    std::fs::write(
        h.sys.join(MODEL_ORIGINS_FILE),
        format!("[{ROOT_REL}]\nrepo = {REPO}\ntag = Q8_0\n"),
    )
    .expect("the origin row of the file outside");
    let out = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Model], true)
        .expect("CM3b 6: the delete answers");
    assert!(
        root_file.is_file(),
        "CM3b 6: a file outside the subfolders is never removed"
    );
    assert!(
        out.outcome.removed.is_empty(),
        "CM3b 6: nothing removed: {out:?}"
    );
    assert_eq!(
        out.outside,
        vec![ROOT_REL.to_string()],
        "CM3b 6: the file is reported outside, by name: {out:?}"
    );
    assert!(
        !origin_row(&h, ROOT_REL).is_empty(),
        "CM3b 6: the kept file's origin row stays"
    );
    assert!(
        !h.asked
            .lock()
            .expect("asked")
            .iter()
            .any(|p| p == &root_file),
        "CM3b 6: the child is never asked for the outside file"
    );
}

/// E2E phase: CM3b 7. A file the child fails is reported, the others still go, and
/// the profile stays removed.
pub(crate) fn cm3b_7_a_failed_file_is_reported_and_the_section_stays_removed() {
    let h = harness(Some(MMPROJ_NAME));
    seed(&h, false);
    let model = h.models.join(MODEL_REL);
    let mmproj = h.models.join(MMPROJ_REL);
    let out = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false)
        .expect("CM3b 7: the delete answers");
    assert!(
        out.outcome.failed.iter().any(|(p, _)| p == &mmproj),
        "CM3b 7: the file the child fails is reported: {out:?}"
    );
    assert!(
        out.outcome.removed.iter().any(|(p, _)| p == &model) && !model.exists(),
        "CM3b 7: the other file still goes"
    );
    assert!(mmproj.is_file(), "CM3b 7: the failed file is still there");
    assert!(
        pai_core::ini::text::section_text(&pool(&h), ALPHA).is_none(),
        "CM3b 7: a failed file does not bring the profile back"
    );
}

/// E2E phase: CM3b 8. An id the pool does not name is refused by both verbs, and
/// nothing is removed.
pub(crate) fn cm3b_8_an_unknown_profile_is_refused_by_both_verbs() {
    let h = harness(None);
    seed(&h, false);
    let listed = h.mgr.linked_files(&alice(), "ffffffff");
    assert!(
        matches!(&listed, Err(ManagerError::Invalid(k)) if k.key == "no-model-profile-named"),
        "CM3b 8: the listing of an unknown profile is refused no-model-profile-named: {listed:?}"
    );
    let deleted =
        h.mgr
            .delete_model_profile_with_files(&alice(), "ffffffff", &alpha_roles(), false);
    assert!(
        matches!(&deleted, Err(ManagerError::Invalid(k)) if k.key == "no-model-profile-named"),
        "CM3b 8: the delete of an unknown profile is refused no-model-profile-named: {deleted:?}"
    );
    assert!(
        h.models.join(MODEL_REL).is_file() && h.models.join(MMPROJ_REL).is_file(),
        "CM3b 8: no file is removed for an unknown profile"
    );
    assert!(
        h.asked.lock().expect("asked").is_empty(),
        "CM3b 8: the child is never asked"
    );
}

/// E2E phase: CM3b 9. A pool that cannot be read (a folder where `models.ini` is)
/// fails the delete before any file goes.
pub(crate) fn cm3b_9_an_unreadable_pool_removes_nothing() {
    let h = harness(None);
    seed(&h, false);
    std::fs::remove_file(h.sys.join("models.ini")).expect("the pool file");
    std::fs::create_dir_all(h.sys.join("models.ini")).expect("a folder at the pool's path");
    let r = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false);
    assert!(
        matches!(&r, Err(ManagerError::Io(kind)) if *kind == std::io::ErrorKind::IsADirectory),
        "CM3b 9: an unreadable pool fails the delete with its read error: {r:?}"
    );
    assert!(
        h.models.join(MODEL_REL).is_file() && h.models.join(MMPROJ_REL).is_file(),
        "CM3b 9: no file is removed when the pool cannot be read"
    );
    assert!(
        h.asked.lock().expect("asked").is_empty(),
        "CM3b 9: the child is never asked"
    );
}

// ── The keep rules and the removal ───────────────────────────────────────────

/// E2E phase: CM3b 11. With `even_if_shared` a shared file asked is removed, and the
/// profile that also links it keeps its section.
pub(crate) fn cm3b_11_even_if_shared_removes_a_shared_file() {
    let h = harness(None);
    seed(&h, true);
    let model = h.models.join(MODEL_REL);
    let out = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Model], true)
        .expect("CM3b 11: the delete answers");
    assert!(
        !model.exists(),
        "CM3b 11: even_if_shared removes the shared file"
    );
    assert_eq!(
        out.outcome.removed.len(),
        1,
        "CM3b 11: the shared file is reported removed: {out:?}"
    );
    assert!(
        origin_row(&h, MODEL_REL).is_empty(),
        "CM3b 11: the removed file's origin row goes with it"
    );
    assert!(
        pai_core::ini::text::section_text(&pool(&h), ALPHA).is_none(),
        "CM3b 11: the profile is removed"
    );
    assert!(
        pai_core::ini::text::section_text(&pool(&h), BETA).is_some(),
        "CM3b 11: the other profile that links the file keeps its section"
    );
}

/// E2E phase: CM3b 2. A delete with no roles removes the profile and keeps its files.
pub(crate) fn cm3b_2_a_delete_with_no_roles_keeps_the_files() {
    let h = harness(None);
    seed(&h, false);
    let out = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[], false)
        .expect("CM3b 2: the delete answers");
    assert!(
        h.models.join(MODEL_REL).is_file() && h.models.join(MMPROJ_REL).is_file(),
        "CM3b 2: no role ticked, every file is kept"
    );
    assert!(
        out.outcome.removed.is_empty(),
        "CM3b 2: nothing removed: {out:?}"
    );
    assert!(
        pai_core::ini::text::section_text(&pool(&h), ALPHA).is_none(),
        "CM3b 2: the profile is removed"
    );
}

/// E2E phase: CM3b 3. A delete with roles removes the picked files, then the folders
/// they leave empty, never the subfolder itself, and their origin rows with them.
pub(crate) fn cm3b_3_a_delete_with_roles_removes_the_files_the_folders_and_the_rows() {
    let h = harness(None);
    seed(&h, false);
    let out = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false)
        .expect("CM3b 3: the delete answers");
    assert_eq!(
        out.outcome.removed.len(),
        2,
        "CM3b 3: both picked files are removed: {out:?}"
    );
    assert!(
        !h.models.join(MODEL_REL).exists() && !h.models.join(MMPROJ_REL).exists(),
        "CM3b 3: the picked files are gone"
    );
    assert!(
        !h.models.join("models/ggml-org").exists() && !h.models.join("mmprojs/ggml-org").exists(),
        "CM3b 3: the repository folders left empty are removed"
    );
    assert!(
        h.models.join("models").is_dir() && h.models.join("mmprojs").is_dir(),
        "CM3b 3: the four subfolders are never removed"
    );
    assert!(
        origin_row(&h, MODEL_REL).is_empty() && origin_row(&h, MMPROJ_REL).is_empty(),
        "CM3b 3: the origin rows of the removed files go with them"
    );
    assert!(
        pai_core::ini::text::section_text(&pool(&h), ALPHA).is_none(),
        "CM3b 3: the profile is removed"
    );
}

/// E2E phase: CM3b 1. The listing answers each linked file with its role, size and
/// the other profiles that link it, and lists no role the profile does not link.
pub(crate) fn cm3b_1_the_listing_answers_each_file_with_its_size_and_users() {
    let h = harness(None);
    seed(&h, true);
    let rows = h
        .mgr
        .linked_files(&alice(), ALPHA)
        .expect("CM3b 1: the listing answers the bff's caller");
    let model = rows
        .iter()
        .find(|r| r.file.role == Role::Model)
        .expect("CM3b 1: the model is listed");
    assert_eq!(
        model.file.size, GGUF_LEN,
        "CM3b 1: the model's size is its bytes"
    );
    assert_eq!(
        model.file.used_by,
        vec![BETA.to_string()],
        "CM3b 1: the model's users are the other profiles that link it"
    );
    let mmproj = rows
        .iter()
        .find(|r| r.file.role == Role::Mmproj)
        .expect("CM3b 1: the projector is listed");
    assert_eq!(mmproj.file.size, GGUF_LEN, "CM3b 1: the projector's size");
    assert!(
        mmproj.file.used_by.is_empty(),
        "CM3b 1: no other profile links the projector"
    );
    assert!(
        !rows.iter().any(|r| r.file.role == Role::Draft),
        "CM3b 1: a role the profile does not link is not listed"
    );
}

/// E2E phase: CM3b 12. The listing answers `deletable` false for a file outside the
/// four subfolders, and true for one inside them.
pub(crate) fn cm3b_12_the_listing_answers_deletable_by_the_subfolders() {
    let h = harness(None);
    let root_file = h.models.join(ROOT_REL);
    let mmproj = h.models.join(MMPROJ_REL);
    std::fs::create_dir_all(mmproj.parent().expect("parent")).expect("mkdir");
    std::fs::write(&root_file, "gguf").expect("the model at the folder's root");
    std::fs::write(&mmproj, "gguf").expect("the projector below mmprojs");
    std::fs::write(
        h.sys.join("models.ini"),
        format!(
            "[{ALPHA}]\nmodel = {}\nmmproj = {}\n",
            root_file.display(),
            mmproj.display()
        ),
    )
    .expect("pool");
    let rows = h
        .mgr
        .linked_files(&alice(), ALPHA)
        .expect("CM3b 12: the listing answers");
    let outside = rows
        .iter()
        .find(|r| r.file.role == Role::Model)
        .expect("CM3b 12: the model at the root is listed");
    assert!(
        !outside.deletable,
        "CM3b 12: a file outside the subfolders is answered deletable false"
    );
    let inside = rows
        .iter()
        .find(|r| r.file.role == Role::Mmproj)
        .expect("CM3b 12: the projector is listed");
    assert!(
        inside.deletable,
        "CM3b 12: a file below a subfolder is answered deletable"
    );
}

/// E2E phase: CM3b 10 (Windows, CM9w). Both verbs answer as on Linux: the listing with its
/// deletable files, the delete through the wired child. Type-checked only on Linux.
#[cfg(windows)]
pub(crate) fn cm3b_10_on_windows_both_verbs_answer_as_on_linux() {
    let h = harness(None);
    seed(&h, false);
    let rows = h
        .mgr
        .linked_files(&alice(), ALPHA)
        .expect("CM3b 10: the listing answers on Windows");
    assert!(
        rows.len() == 2 && rows.iter().all(|r| r.deletable),
        "CM3b 10: the model and the projector, both deletable: {rows:?}"
    );
    let deleted = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false)
        .expect("CM3b 10: the delete answers on Windows");
    assert_eq!(deleted.outcome.removed.len(), 2, "CM3b 10: {deleted:?}");
    assert!(
        !h.models.join(MODEL_REL).exists() && !h.models.join(MMPROJ_REL).exists(),
        "CM3b 10: the files are gone"
    );
    assert_eq!(h.asked.lock().expect("asked").len(), 2);
}

/// A child whose whole job fails: it answers an error, not a report.
struct WholeJobFails;

impl RemoveChild for WholeJobFails {
    fn run(&self, _models_dir: &Path, _files: &[PathBuf]) -> Result<Outcome, String> {
        Err("boom".into())
    }
}

/// A child that reports the file `rel` (below ModelsDir) as removed, though it was
/// never asked for it.
struct ClaimsRemoved(&'static str);

impl RemoveChild for ClaimsRemoved {
    fn run(&self, models_dir: &Path, _files: &[PathBuf]) -> Result<Outcome, String> {
        Ok(Outcome {
            removed: vec![(models_dir.join(self.0), GGUF_LEN)],
            ..Outcome::default()
        })
    }
}

/// E2E phase: CM3b 13 (review D1). The listing answers `deletable` false for a file
/// reached through a parent folder that is a link to a folder outside ModelsDir.
#[cfg(unix)]
pub(crate) fn cm3b_13_a_file_under_a_linked_parent_is_not_deletable_review_d1() {
    let h = harness(None);
    let elsewhere = h._dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("the folder outside");
    std::fs::write(elsewhere.join("x.gguf"), "gguf").expect("the file outside");
    let parent = h.models.join("models");
    std::fs::create_dir_all(&parent).expect("the models subfolder");
    std::os::unix::fs::symlink(&elsewhere, parent.join("linkdir")).expect("the link");
    let through_link = parent.join("linkdir/x.gguf");
    std::fs::write(
        h.sys.join("models.ini"),
        format!("[{ALPHA}]\nmodel = {}\n", through_link.display()),
    )
    .expect("pool");
    let rows = h
        .mgr
        .linked_files(&alice(), ALPHA)
        .expect("CM3b 13: the listing answers");
    let row = rows
        .iter()
        .find(|r| r.file.role == Role::Model)
        .expect("CM3b 13: the model through the link is listed");
    assert!(
        !row.deletable,
        "CM3b 13 (review D1): a file reached through a linked parent is answered deletable false"
    );
}

/// E2E phase: CM3b 14 (review D3). A child that fails as a whole is no refusal: the
/// delete answers Ok, every requested file is reported failed with the child's
/// message, and the profile stays removed.
pub(crate) fn cm3b_14_a_child_failing_as_a_whole_is_reported_per_file_review_d3() {
    let h = harness_with(WholeJobFails, Arc::new(Mutex::new(Vec::new())));
    seed(&h, false);
    let model = h.models.join(MODEL_REL);
    let mmproj = h.models.join(MMPROJ_REL);
    let out = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false)
        .expect("CM3b 14 (review D3): a whole-job failure answers the delete, not a refusal");
    for file in [&model, &mmproj] {
        assert!(
            out.outcome
                .failed
                .iter()
                .any(|(p, m)| p == file && m == "boom"),
            "CM3b 14 (review D3): every requested file is failed with the message: {out:?}"
        );
    }
    assert!(
        model.is_file() && mmproj.is_file(),
        "CM3b 14 (review D3): the files stay"
    );
    assert!(
        pai_core::ini::text::section_text(&pool(&h), ALPHA).is_none(),
        "CM3b 14 (review D3): the profile stays removed"
    );
}

/// E2E phase: CM3b 15 (review S1). A reported removal of a file the delete did not
/// ask for keeps that file's origin row: only the requested files lose theirs.
pub(crate) fn cm3b_15_a_reported_removal_not_asked_keeps_its_origin_row_review_s1() {
    let keep_rel = "models/ggml-org/Keep-Repo/keep.gguf";
    let h = harness_with(ClaimsRemoved(keep_rel), Arc::new(Mutex::new(Vec::new())));
    seed(&h, false);
    let keep = h.models.join(keep_rel);
    std::fs::create_dir_all(keep.parent().expect("parent")).expect("mkdir");
    std::fs::write(&keep, "gguf").expect("the file the child claims");
    let origins = h.sys.join(MODEL_ORIGINS_FILE);
    let text = std::fs::read_to_string(&origins).expect("the origin rows");
    std::fs::write(
        &origins,
        format!("{text}\n[{keep_rel}]\nrepo = {REPO}\ntag = Q8_0\n"),
    )
    .expect("the origin row of the file not asked");
    h.mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false)
        .expect("CM3b 15: the delete answers");
    assert!(
        !origin_row(&h, keep_rel).is_empty(),
        "CM3b 15 (review S1): the origin row of a file the delete did not ask for stays"
    );
}

// ── S8d8: a file a Strata model profile names is kept, never removed nor refused ─

/// The two shards of a split model, as the llama.cpp profile `ALPHA` names shard 1.
const SHARD1_REL: &str =
    "models/ggml-org/Qwen4-35B-A3B-GGUF/Qwen4-35B-A3B-UD-Q8_K_XL-00001-of-00002.gguf";
const SHARD2_REL: &str =
    "models/ggml-org/Qwen4-35B-A3B-GGUF/Qwen4-35B-A3B-UD-Q8_K_XL-00002-of-00002.gguf";
const SHARD2_NAME: &str = "Qwen4-35B-A3B-UD-Q8_K_XL-00002-of-00002.gguf";
/// The Strata model profile the phases name the files of.
const STRATA: &str = "swift";

/// Strata's pool folder under the redirected data root.
fn strata_pool_dir() -> PathBuf {
    crate::paths::engine_config_dir_of(pai_core::engine::Engine::Strata)
}

/// Writes Strata's model pool text.
fn write_strata_pool(text: &str) {
    let dir = strata_pool_dir();
    std::fs::create_dir_all(&dir).expect("Strata's folder");
    std::fs::write(dir.join("models.ini"), text).expect("Strata's pool");
}

/// Places a split model (both shards) and its projector; `ALPHA` names shard 1 and the
/// projector. Returns the three paths.
fn seed_split(h: &Harness) -> (PathBuf, PathBuf, PathBuf) {
    let shard1 = h.models.join(SHARD1_REL);
    let shard2 = h.models.join(SHARD2_REL);
    let mmproj = h.models.join(MMPROJ_REL);
    for file in [&shard1, &shard2, &mmproj] {
        std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
        std::fs::write(file, "gguf").expect("place");
    }
    std::fs::write(
        h.sys.join("models.ini"),
        format!(
            "[{ALPHA}]\nmodel = {}\nmmproj = {}\n",
            shard1.display(),
            mmproj.display()
        ),
    )
    .expect("pool");
    (shard1, shard2, mmproj)
}

/// E2E phase: S8d8.1 (failure). A Strata pool that cannot be read (a directory in its
/// place) refuses the delete before anything goes: no file is removed and the child is
/// never asked. Fail closed: the manager cannot tell which files Strata names.
pub(crate) fn s8d8_1_an_unreadable_strata_pool_refuses_and_removes_nothing() {
    let h = harness(None);
    let (shard1, shard2, mmproj) = seed_split(&h);
    std::fs::create_dir_all(strata_pool_dir().join("models.ini"))
        .expect("a directory in the pool's place");
    let r = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false);
    assert!(
        r.is_err(),
        "S8d8.1: an unreadable Strata pool refuses the delete: {r:?}"
    );
    assert!(
        shard1.is_file() && shard2.is_file() && mmproj.is_file(),
        "S8d8.1: no file is removed when the Strata pool cannot be read"
    );
    assert!(
        h.asked.lock().expect("asked").is_empty(),
        "S8d8.1: the child is never asked"
    );
}

/// E2E phase: S8d8.2. A Strata profile naming shard 2 (`ple-gguf`) and the projector
/// (`mmproj`): the delete removes shard 1 only, and names shard 2 and the projector back
/// in `kept`.
pub(crate) fn s8d8_2_a_strata_named_shard_and_projector_are_kept_and_the_rest_removed() {
    let h = harness(None);
    let (shard1, shard2, mmproj) = seed_split(&h);
    write_strata_pool(&format!(
        "[{STRATA}]\nple-gguf = {}\nmmproj = {}\n",
        shard2.display(),
        mmproj.display()
    ));
    let d = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false)
        .expect("S8d8.2: the delete answers");
    assert!(
        !shard1.exists(),
        "S8d8.2: shard 1, named by no Strata profile, is removed"
    );
    assert!(
        shard2.is_file() && mmproj.is_file(),
        "S8d8.2: the Strata-named shard 2 and projector stay on disk"
    );
    assert_eq!(
        d.outcome
            .removed
            .iter()
            .map(|(f, _)| f.clone())
            .collect::<Vec<_>>(),
        vec![shard1.clone()],
        "S8d8.2: only shard 1 is reported removed: {d:?}"
    );
    assert_eq!(
        d.kept.len(),
        2,
        "S8d8.2: shard 2 and the projector are kept: {:?}",
        d.kept
    );
    assert!(
        d.kept.iter().any(|k| k.contains(SHARD2_NAME)),
        "S8d8.2: shard 2 is named back in kept: {:?}",
        d.kept
    );
    assert!(
        d.kept.iter().any(|k| k.contains(MMPROJ_NAME)),
        "S8d8.2: the projector is named back in kept: {:?}",
        d.kept
    );
}

/// E2E phase: S8d8.3. A file a Strata profile names under any file key (`native`) is never
/// refused and never removed, even when the Strata profile spells the path differently
/// (a `..` step that resolves to the same file): the delete answers and both files stay.
pub(crate) fn s8d8_3_a_strata_name_under_any_key_is_kept_and_never_refuses() {
    let h = harness(None);
    seed(&h, false);
    let model = h.models.join(MODEL_REL);
    let mmproj = h.models.join(MMPROJ_REL);
    let spelt_model = h
        .models
        .join("models/ggml-org/Qwen4-35B-A3B-GGUF/../Qwen4-35B-A3B-GGUF/Qwen4-35B-A3B-Q8_0.gguf");
    write_strata_pool(&format!(
        "[{STRATA}]\nnative = {}\nmmproj = {}\n",
        spelt_model.display(),
        mmproj.display()
    ));
    let d = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false)
        .expect("S8d8.3: a Strata-named file never makes the delete refuse");
    assert!(
        model.is_file() && mmproj.is_file(),
        "S8d8.3: the files a Strata profile names under any key stay on disk"
    );
    assert!(
        d.outcome.removed.is_empty(),
        "S8d8.3: nothing is removed: {:?}",
        d.outcome.removed
    );
    assert_eq!(
        d.kept.len(),
        2,
        "S8d8.3: both are named back in kept: {:?}",
        d.kept
    );
}

/// E2E phase: S8d8.4. The refusal of a llama.cpp instance profile listing the profile
/// (`model-profile-assigned`) comes first even with a Strata profile naming its files:
/// nothing is removed and the pool is unchanged.
pub(crate) fn s8d8_4_a_strata_name_does_not_lift_the_assigned_refusal() {
    let h = harness(None);
    let (shard1, shard2, mmproj) = seed_split(&h);
    write_strata_pool(&format!(
        "[{STRATA}]\nple-gguf = {}\nmmproj = {}\n",
        shard2.display(),
        mmproj.display()
    ));
    std::fs::write(
        h.sys.join("instance-profiles.ini"),
        format!("[a0b1c2d3]\nServerProfile = 5d2e3f40\n\n[a0b1c2d3/{ALPHA}]\nsame-as = {ALPHA}\n"),
    )
    .expect("the instance profile that lists the model");
    let pool_before = pool(&h);
    let r = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false);
    assert!(
        matches!(&r, Err(ManagerError::Invalid(k)) if k.key == "model-profile-assigned"),
        "S8d8.4: a listed profile is refused model-profile-assigned: {r:?}"
    );
    assert!(
        shard1.is_file() && shard2.is_file() && mmproj.is_file(),
        "S8d8.4: the refused delete removes no file"
    );
    assert_eq!(pool(&h), pool_before, "S8d8.4: the pool is unchanged");
}

/// E2E phase: S8d8.5. A node with no Strata pool: every shard of the split model is removed
/// as today, and `kept` is empty.
pub(crate) fn s8d8_5_without_a_strata_pool_every_shard_is_removed_and_kept_is_empty() {
    let h = harness(None);
    let (shard1, shard2, mmproj) = seed_split(&h);
    let d = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &alpha_roles(), false)
        .expect("S8d8.5: the delete answers");
    assert!(
        !shard1.exists() && !shard2.exists(),
        "S8d8.5: both shards are removed when no Strata profile names them"
    );
    assert!(!mmproj.exists(), "S8d8.5: the projector is removed");
    assert!(d.kept.is_empty(), "S8d8.5: kept is empty: {:?}", d.kept);
}

/// E2E phase: S8d8.6. A file a Strata profile names that sits outside the four subfolders
/// is named in `kept` only, never in `outside`; it stays on disk.
pub(crate) fn s8d8_6_a_strata_named_file_outside_the_subfolders_is_kept_not_outside() {
    let h = harness(None);
    let root_file = h.models.join(ROOT_REL);
    std::fs::write(&root_file, "gguf").expect("the model at the folder's root");
    std::fs::write(
        h.sys.join("models.ini"),
        format!("[{ALPHA}]\nmodel = {}\n", root_file.display()),
    )
    .expect("pool");
    write_strata_pool(&format!("[{STRATA}]\nnative = {}\n", root_file.display()));
    let d = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Model], false)
        .expect("S8d8.6: the delete answers");
    assert!(
        root_file.is_file(),
        "S8d8.6: the Strata-named file stays on disk"
    );
    assert!(
        d.outside.is_empty(),
        "S8d8.6: a Strata-named file is not also reported outside: {:?}",
        d.outside
    );
    assert_eq!(d.kept.len(), 1, "S8d8.6: it is named in kept: {:?}", d.kept);
    assert!(
        d.kept[0].contains(ROOT_REL),
        "S8d8.6: kept names the file: {:?}",
        d.kept
    );
}

/// The nine file keys of the Strata pool a Strata profile may name a file under.
const STRATA_KEYS: [&str; 9] = [
    "pack",
    "native",
    "ple-gguf",
    "native-dense-gguf",
    "mtp",
    "expert-profile",
    "expert-profile-save",
    "tokenizer",
    "mmproj",
];

/// E2E phase: S8d8.7. Each of the nine Strata file keys, naming the llama.cpp model file, keeps
/// it: the file stays on disk and is named in `kept`, whichever key holds it.
pub(crate) fn s8d8_7_every_strata_file_key_keeps_the_file() {
    for key in STRATA_KEYS {
        let h = harness(None);
        seed(&h, false);
        let model = h.models.join(MODEL_REL);
        write_strata_pool(&format!("[{STRATA}]\n{key} = {}\n", model.display()));
        let d = h
            .mgr
            .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Model], false)
            .expect("S8d8.7: the delete answers");
        assert!(
            model.is_file(),
            "S8d8.7: key `{key}` keeps the file on disk"
        );
        assert_eq!(
            d.kept.len(),
            1,
            "S8d8.7: key `{key}` names the file in kept: {:?}",
            d.kept
        );
    }
}

/// E2E phase: S8d8.8. A Strata pool entry that is a symlink to the llama.cpp model file keeps
/// the file: the Strata name and the file resolve to the same place.
#[cfg(unix)]
pub(crate) fn s8d8_8_a_strata_symlink_to_the_file_keeps_it() {
    let h = harness(None);
    seed(&h, false);
    let model = h.models.join(MODEL_REL);
    let link = h.models.join("strata-link.gguf");
    std::os::unix::fs::symlink(&model, &link).expect("the symlink");
    write_strata_pool(&format!("[{STRATA}]\nnative = {}\n", link.display()));
    let d = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Model], false)
        .expect("S8d8.8: the delete answers");
    assert!(
        model.is_file(),
        "S8d8.8: the file a Strata symlink names stays on disk"
    );
    assert_eq!(d.kept.len(), 1, "S8d8.8: it is named in kept: {:?}", d.kept);
}

/// E2E phase: S8d8.9. A llama.cpp path that is a symlink to a file a Strata profile names keeps
/// the real file: the delete never removes through the link.
#[cfg(unix)]
pub(crate) fn s8d8_9_a_llama_symlink_to_a_strata_named_file_keeps_it() {
    let h = harness(None);
    seed(&h, false);
    let model = h.models.join(MODEL_REL);
    let link = h.models.join("llama-link.gguf");
    std::os::unix::fs::symlink(&model, &link).expect("the symlink");
    std::fs::write(
        h.sys.join("models.ini"),
        format!("[{ALPHA}]\nmodel = {}\n", link.display()),
    )
    .expect("pool");
    write_strata_pool(&format!("[{STRATA}]\nnative = {}\n", model.display()));
    let d = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Model], false)
        .expect("S8d8.9: the delete answers");
    assert!(
        model.is_file(),
        "S8d8.9: the real file, named by Strata, stays on disk"
    );
    assert!(
        d.kept.len() == 1,
        "S8d8.9: it is named in kept: {:?}",
        d.kept
    );
}

/// Writes the pool: `ALPHA` (unnamed) and each holder linking the model file, a
/// holder named by its `display-name` when it has one.
fn write_pool_with_holders(h: &Harness, holders: &[(&str, Option<&str>)]) {
    let model = h.models.join(MODEL_REL);
    let mmproj = h.models.join(MMPROJ_REL);
    for file in [&model, &mmproj] {
        std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
        std::fs::write(file, "gguf").expect("place");
    }
    let mut text = format!(
        "[{ALPHA}]\nmodel = {}\nmmproj = {}\n",
        model.display(),
        mmproj.display()
    );
    for (id, name) in holders {
        text.push_str(&format!("\n[{id}]\n"));
        if let Some(name) = name {
            text.push_str(&format!("display-name = {name}\n"));
        }
        text.push_str(&format!("model = {}\n", model.display()));
    }
    std::fs::write(h.sys.join("models.ini"), text).expect("pool");
    seed_origins(h);
}

/// The refusal of a delete of `ALPHA`'s model, which another profile still links:
/// its key and values, or a panic naming what came back instead.
fn shared_refusal(h: &Harness) -> Refusal {
    match h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Model], false)
    {
        Err(ManagerError::Invalid(refusal)) => refusal,
        other => panic!("a shared model must be refused, got {other:?}"),
    }
}

/// E2E phase: CM3b 16a. The shared-file refusal carries the file first and then the
/// other profile's display name (not its id): the words name who still links it.
pub(crate) fn cm3b_16a_the_shared_refusal_names_the_other_profile_by_its_name() {
    let h = harness(None);
    write_pool_with_holders(&h, &[(BETA, Some("Beta"))]);
    let refusal = shared_refusal(&h);
    assert_eq!(refusal.key, "model-profile-file-shared");
    assert_eq!(
        refusal.values.first().map(String::as_str),
        Some(MODEL_NAME),
        "CM3b 16a: the shared file is the first value: {refusal:?}"
    );
    let others: Vec<&str> = refusal
        .values
        .iter()
        .skip(1)
        .flat_map(|v| v.split(", "))
        .collect();
    assert_eq!(
        others,
        vec!["Beta"],
        "CM3b 16a: the other profile is named by its display name, not its id: {refusal:?}"
    );
}

/// E2E phase: CM3b 16b. Every other profile linking the file is named: two holders
/// give both display names, and neither id.
pub(crate) fn cm3b_16b_the_shared_refusal_names_every_other_profile() {
    let h = harness(None);
    // Gamma first in the pool: the names come back in the pool's order unless the
    // refusal sorts them, so the raw value pins the order too.
    write_pool_with_holders(&h, &[("c3d4e5f6", Some("Gamma")), (BETA, Some("Beta"))]);
    let refusal = shared_refusal(&h);
    assert_eq!(
        refusal
            .values
            .iter()
            .skip(1)
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["Beta", "Gamma"],
        "CM3b 16b (112 SA112.13): one value per other profile, by name, sorted: {refusal:?}"
    );
}

/// E2E phase: CM3b 16c. A holder with no display name is named by its id, as a
/// user sees it (`AGENTS.md` "Ids and names").
pub(crate) fn cm3b_16c_the_shared_refusal_names_an_unnamed_profile_by_its_id() {
    let h = harness(None);
    write_pool_with_holders(&h, &[(BETA, None)]);
    let refusal = shared_refusal(&h);
    let others: Vec<&str> = refusal
        .values
        .iter()
        .skip(1)
        .flat_map(|v| v.split(", "))
        .collect();
    assert_eq!(
        others,
        vec![BETA],
        "CM3b 16c: a profile with no name is named by its id: {refusal:?}"
    );
}

/// E2E phase: CM3b 16d (day-one guard). A file no other profile links is not
/// refused: the profile and its model go.
pub(crate) fn cm3b_16d_an_unshared_file_still_deletes() {
    let h = harness(None);
    write_pool_with_holders(&h, &[]);
    let model = h.models.join(MODEL_REL);
    let r = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Model], false);
    assert!(r.is_ok(), "CM3b 16d: an unshared model is deleted: {r:?}");
    assert!(!model.exists(), "CM3b 16d: the unshared model is removed");
}
