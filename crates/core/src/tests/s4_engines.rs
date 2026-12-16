//! S4 (`ARCHITECTURE.md`, "Strata as the second engine", (2)): under the data-root
//! redirect each engine has a config folder of its own.

use crate::bff_cfg;
use crate::engine::Engine;
use crate::paths;

/// S4.11: under the redirect Strata's folder is `<root>/strata-config`, beside
/// llama.cpp's `<root>/engine-config`, never the same folder.
pub(crate) fn s4_engine_config_dir_of_under_the_redirect_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    let llama = paths::engine_config_dir_of(Engine::LlamaCpp);
    let strata = paths::engine_config_dir_of(Engine::Strata);
    assert_eq!(
        llama,
        root.path().join("engine-config"),
        "llama.cpp keeps engine-config"
    );
    assert_eq!(
        strata,
        root.path().join("strata-config"),
        "Strata's folder is strata-config"
    );
}

/// S4.18: under the redirect each engine's version files are `<root>/versions/<package>`.
pub(crate) fn s4_versions_dir_of_under_the_redirect_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    let versions = root.path().join("versions");
    assert_eq!(
        bff_cfg::versions_dir_of(Engine::LlamaCpp),
        Some(versions.join("llama.cpp")),
        "llama.cpp's version files"
    );
    assert_eq!(
        bff_cfg::versions_dir_of(Engine::Strata),
        Some(versions.join("strata")),
        "Strata's version files"
    );
}
