//! S6a (`ARCHITECTURE.md`, "S6 decisions" 1 and 2): Strata's install root and its runtime render
//! paths under the data-root redirect.

use crate::paths;
use std::path::PathBuf;

/// S6a.1: under the redirect Strata's install root is `<root>/opt-strata`.
pub(crate) fn s6a_strata_install_dir_under_the_redirect_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    assert_eq!(
        paths::strata_install_dir(),
        Some(root.path().join("opt-strata")),
        "S6a: the install root under the redirect"
    );
}

/// S6a.2: under the redirect the run config of instance `<id>` is `<root>/strata-run/<id>/run@<id>.json`.
pub(crate) fn s6a_strata_run_config_under_the_redirect_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    let want: PathBuf = root
        .path()
        .join("strata-run")
        .join("aaaaaaaa")
        .join("run@aaaaaaaa.json");
    assert_eq!(
        paths::strata_run_config("aaaaaaaa"),
        want,
        "S6a: the run config path"
    );
}
