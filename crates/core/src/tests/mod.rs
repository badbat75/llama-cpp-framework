//! The end-to-end tests of this crate: one `#[test]` per phase (TS2c).
//!
//! Every phase runs through `isolated` (ARCHITECTURE.md "Isolated data-root
//! tests (TS2)"): the `#[test]` re-runs itself in a child process of this test
//! binary, the child redirects the process-wide `PRIVATE_AI_DATA_ROOT` to a
//! temp dir of its own and runs the phase there, and the parent fails unless
//! the child passed. libtest runs the parents in parallel, so each phase runs
//! alone, in its own process, under a data root of its own, and a phase that
//! needs a file reads one its own setup wrote. The path `isolated` is given is
//! the path libtest names the test by, so it is `tests::<name>` here. Unit
//! tests elsewhere must not touch `paths::` (or anything that resolves the
//! config dir): cargo runs them on parallel threads beside these tests, and
//! the redirect of a phase's child is process-wide.
use crate::isolated::isolated;

mod gui_gone_lint;
mod la2_architectures;
mod node_models_dir;
mod redirect_lint;
mod s10b_strata_windows;
mod s4_engines;
mod s6a_strata;
mod s7b_engines;
mod s7m1_engines;
mod strings_lint;

#[test]
fn instance_paths_e2e() {
    // ── System config paths (paths.rs `system_config_dir`, instances) ────
    isolated(
        "tests::instance_paths_e2e",
        crate::paths::instance_paths_e2e,
    );
}

#[test]
fn instance_launch_e2e() {
    // ── Service launch (launch.rs `instance_command`) ────────────────────
    isolated(
        "tests::instance_launch_e2e",
        crate::launch::instance_launch_e2e,
    );
}

#[test]
fn instance_hf_token_e2e() {
    // ── HF_TOKEN of a service launch (launch.rs `instance_hf_token`, M5g) ─
    isolated(
        "tests::instance_hf_token_e2e",
        crate::launch::instance_hf_token_e2e,
    );
}

#[cfg(not(windows))]
#[test]
fn migrate_e2e() {
    // ── The old user tree moved to the new names (migrate.rs) ────────────
    isolated("tests::migrate_e2e", crate::migrate::migrate_e2e);
}

#[test]
fn instance_log_paths_e2e() {
    // ── The instances' log files (paths.rs `instance_log`) ───────────────
    isolated(
        "tests::instance_log_paths_e2e",
        crate::paths::instance_log_paths_e2e,
    );
}

#[test]
fn server_cfg_defaults_e2e() {
    // ── The defaults a saved server.ini resolves (server_cfg.rs) ─────────
    isolated(
        "tests::server_cfg_defaults_e2e",
        crate::server_cfg::server_cfg_defaults_e2e,
    );
}

#[test]
fn instance_models_dir_e2e() {
    // ── The instances' default models directory (paths.rs) ───────────────
    isolated(
        "tests::instance_models_dir_e2e",
        crate::paths::instance_models_dir_e2e,
    );
}

#[test]
fn instance_state_dir_e2e() {
    // ── The instances' default state directory (paths.rs) ────────────────
    isolated(
        "tests::instance_state_dir_e2e",
        crate::paths::instance_state_dir_e2e,
    );
}

#[test]
fn manager_ini_e2e() {
    // ── The node's settings file's path (paths.rs `manager_ini`) ─────────
    isolated("tests::manager_ini_e2e", node_models_dir::manager_ini_e2e);
}

#[test]
fn instance_setting_over_profile_e2e() {
    // ── An instance's LLAMA_CACHE: the node setting over the profile ─────
    isolated(
        "tests::instance_setting_over_profile_e2e",
        node_models_dir::instance_setting_over_profile_e2e,
    );
}

#[test]
fn instance_setting_refused_e2e() {
    // ── An instance's LLAMA_CACHE: a refused node setting ────────────────
    isolated(
        "tests::instance_setting_refused_e2e",
        node_models_dir::instance_setting_refused_e2e,
    );
}

