//! Unit tests of `linked_files`: which files a model profile links, which other model
//! profiles use them, and what deleting them removes. Moved from `pai-app`'s
//! `linked_files.rs` by CM2 (ARCHITECTURE.md "An instance serves only its own model
//! profiles", decision 8). The model profile is its raw section (`ini::Section`, the
//! keys `model`, `mmproj`, `mmproj-url`, `model-draft`, `hf-repo-draft`); the
//! assertions are pai-app's, its presentation lines (`row_label`, `report`) stay there.

use super::*;
use crate::gguf_shape::shard_set;
use crate::ini::Section;
use std::fs;
use std::path::{Path, PathBuf};

fn profile(id: &str, keys: &[(&str, &str)]) -> Section {
    Section {
        id: id.into(),
        keys: keys
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        comments: Vec::new(),
    }
}

fn model_profile(id: &str, model: &str, mmproj: &str, draft: &str) -> Section {
    profile(
        id,
        &[("model", model), ("mmproj", mmproj), ("model-draft", draft)],
    )
}

fn touch(p: &Path, bytes: usize) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, vec![0u8; bytes]).unwrap();
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

#[test]
fn users_names_other_model_profiles_in_either_file_and_matches_shards() {
    let all = vec![
        model_profile(
            "me",
            r"C:\M\models\s-00001-of-00002.gguf",
            r"C:\M\mmprojs\p.gguf",
            "",
        ),
        // Names shard 2 of the same set, in another spelling.
        model_profile("twin", "c:/m/models/S-00002-of-00002.gguf", "", ""),
        model_profile(
            "vision",
            r"C:\M\models\other.gguf",
            r"C:\M\mmprojs\p.gguf",
            "",
        ),
        model_profile("ME", r"C:\M\models\s-00001-of-00002.gguf", "", ""),
    ];
    let model = shard_set(Path::new(r"C:\M\models\s-00001-of-00002.gguf"));
    assert_eq!(
        users(&model, "me", &all),
        ["twin"],
        "the target is skipped in any case"
    );
    assert_eq!(
        users(&[PathBuf::from(r"C:\M\mmprojs\p.gguf")], "me", &all),
        ["vision"]
    );
    assert!(users(&[PathBuf::from(r"C:\M\mtps\d.gguf")], "me", &all).is_empty());
}

/// 19c-K4 (ARCHITECTURE.md (11), (e)): a repo draft's `model-draft` is a file
/// of the repo, not a node file, so it is never listed, even when a file at
/// that path exists here.
#[test]
fn a_repo_draft_path_is_not_a_node_file() {
    let dir = tempfile::tempdir().unwrap();
    let local = dir.path().join("mtps").join("mtp-Q8_0.gguf");
    touch(&local, 7);
    let target = profile(
        "t",
        &[("model-draft", &s(&local)), ("hf-repo-draft", "o/r")],
    );
    let files = linked_files(&target, &[]);
    assert!(
        files.iter().all(|f| f.role != Role::Draft),
        "a repo draft is not a node file: {files:?}"
    );
}

/// 19c-K4 (ARCHITECTURE.md (11), (e)): a projector that `mmproj-url` has
/// downloaded is a node file once it is on disk. `delete` takes it and the
/// folders its download left empty; `mmprojs` itself stays.
#[test]
fn a_downloaded_projector_is_deleted_with_its_folders() {
    let dir = tempfile::tempdir().unwrap();
    let m = dir.path();
    let mm = m
        .join("mmprojs")
        .join("o")
        .join("r")
        .join("mmproj-F16.gguf");
    touch(&mm, 5);
    let target = profile(
        "t",
        &[
            ("mmproj", &s(&mm)),
            (
                "mmproj-url",
                "https://huggingface.co/o/r/resolve/main/mmproj-F16.gguf",
            ),
        ],
    );
    let files = linked_files(&target, &[]);
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(files[0].role, Role::Mmproj);
    let out = delete(&files, &s(m), false);
    assert_eq!(out.removed.len(), 1, "{out:?}");
    assert!(!mm.exists() && !m.join("mmprojs").join("o").exists());
    assert!(m.join("mmprojs").is_dir(), "the subfolder stays");
}

