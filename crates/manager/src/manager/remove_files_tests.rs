//! CM3b (ARCHITECTURE.md "An instance serves only its own model profiles", slice
//! CM3b): the pure parts of a profile's file delete. The shared-file refusal, the
//! selection of the files a delete removes, the containment of a path below
//! ModelsDir's four subfolders, and the text of the removal child's spawn (the
//! instance account's ids, as CM3 pins them).
//!
//! No test here reaches `paths::`: every path is one the test names.

use super::*;
use pai_core::linked_files::{LinkedFile, Role};
use std::path::PathBuf;

/// The production text of this file: everything before its test module.
#[cfg(unix)]
fn production_text() -> &'static str {
    include_str!("remove_files.rs")
        .split("#[cfg(test)]")
        .next()
        .expect("split yields one part")
}

/// The models folder the tests name.
fn root() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\srv\models")
    } else {
        PathBuf::from("/srv/models")
    }
}

/// A linked file of one path, as the listing reports it.
fn linked(role: Role, path: PathBuf, used_by: &[&str]) -> LinkedFile {
    LinkedFile {
        role,
        files: vec![path.clone()],
        path,
        size: 4,
        used_by: used_by.iter().map(|s| s.to_string()).collect(),
    }
}

fn model_file() -> LinkedFile {
    linked(
        Role::Model,
        root().join("models/ggml-org/Qwen4/Qwen4-Q8_0.gguf"),
        &[],
    )
}

fn mmproj_file() -> LinkedFile {
    linked(
        Role::Mmproj,
        root().join("mmprojs/ggml-org/Qwen4/mmproj-Q8_0.gguf"),
        &[],
    )
}

// ── The shared-file refusal: a shared file asked is named ────────────────────

/// 112 SA112.13: the refusal's values are the file, then one value per other
/// profile in `used_by` order sorted, never joined: a name holding `, ` is one value.
#[test]
fn sa112_13_the_shared_file_refusal_carries_one_value_per_other_profile() {
    let shared = linked(
        Role::Mmproj,
        root().join("mmprojs/ggml-org/Qwen4/mmproj-Q8_0.gguf"),
        &["coder", "Qwen4, vision", "b"],
    );
    let files = [model_file(), shared.clone()];
    let name = shared_file(&files, &[Role::Mmproj]).expect("the shared file is named");
    let values = shared_refusal_values(name.clone(), shared_others(&files, &[Role::Mmproj]));
    assert_eq!(
        values,
        vec![
            name,
            "Qwen4, vision".to_string(),
            "b".to_string(),
            "coder".to_string()
        ],
        "[file, profile1, profile2, ...] sorted, one value each"
    );
}

/// 112 SA112.13: one other profile is one value after the file.
#[test]
fn sa112_13_one_other_profile_is_one_value() {
    let values = shared_refusal_values("f.gguf".to_string(), vec!["only, one".to_string()]);
    assert_eq!(values, vec!["f.gguf".to_string(), "only, one".to_string()]);
}

#[test]
fn cm3b_shared_file_names_the_shared_file_when_its_role_is_asked() {
    let shared = linked(
        Role::Model,
        root().join("models/ggml-org/Qwen4/Qwen4-Q8_0.gguf"),
        &["b2c3d4e5"],
    );
    let files = [shared.clone(), mmproj_file()];
    assert_eq!(
        shared_file(&files, &[Role::Model]),
        Some(shared.name()),
        "CM3b: a shared file whose role is asked is the refusal's file"
    );
    assert_eq!(
        shared_file(&files, &[Role::Mmproj]),
        None,
        "CM3b: a shared file whose role is not asked is no refusal"
    );
}

// ── Selection: the roles asked, the files outside the subfolders ─────────────

#[test]
fn cm3b_select_takes_only_the_files_of_the_roles_asked() {
    let files = [model_file(), mmproj_file()];
    let picked = select(&files, &[Role::Mmproj], &root());
    assert_eq!(
        picked.remove,
        mmproj_file().files,
        "CM3b: only the projector's file is picked when only the projector's role is asked"
    );
    assert!(
        picked.outside.is_empty(),
        "CM3b: no file outside the subfolders: {:?}",
        picked.outside
    );
    let none = select(&files, &[], &root());
    assert!(
        none.remove.is_empty(),
        "CM3b: no roles, no file removed: {:?}",
        none.remove
    );
}

