//! CM8 (`ARCHITECTURE.md`, "DW1 to DW7 and the dedup key"): the probe child
//! and its fail-closed paths are retired. What stays is the group list the
//! download, removal and adoption children share, pinned here, and the
//! retirement of the `probe-write` subcommand.

use super::*;

// ── The group list (pure) ────────────────────────────────────────────────────

#[test]
fn dw2_group_list_adds_render_and_video_to_the_account_groups() {
    let got: std::collections::BTreeSet<u32> =
        probe_group_list(1000, &[1000, 27], Some(110), Some(44))
            .into_iter()
            .collect();
    assert_eq!(
        got,
        std::collections::BTreeSet::from([1000, 27, 110, 44]),
        "the account's groups plus render and video"
    );
}

#[test]
fn dw2_group_list_leaves_out_a_render_or_video_group_that_is_missing() {
    let list = probe_group_list(1000, &[1000], None, Some(44));
    assert!(!list.is_empty());
    let got: std::collections::BTreeSet<u32> = list.into_iter().collect();
    assert_eq!(
        got,
        std::collections::BTreeSet::from([1000, 44]),
        "a missing render group adds nothing"
    );
}

#[test]
fn dw2_group_list_is_deduplicated() {
    let list = probe_group_list(1000, &[1000, 27, 27], Some(27), Some(44));
    let unique: std::collections::BTreeSet<u32> = list.iter().copied().collect();
    assert_eq!(list.len(), unique.len(), "no gid appears twice: {list:?}");
    assert_eq!(unique, std::collections::BTreeSet::from([1000, 27, 44]),);
}

#[test]
fn dw2_group_list_keeps_the_primary_gid_even_when_getgrouplist_omits_it() {
    // Assumption for the coder: the primary gid is always in the list.
    let got: std::collections::BTreeSet<u32> = probe_group_list(1000, &[], None, None)
        .into_iter()
        .collect();
    assert_eq!(got, std::collections::BTreeSet::from([1000]));
}

// ── The retired subcommand ───────────────────────────────────────────────────

#[test]
fn cm8_1_parse_refuses_probe_write_as_an_unknown_command() {
    let args = vec!["probe-write".to_string(), "/srv/a".to_string()];
    assert!(
        matches!(
            crate::manager::parse_args(&args),
            Err(crate::manager::ArgsError::UnknownCommand(ref c)) if c == "probe-write"
        ),
        "CM8 1: probe-write is no subcommand of the manager"
    );
}
