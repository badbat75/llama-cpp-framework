//! S7b (`ARCHITECTURE.md`, "Strata as the second engine"): the engine an instance id runs is
//! read from both records, llama.cpp's first on a clash (decision 1). Each phase redirects the data
//! root, so each runs through `isolated` (the `#[test]`s of `mod.rs`).

use crate::engine::{instance_engine, Engine};
use crate::paths;

const ID: &str = "a1b2c3d4";

/// A record of one section, the way the manager writes `instances.ini`.
fn record_of(id: &str) -> String {
    format!("[{id}]\nPort = 8580\n")
}

/// S7b.1: an id Strata's record holds runs on Strata.
pub(crate) fn s7b_1_an_id_in_strata_record_runs_on_strata_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    let dir = paths::engine_config_dir_of(Engine::Strata);
    std::fs::create_dir_all(&dir).expect("strata config dir");
    std::fs::write(dir.join("instances.ini"), record_of(ID)).expect("strata record");
    assert_eq!(
        instance_engine(ID).expect("a readable record answers"),
        Engine::Strata,
        "the id is in Strata's record"
    );
}

/// S7b.2: a Strata record that cannot be read is an error, never llama.cpp's answer.
pub(crate) fn s7b_2_an_unreadable_strata_record_is_an_error_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    let dir = paths::engine_config_dir_of(Engine::Strata);
    // A directory where the record file should be: reading it fails.
    std::fs::create_dir_all(dir.join("instances.ini")).expect("record as a directory");
    assert!(
        instance_engine(ID).is_err(),
        "an unreadable record is refused, not read as llama.cpp's"
    );
}

/// S7b.3: an id Strata's record does not hold runs on llama.cpp (a guard: day one green).
pub(crate) fn s7b_3_an_id_outside_strata_record_runs_on_llama_cpp_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    let dir = paths::engine_config_dir_of(Engine::Strata);
    std::fs::create_dir_all(&dir).expect("strata config dir");
    std::fs::write(dir.join("instances.ini"), record_of("ffff0000")).expect("strata record");
    assert_eq!(
        instance_engine(ID).expect("a readable record answers"),
        Engine::LlamaCpp,
        "the id is not in Strata's record"
    );
}

/// S7b.4: with no Strata record at all, every id runs on llama.cpp (a guard: day one green).
pub(crate) fn s7b_4_no_strata_record_runs_every_id_on_llama_cpp_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    assert_eq!(
        instance_engine(ID).expect("a missing record reads as empty"),
        Engine::LlamaCpp,
        "no Strata record, so llama.cpp"
    );
}

/// S7b.5 (red): an id both records hold is a clash, and a clash goes to llama.cpp (ARCHITECTURE.md,
/// "Strata as the second engine", (8) decision 1): llama.cpp's record wins, Strata's does not.
pub(crate) fn s7b_5_an_id_in_both_records_runs_on_llama_cpp_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    let strata = paths::engine_config_dir_of(Engine::Strata);
    std::fs::create_dir_all(&strata).expect("strata config dir");
    std::fs::write(strata.join("instances.ini"), record_of(ID)).expect("strata record");
    let llama = paths::engine_config_dir_of(Engine::LlamaCpp);
    std::fs::create_dir_all(&llama).expect("llama.cpp config dir");
    std::fs::write(llama.join("instances.ini"), record_of(ID)).expect("llama.cpp record");
    assert_eq!(
        instance_engine(ID).expect("a readable record answers"),
        Engine::LlamaCpp,
        "S7b.5: a clash goes to llama.cpp's record"
    );
}
