//! DW2 (`ARCHITECTURE.md`, "A download the instance cannot write"): the probe
//! child's folder loop, the group list, the spawner's fail-closed paths and
//! the text pins of its spawn.
//!
//! The folder loop (`probe_dirs`) is a plain function, so it runs as the
//! current user in temp dirs. The spawner cannot run its child as a non-root
//! test (`setgroups` needs CAP_SETGID), so its timeout is pinned on
//! `run_bounded`, the bounded run the spawner uses, with a `sleep` the bound
//! kills. The binary's exit codes are pinned in `tests/dw2_probe_write.rs`.
//!
//! Tests that need a folder that refuses a write (mode 0555) skip when the
//! process runs as root, which writes anywhere.

use super::*;
#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::time::Instant;

/// The bound a test gives a child that should answer at once.
#[cfg(unix)]
const QUICK: Duration = Duration::from_secs(10);

/// The production text of this file: everything before its test module.
fn production_text() -> &'static str {
    include_str!("write_probe.rs")
        .split("#[cfg(test)]")
        .next()
        .expect("split yields one part")
}

/// Whether the process can write anywhere regardless of mode bits.
#[cfg(unix)]
fn running_as_root() -> bool {
    nix::unistd::geteuid().is_root()
}

/// A folder that refuses a probe file: mode 0555 for the current user.
#[cfg(unix)]
fn read_only_dir(parent: &Path, name: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = parent.join(name);
    std::fs::create_dir(&dir).expect("mkdir");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).expect("chmod");
    dir
}

/// Restores a folder's mode so the temp dir can be removed by its guard.
#[cfg(unix)]
fn restore(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
}

// ── Failure paths first ──────────────────────────────────────────────────────

#[test]
fn dw2_probe_refuses_a_folder_that_does_not_exist() {
    let parent = tempfile::tempdir().expect("tempdir");
    let missing = parent.path().join("no-such-folder");
    assert_eq!(
        probe_dirs(std::slice::from_ref(&missing)),
        Err(missing),
        "a missing folder is not writable, and it is the one named"
    );
}

#[test]
#[cfg(unix)]
fn dw2_probe_names_the_first_refused_folder_and_stops_there() {
    if running_as_root() {
        eprintln!("skipped: root writes into a 0555 folder");
        return;
    }
    let parent = tempfile::tempdir().expect("tempdir");
    let first = read_only_dir(parent.path(), "first");
    let second = read_only_dir(parent.path(), "second");
    let answer = probe_dirs(&[first.clone(), second]);
    restore(&first);
    assert_eq!(answer, Err(first), "the first refused folder is named");
}

#[test]
#[cfg(unix)]
fn dw2_bounded_run_of_a_missing_program_is_none() {
    let parent = tempfile::tempdir().expect("tempdir");
    let mut cmd = Command::new(parent.path().join("no-such-pai-manager"));
    assert!(
        run_bounded(&mut cmd, QUICK).is_none(),
        "a program that cannot be spawned reads as no answer"
    );
}

#[test]
#[cfg(unix)]
fn dw2_bounded_run_kills_a_child_past_the_bound() {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "exec sleep 30"]);
    let started = Instant::now();
    let status = run_bounded(&mut cmd, Duration::from_millis(200));
    assert!(
        status.is_none(),
        "a child past the bound reads as no answer"
    );
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "the child was killed at the bound, not waited out: {:?}",
        started.elapsed()
    );
}

#[test]
#[cfg(unix)]
fn dw2_bounded_run_reports_a_non_zero_exit_as_a_status() {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "exit 3"]);
    let status = run_bounded(&mut cmd, QUICK).expect("a child that exits is answered");
    assert_eq!(
        status.code(),
        Some(3),
        "the exit status is returned, not dropped"
    );
}

#[test]
#[cfg(unix)]
fn dw2_spawner_fails_closed_on_a_missing_program() {
    let parent = tempfile::tempdir().expect("tempdir");
    let probe = ProbeSpawner::new(
        parent.path().join("no-such-pai-manager"),
        "private-ai",
        QUICK,
    );
    let answer = probe.check(&[parent.path().to_path_buf()]);
    assert!(
        answer.is_err(),
        "a spawn error reads not writable: {answer:?}"
    );
}

#[test]
#[cfg(unix)]
fn dw2_spawner_fails_closed_on_an_unknown_account() {
    let parent = tempfile::tempdir().expect("tempdir");
    let probe = ProbeSpawner::new("/bin/true", "no-such-account-dw2", QUICK);
    let answer = probe.check(&[parent.path().to_path_buf()]);
    assert!(
        answer.is_err(),
        "a missing account reads not writable: {answer:?}"
    );
}

