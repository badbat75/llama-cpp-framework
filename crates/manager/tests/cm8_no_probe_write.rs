//! CM8 (`ARCHITECTURE.md`, "DW1 to DW7 and the dedup key", point 10): the hidden
//! child `pai-manager probe-write` is retired. Run as built, it is no
//! subcommand: a folder a write would pass is refused as an unknown command,
//! and no probe file is made. The parse is pinned in
//! `src/manager/write_probe_tests.rs`.
//!
//! Every run gets a data root of its own (`PRIVATE_AI_DATA_ROOT`).

#![cfg(unix)]

use std::path::PathBuf;
use std::process::Command;

#[test]
fn cm8_1_probe_write_is_no_subcommand() {
    let data = tempfile::tempdir().expect("data root");
    let dir = tempfile::tempdir().expect("folder");
    let out = Command::new(env!("CARGO_BIN_EXE_pai-manager"))
        .arg("probe-write")
        .arg(dir.path())
        .env("PRIVATE_AI_DATA_ROOT", data.path())
        .output()
        .expect("pai-manager runs");
    assert!(
        !out.status.success(),
        "CM8 1: probe-write is no subcommand, so the binary refuses it: {:?}",
        out.status
    );
    let left: Vec<PathBuf> = std::fs::read_dir(dir.path())
        .expect("read_dir")
        .map(|e| e.expect("entry").path())
        .collect();
    assert!(left.is_empty(), "CM8 1: no probe file is written: {left:?}");
}