#[test]
fn cm3b_select_keeps_a_file_outside_the_subfolders_and_names_it() {
    let outside = linked(Role::Model, root().join("Qwen4-Q8_0.gguf"), &[]);
    let s = select(std::slice::from_ref(&outside), &[Role::Model], &root());
    assert!(
        s.remove.is_empty(),
        "CM3b: a file outside the subfolders is never removed"
    );
    assert_eq!(
        s.outside,
        vec![outside.name()],
        "CM3b: the file outside is reported as outside, by name"
    );
}

// ── Containment: below the four subfolders, never a parent, a root or a link ─

#[test]
fn cm3b_contained_accepts_a_file_below_each_subfolder() {
    for sub in ["models", "mmprojs", "mtps", "dflashs"] {
        let p = root().join(sub).join("org/repo/f.gguf");
        assert!(
            contained(&p, &root()),
            "CM3b: {p:?} is below the {sub} subfolder"
        );
    }
}

#[test]
fn cm3b_contained_refuses_the_root_the_subfolders_and_a_parent_component() {
    for p in [
        root(),
        root().join("models"),
        root().join("f.gguf"),
        root().join("other/f.gguf"),
        root().join("models/../f.gguf"),
        root().join("models/a/../../../f.gguf"),
    ] {
        assert!(
            !contained(&p, &root()),
            "CM3b: {p:?} is not a file the delete may remove"
        );
    }
}

#[test]
#[cfg(unix)]
fn cm3b_contained_refuses_a_link_and_accepts_the_real_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("models");
    let folder = models.join("models/org/repo");
    std::fs::create_dir_all(&folder).expect("the repository folder");
    let real = folder.join("real.gguf");
    std::fs::write(&real, "gguf").expect("the real file");
    let outside = dir.path().join("outside.gguf");
    std::fs::write(&outside, "gguf").expect("the target");
    let link = folder.join("link.gguf");
    std::os::unix::fs::symlink(&outside, &link).expect("the link");
    assert!(
        contained(&real, &models),
        "CM3b: a real file below a subfolder is contained (the control)"
    );
    assert!(
        !contained(&link, &models),
        "CM3b: a link is never removed, whatever it points to"
    );
}

// ── The child's spawn (as the instance account, CM3's pin) ───────────────────

#[test]
#[cfg(unix)]
fn cm3b_the_remove_child_runs_as_the_instance_account_in_pre_exec() {
    let text = production_text();
    assert!(text.contains("pre_exec"), "the switch runs in pre_exec");
    for call in ["setgroups", "setgid", "setuid"] {
        assert!(text.contains(call), "pre_exec makes the {call} system call");
    }
    for banned in [".uid(", ".gid(", ".groups("] {
        assert!(
            !text.contains(banned),
            "{banned} would run setgroups(0) or after the switch: use pre_exec"
        );
    }
    assert!(
        text.contains("\"remove-files\""),
        "the child is the hidden `pai-manager remove-files` subcommand"
    );
}

// ── Review D1: a file reached through a linked parent is no containment ─────

/// CM3b review D1: a file below a subfolder, reached through a parent folder that
/// is a link to a folder outside ModelsDir, is not contained: the delete would
/// unlink a file the models folder does not hold.
#[test]
#[cfg(unix)]
fn cm3b_contained_refuses_a_file_under_a_linked_parent_review_d1() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("models");
    std::fs::create_dir_all(models.join("models")).expect("the models subfolder");
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&outside).expect("the folder outside");
    std::fs::write(outside.join("x.gguf"), "gguf").expect("the file outside");
    std::os::unix::fs::symlink(&outside, models.join("models/linkdir")).expect("the link");
    let through_link = models.join("models/linkdir/x.gguf");
    assert!(
        !contained(&through_link, &models),
        "CM3b review D1: a file reached through a linked parent is not contained"
    );
}

// ── Review D2: the child body refuses what argv names outside the subfolders ─

/// The removal child's body, run in a spawned copy of this test binary: the body
/// prints its report on stdout, which the parent reads. Without the environment it
/// is a no-op, so the suite runs it as an ordinary test that does nothing.
#[test]
#[cfg(unix)]
fn cm3b_removal_child_body() {
    let Ok(models) = std::env::var("CM3B_CHILD_MODELS") else {
        return;
    };
    let files: Vec<PathBuf> = std::env::var("CM3B_CHILD_FILES")
        .unwrap_or_default()
        .split('\n')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    assert_eq!(run_remove_files(Path::new(&models), &files), 0);
}

