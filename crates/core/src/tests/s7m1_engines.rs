//! S7m1 (`ARCHITECTURE.md`, "Strata as the second engine", (8)): the engine a profile id belongs
//! to is read from its own folder, Strata's first only when llama.cpp's does not hold it. Each
//! phase redirects the data root, so each runs through `isolated` (the `#[test]`s of `mod.rs`).

use crate::engine::{instance_engine, instance_profile_engine, model_profile_engine, Engine};
use crate::paths;

const ID: &str = "a1b2c3d4";

/// One section of a pool file, the way the manager writes `models.ini` and
/// `instance-profiles.ini`.
fn pool_of(id: &str) -> String {
    format!("[{id}]\ndisplay-name = Swift\n")
}

/// Writes `text` as `file` in `dir`, creating `dir`.
fn write_in(dir: &std::path::Path, file: &str, text: &str) {
    std::fs::create_dir_all(dir).expect("config dir");
    std::fs::write(dir.join(file), text).expect("pool file");
}

/// S7m1.L1: a model profile id Strata's pool holds, and llama.cpp's does not, is Strata's.
pub(crate) fn s7m1_l1_a_model_profile_in_strata_pool_is_strata_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    write_in(
        &paths::engine_config_dir_of(Engine::Strata),
        "models.ini",
        &pool_of(ID),
    );
    assert_eq!(
        model_profile_engine(ID).expect("a readable pool answers"),
        Engine::Strata,
        "the id is in Strata's pool only"
    );
}

/// S7m1.L2: a model profile id both pools hold reads as llama.cpp's (the clash rule).
pub(crate) fn s7m1_l2_a_model_profile_in_both_pools_is_llama_cpp_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    write_in(&paths::engine_config_dir(), "models.ini", &pool_of(ID));
    write_in(
        &paths::engine_config_dir_of(Engine::Strata),
        "models.ini",
        &pool_of(ID),
    );
    assert_eq!(
        model_profile_engine(ID).expect("a readable pool answers"),
        Engine::LlamaCpp,
        "llama.cpp's folder wins a clash"
    );
}

/// S7m1.L3: with no pool file at all, a model profile id is llama.cpp's (a missing file reads as
/// empty, not as an error).
pub(crate) fn s7m1_l3_no_pool_file_reads_a_model_profile_as_llama_cpp_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    assert_eq!(
        model_profile_engine(ID).expect("a missing pool reads as empty"),
        Engine::LlamaCpp,
        "no pool holds the id, so llama.cpp"
    );
}

/// S7m1.L4: a Strata pool that cannot be read is an error, never llama.cpp's answer (the failure
/// path: a directory where the file should be).
pub(crate) fn s7m1_l4_an_unreadable_strata_pool_is_an_error_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    let pool = paths::engine_config_dir_of(Engine::Strata).join("models.ini");
    std::fs::create_dir_all(&pool).expect("pool as a directory");
    assert!(
        model_profile_engine(ID).is_err(),
        "an unreadable pool is refused, not read as llama.cpp's"
    );
}

/// S7m1.L5: an instance profile id Strata's pool holds, and llama.cpp's does not, is Strata's.
pub(crate) fn s7m1_l5_an_instance_profile_in_strata_pool_is_strata_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    write_in(
        &paths::engine_config_dir_of(Engine::Strata),
        "instance-profiles.ini",
        &pool_of(ID),
    );
    assert_eq!(
        instance_profile_engine(ID).expect("a readable pool answers"),
        Engine::Strata,
        "the profile is in Strata's instance profiles only"
    );
}

/// S7m1.L6: an instance profile id both pools hold reads as llama.cpp's (the clash rule).
pub(crate) fn s7m1_l6_an_instance_profile_in_both_pools_is_llama_cpp_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    write_in(
        &paths::engine_config_dir(),
        "instance-profiles.ini",
        &pool_of(ID),
    );
    write_in(
        &paths::engine_config_dir_of(Engine::Strata),
        "instance-profiles.ini",
        &pool_of(ID),
    );
    assert_eq!(
        instance_profile_engine(ID).expect("a readable pool answers"),
        Engine::LlamaCpp,
        "llama.cpp's folder wins a clash"
    );
}

/// S7m1.L7: a model profile id is matched in any letter case: Strata's pool holds `[0A1B2C3D]`,
/// the id asked is `0a1b2c3d`, and it is Strata's.
pub(crate) fn s7m1_l7_a_model_profile_id_matches_in_any_letter_case_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    write_in(
        &paths::engine_config_dir_of(Engine::Strata),
        "models.ini",
        &pool_of("0A1B2C3D"),
    );
    assert_eq!(
        model_profile_engine("0a1b2c3d").expect("a readable pool answers"),
        Engine::Strata,
        "the section matches the id in any letter case"
    );
}

/// S7m1.L8: an instance profile id is matched in any letter case: Strata's
/// `instance-profiles.ini` holds `[0A1B2C3D]`, the id asked is `0a1b2c3d`, and it is Strata's.
pub(crate) fn s7m1_l8_an_instance_profile_id_matches_in_any_letter_case_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    write_in(
        &paths::engine_config_dir_of(Engine::Strata),
        "instance-profiles.ini",
        &pool_of("0A1B2C3D"),
    );
    assert_eq!(
        instance_profile_engine("0a1b2c3d").expect("a readable pool answers"),
        Engine::Strata,
        "the section matches the id in any letter case"
    );
}

/// S7m1.L9: an instance id is matched in any letter case: Strata's record holds `[0A1B2C3D]`,
/// the id asked is `0a1b2c3d`, and it runs on Strata.
pub(crate) fn s7m1_l9_an_instance_id_matches_in_any_letter_case_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    write_in(
        &paths::engine_config_dir_of(Engine::Strata),
        "instances.ini",
        "[0A1B2C3D]\nPort = 8580\n",
    );
    assert_eq!(
        instance_engine("0a1b2c3d").expect("a readable record answers"),
        Engine::Strata,
        "the record section matches the id in any letter case"
    );
}

/// S7m1.L10: a llama.cpp pool that cannot be read is an error even when Strata's pool holds the
/// id: the llama.cpp folder is read first, never skipped.
pub(crate) fn s7m1_l10_an_unreadable_llama_cpp_pool_is_an_error_even_when_strata_holds_the_id_e2e()
{
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    write_in(
        &paths::engine_config_dir_of(Engine::Strata),
        "models.ini",
        &pool_of(ID),
    );
    let pool = paths::engine_config_dir().join("models.ini");
    std::fs::create_dir_all(&pool).expect("pool as a directory");
    assert!(
        model_profile_engine(ID).is_err(),
        "an unreadable llama.cpp pool is an error, not Strata's answer"
    );
}
