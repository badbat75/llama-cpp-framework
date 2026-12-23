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

mod au5g_lint;
mod deps_lint;
mod lock_walk;
mod mod_readers;
// Not on Windows: `migration::run` reads the real login entry there.
#[cfg(not(windows))]
mod nb9d;
mod s7b_journal;
mod v3b;
mod v3c;

#[cfg(target_os = "linux")]
#[test]
fn migration_e2e() {
    // ── The 2.4 tree and login entry migrated (migration.rs) ─────────────
    isolated("tests::migration_e2e", crate::migration::migration_e2e);
}

#[test]
fn server_control_e2e() {
    // ── Starting and stopping through the manager (server_control.rs) ────
    isolated(
        "tests::server_control_e2e",
        crate::server_control::server_control_e2e,
    );
}

#[test]
fn config_seam_e2e() {
    // ── The configuration files through the seam (server_control.rs) ─────
    isolated(
        "tests::config_seam_e2e",
        crate::server_control::config_seam_e2e,
    );
}

/// AU5: the recorder's database is the one `bench run --db` set for the process.
#[test]
fn au5_work_path_follows_set_run_db() {
    // ── The run's database is the flag's path (bench/db.rs) ──────────────
    isolated(
        "tests::au5_work_path_follows_set_run_db",
        crate::bench::db::au5_tests::au5_work_path_follows_set_run_db,
    );
}

/// AU5 guard: `set_run_db` is set once per process; a second call panics in debug.
#[test]
fn au5g_set_run_db_twice_panics() {
    isolated(
        "tests::au5g_set_run_db_twice_panics",
        crate::bench::db::au5_tests::au5g_set_run_db_twice_panics,
    );
}

#[test]
fn model_profile_checks_every_backend_e2e() {
    // ── The model profile checks on every backend (model_profiles.rs) ──────────────────
    isolated(
        "tests::model_profile_checks_every_backend_e2e",
        crate::model_profiles::model_profile_checks_every_backend_e2e,
    );
}

#[test]
fn hf_keys_survive_a_save_e2e() {
    // ── A Hugging Face model profile survives a save (model_profiles.rs) ──
    isolated(
        "tests::hf_keys_survive_a_save_e2e",
        crate::model_profiles::hf_keys_survive_a_save_e2e,
    );
}

#[test]
fn api_key_kept_e2e() {
    // ── A save after the manager withheld the API key ───────────────────
    isolated(
        "tests::api_key_kept_e2e",
        crate::server_control::api_key_kept_e2e,
    );
}

#[test]
fn sweep_config_e2e() {
    // ── The sweep reads the value to restore through the seam ────────────
    isolated(
        "tests::sweep_config_e2e",
        crate::bench::sweep::sweep_config_e2e,
    );
}

/// IP7f review 5: a settings save (the configurator's and `pai`'s share
/// `settings::save`) keeps a key it does not know, `ImportedDisabled`, the
/// import's marker: losing it brings the import back at every start.
#[test]
fn settings_save_keeps_the_import_marker_e2e() {
    isolated("tests::settings_save_keeps_the_import_marker_e2e", || {
        let dir = tempfile::tempdir().expect("tempdir");
        pai_core::paths::redirect_for_tests(dir.path());
        let path = crate::paths::settings_ini();
        crate::settings::save(&crate::settings::Settings::default()).expect("first save");
        pai_core::ini::replace_key(&path, "Settings", "ImportedDisabled", "abc123")
            .expect("marker");
        let mut cfg = crate::settings::load();
        cfg.log_rotate = !cfg.log_rotate;
        crate::settings::save(&cfg).expect("second save");
        assert_eq!(
            pai_core::ini::read_section(&path, "Settings")
                .get("ImportedDisabled")
                .map(String::as_str),
            Some("abc123"),
            "the save dropped the marker"
        );
    });
}

#[test]
fn config_import_e2e() {
    // ── The per-user config handed to the manager (migration.rs) ─────────
    isolated(
        "tests::config_import_e2e",
        crate::migration::config_import_e2e,
    );
}

