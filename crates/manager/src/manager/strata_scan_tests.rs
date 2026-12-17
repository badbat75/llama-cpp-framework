//! The parent check of a scan's job folder (`ensure_parent`, S8d2 review): a component that is a
//! link or not a directory is refused in both modes; in production (`root_owned`) a component not
//! owned by root is refused; a group- or world-writable component is refused in both modes. These
//! are unit pins of the private function, reached as a child module of `strata_scan`. Each refusal
//! has a control path of the same shape that is accepted, so a refusal for the wrong reason (a
//! temp folder's own mode, say) cannot pass.

use super::ensure_parent;
use crate::manager::service::ManagerError;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// A temp folder at mode 0700. `tempfile` makes it with the process umask (002 here), so 0775,
/// and a group-writable component of a scan's parent is refused.
fn private_tempdir() -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))
        .expect("the temp folder at 0700");
    dir
}

/// The refusal's key and values `ensure_parent` answers, or None when it accepts the path.
fn refusal_of(parent: &Path, root_owned: bool) -> Option<(String, Vec<String>)> {
    match ensure_parent(parent, root_owned) {
        Ok(()) => None,
        Err(ManagerError::Invalid(refusal)) => Some((refusal.key.to_string(), refusal.values)),
        Err(_) => Some(("other-error".to_string(), Vec::new())),
    }
}

/// The refusal `ensure_parent` gives a parent it judges unsafe.
fn unsafe_refusal() -> Option<(String, Vec<String>)> {
    Some((
        "strata-scan-failed".to_string(),
        vec!["strata-scan-why-unsafe".to_string()],
    ))
}

/// S8d2 review (a): in production mode a folder the test user owns is refused as unsafe, and the
/// same folder is accepted when the owner check is off.
#[test]
fn review_a_a_folder_owned_by_another_account_is_refused_in_production_mode() {
    let dir = private_tempdir();
    let job = dir.path().join("job");
    assert_eq!(
        refusal_of(&job, false),
        None,
        "control: the path is accepted without the owner check"
    );
    assert_eq!(
        refusal_of(&job, true),
        unsafe_refusal(),
        "production mode refuses a parent the test user owns"
    );
}

/// S8d2 review (b): a group-writable component is refused as unsafe, though its owner checks pass;
/// a folder of the same shape with mode 0755 is accepted.
#[test]
fn review_b_a_group_writable_component_is_refused() {
    let dir = private_tempdir();
    let clean = dir.path().join("clean");
    let wide = dir.path().join("wide");
    std::fs::create_dir(&clean).expect("clean");
    std::fs::create_dir(&wide).expect("wide");
    std::fs::set_permissions(&clean, std::fs::Permissions::from_mode(0o755)).expect("0755");
    std::fs::set_permissions(&wide, std::fs::Permissions::from_mode(0o775)).expect("0775");
    assert_eq!(
        refusal_of(&clean.join("job"), false),
        None,
        "control: a 0755 component is accepted"
    );
    assert_eq!(
        refusal_of(&wide.join("job"), false),
        unsafe_refusal(),
        "a group-writable component is refused in both modes"
    );
}
