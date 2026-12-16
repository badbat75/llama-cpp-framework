//! S7b (`ARCHITECTURE.md`, "Strata as the second engine", Logs): the observer's instance log
//! reads the journal of the unit the engine of the id names. Each phase redirects the data
//! root, so each runs through `isolated` (the `#[test]`s of `mod.rs`).

use crate::observer::{tail_argv, Log, ObserverError};

const ID: &str = "a1b2c3d4";

fn strata_record_dir() -> std::path::PathBuf {
    crate::paths::engine_config_dir_of(pai_core::engine::Engine::Strata)
}

/// S7b.5: the tail of an instance Strata's record holds reads `strata@<id>.service`.
pub(crate) fn s7b_5_tail_of_a_strata_instance_reads_its_unit_e2e() {
    let _root = fresh_root();
    let dir = strata_record_dir();
    std::fs::create_dir_all(&dir).expect("strata config dir");
    std::fs::write(dir.join("instances.ini"), format!("[{ID}]\nPort = 8580\n"))
        .expect("strata record");
    let argv = tail_argv(&Log::Instance(ID.into()), 5).expect("a valid id is served");
    assert_eq!(argv[1], format!("strata@{ID}.service"), "{argv:?}");
}

/// S7b.6: the tail of an id no record holds reads `llama.cpp@<id>.service` (a guard: day one green).
pub(crate) fn s7b_6_tail_of_an_unrecorded_instance_reads_llama_cpp_unit_e2e() {
    let _root = fresh_root();
    let argv = tail_argv(&Log::Instance(ID.into()), 5).expect("a valid id is served");
    assert_eq!(argv[1], format!("llama.cpp@{ID}.service"), "{argv:?}");
}

/// S7b.7: an unreadable Strata record refuses the tail; the llama.cpp unit is never read.
pub(crate) fn s7b_7_unreadable_strata_record_refuses_the_tail_e2e() {
    let _root = fresh_root();
    let dir = strata_record_dir();
    std::fs::create_dir_all(dir.join("instances.ini")).expect("record as a directory");
    let answer = tail_argv(&Log::Instance(ID.into()), 5);
    assert!(
        matches!(answer, Err(ObserverError::Io(_))),
        "an unreadable record is an I/O refusal, got {answer:?}"
    );
}

fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}