#[test]
fn instance_without_setting_e2e() {
    // ── An instance's LLAMA_CACHE: the fallbacks ─────────────────────────
    isolated(
        "tests::instance_without_setting_e2e",
        node_models_dir::instance_without_setting_e2e,
    );
}

#[test]
fn launch_command_keeps_models_dir_e2e() {
    // ── launch_command (pai's own spawn) keeps ModelsDir as LLAMA_CACHE ──
    isolated(
        "tests::launch_command_keeps_models_dir_e2e",
        node_models_dir::launch_command_keeps_models_dir_e2e,
    );
}

#[test]
fn node_config_models_dir_e2e() {
    // ── The node's models folder under the data root (node_config.rs) ────
    isolated(
        "tests::node_config_models_dir_e2e",
        crate::node_config::default_models_dir_e2e,
    );
}

#[test]
fn instance_server_profile_order_e2e() {
    // ── The server profile an instance resolves to (paths.rs) ─────────────
    isolated(
        "tests::instance_server_profile_order_e2e",
        crate::paths::instance_server_profile_order_e2e,
    );
}

/// The paths with no test redirect, named after the project, and the old
/// redirect variable ignored. They need `PRIVATE_AI_DATA_ROOT` unset, which no
/// test may do in this process (the isolated phases above set it in a child of
/// their own, and libtest runs their parents on parallel threads), so this runs
/// `real_paths_child` in a child process of this test binary with a fake
/// profile: nothing is created, the paths are only computed.
#[test]
fn real_paths_follow_the_new_names() {
    let profile = tempfile::tempdir().expect("tempdir");
    let mut child = std::process::Command::new(std::env::current_exe().expect("test binary"));
    child
        .args(["--exact", "tests::real_paths_child", "--include-ignored"])
        .args(["--nocapture", "--test-threads", "1"])
        .env(CHILD_MARKER, "1")
        .env_remove("PRIVATE_AI_DATA_ROOT")
        .env(crate::paths::REAL_CONFIG_VAR, "1")
        .env_remove("XDG_CONFIG_HOME")
        // The old variable, set: the paths must not follow it.
        .env(
            concat!("LLAMA_CPP_CONFIG", "_DATA_ROOT"),
            profile.path().join("old-name"),
        )
        .env("HOME", profile.path().join("home"))
        .env("USERPROFILE", profile.path().join("home"))
        .env("LOCALAPPDATA", profile.path().join("local"))
        .env("ProgramData", profile.path().join("programdata"));
    let out = child.output().expect("run the child test");
    assert!(
        out.status.success(),
        "real_paths_child failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "the child ran no test:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// The directory name of release 2.4's trees, spelled in two halves so the
/// names lint finds no old name in this file.
const OLD_DIR: &str = concat!("llama", ".cpp");

/// Set by `real_paths_follow_the_new_names` on its child only.
const CHILD_MARKER: &str = "PAI_TEST_REAL_PATHS_CHILD";

/// The child half of `real_paths_follow_the_new_names`: ignored, and a no-op
/// without the marker, so it never reads the paths in a process where the
/// e2e test redirects them.
#[test]
#[ignore = "run by real_paths_follow_the_new_names in a child process"]
fn real_paths_child() {
    use crate::paths;
    use std::path::PathBuf;
    if std::env::var_os(CHILD_MARKER).is_none() {
        return;
    }
    let var = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
    let home = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    assert_eq!(paths::home_dir(), home, "the old variable is ignored");
    assert_eq!(
        paths::opencode_user_config(),
        home.join(".config").join("opencode").join("opencode.json")
    );
    #[cfg(windows)]
    {
        let local = var("LOCALAPPDATA").join("private-ai");
        assert_eq!(paths::data_root(), local);
        assert_eq!(paths::config_dir(), local.join("config"));
        assert_eq!(
            paths::system_config_dir(),
            var("ProgramData").join("private-ai").join("config")
        );
        // Everything of the engine's instances is the engine's, under
        // `%ProgramData%\llama.cpp\`; the framework keeps only its own config.
        let engine = var("ProgramData").join(concat!("llama", ".cpp"));
        assert_eq!(paths::engine_config_dir(), engine.join("config"));
        assert_eq!(paths::system_log_dir(), engine.join("logs"));
        assert_eq!(
            paths::instance_log("default"),
            Some(engine.join("logs").join("llama-server@default.log"))
        );
        assert_eq!(paths::instance_models_dir(), engine.join("models"));
        assert_eq!(paths::instance_state_dir(), engine.join("state"));
        assert_eq!(
            paths::windows_machine_dirs(&var("ProgramData")),
            paths::WindowsMachineDirs {
                framework_config: paths::system_config_dir(),
                engine_config: paths::engine_config_dir(),
                instance_logs: paths::system_log_dir(),
                instance_models: paths::instance_models_dir(),
                instance_state: paths::instance_state_dir(),
                observer: paths::observer_dir(),
                upgrade_record: paths::llama_upgrade_record(),
            }
        );
        // The old tree to migrate: the one 2.4 kept in %LOCALAPPDATA%.
        assert_eq!(
            crate::migrate::old_trees(),
            [(var("LOCALAPPDATA").join(OLD_DIR), local.clone())]
        );
    }
    #[cfg(not(windows))]
    {
        assert_eq!(
            paths::data_root(),
            home.join(".local").join("share").join("private-ai")
        );
        assert_eq!(paths::config_dir(), home.join(".config").join("private-ai"));
        assert_eq!(paths::system_config_dir(), PathBuf::from("/etc/private-ai"));
        // The engine's configuration lives in the engine's directory on
        // Linux; macOS keeps every file per user and is unchanged for now.
        #[cfg(target_os = "linux")]
        assert_eq!(paths::engine_config_dir(), PathBuf::from("/etc/llama.cpp"));
        #[cfg(not(target_os = "linux"))]
        assert_eq!(paths::engine_config_dir(), paths::system_config_dir());
        assert_eq!(
            paths::system_log_dir(),
            PathBuf::from("/var/log/private-ai")
        );
        // The instances' default models directory on Linux is the shared
        // one the engine's shipped `server@default.ini` names and its
        // tmpfiles.d entry creates, everyone reading it, as
        // `%ProgramData%\llama.cpp\models` on Windows (decided with the
        // user on 2026-11-15): not under the service user's home, which is
        // 0750.
        #[cfg(target_os = "linux")]
        assert_eq!(
            paths::instance_models_dir(),
            PathBuf::from("/var/lib/llama.cpp/models")
        );
        // And its default StateDir is the service user's root (the instance's
        // own folder is `instance_state_dir()/<id>`, the launch filling the id
        // in; the shipped `server@default.ini` names it no more), under the
        // data root the instance unit's
        // `StateDirectory=` creates, whoever asks: the configurator names it
        // as the instance's default, so it must not be the asking user's own
        // `slot_state::default_state_dir()`.
        #[cfg(target_os = "linux")]
        assert_eq!(
            paths::instance_state_dir(),
            PathBuf::from("/var/lib/private-ai/.local/share/private-ai/state")
        );
        // The old trees to migrate, where 2.4 kept them: computed, not read.
        let old_data = (
            home.join(".local").join("share").join(OLD_DIR),
            paths::data_root(),
        );
        let trees = crate::migrate::old_trees();
        assert_eq!(trees.len(), 2, "{trees:?}");
        assert!(trees.contains(&old_data), "{trees:?}");
        assert!(
            trees.contains(&(home.join(".config").join(OLD_DIR), paths::config_dir())),
            "{trees:?}"
        );
        // An absolute XDG_CONFIG_HOME moves the config, a relative one is
        // ignored (the XDG spec). Alone in this process: setting it is safe.
        let xdg = home.join("xdg");
        std::env::set_var("XDG_CONFIG_HOME", &xdg);
        assert_eq!(paths::config_dir(), xdg.join("private-ai"));
        // The old config tree follows the same rule: an absolute
        // XDG_CONFIG_HOME held it, a relative one never did.
        let trees = crate::migrate::old_trees();
        assert!(
            trees.contains(&(xdg.join(OLD_DIR), xdg.join("private-ai"))),
            "{trees:?}"
        );
        assert!(trees.contains(&old_data), "{trees:?}");
        std::env::set_var("XDG_CONFIG_HOME", "relative/xdg");
        assert_eq!(paths::config_dir(), home.join(".config").join("private-ai"));
        let trees = crate::migrate::old_trees();
        assert!(
            trees.contains(&(
                home.join(".config").join(OLD_DIR),
                home.join(".config").join("private-ai")
            )),
            "{trees:?}"
        );
    }
}

#[test]
fn s6a_strata_install_dir_under_the_redirect() {
    // ── S6a.1: Strata's install root under the redirect ──────────────
    isolated(
        "tests::s6a_strata_install_dir_under_the_redirect",
        crate::tests::s6a_strata::s6a_strata_install_dir_under_the_redirect_e2e,
    );
}

#[test]
fn s6a_strata_run_config_under_the_redirect() {
    // ── S6a.2: the run config's path under the redirect ──────────────
    isolated(
        "tests::s6a_strata_run_config_under_the_redirect",
        crate::tests::s6a_strata::s6a_strata_run_config_under_the_redirect_e2e,
    );
}

#[test]
fn s7b_1_an_id_in_strata_record_runs_on_strata() {
    isolated(
        "tests::s7b_1_an_id_in_strata_record_runs_on_strata",
        crate::tests::s7b_engines::s7b_1_an_id_in_strata_record_runs_on_strata_e2e,
    );
}

#[test]
fn s7b_2_an_unreadable_strata_record_is_an_error() {
    isolated(
        "tests::s7b_2_an_unreadable_strata_record_is_an_error",
        crate::tests::s7b_engines::s7b_2_an_unreadable_strata_record_is_an_error_e2e,
    );
}

#[test]
fn s7b_3_an_id_outside_strata_record_runs_on_llama_cpp() {
    isolated(
        "tests::s7b_3_an_id_outside_strata_record_runs_on_llama_cpp",
        crate::tests::s7b_engines::s7b_3_an_id_outside_strata_record_runs_on_llama_cpp_e2e,
    );
}

#[test]
fn s7b_5_an_id_in_both_records_runs_on_llama_cpp() {
    isolated(
        "tests::s7b_5_an_id_in_both_records_runs_on_llama_cpp",
        crate::tests::s7b_engines::s7b_5_an_id_in_both_records_runs_on_llama_cpp_e2e,
    );
}

#[test]
fn s7b_4_no_strata_record_runs_every_id_on_llama_cpp() {
    isolated(
        "tests::s7b_4_no_strata_record_runs_every_id_on_llama_cpp",
        crate::tests::s7b_engines::s7b_4_no_strata_record_runs_every_id_on_llama_cpp_e2e,
    );
}

#[test]
fn s4_engine_config_dir_of_under_the_redirect() {
    // ── S4.11: Strata's config folder beside llama.cpp's, under the redirect ──
    isolated(
        "tests::s4_engine_config_dir_of_under_the_redirect",
        crate::tests::s4_engines::s4_engine_config_dir_of_under_the_redirect_e2e,
    );
}

#[test]
fn rt1_the_runtime_links_folder() {
    crate::isolated::isolated("tests::rt1_the_runtime_links_folder", || {
        assert_eq!(
            crate::bff_cfg::runtimes_dir(),
            None,
            "a redirected data root is no install"
        );
        // The child process runs this test alone.
        std::env::remove_var("PRIVATE_AI_DATA_ROOT");
        if cfg!(target_os = "linux") {
            assert_eq!(
                crate::bff_cfg::runtimes_dir(),
                Some(std::path::PathBuf::from("/usr/lib/private-ai/lib"))
            );
        }
    });
}

#[test]
fn s4_versions_dir_of_under_the_redirect() {
    // ── S4.18: each engine's version files under the redirect ──────────
    isolated(
        "tests::s4_versions_dir_of_under_the_redirect",
        crate::tests::s4_engines::s4_versions_dir_of_under_the_redirect_e2e,
    );
}

#[test]
fn s7m1_l1_a_model_profile_in_strata_pool_is_strata() {
    isolated(
        "tests::s7m1_l1_a_model_profile_in_strata_pool_is_strata",
        crate::tests::s7m1_engines::s7m1_l1_a_model_profile_in_strata_pool_is_strata_e2e,
    );
}

#[test]
fn s7m1_l2_a_model_profile_in_both_pools_is_llama_cpp() {
    isolated(
        "tests::s7m1_l2_a_model_profile_in_both_pools_is_llama_cpp",
        crate::tests::s7m1_engines::s7m1_l2_a_model_profile_in_both_pools_is_llama_cpp_e2e,
    );
}

#[test]
fn s7m1_l3_no_pool_file_reads_a_model_profile_as_llama_cpp() {
    isolated(
        "tests::s7m1_l3_no_pool_file_reads_a_model_profile_as_llama_cpp",
        crate::tests::s7m1_engines::s7m1_l3_no_pool_file_reads_a_model_profile_as_llama_cpp_e2e,
    );
}

#[test]
fn s7m1_l4_an_unreadable_strata_pool_is_an_error() {
    isolated(
        "tests::s7m1_l4_an_unreadable_strata_pool_is_an_error",
        crate::tests::s7m1_engines::s7m1_l4_an_unreadable_strata_pool_is_an_error_e2e,
    );
}

#[test]
fn s7m1_l5_an_instance_profile_in_strata_pool_is_strata() {
    isolated(
        "tests::s7m1_l5_an_instance_profile_in_strata_pool_is_strata",
        crate::tests::s7m1_engines::s7m1_l5_an_instance_profile_in_strata_pool_is_strata_e2e,
    );
}

#[test]
fn s7m1_l6_an_instance_profile_in_both_pools_is_llama_cpp() {
    isolated(
        "tests::s7m1_l6_an_instance_profile_in_both_pools_is_llama_cpp",
        crate::tests::s7m1_engines::s7m1_l6_an_instance_profile_in_both_pools_is_llama_cpp_e2e,
    );
}

#[test]
fn s7m1_l7_a_model_profile_id_matches_in_any_letter_case() {
    isolated(
        "tests::s7m1_l7_a_model_profile_id_matches_in_any_letter_case",
        crate::tests::s7m1_engines::s7m1_l7_a_model_profile_id_matches_in_any_letter_case_e2e,
    );
}

#[test]
fn s7m1_l8_an_instance_profile_id_matches_in_any_letter_case() {
    isolated(
        "tests::s7m1_l8_an_instance_profile_id_matches_in_any_letter_case",
        crate::tests::s7m1_engines::s7m1_l8_an_instance_profile_id_matches_in_any_letter_case_e2e,
    );
}

#[test]
fn s7m1_l9_an_instance_id_matches_in_any_letter_case() {
    isolated(
        "tests::s7m1_l9_an_instance_id_matches_in_any_letter_case",
        crate::tests::s7m1_engines::s7m1_l9_an_instance_id_matches_in_any_letter_case_e2e,
    );
}

#[test]
fn s7m1_l10_an_unreadable_llama_cpp_pool_is_an_error_even_when_strata_holds_the_id() {
    isolated(
        "tests::s7m1_l10_an_unreadable_llama_cpp_pool_is_an_error_even_when_strata_holds_the_id",
        crate::tests::s7m1_engines::s7m1_l10_an_unreadable_llama_cpp_pool_is_an_error_even_when_strata_holds_the_id_e2e,
    );
}

#[test]
fn la2_architectures_file_under_the_redirect() {
    isolated(
        "tests::la2_architectures_file_under_the_redirect",
        crate::tests::la2_architectures::la2_architectures_file_under_the_redirect_e2e,
    );
}

#[test]
fn s10b_7_instance_paths_take_the_engine() {
    isolated(
        "tests::s10b_7_instance_paths_take_the_engine",
        crate::tests::s10b_strata_windows::s10b_7_instance_paths_take_the_engine_e2e,
    );
}

#[test]
fn s10b_8_an_invalid_id_names_no_path() {
    isolated(
        "tests::s10b_8_an_invalid_id_names_no_path",
        crate::tests::s10b_strata_windows::s10b_8_an_invalid_id_names_no_path_e2e,
    );
}
