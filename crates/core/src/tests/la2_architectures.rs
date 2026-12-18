//! LA2: where the installed llama.cpp's architecture list lives, under the data-root redirect.

use crate::paths;

/// LA2.1: under the redirect the list is `<root>/llama-share/architectures.txt`, as the Strata
/// install root is `<root>/opt-strata`; asking creates nothing.
pub(crate) fn la2_architectures_file_under_the_redirect_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(root.path());
    let want = root.path().join("llama-share").join("architectures.txt");
    assert_eq!(paths::llama_architectures_file(), Some(want.clone()));
    assert!(!want.exists(), "asking creates nothing");
}
