//! CM5 unit tests (ARCHITECTURE.md "An instance serves only its own model
//! profiles", decision 7): the planning of a cache folder, its execution and the
//! pool section rewrite. They touch no data root: the fixture is a temp folder
//! of their own (`crate::tests::cm5_adopt`).
#![cfg_attr(windows, allow(dead_code, unused_imports))]

use super::*;
#[cfg(unix)]
use crate::tests::cm5_adopt::repo_fixture;
use crate::tests::cm5_adopt::{
    blob, COMMIT, DRAFT, DRAFT_DIR, MMPROJ, MMPROJ_DIR, MODEL_DIR, REPO, REPO_DIR, SHARD1, SHARD2,
};
use pai_core::ini::section_keys;
use pai_core::ini::text::section_text;

/// `path` relative to `models`, for the layout pins.
#[cfg(unix)]
fn rel(models: &Path, path: &Path) -> String {
    path.strip_prefix(models)
        .expect("a path under ModelsDir")
        .display()
        .to_string()
}

/// A temp ModelsDir with the fixture's cache folder in it.
#[cfg(unix)]
fn models() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("models-dir");
    std::fs::create_dir_all(&models).expect("models dir");
    let repo = repo_fixture(&models);
    (dir, models, repo)
}

/// Each placed file's role, relative target, in name order.
#[cfg(unix)]
fn placed_of(plan: &RepoPlan, models: &Path) -> Vec<(String, Role, String)> {
    let mut out: Vec<_> = plan
        .placed
        .iter()
        .map(|p| (p.name.clone(), p.role, rel(models, &p.target)))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
#[cfg(unix)]
fn cm5_plan_lands_each_file_in_its_layout_folder() {
    let (_dir, models, repo) = models();
    let plan = plan_repo(&models, &repo).expect("CM5: a complete cache folder plans");
    assert_eq!(plan.repo, REPO, "CM5: the plan names the repository");
    assert_eq!(plan.commit, COMMIT, "CM5: and the snapshot it reads");
    let mut want = vec![
        (
            DRAFT.to_string(),
            Role::Draft,
            format!("{DRAFT_DIR}/{DRAFT}"),
        ),
        (
            MMPROJ.to_string(),
            Role::Mmproj,
            format!("{MMPROJ_DIR}/{MMPROJ}"),
        ),
        (
            SHARD1.to_string(),
            Role::Model,
            format!("{MODEL_DIR}/{SHARD1}"),
        ),
        (
            SHARD2.to_string(),
            Role::Model,
            format!("{MODEL_DIR}/{SHARD2}"),
        ),
    ];
    want.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        placed_of(&plan, &models),
        want,
        "CM5: the model and its shards go to models/, the projector to mmprojs/, the drafter to mtps/"
    );
}

#[test]
#[cfg(unix)]
fn cm5_plan_refuses_a_partial_and_leaves_the_repository() {
    let (_dir, models, repo) = models();
    std::fs::write(
        repo.join("blobs")
            .join(format!("{}.downloadInProgress", blob(9))),
        "",
    )
    .expect("the partial");
    assert!(
        matches!(plan_repo(&models, &repo), Err(AdoptRefusal::Partial(_))),
        "CM5: a partial in blobs/ refuses the repository"
    );
    assert!(
        repo.join("refs/main").is_file(),
        "CM5: the folder is untouched"
    );
}

#[test]
#[cfg(unix)]
fn cm5_plan_refuses_a_target_of_another_size_and_keeps_it() {
    let (_dir, models, repo) = models();
    let target = models.join(MODEL_DIR).join(SHARD1);
    std::fs::create_dir_all(target.parent().expect("parent")).expect("mkdir");
    std::fs::write(&target, "x").expect("a conflicting file");
    assert!(
        matches!(
            plan_repo(&models, &repo),
            Err(AdoptRefusal::SizeConflict(_))
        ),
        "CM5: a target of another size refuses the repository"
    );
    assert_eq!(
        std::fs::read_to_string(&target).expect("the file"),
        "x",
        "CM5: the conflicting file is not touched"
    );
}

#[test]
#[cfg(unix)]
fn cm5_plan_counts_a_target_of_the_same_size_as_moved() {
    let (_dir, models, repo) = models();
    let target = models.join(MODEL_DIR).join(SHARD1);
    std::fs::create_dir_all(target.parent().expect("parent")).expect("mkdir");
    std::fs::write(&target, "shard one").expect("the same bytes already placed");
    let plan = plan_repo(&models, &repo).expect("CM5: a same-size target plans");
    execute(&plan).expect("CM5: the adoption completes");
    assert!(
        !repo.exists(),
        "CM5: a same-size target counts as moved, so the repository goes"
    );
}