/// Runs the child body over `files` below `models` and parses its report line.
#[cfg(target_os = "linux")]
fn run_child_body(models: &Path, files: &[PathBuf]) -> Outcome {
    let exe = std::env::current_exe().expect("the test binary");
    let names: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    let out = std::process::Command::new(exe)
        .args([
            "--exact",
            "manager::remove_files::tests::cm3b_removal_child_body",
            "--nocapture",
        ])
        .env("CM3B_CHILD_MODELS", models)
        .env("CM3B_CHILD_FILES", names.join("\n"))
        .output()
        .expect("the child body's test process");
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout
        .match_indices('{')
        .find_map(|(at, _)| parse_report(stdout[at..].lines().next()?))
        .expect("CM3b review D2: the child prints its report line")
}

/// A real file below a subfolder: the control, removed by the body.
#[cfg(target_os = "linux")]
fn control_file(models: &Path) -> PathBuf {
    let file = models.join("models/org/repo/ok.gguf");
    std::fs::create_dir_all(file.parent().expect("parent")).expect("the repository folder");
    std::fs::write(&file, "gguf").expect("the control file");
    file
}

/// CM3b review D2: a file at the models folder's root, and a file in a folder
/// beside it, are refused by the child body: both stay on disk and are reported
/// failed; the control below a subfolder is removed.
#[test]
#[cfg(target_os = "linux")]
fn cm3b_removal_child_refuses_a_file_outside_the_subfolders_review_d2() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("models");
    std::fs::create_dir_all(&models).expect("models");
    let control = control_file(&models);
    let at_root = models.join("root.gguf");
    std::fs::write(&at_root, "gguf").expect("the root file");
    let elsewhere = tempfile::tempdir().expect("a second tempdir");
    let victim = elsewhere.path().join("victim.gguf");
    std::fs::write(&victim, "gguf").expect("the file outside the tree");
    let out = run_child_body(&models, &[control.clone(), at_root.clone(), victim.clone()]);
    assert!(
        at_root.is_file(),
        "CM3b review D2: a file at the models folder's root is not removed"
    );
    assert!(
        victim.is_file(),
        "CM3b review D2: a file outside the models folder is not removed"
    );
    assert!(
        out.failed.iter().any(|(p, _)| p == &at_root)
            && out.failed.iter().any(|(p, _)| p == &victim),
        "CM3b review D2: both refused files are reported failed: {out:?}"
    );
    assert!(
        !control.exists(),
        "CM3b review D2: the control below a subfolder is removed"
    );
}

/// CM3b review D2: a file reached through a parent folder that is a link to a
/// folder outside ModelsDir is refused by the child body and not removed.
#[test]
#[cfg(target_os = "linux")]
fn cm3b_removal_child_refuses_a_file_through_a_linked_parent_review_d2() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("models");
    std::fs::create_dir_all(models.join("models")).expect("the models subfolder");
    let control = control_file(&models);
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&outside).expect("the folder outside");
    let victim = outside.join("x.gguf");
    std::fs::write(&victim, "gguf").expect("the file outside");
    std::os::unix::fs::symlink(&outside, models.join("models/linkdir")).expect("the link");
    let through_link = models.join("models/linkdir/x.gguf");
    let out = run_child_body(&models, &[control.clone(), through_link.clone()]);
    assert!(
        victim.is_file(),
        "CM3b review D2: a file reached through a linked parent is not removed"
    );
    assert!(
        out.failed.iter().any(|(p, _)| p == &through_link),
        "CM3b review D2: the file reached through the link is reported failed: {out:?}"
    );
    assert!(
        !control.exists(),
        "CM3b review D2: the control below a subfolder is removed"
    );
}

/// CM3b review D2: a path with a `..` component is refused by the child body and
/// not removed, even when it resolves to a file below a subfolder's sibling.
#[test]
#[cfg(target_os = "linux")]
fn cm3b_removal_child_refuses_a_dot_dot_path_review_d2() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("models");
    std::fs::create_dir_all(models.join("models")).expect("the models subfolder");
    let control = control_file(&models);
    let victim_dir = dir.path().join("victim");
    std::fs::create_dir_all(&victim_dir).expect("the sibling folder");
    let victim = victim_dir.join("victim.gguf");
    std::fs::write(&victim, "gguf").expect("the file in the sibling folder");
    let dotted = models.join("models/../../victim/victim.gguf");
    let out = run_child_body(&models, &[control.clone(), dotted.clone()]);
    assert!(
        victim.is_file(),
        "CM3b review D2: a `..` path that resolves outside is not removed"
    );
    assert!(
        out.failed.iter().any(|(p, _)| p == &dotted),
        "CM3b review D2: the `..` path is reported failed: {out:?}"
    );
    assert!(
        !control.exists(),
        "CM3b review D2: the control below a subfolder is removed"
    );
}

