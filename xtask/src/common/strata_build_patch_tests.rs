//! SH11d (ARCHITECTURE.md, "The history of the engines' speeds, and the live charts", (11)):
//! `build strata` applies patches/strata/ on the clone at its release tag, as `build llama` applies
//! patches/llama.cpp/. `source` is run on small repositories under the temp dir: the clone's origin
//! is a local folder, so nothing reaches the network, and nothing is built.

use super::*;
use crate::common::strata::layout;
use crate::Backend;
use std::time::{Duration, SystemTime};

const ENGINE_CMAKE: &str = "project(strata VERSION 0.2.38 LANGUAGES CXX)\n";
const SETUP_PY: &str = "LLAMA_CPP_COMMIT = \"3cf03257f219afbe7334045ff7c6a06ac68c627d\"\n";
const SERVER: &str = "engine/server.cpp";
const OTHER: &str = "engine/other.cpp";
/// One script of upstream's, unchanged by every release here, and the list that pins it.
const PINNED_SCRIPT: &str = "tools/packaging/build_hip_linux.sh";
const LIST: &str = "upstream-scripts.toml";
const BASE: &str = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl\n";

/// An upstream repository, the Strata clone of it and a patches folder, removed on drop.
struct Repos {
    root: PathBuf,
}

impl Drop for Repos {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Git without the user's and the system's configuration.
pub(super) fn run_git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf-8")
}

/// What `dir` needs set for itself: `source` runs git there with the user's configuration.
pub(super) fn identity(dir: &Path) {
    run_git(dir, &["config", "user.name", "sh11d"]);
    run_git(dir, &["config", "user.email", "sh11d@invalid"]);
    run_git(dir, &["config", "commit.gpgsign", "false"]);
    run_git(dir, &["config", "core.autocrlf", "false"]);
}

pub(super) fn put(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

impl Repos {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("sh11d-t-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let repos = Repos { root };
        let up = repos.upstream();
        fs::create_dir_all(&up).unwrap();
        run_git(&up, &["init", "--quiet"]);
        identity(&up);
        put(&up, "engine/CMakeLists.txt", ENGINE_CMAKE);
        put(&up, "terminal/setup.py", SETUP_PY);
        put(&up, SERVER, BASE);
        put(&up, OTHER, BASE);
        put(&up, PINNED_SCRIPT, BASE);
        repos.release("v0.2.38");
        let id = run_git(&up, &["rev-parse", &format!("v0.2.38:{PINNED_SCRIPT}")]);
        let list = format!(
            "release = \"v0.2.38\"\n[scripts]\n\"{PINNED_SCRIPT}\" = \"{}\"\n",
            id.trim()
        );
        fs::write(repos.root.join(LIST), list).unwrap();
        let clone = repos.layout().clone;
        fs::create_dir_all(clone.parent().unwrap()).unwrap();
        run_git(
            &repos.root,
            &[
                "clone",
                "--quiet",
                up.to_str().unwrap(),
                clone.to_str().unwrap(),
            ],
        );
        identity(&clone);
        fs::create_dir_all(repos.patches()).unwrap();
        repos
    }

    fn upstream(&self) -> PathBuf {
        self.root.join("upstream")
    }

    fn patches(&self) -> PathBuf {
        self.root.join("patches")
    }

    fn layout(&self) -> StrataLayout {
        layout(&self.root.join("build"), Backend::Hip)
    }

    /// Commits the upstream tree and tags it.
    fn release(&self, tag: &str) {
        let up = self.upstream();
        run_git(&up, &["add", "-A"]);
        run_git(&up, &["commit", "--quiet", "-m", tag]);
        run_git(&up, &["tag", tag]);
    }

    /// The patch that turns the upstream tree with `before` applied into one with `edits` too.
    fn patch(&self, before: &[(&str, &str)], edits: &[(&str, &str)]) -> String {
        let up = self.upstream();
        for (rel, text) in before {
            put(&up, rel, text);
        }
        run_git(&up, &["add", "-A"]);
        for (rel, text) in edits {
            put(&up, rel, text);
        }
        run_git(&up, &["add", "--intent-to-add", "-A"]);
        let diff = run_git(&up, &["diff"]);
        run_git(&up, &["reset", "--quiet", "--hard", "HEAD"]);
        assert!(!diff.is_empty(), "the fixture's patch is empty");
        diff
    }

    fn write_patch(&self, name: &str, text: &str) {
        fs::write(self.patches().join(name), text).unwrap();
    }

    fn build(&self) -> Result<()> {
        source_pinned(&self.layout(), &self.patches(), &self.root.join(LIST)).map(|_| ())
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.layout().clone.join(rel)).unwrap()
    }

    fn changes(&self) -> String {
        run_git(&self.layout().clone, &["status", "--porcelain"])
    }
}

/// `BASE` with one line replaced.
fn edit(line: &str, with: &str) -> String {
    BASE.replace(&format!("{line}\n"), &format!("{with}\n"))
}