/// 19c-K4 (ARCHITECTURE.md (11), (e)): a projector `mmproj-url` has not
/// downloaded yet has nothing on disk, so nothing is listed to delete.
#[test]
fn a_projector_not_downloaded_yet_is_not_listed() {
    let dir = tempfile::tempdir().unwrap();
    let mm = dir
        .path()
        .join("mmprojs")
        .join("o")
        .join("r")
        .join("mmproj-F16.gguf");
    let target = profile(
        "t",
        &[
            ("mmproj", &s(&mm)),
            (
                "mmproj-url",
                "https://huggingface.co/o/r/resolve/main/mmproj-F16.gguf",
            ),
        ],
    );
    assert!(linked_files(&target, &[]).is_empty());
}

#[test]
fn folder_cleanup_never_leaves_the_four_subfolders() {
    let dir = tempfile::tempdir().unwrap();
    let m = dir.path().join("M");
    // Outside ModelsDir, and in a ModelsDir folder that is not one of the
    // four: nothing is removed, empty or not.
    let outside = dir.path().join("elsewhere").join("x.gguf");
    fs::create_dir_all(outside.parent().unwrap()).unwrap();
    assert!(remove_empty_dirs(&outside, &s(&m)).is_empty());
    assert!(outside.parent().unwrap().is_dir());
    let stray = m.join("downloads").join("x.gguf");
    fs::create_dir_all(stray.parent().unwrap()).unwrap();
    assert!(remove_empty_dirs(&stray, &s(&m)).is_empty());
    assert!(stray.parent().unwrap().is_dir());
    // Directly in a subfolder: the subfolder is the bound, never removed.
    let direct = m.join("models").join("x.gguf");
    fs::create_dir_all(direct.parent().unwrap()).unwrap();
    assert!(remove_empty_dirs(&direct, &s(&m)).is_empty());
    assert!(m.join("models").is_dir());
    // A `..` is refused rather than resolved.
    let dotted = m
        .join("models")
        .join("a")
        .join("..")
        .join("b")
        .join("x.gguf");
    fs::create_dir_all(m.join("models").join("b")).unwrap();
    assert!(remove_empty_dirs(&dotted, &s(&m)).is_empty());
    // No ModelsDir: no cleanup.
    assert!(remove_empty_dirs(&m.join("models").join("b").join("x.gguf"), " ").is_empty());
    assert!(m.join("models").join("b").is_dir());
    // The normal case, for contrast.
    assert_eq!(
        remove_empty_dirs(&m.join("models").join("b").join("x.gguf"), &s(&m)),
        vec![m.join("models").join("b")]
    );
}

#[test]
fn depth_counts_levels_below_a_subfolder() {
    let m = Path::new("root");
    assert_eq!(
        depth_inside_subfolder(&m.join("models").join("o").join("r"), m),
        Some(2)
    );
    assert_eq!(
        depth_inside_subfolder(&m.join("dflashs").join("o"), m),
        Some(1)
    );
    assert_eq!(depth_inside_subfolder(&m.join("models"), m), None);
    assert_eq!(
        depth_inside_subfolder(Path::new("other").join("models").join("o").as_path(), m),
        None
    );
}

#[test]
fn linked_files_lists_what_exists_with_sizes_and_users() {
    let dir = tempfile::tempdir().unwrap();
    let m = dir.path();
    let s1 = m
        .join("models")
        .join("o")
        .join("r")
        .join("s-00001-of-00002.gguf");
    let s2 = s1.with_file_name("s-00002-of-00002.gguf");
    let mm = m.join("mmprojs").join("o").join("r").join("mmproj.gguf");
    touch(&s1, 10);
    touch(&s2, 20);
    touch(&mm, 5);
    let target = model_profile("t", &s(&s1), &s(&mm), &s(&m.join("mtps").join("gone.gguf")));
    let all = vec![
        target.clone(),
        model_profile("other", "x.gguf", &s(&mm), ""),
    ];
    let files = linked_files(&target, &all);
    assert_eq!(files.len(), 2, "a drafter not on disk is not listed");
    assert_eq!(files[0].role, Role::Model);
    assert_eq!(files[0].files, vec![s1.clone(), s2.clone()]);
    assert_eq!(files[0].size, 30);
    assert!(!files[0].in_use());
    assert_eq!(files[1].role, Role::Mmproj);
    assert_eq!(files[1].used_by, ["other"]);
    // A path under two keys is one entry.
    let doubled = model_profile("d", &s(&mm), &s(&mm), "");
    assert_eq!(linked_files(&doubled, &[]).len(), 1);
}

