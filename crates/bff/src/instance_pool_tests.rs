//! The profile revision covers a Shadow's `same-as` and `display-name`: the
//! page's save compares it, so a change to either must move it.

use super::*;

const BASE: &str = "[default]\nServerProfile = default\n\n\
                    [default/3f9a2c1e]\nsame-as = alpha\ndisplay-name = Qwen4\ndevice = cuda0\n";

/// `sh1` criterion (bff revision): a Shadow whose only change is its `same-as`
/// moves the profile's revision.
#[test]
fn a_shadows_same_as_change_moves_the_profile_revision() {
    let moved = BASE.replace("same-as = alpha", "same-as = beta");
    assert_ne!(
        revision(BASE, "default"),
        revision(&moved, "default"),
        "the profile revision does not move when a Shadow's same-as changes"
    );
}

/// `sh1` criterion (bff revision): a Shadow whose only change is its
/// `display-name` moves the profile's revision.
#[test]
fn a_shadows_display_name_change_moves_the_profile_revision() {
    let moved = BASE.replace("display-name = Qwen4", "display-name = Other");
    assert_ne!(
        revision(BASE, "default"),
        revision(&moved, "default"),
        "the profile revision does not move when a Shadow's display-name changes"
    );
}