#[test]
fn sh11d_patches_apply_in_name_order() {
    let repos = Repos::new("order");
    let one = edit("b", "one");
    let two = edit("b", "two");
    let first = repos.patch(&[], &[(SERVER, &one)]);
    // The second stands on the first's result, so the other order cannot apply.
    let second = repos.patch(&[(SERVER, &one)], &[(SERVER, &two)]);
    repos.write_patch("0002-second.patch", &second);
    repos.write_patch("0001-first.patch", &first);
    repos.write_patch("README.md", "not a patch\n");

    repos.build().expect("both apply");

    assert_eq!(repos.read(SERVER), two);
}

#[test]
fn sh11d_a_second_build_patches_nothing_again() {
    let repos = Repos::new("twice");
    // An added line, which a second application would double.
    let added = edit("b", "b\nspeeds");
    repos.write_patch("0001-speeds.patch", &repos.patch(&[], &[(SERVER, &added)]));
    repos.build().expect("the first build");
    let file = repos.layout().clone.join(SERVER);
    let past = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    OpenOptions::new()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(past)
        .unwrap();

    repos.build().expect("the second build");

    assert_eq!(repos.read(SERVER), added);
    assert_eq!(
        fs::metadata(&file).unwrap().modified().unwrap(),
        past,
        "the patched file was written again, so it would be compiled again"
    );
    assert_eq!(
        run_git(&repos.layout().clone, &["stash", "list"]),
        "",
        "the build stashed its own patch"
    );
}

#[test]
fn sh11d_the_patches_are_applied_on_a_newer_release() {
    let repos = Repos::new("newer");
    let patched = edit("b", "speeds");
    repos.write_patch(
        "0001-speeds.patch",
        &repos.patch(&[], &[(SERVER, &patched)]),
    );
    repos.build().expect("the first build");
    put(&repos.upstream(), SERVER, &edit("k", "upstream"));
    repos.release("v0.2.39");

    repos.build().expect("the build of the newer tag");

    assert_eq!(
        repos.read(SERVER),
        BASE.replace("b\n", "speeds\n").replace("k\n", "upstream\n")
    );
}

#[test]
fn sh11d_a_patch_that_no_longer_applies_stops_the_build_and_is_named() {
    let repos = Repos::new("stale");
    let patch = repos.patch(&[], &[(SERVER, &edit("b", "speeds"))]);
    repos.write_patch("0001-speeds.patch", &patch);
    repos.build().expect("the first build");
    put(&repos.upstream(), SERVER, &edit("b", "moved"));
    repos.release("v0.2.39");

    let err = format!("{:#}", repos.build().expect_err("the build must stop"));

    assert!(err.contains("0001-speeds.patch"), "not named: {err}");
}

#[test]
fn sh11d_a_changed_patch_leaves_no_trace_of_the_old_one() {
    let repos = Repos::new("changed");
    let old = repos.patch(&[], &[(SERVER, &edit("b", "old"))]);
    repos.write_patch("0001-speeds.patch", &old);
    repos.build().expect("the first build");
    // The new text touches another line, so it also applies on top of the old one.
    let new = edit("k", "new");
    repos.write_patch("0001-speeds.patch", &repos.patch(&[], &[(SERVER, &new)]));

    repos.build().expect("the second build");

    assert_eq!(repos.read(SERVER), new);
}

#[test]
fn sh11d_a_changed_patch_that_adds_a_file_is_applied_afresh() {
    let repos = Repos::new("changed-new-file");
    let old = repos.patch(&[], &[("engine/speeds.h", "old\n")]);
    repos.write_patch("0001-speeds.patch", &old);
    repos.build().expect("the first build");
    let new = repos.patch(&[], &[("engine/speeds.h", "new\n")]);
    repos.write_patch("0001-speeds.patch", &new);

    repos.build().expect("the second build");

    assert_eq!(repos.read("engine/speeds.h"), "new\n");
}

#[test]
fn sh11d_a_removed_patch_leaves_no_trace() {
    let repos = Repos::new("removed");
    let kept = edit("b", "kept");
    repos.write_patch("0001-kept.patch", &repos.patch(&[], &[(SERVER, &kept)]));
    let gone = repos.patch(
        &[],
        &[(OTHER, &edit("b", "gone")), ("engine/gone.h", "gone\n")],
    );
    repos.write_patch("0002-gone.patch", &gone);
    repos.build().expect("the first build");
    assert_eq!(repos.read(OTHER), edit("b", "gone"));
    fs::remove_file(repos.patches().join("0002-gone.patch")).unwrap();

    repos.build().expect("the build without the second");

    assert_eq!(repos.read(SERVER), kept);
    assert_eq!(repos.read(OTHER), BASE);
    assert!(!repos.layout().clone.join("engine/gone.h").exists());

    fs::remove_file(repos.patches().join("0001-kept.patch")).unwrap();
    repos.build().expect("the build without any");

    assert_eq!(repos.changes(), "");
}