#[test]
fn restore_reads_the_instance_state_dir_e2e() {
    // ── The restore reads the instance's state folder (slot_state.rs) ────
    isolated(
        "tests::restore_reads_the_instance_state_dir_e2e",
        crate::slot_state::restore_reads_the_instance_state_dir_e2e,
    );
}

#[test]
fn sweep_checks_values_with_the_save_e2e() {
    // ── The sweep's up-front check runs the save's checks (bench/sweep.rs)
    isolated(
        "tests::sweep_checks_values_with_the_save_e2e",
        crate::bench::sweep::sweep_checks_values_with_the_save_e2e,
    );
}

#[test]
fn the_log_is_the_journal_on_linux_and_the_services_file_on_windows() {
    isolated(
        "tests::the_log_is_the_journal_on_linux_and_the_services_file_on_windows",
        crate::tests::s7b_journal::the_log_is_the_journal_on_linux_and_the_services_file_on_windows_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn the_log_is_the_journal_on_linux() {
    isolated(
        "tests::the_log_is_the_journal_on_linux",
        crate::tests::s7b_journal::the_log_is_the_journal_on_linux_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn the_manager_reads_the_log_from_the_units_journal_without_a_call() {
    isolated(
        "tests::the_manager_reads_the_log_from_the_units_journal_without_a_call",
        crate::tests::s7b_journal::the_manager_reads_the_log_from_the_units_journal_without_a_call_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn v3a_the_journal_unit_is_the_given_instances() {
    isolated(
        "tests::v3a_the_journal_unit_is_the_given_instances",
        crate::tests::s7b_journal::v3a_the_journal_unit_is_the_given_instances_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s7b_pai_7_an_invalid_id_is_refused_before_the_record_is_read() {
    isolated(
        "tests::s7b_pai_7_an_invalid_id_is_refused_before_the_record_is_read",
        crate::tests::s7b_journal::s7b_pai_7_an_invalid_id_is_refused_before_the_record_is_read_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s7b_pai_6_an_unreadable_strata_record_reads_nothing() {
    isolated(
        "tests::s7b_pai_6_an_unreadable_strata_record_reads_nothing",
        crate::tests::s7b_journal::s7b_pai_6_an_unreadable_strata_record_reads_nothing_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s7b_pai_4_a_strata_record_id_log_source_is_its_strata_unit() {
    isolated(
        "tests::s7b_pai_4_a_strata_record_id_log_source_is_its_strata_unit",
        crate::tests::s7b_journal::s7b_pai_4_a_strata_record_id_log_source_is_its_strata_unit_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s7b_pai_5_an_id_outside_strata_record_log_source_is_llama_cpp_unit() {
    isolated(
        "tests::s7b_pai_5_an_id_outside_strata_record_log_source_is_llama_cpp_unit",
        crate::tests::s7b_journal::s7b_pai_5_an_id_outside_strata_record_log_source_is_llama_cpp_unit_e2e,
    );
}

#[test]
fn v3b_restore_reads_the_chosen_instance_state_dir() {
    isolated(
        "tests::v3b_restore_reads_the_chosen_instance_state_dir",
        crate::tests::v3b::v3b_restore_reads_the_chosen_instance_state_dir,
    );
}

#[test]
fn v3b_save_reaches_the_chosen_instances_port() {
    isolated(
        "tests::v3b_save_reaches_the_chosen_instances_port",
        crate::tests::v3b::v3b_save_reaches_the_chosen_instances_port,
    );
}

#[test]
fn v3b_restore_reaches_the_chosen_instances_port() {
    isolated(
        "tests::v3b_restore_reaches_the_chosen_instances_port",
        crate::tests::v3b::v3b_restore_reaches_the_chosen_instances_port,
    );
}

#[test]
fn v3b_reach_port_direct_reads_the_config() {
    isolated(
        "tests::v3b_reach_port_direct_reads_the_config",
        crate::tests::v3b::v3b_reach_port_direct_reads_the_config,
    );
}

#[test]
#[cfg(target_os = "linux")]
fn v3c_save_dials_the_record_hostname() {
    isolated(
        "tests::v3c_save_dials_the_record_hostname",
        crate::tests::v3c::v3c_save_dials_the_record_hostname,
    );
}

#[test]
#[cfg(target_os = "linux")]
fn v3c_direct_save_dials_the_server_ini_hostname() {
    isolated(
        "tests::v3c_direct_save_dials_the_server_ini_hostname",
        crate::tests::v3c::v3c_direct_save_dials_the_server_ini_hostname,
    );
}

#[test]
#[cfg(target_os = "linux")]
fn v3c_restore_dials_the_record_hostname() {
    isolated(
        "tests::v3c_restore_dials_the_record_hostname",
        crate::tests::v3c::v3c_restore_dials_the_record_hostname,
    );
}

#[test]
fn served_name_the_entrys_name_is_sent() {
    isolated(
        "tests::served_name_the_entrys_name_is_sent",
        crate::bench::exec::served_name_tests::the_entrys_name_is_sent_phase,
    );
}

#[cfg(unix)]
#[test]
fn a_sweep_that_records_nothing_touches_no_campaign() {
    let name = "tests::a_sweep_that_records_nothing_touches_no_campaign";
    isolated(name, || {
        crate::bench::exec::served_name_tests::a_sweep_that_records_nothing_touches_no_campaign(
            name,
        )
    });
}

#[test]
fn an_unreadable_model_is_told_before_measuring() {
    isolated(
        "tests::an_unreadable_model_is_told_before_measuring",
        crate::bench::exec::served_name_tests::an_unreadable_model_is_told_before_measuring_phase,
    );
}

#[test]
fn served_name_no_entry_name_sends_the_profiles_name() {
    isolated(
        "tests::served_name_no_entry_name_sends_the_profiles_name",
        crate::bench::exec::served_name_tests::no_entry_name_sends_the_profiles_name_phase,
    );
}

#[test]
fn served_name_the_first_shadow_switched_on_names_the_model() {
    isolated(
        "tests::served_name_the_first_shadow_switched_on_names_the_model",
        crate::bench::exec::served_name_tests::the_first_shadow_switched_on_names_the_model_phase,
    );
}

#[test]
fn served_name_concurrent_requests_and_props_use_the_served_name() {
    isolated(
        "tests::served_name_concurrent_requests_and_props_use_the_served_name",
        crate::bench::exec::served_name_tests::concurrent_requests_and_props_use_the_served_name_phase,
    );
}

#[test]
fn served_name_memory_is_read_off_the_served_names_load() {
    isolated(
        "tests::served_name_memory_is_read_off_the_served_names_load",
        crate::bench::exec::served_name_tests::memory_is_read_off_the_served_names_load_phase,
    );
}

#[test]
fn run_params_hold_the_measured_instances_entry() {
    isolated(
        "tests::run_params_hold_the_measured_instances_entry",
        crate::bench::exec::served_name_tests::the_entrys_keys_are_recorded_phase,
    );
}

#[test]
fn run_gpus_follow_the_entrys_device() {
    isolated(
        "tests::run_gpus_follow_the_entrys_device",
        crate::bench::exec::served_name_tests::the_entrys_device_is_the_runs_gpu_phase,
    );
}

#[test]
fn concurrent_run_of_several_shadows_is_sized_by_the_measured_entry() {
    isolated(
        "tests::concurrent_run_of_several_shadows_is_sized_by_the_measured_entry",
        crate::bench::exec::served_name_tests::several_shadows_size_the_run_by_the_measured_entry_phase,
    );
}

#[cfg(unix)]
#[test]
fn synthetic_bench_args_take_the_entrys_placement() {
    let name = "tests::synthetic_bench_args_take_the_entrys_placement";
    isolated(name, || {
        crate::bench::exec::served_name_tests::synthetic_argv_takes_the_entrys_placement(name)
    });
}

#[cfg(unix)]
#[test]
fn synthetic_run_records_the_measured_entry() {
    let name = "tests::synthetic_run_records_the_measured_entry";
    isolated(name, || {
        crate::bench::exec::served_name_tests::synthetic_run_records_the_entry(name)
    });
}

#[cfg(unix)]
#[test]
fn synthetic_bench_args_without_an_entry_are_the_sections() {
    let name = "tests::synthetic_bench_args_without_an_entry_are_the_sections";
    isolated(name, || {
        crate::bench::exec::served_name_tests::synthetic_argv_without_an_entry_is_the_sections(name)
    });
}
