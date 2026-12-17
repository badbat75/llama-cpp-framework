//! PLE1: the model profile key `ple` (llama.cpp `--ple`, alias `--shard`, "extra GGUF
//! shards for the model, comma separated; paths may live anywhere"). A profile's `ple`
//! files are the files its section links, listed, removed with the profile and kept
//! while another profile names them, as `model-draft` is (CM3b). Each phase redirects the
//! data root and runs through `isolated` (the `#[test]`s of `mod.rs`).
//!
//! The ple files are placed below `models`, one of the four subfolders, so the delete may
//! take them; no test reads anything outside its temp tree.
#![cfg_attr(windows, allow(dead_code))]

use crate::manager::remove_files::RemoveChild;
use crate::manager::service::fakes::{FakeAuthority, FakeGroup, FakeResolver, FakeService};
use crate::manager::service::{Caller, Manager, ManagerError};
use pai_core::checks::Refusal;
use pai_core::linked_files::{LinkedFile, Outcome, Role};
use std::path::{Path, PathBuf};

const ALPHA: &str = "a1b2c3d4";
const BETA: &str = "b2c3d4e5";
/// The bytes every fixture file holds.
const GGUF_LEN: u64 = 4;

/// The fake child: removes every file it is given, as the real child does.
struct Fake;

impl RemoveChild for Fake {
    fn run(&self, _models_dir: &Path, files: &[PathBuf]) -> Result<Outcome, String> {
        let mut out = Outcome::default();
        for file in files {
            match std::fs::remove_file(file) {
                Ok(()) => out.removed.push((file.clone(), GGUF_LEN)),
                Err(e) => out.failed.push((file.clone(), e.to_string())),
            }
        }
        Ok(out)
    }
}

/// A started manager over a redirected tree, wired with the fake child. `_dir` keeps
/// the temp tree alive for the whole phase.
struct Harness {
    mgr: Manager<FakeService, FakeAuthority, FakeResolver>,
    models: PathBuf,
    sys: PathBuf,
    _dir: tempfile::TempDir,
}

fn harness() -> Harness {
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
    .with_remove_child(Fake);
    mgr.start_up();
    let models = PathBuf::from(mgr.models_dir());
    std::fs::create_dir_all(&models).expect("models dir");
    Harness {
        mgr,
        models,
        sys,
        _dir: dir,
    }
}

fn alice() -> Caller {
    Caller(":1.42".into())
}

fn model_path(h: &Harness) -> PathBuf {
    h.models
        .join("models/ggml-org/Qwen4-35B-A3B-GGUF/Qwen4-35B-A3B-Q8_0.gguf")
}

/// Two ple shards below `models`; the second profile of PLE1 3 names the first.
fn ple_paths(h: &Harness) -> (PathBuf, PathBuf) {
    let dir = h.models.join("models/ggml-org/Qwen4-35B-A3B-GGUF/engram");
    (dir.join("ple-00001.gguf"), dir.join("ple-00002.gguf"))
}

/// Places the model and the two ple shards, and writes the pool: `ALPHA` links the
/// model and `ple = <p1>,<p2>`; `BETA` (when `beta_names_p1`) links `<p1>` by its `ple`.
fn seed(h: &Harness, beta_names_p1: bool) -> (PathBuf, PathBuf) {
    let model = model_path(h);
    let (p1, p2) = ple_paths(h);
    for file in [&model, &p1, &p2] {
        std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
        std::fs::write(file, "gguf").expect("place");
    }
    let mut text = format!(
        "[{ALPHA}]\nmodel = {}\nple = {},{}\n",
        model.display(),
        p1.display(),
        p2.display()
    );
    if beta_names_p1 {
        text.push_str(&format!(
            "\n[{BETA}]\nmodel = {}\nple = {}\n",
            h.models.join("models/other/Other-Q8_0.gguf").display(),
            p1.display()
        ));
    }
    std::fs::write(h.sys.join("models.ini"), text).expect("pool");
    (p1, p2)
}

fn pool(h: &Harness) -> String {
    std::fs::read_to_string(h.sys.join("models.ini")).expect("models.ini")
}

// ── The listing ──────────────────────────────────────────────────────────────