#[test]
fn sh11d_a_patch_added_between_two_is_applied_in_its_place() {
    let repos = Repos::new("between");
    let one = edit("b", "one");
    let two = edit("b", "two");
    repos.write_patch("0001-first.patch", &repos.patch(&[], &[(SERVER, &one)]));
    let third = repos.patch(&[], &[(OTHER, &edit("b", "three"))]);
    repos.write_patch("0003-third.patch", &third);
    repos.build().expect("the first build");
    let second = repos.patch(&[(SERVER, &one)], &[(SERVER, &two)]);
    repos.write_patch("0002-second.patch", &second);

    repos.build().expect("the second build");

    assert_eq!(repos.read(SERVER), two);
    assert_eq!(repos.read(OTHER), edit("b", "three"));
}

#[test]
fn sh11d_an_edit_of_the_users_in_the_clone_is_stashed_not_lost() {
    let repos = Repos::new("user-edit");
    let patched = edit("b", "speeds");
    repos.write_patch(
        "0001-speeds.patch",
        &repos.patch(&[], &[(SERVER, &patched)]),
    );
    repos.build().expect("the first build");
    // One edit in the patched file, away from the patch, and one in a file no patch touches.
    let clone = repos.layout().clone;
    put(&clone, SERVER, &patched.replace("k\n", "mine\n"));
    put(&clone, OTHER, &edit("k", "mine too"));

    repos.build().expect("the second build");

    assert_eq!(repos.read(SERVER), patched);
    assert_eq!(repos.read(OTHER), BASE);
    let kept = run_git(&clone, &["stash", "show", "-p"]);
    assert!(kept.contains("+mine\n"), "lost: {kept}");
    assert!(kept.contains("+mine too\n"), "lost: {kept}");
    assert!(
        !kept.contains("+speeds"),
        "the patch was stashed too: {kept}"
    );
}

#[test]
fn sh11d_an_empty_or_missing_patch_folder_changes_nothing() {
    let repos = Repos::new("none");

    repos.build().expect("an empty folder");
    assert_eq!(repos.changes(), "");

    fs::remove_dir_all(repos.patches()).unwrap();
    repos.build().expect("a missing folder");
    assert_eq!(repos.changes(), "");
    assert_eq!(repos.read(SERVER), BASE);
}

const CLONE_ROOT: &str = "XTASK_TEST_STRATA_CLONE_ROOT";

/// The layout of a first build under the fixture's `root`: no clone is there.
fn fresh(root: &Path) -> StrataLayout {
    layout(&root.join("fresh"), Backend::Hip)
}

/// The first build's own clone, run in a child of this test whose git configuration asks for CRLF
/// and takes the upstream fixture for Strata's repository.
#[test]
fn s10f1_the_clone_keeps_lf_whatever_the_users_git_configuration_says() {
    const NAME: &str = "common::strata_build::patch_tests::s10f1_the_clone_keeps_lf_whatever_the_users_git_configuration_says";
    if let Some(root) = std::env::var_os(CLONE_ROOT) {
        let root = PathBuf::from(root);
        source_pinned(&fresh(&root), &root.join("patches"), &root.join(LIST))
            .expect("the first build");
        return;
    }
    let repos = Repos::new("autocrlf");
    run_under_autocrlf(&repos, NAME, STRATA_REPO);
    let file = fresh(&repos.root).clone.join(SERVER);
    assert_eq!(fs::read_to_string(file).expect("the clone's file"), BASE);
}

/// The same for llama.cpp's checkout, which is made without a `git clone`.
#[test]
fn s10f4_llama_cpp_s_checkout_keeps_lf_whatever_the_users_git_configuration_says() {
    const NAME: &str = "common::strata_build::patch_tests::s10f4_llama_cpp_s_checkout_keeps_lf_whatever_the_users_git_configuration_says";
    if let Some(root) = std::env::var_os(CLONE_ROOT) {
        let root = PathBuf::from(root);
        let pin = run_git(&root.join("upstream"), &["rev-parse", "HEAD"]);
        llama_checkout(&fresh(&root), pin.trim()).expect("the first checkout");
        return;
    }
    let repos = Repos::new("autocrlf-llama");
    run_under_autocrlf(&repos, NAME, LLAMA_CPP_REPO);
    let file = fresh(&repos.root).llama_clone.join(SERVER);
    assert_eq!(fs::read_to_string(file).expect("the clone's file"), BASE);
}

/// Runs the test `name` again in a child with [`CLONE_ROOT`] set, where git asks for CRLF and takes
/// the upstream fixture for `repository`.
fn run_under_autocrlf(repos: &Repos, name: &str, repository: &str) {
    let upstream = repos.upstream().to_str().unwrap().replace('\\', "/");
    let config = repos.root.join("gitconfig");
    let text =
        format!("[core]\n\tautocrlf = true\n[url \"{upstream}\"]\n\tinsteadOf = {repository}\n");
    fs::write(&config, text).unwrap();

    let out = Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture"])
        .env(CLONE_ROOT, &repos.root)
        .env("GIT_CONFIG_GLOBAL", &config)
        // Never the network, should the substitution not hold.
        .env("GIT_ALLOW_PROTOCOL", "file")
        .output()
        .unwrap();

    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{printed}");
}