/// Review S1: an account whose uid is 0 is refused before any spawn, so the
/// probe never runs a child as root.
#[test]
#[cfg(unix)]
fn dw2_spawner_refuses_the_root_uid() {
    assert!(refuses_account_uid(0), "uid 0 is refused before the spawn");
}

/// Guard against a refusal of every account: an ordinary uid still spawns.
#[test]
#[cfg(unix)]
fn dw2_spawner_allows_an_ordinary_uid() {
    assert!(!refuses_account_uid(1000), "an ordinary uid is not refused");
}

#[test]
fn dw2_parse_refuses_probe_write_without_a_folder() {
    let args = vec!["probe-write".to_string()];
    assert!(
        crate::manager::parse_args(&args).is_err(),
        "probe-write names at least one folder"
    );
}

#[test]
fn dw2_parse_reads_probe_write_with_its_folders() {
    let args: Vec<String> = ["probe-write", "/srv/a", "/srv/b"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(
        crate::manager::parse_args(&args).is_ok(),
        "probe-write takes one or more folders"
    );
}

// ── The folder loop ──────────────────────────────────────────────────────────

#[test]
fn dw2_probe_passes_every_writable_folder() {
    let parent = tempfile::tempdir().expect("tempdir");
    let a = parent.path().join("a");
    let b = parent.path().join("b");
    std::fs::create_dir(&a).expect("mkdir");
    std::fs::create_dir(&b).expect("mkdir");
    assert_eq!(probe_dirs(&[a, b]), Ok(()));
}

#[test]
fn dw2_probe_leaves_no_file_in_a_writable_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    assert_eq!(probe_dirs(&[dir.path().to_path_buf()]), Ok(()));
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .expect("read_dir")
        .map(|e| e.expect("entry").file_name())
        .collect();
    assert!(left.is_empty(), "the probe removes its file: {left:?}");
}

// ── The group list (pure) ────────────────────────────────────────────────────

#[test]
fn dw2_group_list_adds_render_and_video_to_the_account_groups() {
    let got: std::collections::BTreeSet<u32> =
        probe_group_list(1000, &[1000, 27], Some(110), Some(44))
            .into_iter()
            .collect();
    assert_eq!(
        got,
        std::collections::BTreeSet::from([1000, 27, 110, 44]),
        "the account's groups plus render and video"
    );
}

#[test]
fn dw2_group_list_leaves_out_a_render_or_video_group_that_is_missing() {
    let list = probe_group_list(1000, &[1000], None, Some(44));
    assert!(!list.is_empty());
    let got: std::collections::BTreeSet<u32> = list.into_iter().collect();
    assert_eq!(
        got,
        std::collections::BTreeSet::from([1000, 44]),
        "a missing render group adds nothing"
    );
}

#[test]
fn dw2_group_list_is_deduplicated() {
    let list = probe_group_list(1000, &[1000, 27, 27], Some(27), Some(44));
    let unique: std::collections::BTreeSet<u32> = list.iter().copied().collect();
    assert_eq!(list.len(), unique.len(), "no gid appears twice: {list:?}");
    assert_eq!(unique, std::collections::BTreeSet::from([1000, 27, 44]),);
}

#[test]
fn dw2_group_list_keeps_the_primary_gid_even_when_getgrouplist_omits_it() {
    // Assumption for the coder: the primary gid is always in the list.
    let got: std::collections::BTreeSet<u32> = probe_group_list(1000, &[], None, None)
        .into_iter()
        .collect();
    assert_eq!(got, std::collections::BTreeSet::from([1000]));
}

// ── The spawner's text (no Command::uid / gid, groups in pre_exec) ───────────

#[test]
fn dw2_spawner_sets_groups_uid_and_gid_in_pre_exec() {
    let text = production_text();
    assert!(text.contains("pre_exec"), "the switch runs in pre_exec");
    for call in ["setgroups", "setgid", "setuid"] {
        assert!(text.contains(call), "pre_exec makes the {call} system call");
    }
}

#[test]
fn dw2_spawner_never_uses_command_uid_gid_or_groups() {
    let text = production_text();
    for banned in [".uid(", ".gid(", ".groups("] {
        assert!(
            !text.contains(banned),
            "{banned} would run setgroups(0) or after the switch: use pre_exec"
        );
    }
}

#[test]
fn dw2_probe_file_is_created_exclusively_and_without_following_links() {
    let text = production_text();
    assert!(
        text.contains("create_new(true)"),
        "the probe file is O_CREAT|O_EXCL"
    );
    assert!(text.contains("O_NOFOLLOW"), "the probe file is O_NOFOLLOW");
}