/// E2E phase: PLE1 1. The listing answers each ple file of the profile, both shards of
/// the comma list, with its bytes.
pub(crate) fn ple1_1_the_listing_answers_each_ple_file_of_the_comma_list() {
    let h = harness();
    let (p1, p2) = seed(&h, false);
    let rows = h
        .mgr
        .linked_files(&alice(), ALPHA)
        .expect("PLE1 1: the listing answers the bff's caller");
    let mut ple: Vec<&LinkedFile> = rows
        .iter()
        .map(|r| &r.file)
        .filter(|f| f.role == Role::Ple)
        .collect();
    ple.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(
        ple.iter().map(|f| f.path.clone()).collect::<Vec<_>>(),
        vec![p1.clone(), p2.clone()],
        "PLE1 1: exactly two ple rows, one per shard, each row's path one shard"
    );
    for f in &ple {
        assert_eq!(f.files.len(), 1, "PLE1 1: one shard per row, not merged");
        assert_eq!(f.size, GGUF_LEN, "PLE1 1: each shard's bytes");
    }
}

/// The ple rows the listing answers for the profile `ALPHA`, as their paths.
fn listed_ple(h: &Harness) -> Vec<PathBuf> {
    let rows = h
        .mgr
        .linked_files(&alice(), ALPHA)
        .expect("the listing answers the bff's caller");
    let mut paths: Vec<PathBuf> = rows
        .iter()
        .filter(|r| r.file.role == Role::Ple)
        .map(|r| r.file.path.clone())
        .collect();
    paths.sort();
    paths
}

/// Writes the pool with a model and `ple` as given, and places the two ple shards.
fn seed_ple(h: &Harness, ple: &str) -> (PathBuf, PathBuf) {
    let model = model_path(h);
    let (p1, p2) = ple_paths(h);
    for file in [&model, &p1, &p2] {
        std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
        std::fs::write(file, "gguf").expect("place");
    }
    std::fs::write(
        h.sys.join("models.ini"),
        format!("[{ALPHA}]\nmodel = {}\nple = {ple}\n", model.display()),
    )
    .expect("pool");
    (p1, p2)
}

/// E2E phase: PLE1 6. Spaces around the comma are not part of the paths: both shards
/// are listed by their trimmed paths.
pub(crate) fn ple1_6_spaces_around_the_comma_are_not_part_of_the_paths() {
    let h = harness();
    let (p1, p2) = ple_paths(&h);
    seed_ple(&h, &format!("{}, {}", p1.display(), p2.display()));
    assert_eq!(
        listed_ple(&h),
        vec![p1.clone(), p2.clone()],
        "PLE1 6: each item is listed trimmed"
    );
}

/// E2E phase: PLE1 7. A trailing comma and an empty item between two commas name no
/// file: the listing answers only the real shards.
pub(crate) fn ple1_7_a_trailing_or_empty_item_names_no_file() {
    let h = harness();
    let (p1, p2) = ple_paths(&h);
    seed_ple(&h, &format!("{},{},", p1.display(), p2.display()));
    assert_eq!(
        listed_ple(&h),
        vec![p1.clone(), p2.clone()],
        "PLE1 7: a trailing comma adds no row"
    );
    let h2 = harness();
    let (q1, q2) = ple_paths(&h2);
    seed_ple(&h2, &format!("{},,{}", q1.display(), q2.display()));
    assert_eq!(
        listed_ple(&h2),
        vec![q1.clone(), q2.clone()],
        "PLE1 7: an empty item between two commas adds no row"
    );
}

/// E2E phase: PLE1 8. A path the list names twice is listed once.
pub(crate) fn ple1_8_a_path_named_twice_is_listed_once() {
    let h = harness();
    let (p1, _p2) = ple_paths(&h);
    seed_ple(&h, &format!("{},{}", p1.display(), p1.display()));
    assert_eq!(
        listed_ple(&h),
        vec![p1.clone()],
        "PLE1 8: one row for a path named twice"
    );
}