#[test]
#[cfg(unix)]
fn cm5_plan_refuses_a_link_outside_blobs() {
    let (_dir, models, repo) = models();
    let outside = models.join("outside.gguf");
    std::fs::write(&outside, "shard one").expect("a file outside the repository");
    let link = repo.join("snapshots").join(COMMIT).join(SHARD1);
    std::fs::remove_file(&link).expect("the link");
    std::os::unix::fs::symlink(&outside, &link).expect("a link outside blobs/");
    assert!(
        matches!(
            plan_repo(&models, &repo),
            Err(AdoptRefusal::LinkOutsideBlobs(_))
        ),
        "CM5: a link that resolves outside the repository's blobs/ refuses it"
    );
    assert!(
        !models.join(MODEL_DIR).join(SHARD1).exists(),
        "CM5: nothing is placed"
    );
}

#[test]
#[cfg(unix)]
fn cm5_execute_renames_the_blobs_and_removes_the_folder_and_lock() {
    let (_dir, models, repo) = models();
    let plan = plan_repo(&models, &repo).expect("CM5: the plan");
    let sources: Vec<PathBuf> = plan.moves.iter().map(|m| m.from.clone()).collect();
    assert!(!sources.is_empty(), "CM5: the plan moves the blobs");
    execute(&plan).expect("CM5: the renames");
    assert!(!repo.exists(), "CM5: the repository folder goes");
    assert!(
        !models.join(".locks").join(REPO_DIR).exists(),
        "CM5: its lock goes"
    );
    for from in &sources {
        assert!(
            !from.exists(),
            "CM5: a blob is renamed, not copied: {from:?}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(models.join(MODEL_DIR).join(SHARD1)).expect("the shard"),
        "shard one",
        "CM5: the first shard lands with its bytes"
    );
}

#[test]
#[cfg(unix)]
fn cm5_rewrite_turns_the_download_key_into_paths_and_keeps_the_rest() {
    let (_dir, models, _repo) = models();
    let plan = placed_only(&models);
    let pool = "[0f0a1b2c]\nhf-repo = ggml-org/Qwen4-35B-A3B-GGUF:Q8_0\ndisplay-name = qwen4\n";
    let (text, _) = rewrite_sections(pool, REPO, &plan.placed);
    let keys = section_keys(&text, "0f0a1b2c");
    let shard = models.join(MODEL_DIR).join(SHARD1);
    assert_eq!(
        value_of(&keys, "model").as_deref(),
        Some(shard.display().to_string().as_str()),
        "CM5: the model is the first shard the tag selects, by path"
    );
    assert_eq!(
        value_of(&keys, "mmproj").as_deref(),
        Some(
            models
                .join(MMPROJ_DIR)
                .join(MMPROJ)
                .display()
                .to_string()
                .as_str()
        ),
        "CM5: the projector the rules pair is added, the section having none"
    );
    assert_eq!(
        value_of(&keys, "hf-repo"),
        None,
        "CM5: the download key goes"
    );
    assert_eq!(
        value_of(&keys, "display-name").as_deref(),
        Some("qwen4"),
        "CM5: the other keys stay"
    );
}

/// The placed files of the fixture, written out by hand, for the rewrite
/// pins when the planner is not there yet.
#[cfg(unix)]
fn placed_only(models: &Path) -> RepoPlan {
    let placed = |role, name: &str, dir: &str| Placed {
        role,
        name: name.to_string(),
        target: models.join(dir).join(name),
    };
    RepoPlan {
        repo: REPO.to_string(),
        commit: COMMIT.to_string(),
        repo_dir: models.join(REPO_DIR),
        lock_dir: models.join(".locks").join(REPO_DIR),
        moves: Vec::new(),
        placed: vec![
            placed(Role::Model, SHARD1, MODEL_DIR),
            placed(Role::Model, SHARD2, MODEL_DIR),
            placed(Role::Mmproj, MMPROJ, MMPROJ_DIR),
            placed(Role::Draft, DRAFT, DRAFT_DIR),
        ],
    }
}

#[test]
#[cfg(unix)]
fn cm5_rewrite_takes_the_drafter_into_model_draft_and_spec_type() {
    let (_dir, models, _repo) = models();
    let plan = placed_only(&models);
    let pool = format!(
        "[0f0a1b2d]\nhf-repo = {REPO}:Q8_0\nhf-repo-draft = {REPO}:Q8_0\nmodel-draft = {DRAFT}\n"
    );
    let (text, _) = rewrite_sections(&pool, REPO, &plan.placed);
    let keys = section_keys(&text, "0f0a1b2d");
    assert_eq!(
        value_of(&keys, "model-draft").as_deref(),
        Some(
            models
                .join(DRAFT_DIR)
                .join(DRAFT)
                .display()
                .to_string()
                .as_str()
        ),
        "CM5: the drafter is named by its placed path"
    );
    assert_eq!(
        value_of(&keys, "spec-type").as_deref(),
        Some("draft-mtp"),
        "CM5: a drafter sets its spec-type"
    );
    assert_eq!(
        value_of(&keys, "hf-repo-draft"),
        None,
        "CM5: its download key goes"
    );
}

#[test]
#[cfg(unix)]
fn cm5_rewrite_leaves_a_section_it_cannot_resolve_and_logs_it() {
    let (_dir, models, _repo) = models();
    let plan = placed_only(&models);
    let pool = format!(
        "[0f0a1b2e]\nhf-repo = {REPO}:Q4_K_M\n[0f0a1b2f]\nhf-repo = other-org/Other-GGUF:Q8_0\n"
    );
    let (text, logged) = rewrite_sections(&pool, REPO, &plan.placed);
    assert!(
        !logged.is_empty(),
        "CM5: a section the tag cannot resolve is logged"
    );
    assert_eq!(
        value_of(&section_keys(&text, "0f0a1b2e"), "hf-repo").as_deref(),
        Some(format!("{REPO}:Q4_K_M").as_str()),
        "CM5: and it stays with its download key"
    );
    assert_eq!(
        section_text(&text, "0f0a1b2f"),
        section_text(&pool, "0f0a1b2f"),
        "CM5: a section of another repository is left byte for byte"
    );
}

#[cfg(windows)]
#[test]
fn cm5_windows_answers_not_on_this_os() {
    assert_eq!(
        plan_repo(Path::new("models"), Path::new("models/models--a--b")),
        Err(AdoptRefusal::NotOnThisOs),
        "CM5: the adoption is not answered on Windows (decision 13)"
    );
}

#[test]
#[cfg(unix)]
fn cm5_the_adoption_runs_as_the_instance_account_in_pre_exec() {
    let text = include_str!("adopt.rs")
        .split("#[cfg(test)]")
        .next()
        .expect("split yields one part");
    assert!(
        text.contains("pre_exec"),
        "CM5: the switch runs in pre_exec"
    );
    for call in ["setgroups", "setgid", "setuid"] {
        assert!(
            text.contains(call),
            "CM5: pre_exec makes the {call} system call"
        );
    }
    for banned in [".uid(", ".gid(", ".groups("] {
        assert!(
            !text.contains(banned),
            "CM5: {banned} would run setgroups(0) or after the switch: use pre_exec"
        );
    }
    let manager = include_str!("../manager.rs")
        .split("#[cfg(test)]")
        .next()
        .expect("split yields one part");
    assert!(
        manager.contains("\"adopt-cache\""),
        "CM5: the hidden subcommand is `pai-manager adopt-cache`"
    );
}

/// CM5 review D1 (security review): a section whose `spec-type` already names
/// the drafter keeps its value byte for byte.
#[test]
#[cfg(unix)]
fn cm5_review_d1_a_spec_type_naming_the_drafter_is_kept() {
    let (_dir, models, _repo) = models();
    let plan = placed_only(&models);
    let pool = format!(
        "[0f0a1b30]\nhf-repo = {REPO}:Q8_0\nhf-repo-draft = {REPO}:Q8_0\nspec-type = ngram-map-k4v,draft-mtp\n"
    );
    let (text, _) = rewrite_sections(&pool, REPO, &plan.placed);
    assert_eq!(
        value_of(&section_keys(&text, "0f0a1b30"), "spec-type").as_deref(),
        Some("ngram-map-k4v,draft-mtp"),
        "CM5 review D1: the spec-type keeps its value, the drafter already in it"
    );
}

/// CM5 review D1: a section with a `spec-type` and a placed drafter gets the
/// drafter's type appended, its own value kept.
#[test]
#[cfg(unix)]
fn cm5_review_d1_a_spec_type_without_the_drafter_gets_it_appended() {
    let (_dir, models, _repo) = models();
    let plan = placed_only(&models);
    let pool = format!(
        "[0f0a1b31]\nhf-repo = {REPO}:Q8_0\nhf-repo-draft = {REPO}:Q8_0\nspec-type = ngram-map-k4v\n"
    );
    let (text, _) = rewrite_sections(&pool, REPO, &plan.placed);
    assert_eq!(
        value_of(&section_keys(&text, "0f0a1b31"), "spec-type").as_deref(),
        Some("ngram-map-k4v,draft-mtp"),
        "CM5 review D1: the drafter's type is appended after the value the section has"
    );
}

/// CM5 review D1: a section with no `spec-type` takes the drafter's type alone
/// (the day-one guard of the drafter's own type).
#[test]
#[cfg(unix)]
fn cm5_review_d1_a_section_without_spec_type_takes_the_drafter_type() {
    let (_dir, models, _repo) = models();
    let plan = placed_only(&models);
    let pool = format!("[0f0a1b32]\nhf-repo = {REPO}:Q8_0\nhf-repo-draft = {REPO}:Q8_0\n");
    let (text, _) = rewrite_sections(&pool, REPO, &plan.placed);
    assert_eq!(
        value_of(&section_keys(&text, "0f0a1b32"), "spec-type").as_deref(),
        Some("draft-mtp"),
        "CM5 review D1: with no spec-type the drafter's type is the value"
    );
}

/// CM5 review D2a (security review): a later move whose target parent cannot be
/// made leaves every blob where it was, the repository whole, and answers Err.
#[test]
#[cfg(unix)]
fn cm5_review_d2a_a_failed_later_move_rolls_the_earlier_ones_back() {
    let (_dir, models, repo) = models();
    // A file where the drafter's folder must be: its move cannot make its parent.
    let in_the_way = models.join("mtps").join("ggml-org");
    std::fs::create_dir_all(in_the_way.parent().expect("parent")).expect("mkdir");
    std::fs::write(&in_the_way, "in the way").expect("the file");
    let plan = plan_repo(&models, &repo).expect("CM5: the plan");
    let blocked = plan
        .moves
        .iter()
        .position(|m| m.to.starts_with(&in_the_way));
    assert!(
        blocked.is_some_and(|at| at > 0),
        "CM5 review D2a: the fixture has moves before the blocked one"
    );
    assert!(
        execute(&plan).is_err(),
        "CM5 review D2a: a move that cannot be placed answers Err"
    );
    for (n, body) in [
        (1u8, "shard one"),
        (2, "shard two"),
        (3, "projector"),
        (4, "drafter"),
    ] {
        assert_eq!(
            std::fs::read_to_string(repo.join("blobs").join(blob(n)))
                .ok()
                .as_deref(),
            Some(body),
            "CM5 review D2a: blob {n} is back in blobs/"
        );
    }
    assert!(
        repo.join("refs/main").is_file(),
        "CM5 review D2a: the repository folder is whole"
    );
    assert!(
        !models.join(MODEL_DIR).join(SHARD1).exists(),
        "CM5 review D2a: no earlier move is left in place"
    );
}

/// CM5 review D2b (security review): two snapshot names linking to one blob do
/// not fail the adoption: the blob is renamed once.
#[test]
#[cfg(unix)]
fn cm5_review_d2b_two_names_on_one_blob_do_not_fail() {
    let (_dir, models, repo) = models();
    let snapshot = repo.join("snapshots").join(COMMIT);
    let alias = "Qwen4-35B-A3B-Q8_0-alias.gguf";
    std::os::unix::fs::symlink(Path::new("../../blobs").join(blob(1)), snapshot.join(alias))
        .expect("a second name on the same blob");
    let plan = plan_repo(&models, &repo).expect("CM5: the plan");
    let source = repo.join("blobs").join(blob(1));
    assert_eq!(
        plan.moves.iter().filter(|m| m.from == source).count(),
        2,
        "CM5 review D2b: the fixture plans two moves from one blob"
    );
    assert!(
        execute(&plan).is_ok(),
        "CM5 review D2b: a blob named twice is not a failure"
    );
    assert_eq!(
        std::fs::read_to_string(models.join(MODEL_DIR).join(SHARD1)).expect("the shard"),
        "shard one",
        "CM5 review D2b: the first name lands with the blob's bytes"
    );
}

/// Restores a folder's mode when it goes out of scope, so the temp folder can go.
#[cfg(unix)]
struct RestoreMode {
    path: PathBuf,
    mode: u32,
}

#[cfg(unix)]
impl Drop for RestoreMode {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(self.mode));
    }
}