// ── PLAN 26 (CM9): the manager's child prunes the folders a removal empties ──

/// CM9 (PLAN 26, review): the child removes the file, then the repository folder it
/// empties, and keeps the subfolder `models` itself; the report names the folder.
#[test]
#[cfg(target_os = "linux")]
fn cm9_child_prunes_the_emptied_repo_folder_and_keeps_the_subfolder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("models");
    let file = control_file(&models);
    let repo = models.join("models/org/repo");
    let out = run_child_body(&models, std::slice::from_ref(&file));
    assert!(!file.exists(), "CM9: the file is removed: {out:?}");
    assert!(
        !repo.exists(),
        "CM9: the emptied repository folder is removed"
    );
    assert!(
        models.join("models").is_dir(),
        "CM9: the subfolder `models` is kept"
    );
    assert!(
        out.dirs_removed.contains(&repo),
        "CM9: the report names the removed folder: {:?}",
        out.dirs_removed
    );
}

// ── CM9w: the delete by handle, over a scripted seam ─────────────────────────

/// CM9w: the final path of a handle is the path asked, whole, ASCII case, `/` or `\` and the
/// `\\?\` prefix aside; anything else is refused, UNC, a stream and `..` included.
#[test]
fn cm9w_same_final_accepts_only_the_path_asked() {
    for (asked, last) in [
        (r"C:\srv\models\a.gguf", r"\\?\C:\srv\models\a.gguf"),
        (r"c:\SRV\Models\A.GGUF", r"\\?\C:\srv\models\a.gguf"),
        ("C:/srv/models/a.gguf", r"\\?\C:\srv\models\a.gguf"),
    ] {
        assert!(same_final(asked, last), "accepted: {asked} at {last}");
    }
    for (asked, last) in [
        (r"C:\srv\models\a.gguf", r"\\?\C:\srv\elsewhere\a.gguf"),
        (r"C:\srv\models\a.gguf", r"\\?\D:\srv\models\a.gguf"),
        (r"C:\srv\models\a.gguf", r"\\?\C:\srv\models\a.gguf.bak"),
        (r"C:\srv\models\a.gguf", r"\\?\C:\srv\models\a.ggu"),
        (r"C:\srv\models\é.gguf", r"\\?\C:\srv\models\É.gguf"),
        (r"\\host\share\a.gguf", r"\\?\UNC\host\share\a.gguf"),
        (r"C:\srv\models\a.gguf:s", r"\\?\C:\srv\models\a.gguf:s"),
        (r"C:\srv\models\x\..\a.gguf", r"\\?\C:\srv\models\a.gguf"),
    ] {
        assert!(!same_final(asked, last), "refused: {asked} at {last}");
    }
}

/// A seam over the real disk that records what was opened and marked. `elsewhere` names the
/// paths whose handle is not at them, `held` the paths that cannot be opened, `forbidden` the
/// ones the services may not delete, `unknown` the ones whose rights cannot be computed.
/// `calls` records each operation with the number of the handle it was made on.
#[derive(Default, Clone)]
struct Scripted {
    elsewhere: Vec<PathBuf>,
    held: Vec<PathBuf>,
    forbidden: Vec<PathBuf>,
    unknown: Vec<PathBuf>,
    calls: std::sync::Arc<std::sync::Mutex<Vec<(&'static str, usize)>>>,
    opened: std::sync::Arc<std::sync::Mutex<Vec<(PathBuf, bool)>>>,
    marked: std::sync::Arc<std::sync::Mutex<Vec<PathBuf>>>,
}

impl Handles for Scripted {
    /// The number of the open and the path opened.
    type Handle = (usize, PathBuf);

    fn open(&self, path: &Path, dir: bool) -> std::io::Result<(usize, PathBuf)> {
        let number = self.opened.lock().expect("opened").len();
        self.calls.lock().expect("calls").push(("open", number));
        self.opened.lock().expect("opened").push((path.into(), dir));
        if self.held.iter().any(|p| p == path) {
            return Err(std::io::Error::other("held by another process"));
        }
        Ok((number, path.into()))
    }