/// E2E phase: PLE1 5. A ple file outside the models folder is listed not deletable,
/// and a delete asking the ple role keeps it, names it in `outside`, and removes nothing.
pub(crate) fn ple1_5_a_ple_file_outside_the_models_folder_is_kept_and_named() {
    let h = harness();
    let outside = h._dir.path().join("outside/ple-00001.gguf");
    std::fs::create_dir_all(outside.parent().expect("parent")).expect("mkdir");
    std::fs::write(&outside, "gguf").expect("place");
    seed_ple(&h, &outside.display().to_string());
    let rows = h
        .mgr
        .linked_files(&alice(), ALPHA)
        .expect("the listing answers");
    let row = rows
        .iter()
        .find(|r| r.file.role == Role::Ple)
        .expect("PLE1 5: the outside ple file is listed");
    assert!(
        !row.deletable,
        "PLE1 5: a file outside the folder is not deletable"
    );
    let deleted = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Ple], false)
        .expect("PLE1 5: the delete is accepted");
    assert!(outside.is_file(), "PLE1 5: the outside file stays");
    assert_eq!(
        deleted.outside,
        vec!["ple-00001.gguf".to_string()],
        "PLE1 5: the outside file is named back"
    );
}

// ── The delete with files ────────────────────────────────────────────────────

/// E2E phase: PLE1 2. A delete asking the `ple` role removes both ple files, the
/// model stays and the profile goes.
pub(crate) fn ple1_2_a_delete_with_the_ple_role_removes_every_ple_file() {
    let h = harness();
    let (p1, p2) = seed(&h, false);
    let model = model_path(&h);
    h.mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Ple], false)
        .expect("PLE1 2: the delete with the ple role is accepted");
    assert!(
        !p1.exists() && !p2.exists(),
        "PLE1 2: every ple file of the comma list is removed"
    );
    assert!(model.is_file(), "PLE1 2: the model is not asked, it stays");
    assert!(
        pai_core::ini::text::section_text(&pool(&h), ALPHA).is_none(),
        "PLE1 2: the profile is removed"
    );
}

/// E2E phase: PLE1 3. A ple file another profile still names is a shared file: asked,
/// without `even_if_shared`, the whole delete is refused `model-profile-file-shared`,
/// nothing goes and the pool keeps the profile.
pub(crate) fn ple1_3_a_ple_file_another_profile_names_refuses_the_delete() {
    let h = harness();
    let (p1, _p2) = seed(&h, true);
    let pool_before = pool(&h);
    let r = h
        .mgr
        .delete_model_profile_with_files(&alice(), ALPHA, &[Role::Ple], false);
    assert!(
        matches!(
            &r,
            Err(ManagerError::Invalid(Refusal { key, .. })) if *key == "model-profile-file-shared"
        ),
        "PLE1 3: a ple file linked by another profile is refused model-profile-file-shared: {r:?}"
    );
    assert!(p1.is_file(), "PLE1 3: the shared ple file stays");
    assert_eq!(pool(&h), pool_before, "PLE1 3: the profile stays");
}

// ── The write path (day-one guards: the create already judges every value) ──

/// E2E phase: PLE1 4. The write path takes a comma list of ple paths, and refuses a
/// comment marker in one of them with `comment-markers` naming `ple`.
pub(crate) fn ple1_4_the_write_path_takes_a_ple_list_and_refuses_a_comment_marker() {
    let h = harness();
    let model = model_path(&h);
    let (p1, p2) = ple_paths(&h);
    let vals = |ple: String| {
        vec![
            ("model".to_string(), model.display().to_string()),
            ("ple".to_string(), ple),
        ]
    };
    h.mgr
        .create_model_profile(
            &alice(),
            "pleprof1",
            "",
            &vals(format!("{},{}", p1.display(), p2.display())),
        )
        .expect("PLE1 4: a ple comma list is written");
    let written = pool(&h);
    assert!(
        written.contains("ple = ") && written.contains("ple-00002.gguf"),
        "PLE1 4: the pool holds the ple list: {written}"
    );
    let r = h.mgr.create_model_profile(
        &alice(),
        "pleprof2",
        "",
        &vals(format!("{}#x.gguf", p1.display())),
    );
    assert!(
        matches!(
            &r,
            Err(ManagerError::Invalid(Refusal { key, values }))
                if *key == "comment-markers" && values == &vec!["ple".to_string()]
        ),
        "PLE1 4: a comment marker in ple is refused comment-markers naming ple: {r:?}"
    );
}