/// CM5 review D2c (security review): when only the removal of the repository
/// folder fails after every rename, the adoption still answers Ok, the placed
/// files are in place, and the failure is only logged.
#[test]
#[cfg(unix)]
fn cm5_review_d2c_a_failed_cleanup_after_the_renames_is_ok() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, models, repo) = models();
    let plan = plan_repo(&models, &repo).expect("CM5: the plan");
    let snapshot = repo.join("snapshots").join(COMMIT);
    // The links of the snapshot cannot be unlinked, so removing the folder fails.
    std::fs::set_permissions(&snapshot, std::fs::Permissions::from_mode(0o555))
        .expect("read-only snapshot");
    let _restore = RestoreMode {
        path: snapshot.clone(),
        mode: 0o755,
    };
    let result = execute(&plan);
    assert!(
        result.is_ok(),
        "CM5 review D2c: a cleanup failure after every rename is not an Err"
    );
    for m in &plan.moves {
        assert!(m.to.is_file(), "CM5 review D2c: {:?} is placed", m.to);
    }
}

/// CM5 review S1 (security review): a folder whose org or repo part is not one
/// normal path component is refused, and nothing moves.
#[test]
#[cfg(unix)]
fn cm5_review_s1_an_org_or_repo_that_is_not_one_component_is_refused() {
    for folder in ["models--..--..", "models----..--..", "models--ggml-org--.."] {
        let (_dir, models, repo) = models();
        let renamed = models.join(folder);
        std::fs::rename(&repo, &renamed).expect("the folder under the hostile name");
        assert!(
            plan_repo(&models, &renamed).is_err(),
            "CM5 review S1: {folder} is refused, its org or repo is not a normal component"
        );
        assert!(
            renamed.join("blobs").join(blob(1)).is_file(),
            "CM5 review S1: {folder}: nothing moves out of its blobs/"
        );
        assert!(
            !models.parent().expect("parent").join(SHARD1).exists(),
            "CM5 review S1: {folder}: no file lands above ModelsDir"
        );
    }
}