#[test]
fn delete_removes_files_then_only_empty_repo_folders() {
    let dir = tempfile::tempdir().unwrap();
    let m = dir.path();
    let repo = m.join("models").join("org").join("repo");
    let s1 = repo.join("s-00001-of-00002.gguf");
    let s2 = repo.join("s-00002-of-00002.gguf");
    touch(&s1, 3);
    touch(&s2, 4);
    // The org folder holds another repo: it must stay.
    let keep = m.join("models").join("org").join("other").join("k.gguf");
    touch(&keep, 1);
    let draft = m.join("mtps").join("org2").join("repo").join("d.gguf");
    touch(&draft, 2);
    let target = model_profile("t", &s(&s1), "", &s(&draft));
    let files = linked_files(&target, &[]);
    let out = delete(&files, &s(m), false);
    assert_eq!(out.removed.len(), 3);
    assert!(out.failed.is_empty() && out.kept.is_empty());
    assert!(!s1.exists() && !s2.exists() && !draft.exists());
    assert!(!repo.exists(), "the emptied repo folder goes");
    assert!(
        keep.exists() && m.join("models").join("org").is_dir(),
        "a folder with content stays"
    );
    assert!(
        !m.join("mtps").join("org2").exists(),
        "an emptied org folder goes too"
    );
    assert!(
        m.join("models").is_dir() && m.join("mtps").is_dir(),
        "the subfolders themselves stay"
    );
    assert_eq!(out.dirs_removed.len(), 3, "{:?}", out.dirs_removed);
}

#[test]
fn delete_keeps_shared_unless_forced_and_reports_failures() {
    let dir = tempfile::tempdir().unwrap();
    let m = dir.path();
    let mm = m.join("mmprojs").join("p.gguf");
    touch(&mm, 1);
    let shared = LinkedFile {
        role: Role::Mmproj,
        path: mm.clone(),
        files: vec![mm.clone()],
        size: 1,
        used_by: vec!["other".into()],
    };
    let out = delete(std::slice::from_ref(&shared), &s(m), false);
    assert!(mm.exists(), "in use: kept");
    assert_eq!(
        out.kept,
        vec![("p.gguf".to_string(), vec!["other".to_string()])]
    );
    let out = delete(std::slice::from_ref(&shared), &s(m), true);
    assert!(!mm.exists() && out.removed.len() == 1, "forced");
    assert!(
        m.join("mmprojs").is_dir(),
        "a file directly in the subfolder leaves it alone"
    );

    // A path that cannot be removed (a folder here) is reported, and the
    // next file still goes.
    let blocker = m.join("models").join("r").join("b.gguf");
    fs::create_dir_all(&blocker).unwrap();
    let fine = m.join("models").join("r").join("f.gguf");
    touch(&fine, 1);
    let entry = |p: &Path| LinkedFile {
        role: Role::Model,
        path: p.to_path_buf(),
        files: vec![p.to_path_buf()],
        size: 0,
        used_by: Vec::new(),
    };
    let out = delete(&[entry(&blocker), entry(&fine)], &s(m), false);
    assert_eq!(out.failed.len(), 1);
    assert!(!fine.exists());
    assert!(
        blocker.is_dir() && out.dirs_removed.is_empty(),
        "the folder still has content"
    );
}

/// CM9w: the folders a delete prunes, innermost first, never the subfolder, and none for a
/// file outside the four subfolders or reached with a `..`.
#[test]
fn cm9w_the_folders_to_prune_are_innermost_first_and_below_the_subfolders() {
    let m = Path::new("/srv/models");
    let dir = m.to_string_lossy().into_owned();
    let repo = m.join("mtps").join("org").join("repo");
    assert_eq!(
        folders_to_prune(&repo.join("f.gguf"), &dir),
        vec![repo.clone(), m.join("mtps").join("org")]
    );
    for file in [
        m.join("mtps").join("f.gguf"),
        m.join("other").join("org").join("f.gguf"),
        m.join("models").join("..").join("x").join("f.gguf"),
    ] {
        assert!(
            folders_to_prune(&file, &dir).is_empty(),
            "nothing to prune above {file:?}"
        );
    }
}
