//! DW2 (`ARCHITECTURE.md`, "A download the instance cannot write"): the hidden
//! child `pai-manager probe-write <dir>...` run as built. Exit 0 when the
//! running account can create a file in every folder, and no file is left; exit
//! 1 naming the first folder that refuses. The spawner's own switch to the
//! instance account is not run here (it needs root): it is pinned in
//! `src/manager/write_probe_tests.rs`.
//!
//! Every run gets a data root of its own (`PRIVATE_AI_DATA_ROOT`), though the
//! probe reads none. The 0555 test skips when the process runs as root.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Runs `pai-manager probe-write <dirs>` as this process's account.
fn probe_write(dirs: &[&Path]) -> Output {
    let data = tempfile::tempdir().expect("data root");
    Command::new(env!("CARGO_BIN_EXE_pai-manager"))
        .arg("probe-write")
        .args(dirs)
        .env("PRIVATE_AI_DATA_ROOT", data.path())
        .output()
        .expect("pai-manager runs")
}

/// Whether the process can write anywhere regardless of mode bits.
fn running_as_root() -> bool {
    nix::unistd::geteuid().is_root()
}

#[test]
fn dw2_probe_write_exits_0_on_a_writable_folder_and_leaves_no_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = probe_write(&[dir.path()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let left: Vec<PathBuf> = std::fs::read_dir(dir.path())
        .expect("read_dir")
        .map(|e| e.expect("entry").path())
        .collect();
    assert!(left.is_empty(), "the probe removes its file: {left:?}");
}

#[test]
fn dw2_probe_write_exits_1_naming_the_folder_that_refuses() {
    use std::os::unix::fs::PermissionsExt;
    if running_as_root() {
        eprintln!("skipped: root writes into a 0555 folder");
        return;
    }
    let parent = tempfile::tempdir().expect("tempdir");
    let ro = parent.path().join("ro");
    std::fs::create_dir(&ro).expect("mkdir");
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).expect("chmod");
    let out = probe_write(&[&ro]);
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).expect("restore");
    assert_eq!(out.status.code(), Some(1), "a refused folder exits 1");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let named = format!("{stdout}{stderr}");
    assert!(
        named.contains(&ro.display().to_string()),
        "the refusal names the folder: {named}"
    );
}

#[test]
fn dw2_probe_write_without_a_folder_is_refused() {
    let data = tempfile::tempdir().expect("data root");
    let out = Command::new(env!("CARGO_BIN_EXE_pai-manager"))
        .arg("probe-write")
        .env("PRIVATE_AI_DATA_ROOT", data.path())
        .output()
        .expect("pai-manager runs");
    assert!(
        !out.status.success(),
        "probe-write with no folder is a usage error, not a pass"
    );
}