    fn is_at(&self, (number, handle): &(usize, PathBuf), path: &Path) -> bool {
        self.calls.lock().expect("calls").push(("is_at", *number));
        handle == path && !self.elsewhere.iter().any(|p| p == path)
    }

    fn services_may_delete(&self, (number, handle): &(usize, PathBuf)) -> std::io::Result<bool> {
        self.calls.lock().expect("calls").push(("rights", *number));
        if self.unknown.contains(handle) {
            return Err(std::io::Error::other("no security descriptor"));
        }
        Ok(!self.forbidden.contains(handle))
    }

    fn mark_deleted(&self, (number, handle): (usize, PathBuf)) -> std::io::Result<()> {
        self.calls.lock().expect("calls").push(("mark", number));
        self.marked.lock().expect("marked").push(handle.clone());
        if handle.is_dir() {
            std::fs::remove_dir(handle)
        } else {
            std::fs::remove_file(handle)
        }
    }
}

/// A models folder holding `names` in `models/org/repo`: the folder, the org's, the repo's
/// and the files.
fn placed(names: &[&str]) -> (tempfile::TempDir, PathBuf, PathBuf, Vec<PathBuf>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let org = dir.path().join("models").join("org");
    let repo = org.join("repo");
    std::fs::create_dir_all(&repo).expect("mkdir");
    let files = names
        .iter()
        .map(|name| {
            let file = repo.join(name);
            std::fs::write(&file, "gguf").expect("place");
            file
        })
        .collect();
    (dir, org, repo, files)
}

/// CM9w: a file whose handle is not at its path is never marked and is reported failed.
#[test]
fn cm9w_a_file_not_at_its_path_is_never_marked() {
    let (dir, _, _, files) = placed(&["a.gguf"]);
    let seam = Scripted {
        elsewhere: files.clone(),
        ..Scripted::default()
    };
    let out = HandleRemover(seam.clone())
        .run(dir.path(), &files)
        .expect("CM9w: the remover reports");
    let message = crate::strings::fill("remove-job-failed", &[&files[0].display().to_string()]);
    assert_eq!(out.failed, vec![(files[0].clone(), message)]);
    assert!(out.removed.is_empty() && out.dirs_removed.is_empty());
    assert!(seam.marked.lock().expect("marked").is_empty());
    assert!(files[0].is_file());
}

/// CM9w: a file that cannot be opened is reported with the system's message and the rest go;
/// once its folders are empty they go by handle too, innermost first, never the subfolder.
#[test]
fn cm9w_a_held_file_is_reported_and_the_rest_go_and_emptied_folders_follow() {
    let (dir, org, repo, files) = placed(&["held.gguf", "b.gguf"]);
    let seam = Scripted {
        held: vec![files[0].clone()],
        ..Scripted::default()
    };
    let remover = HandleRemover(seam.clone());
    let out = remover.run(dir.path(), &files).expect("CM9w: the report");
    assert_eq!(
        out.failed,
        vec![(files[0].clone(), "held by another process".to_string())]
    );
    assert_eq!(out.removed, vec![(files[1].clone(), 4)]);
    assert!(out.dirs_removed.is_empty() && files[0].is_file());

    let free = HandleRemover(Scripted {
        held: Vec::new(),
        ..seam.clone()
    });
    let out = free.run(dir.path(), &files[..1]).expect("CM9w: the report");
    assert_eq!(out.dirs_removed, vec![repo.clone(), org.clone()]);
    assert!(!org.exists() && dir.path().join("models").is_dir());
    let folders: Vec<PathBuf> = seam
        .opened
        .lock()
        .expect("opened")
        .iter()
        .filter(|(_, is_dir)| *is_dir)
        .map(|(p, _)| p.clone())
        .collect();
    assert_eq!(
        folders,
        vec![repo, org],
        "the folders are opened as folders"
    );
}

/// CM9w: an emptied folder whose handle is not at its path stays, and the walk ends there.
#[test]
fn cm9w_the_folder_walk_stops_at_the_first_failure() {
    let (dir, org, repo, files) = placed(&["a.gguf"]);
    let seam = Scripted {
        elsewhere: vec![repo.clone()],
        ..Scripted::default()
    };
    let out = HandleRemover(seam.clone())
        .run(dir.path(), &files)
        .expect("CM9w: the report");
    assert_eq!(out.removed, vec![(files[0].clone(), 4)]);
    assert!(out.failed.is_empty() && out.dirs_removed.is_empty());
    assert!(repo.is_dir());
    assert_eq!(
        *seam.opened.lock().expect("opened"),
        vec![(files[0].clone(), false), (repo, true)],
        "the walk never reaches {org:?}"
    );
}

/// The reason NS6w gives a path the services may not delete themselves.
fn not_the_services(path: &Path) -> String {
    let key = "remove-not-services-delete";
    assert_ne!(crate::strings::t(key), key, "NS6w: cli.toml lacks `{key}`");
    crate::strings::fill(key, &[&path.display().to_string()])
}

/// NS6w: a file the services may not delete is never marked and is reported with a reason of
/// its own; the others go.
#[test]
fn ns6w1_a_file_the_services_may_not_delete_stays_with_its_own_reason() {
    let (dir, _, _, files) = placed(&["kept.gguf", "b.gguf"]);
    let seam = Scripted {
        forbidden: vec![files[0].clone()],
        ..Scripted::default()
    };
    let out = HandleRemover(seam.clone())
        .run(dir.path(), &files)
        .expect("NS6w: the report");
    assert_eq!(out.removed, vec![(files[1].clone(), 4)], "{out:?}");
    assert_eq!(*seam.marked.lock().expect("marked"), vec![files[1].clone()]);
    assert!(files[0].is_file());
    assert_eq!(
        out.failed,
        vec![(files[0].clone(), not_the_services(&files[0]))]
    );
}

/// NS6w: rights that cannot be computed are a no.
#[test]
fn ns6w1_rights_that_cannot_be_computed_delete_nothing() {
    let (dir, _, _, files) = placed(&["a.gguf"]);
    let seam = Scripted {
        unknown: files.clone(),
        ..Scripted::default()
    };
    let out = HandleRemover(seam.clone())
        .run(dir.path(), &files)
        .expect("NS6w: the report");
    assert!(seam.marked.lock().expect("marked").is_empty(), "{out:?}");
    assert!(files[0].is_file() && out.removed.is_empty() && out.dirs_removed.is_empty());
    assert_eq!(
        out.failed,
        vec![(files[0].clone(), not_the_services(&files[0]))]
    );
}

/// NS6w: the rights are asked on the handle that was opened, after the check of its path and
/// before the disposition, for the file and for each folder.
#[test]
fn ns6w1_the_rights_are_asked_on_the_checked_handle_before_the_disposition() {
    let (dir, _, _, files) = placed(&["a.gguf"]);
    let seam = Scripted::default();
    HandleRemover(seam.clone())
        .run(dir.path(), &files)
        .expect("NS6w: the report");
    let expected: Vec<(&str, usize)> = (0..3)
        .flat_map(|n| ["open", "is_at", "rights", "mark"].map(|call| (call, n)))
        .collect();
    assert_eq!(*seam.calls.lock().expect("calls"), expected);
}

/// NS6w: a handle that is not at its path is refused before its rights are asked.
#[test]
fn ns6w1_a_handle_not_at_its_path_is_not_asked_for_rights() {
    let (dir, _, _, files) = placed(&["a.gguf"]);
    let seam = Scripted {
        elsewhere: files.clone(),
        ..Scripted::default()
    };
    HandleRemover(seam.clone())
        .run(dir.path(), &files)
        .expect("NS6w: the report");
    assert_eq!(
        *seam.calls.lock().expect("calls"),
        vec![("open", 0), ("is_at", 0)]
    );
}

/// NS6w: an emptied folder the services may not delete stays, and the walk ends there.
#[test]
fn ns6w1_an_emptied_folder_the_services_may_not_delete_stays_and_ends_the_walk() {
    let (dir, org, repo, files) = placed(&["a.gguf"]);
    let seam = Scripted {
        forbidden: vec![repo.clone()],
        ..Scripted::default()
    };
    let out = HandleRemover(seam.clone())
        .run(dir.path(), &files)
        .expect("NS6w: the report");
    assert_eq!(out.removed, vec![(files[0].clone(), 4)]);
    assert!(out.dirs_removed.is_empty(), "{out:?}");
    assert!(repo.is_dir() && org.is_dir());
    assert_eq!(*seam.marked.lock().expect("marked"), vec![files[0].clone()]);
}