/// CM5 review D4b (security review): a blob that is a symlink is refused, and
/// nothing is moved.
#[test]
#[cfg(unix)]
fn cm5_review_d4b_a_blob_that_is_a_symlink_is_refused_before_any_move() {
    let (_dir, models, repo) = models();
    let blobs = repo.join("blobs");
    let outside = models.join("outside-blob");
    std::fs::write(&outside, "shard one").expect("a file outside the repository");
    std::fs::remove_file(blobs.join(blob(1))).expect("the blob");
    std::os::unix::fs::symlink(&outside, blobs.join(blob(1))).expect("a symlink blob");
    let result = plan_repo(&models, &repo).and_then(|plan| execute(&plan).map(|()| plan));
    assert!(
        result.is_err(),
        "CM5 review D4b: a blob that is a symlink refuses the repository"
    );
    assert!(
        std::fs::symlink_metadata(blobs.join(blob(1))).is_ok_and(|m| m.file_type().is_symlink()),
        "CM5 review D4b: the symlink is left where it was"
    );
    assert!(
        blobs.join(blob(2)).is_file(),
        "CM5 review D4b: the other blobs do not move"
    );
}

/// CM5 review D4b: the child refuses a placed path the placement check refuses
/// (here a target that is a symlink) before it moves a file of the repository.
#[test]
#[cfg(unix)]
fn cm5_review_d4b_the_child_refuses_a_placed_symlink_before_moving() {
    let (_dir, models, repo) = models();
    let target = models.join(MODEL_DIR).join(SHARD1);
    std::fs::create_dir_all(target.parent().expect("parent")).expect("mkdir");
    let outside = models.join("outside-shard.gguf");
    std::fs::write(&outside, "shard one").expect("a same-size file outside");
    std::os::unix::fs::symlink(&outside, &target).expect("a placed symlink");
    assert_ne!(
        run_adopt_cache(&models, &repo),
        0,
        "CM5 review D4b: a placed path the check refuses answers a refusal"
    );
    assert!(
        repo.join("blobs").join(blob(2)).is_file(),
        "CM5 review D4b: the second shard does not move"
    );
}

/// The value of `key` in `keys`.
fn value_of(keys: &[(String, String)], key: &str) -> Option<String> {
    keys.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}
