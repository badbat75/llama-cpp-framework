//! Cross-cutting tests of the crate.
//!
//! The phases that redirect the data tree (`paths::redirect_for_tests`, which
//! sets the process-wide `PRIVATE_AI_DATA_ROOT` and never restores it) each run
//! through `pai_core::isolated::isolated` (ARCHITECTURE.md "Isolated data-root
//! tests (TS2)"): the `#[test]` re-runs itself in a child process of this test
//! binary, the child redirects the data root to a temp dir of its own and runs
//! the phase there, and the parent fails unless the child passed. libtest runs
//! the parents in parallel, so each phase runs alone, in its own process, under
//! a data root of its own, and a phase that needs a file reads one its own
//! setup wrote. The path `isolated` is given is the path libtest names the test
//! by, so it is `tests::<name>` here. Unit tests elsewhere must not touch
//! `paths::` (or anything that resolves the config dir): cargo runs them on
//! parallel threads beside these tests, and the redirect of a phase's child is
//! process-wide.
use pai_core::isolated::isolated;

mod deps_lint;
// The `model-profile` phases, run as isolated tests below.
mod model_profile;
mod split_lint;

/// The text scan of the stop worker (`crates/app/src/tests/gate_lint.rs`),
/// shared with `pai-app`, used by `cli.rs`'s lint of `snapshot_before_stop`.
#[path = "../../../app/src/tests/gate_lint.rs"]
pub(crate) mod gate_lint;

#[test]
fn cli_control_e2e() {
    // ── The `control` commands on the manager backend (cli.rs) ───────────
    isolated("tests::cli_control_e2e", crate::cli::cli_control_e2e);
}

#[test]
fn cli_config_e2e() {
    // ── `server set` and `model-profile enable` through the seam (cli.rs) ─
    isolated("tests::cli_config_e2e", crate::cli::cli_config_e2e);
}

#[test]
fn cli_server_checks_e2e() {
    // ── `server set` refuses what the Server tab refuses (cli.rs) ────────
    isolated(
        "tests::cli_server_checks_e2e",
        crate::cli::cli_server_checks_e2e,
    );
}

#[test]
fn cli_import_e2e() {
    // ── The per-user config handed to the manager (cli.rs) ───────────────
    isolated("tests::cli_import_e2e", crate::cli::cli_import_e2e);
}

#[test]
fn cli_server_profile_e2e() {
    // ── The server file is the profile the record names (cli.rs) ─────────
    isolated(
        "tests::cli_server_profile_e2e",
        crate::cli::cli_server_profile_e2e,
    );
}

#[test]
fn model_profile_commands_e2e() {
    // ── `model-profile delete|disable|enable` on the test backend ────────
    isolated(
        "tests::model_profile_commands_e2e",
        model_profile::model_profile_commands_e2e,
    );
}

#[test]
fn model_profile_delete_files_e2e() {
    // ── `model-profile delete --delete-files` on disk (cli.rs, linked_files)
    isolated(
        "tests::model_profile_delete_files_e2e",
        model_profile::model_profile_delete_files_e2e,
    );
}

/// The stale start-at-login entry, in the autostart directory of the running
/// user (login.rs). Isolated: the phase names the entry with `XDG_CONFIG_HOME`,
/// and that variable is process-wide, as the data root is. The Windows Run
/// value needs no phase: it is a registry value, and its decision is unit
/// tested through the seam.
#[cfg(target_os = "linux")]
#[test]
fn login_entries_e2e() {
    // ── The autostart entry naming the configurator goes at each start ────
    isolated("tests::login_entries_e2e", crate::login::login_entries_e2e);
}

#[test]
fn web_open_e2e() {
    // ── `pai web` opens the address of the framework's bff.ini (this phase
    // writes the `Listen` form) (web.rs)
    isolated("tests::web_open_e2e", crate::web::web_open_e2e);
}

// V3b: `pai --instance` (instance_flag.rs), each phase isolated.
mod instance_flag;

#[test]
fn v3b_start_reaches_the_given_instance() {
    isolated(
        "tests::v3b_start_reaches_the_given_instance",
        instance_flag::v3b_start_reaches_the_given_instance,
    );
}

#[test]
fn v3b_the_choice_ends_with_its_command() {
    isolated(
        "tests::v3b_the_choice_ends_with_its_command",
        instance_flag::v3b_the_choice_ends_with_its_command,
    );
}

#[test]
fn v3b_show_reads_the_chosen_instances_profile() {
    isolated(
        "tests::v3b_show_reads_the_chosen_instances_profile",
        instance_flag::v3b_show_reads_the_chosen_instances_profile,
    );
}

#[test]
fn v3b_an_ambiguous_name_fails_with_nothing_done() {
    isolated(
        "tests::v3b_an_ambiguous_name_fails_with_nothing_done",
        instance_flag::v3b_an_ambiguous_name_fails_with_nothing_done,
    );
}

#[test]
fn v3b_no_flag_with_two_and_no_default_asks() {
    isolated(
        "tests::v3b_no_flag_with_two_and_no_default_asks",
        instance_flag::v3b_no_flag_with_two_and_no_default_asks,
    );
}

#[test]
fn v3b_given_name_with_no_record_fails_with_nothing_done() {
    isolated(
        "tests::v3b_given_name_with_no_record_fails_with_nothing_done",
        instance_flag::v3b_given_name_with_no_record_fails_with_nothing_done,
    );
}

#[test]
fn v3b_direct_backend_refuses_the_flag() {
    isolated(
        "tests::v3b_direct_backend_refuses_the_flag",
        instance_flag::v3b_direct_backend_refuses_the_flag,
    );
}

#[test]
fn v3b_pool_commands_make_no_instances_call() {
    isolated(
        "tests::v3b_pool_commands_make_no_instances_call",
        instance_flag::v3b_pool_commands_make_no_instances_call,
    );
}

#[test]
fn p26_3_direct_delete_files_stays_local_e2e() {
    // ── PLAN 26 guard: the direct backend keeps the local file delete (cli.rs)
    isolated(
        "tests::p26_3_direct_delete_files_stays_local_e2e",
        model_profile::p26_3_direct_delete_files_stays_local_e2e,
    );
}
