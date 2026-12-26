//! The end-to-end tests of this crate: one `#[test]` per phase (TS2b).
//!
//! Every phase runs through `pai_core::isolated::isolated` (ARCHITECTURE.md
//! "Isolated data-root tests (TS2)"): the `#[test]` re-runs itself in a child
//! process of this test binary, the child redirects the process-wide
//! `PRIVATE_AI_DATA_ROOT` to a temp dir of its own and runs the phase there,
//! and the parent fails unless the child passed. libtest runs the parents in
//! parallel, so each phase runs alone, in its own process, under a data root
//! of its own, and a phase that needs a file reads one its own setup wrote.
//! The path `isolated` is given is the path libtest names the test by, so it
//! is `tests::<name>` here. Unit tests elsewhere must not touch `paths::` (or
//! anything that resolves the config dir): cargo runs them on parallel threads
//! beside these tests, and the redirect of a phase's child is process-wide.
use pai_core::isolated::isolated;

/// Puts in `backend` (`<install>/hip`) the file that marks a Strata engine as
/// installed on this OS (`strata_installed_backends_for`).
pub(crate) fn mark_strata_backend(backend: &std::path::Path) {
    let marker = backend.join(if cfg!(windows) {
        "terminal/current/python/python.exe"
    } else {
        "bin/strata"
    });
    std::fs::create_dir_all(marker.parent().expect("a folder")).expect("the marker's folder");
    std::fs::write(marker, "").expect("the marker");
}

// pai-core's D-Bus client against the interface (Linux only).
#[cfg(target_os = "linux")]
mod dbus_client;
// pai-core's stream client against the stream server (the named pipe's
// protocol), joined by a Unix socket pair.
#[cfg(unix)]
mod pipe_client;
// The Windows service plan against the instance record. It runs on every OS:
// the plan is one of windows.rs' OS-neutral decisions.
mod windows_sync;
// The GPU probe of the engine (manager/service.rs `ProbedGpus`). Its tests
// name the exe themselves and touch no `paths::`, so they run beside the
// isolated phases below; the ones that write a shell script are `#[cfg(unix)]`.
mod gpu_probe;
// The Vulkan child of slice AN2 (manager/service.rs `VulkanProbe`). Same
// shape: the exe is a script the test names, no `paths::`, scripts `#[cfg(unix)]`.
mod vulkan_probe;
// The Vulkan child's extension and version plan (manager/vulkan_child.rs
// `chain_plan`): a pure decision, no loader opened, so it runs on every OS.
mod vulkan_chain;
// The node's own info of slice AN3 (manager/service.rs `node_info`): its gate
// and its document, every figure from a fake seam. No `paths::`, so these plain
// `#[test]`s run beside the isolated phases below.
mod node_info;
// GT5a's Windows rule (ARCHITECTURE.md "ROCm instances load models with
// `load-mode = none`"): a text check of the production sources, so it runs on
// every OS and touches no `paths::`.
mod gt5a_windows_gate;
// IP4f (ARCHITECTURE.md "Instance profiles", slice IP4 part f): the retirement
// of the assignment record and of the two verbs that wrote it, pinned as a
// text check of the production sources. Plain, like `gt5a_windows_gate`'s.
mod assignments_lint;
// IP3b (ARCHITECTURE.md "Instance profiles", slice IP3 part b): the entry-key
// save, the verbs that answer the running instances, `CreateModelProfile` into
// `models.ini` with the stay keys only, and the retirement of the assignment
// record. Every phase redirects the data root, so each runs as an isolated
// test below.
mod instance_profile_entries;
// CM3 (ARCHITECTURE.md "An instance serves only its own model profiles"): the
// download verbs against a fake child. Every phase redirects the data root, so
// each runs as an isolated test at the end of this file.
mod cm3_download;

// CM3b (ARCHITECTURE.md "An instance serves only its own model profiles"): the linked-files
// read and the delete with its files, against a fake removal child. Every phase redirects the data
// root, so each runs as an isolated test at the end of this file.
mod cm3b_remove;

// PLE1 phases (see ple1_files.rs).
mod ple1_files;

// S8d8 phases (see cm3b_remove.rs, "S8d8").

#[test]
#[cfg(not(windows))]
fn s8d8_1_an_unreadable_strata_pool_refuses_and_removes_nothing() {
    isolated(
        "tests::s8d8_1_an_unreadable_strata_pool_refuses_and_removes_nothing",
        cm3b_remove::s8d8_1_an_unreadable_strata_pool_refuses_and_removes_nothing,
    );
}

#[test]
#[cfg(not(windows))]
fn s8d8_2_a_strata_named_shard_and_projector_are_kept_and_the_rest_removed() {
    isolated(
        "tests::s8d8_2_a_strata_named_shard_and_projector_are_kept_and_the_rest_removed",
        cm3b_remove::s8d8_2_a_strata_named_shard_and_projector_are_kept_and_the_rest_removed,
    );
}

#[test]
#[cfg(not(windows))]
fn s8d8_3_a_strata_name_under_any_key_is_kept_and_never_refuses() {
    isolated(
        "tests::s8d8_3_a_strata_name_under_any_key_is_kept_and_never_refuses",
        cm3b_remove::s8d8_3_a_strata_name_under_any_key_is_kept_and_never_refuses,
    );
}

#[test]
#[cfg(not(windows))]
fn s8d8_4_a_strata_name_does_not_lift_the_assigned_refusal() {
    isolated(
        "tests::s8d8_4_a_strata_name_does_not_lift_the_assigned_refusal",
        cm3b_remove::s8d8_4_a_strata_name_does_not_lift_the_assigned_refusal,
    );
}

#[test]
#[cfg(not(windows))]
fn s8d8_5_without_a_strata_pool_every_shard_is_removed_and_kept_is_empty() {
    isolated(
        "tests::s8d8_5_without_a_strata_pool_every_shard_is_removed_and_kept_is_empty",
        cm3b_remove::s8d8_5_without_a_strata_pool_every_shard_is_removed_and_kept_is_empty,
    );
}

#[test]
#[cfg(not(windows))]
fn s8d8_6_a_strata_named_file_outside_the_subfolders_is_kept_not_outside() {
    isolated(
        "tests::s8d8_6_a_strata_named_file_outside_the_subfolders_is_kept_not_outside",
        cm3b_remove::s8d8_6_a_strata_named_file_outside_the_subfolders_is_kept_not_outside,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s8d8_wire_dbus_kept() {
    isolated("tests::s8d8_wire_dbus_kept", cm3_wire::s8d8_wire_dbus_kept);
}

#[cfg(unix)]
#[test]
fn s8d8_wire_pipe_kept() {
    isolated("tests::s8d8_wire_pipe_kept", cm3_wire::s8d8_wire_pipe_kept);
}

#[test]
#[cfg(not(windows))]
fn s8d8_7_every_strata_file_key_keeps_the_file() {
    isolated(
        "tests::s8d8_7_every_strata_file_key_keeps_the_file",
        cm3b_remove::s8d8_7_every_strata_file_key_keeps_the_file,
    );
}

#[test]
#[cfg(not(windows))]
fn s8d8_8_a_strata_symlink_to_the_file_keeps_it() {
    isolated(
        "tests::s8d8_8_a_strata_symlink_to_the_file_keeps_it",
        cm3b_remove::s8d8_8_a_strata_symlink_to_the_file_keeps_it,
    );
}

#[test]
#[cfg(not(windows))]
fn s8d8_9_a_llama_symlink_to_a_strata_named_file_keeps_it() {
    isolated(
        "tests::s8d8_9_a_llama_symlink_to_a_strata_named_file_keeps_it",
        cm3b_remove::s8d8_9_a_llama_symlink_to_a_strata_named_file_keeps_it,
    );
}

// CM3 and CM3b wiring (ARCHITECTURE.md "An instance serves only its own model profiles", decision 8):
// the download and linked-files verbs over D-Bus, the stream and pai-core's two clients. Every phase
// redirects the data root and runs as an isolated test at the end of this file.
mod cm3_wire;

// CM5 (ARCHITECTURE.md "An instance serves only its own model profiles", decision 7): the
// cache adoption at the start and before a Start. The fixture is shared with `manager::adopt`'s
// unit tests; every phase redirects the data root and runs as an isolated test at the end of this file.
pub(crate) mod cm5_adopt;

// CM4 (ARCHITECTURE.md "An instance serves only its own model profiles", decision 6): no download
// key in a model profile write, on the create, the save and the entry save. The phase runs as an
// isolated test at the end of this file.
pub(crate) mod cm4_download_keys;

// K1 (ARCHITECTURE.md "(11) The projector and the draft from the main model's repo", (b)):
// the manager binds `mmproj-url` to its derived `mmproj` on both model profile write paths.
// The phase redirects the data root, so it runs as an isolated test below.
mod projector_binding;
// MT1 (ARCHITECTURE.md "Tags on model profiles"): the record's verbs, reads and prune.
mod model_tags;
// M5b (ARCHITECTURE.md "(9) M5"): the Hugging Face token's files and the four verbs
// that write and read them. The phases redirect the data root and run as isolated
// tests at the end of this file; the DACL pin is a plain text check.
mod hf_token;
// GW2a of the gateway: the manager's API key verbs (`manager/api_keys.rs`). The
// refusals are plain tests in the module; each phase that touches the record is
// registered below.
mod gw10a_turns;
mod gw2_api_keys;
mod gw2d_gateway_config;
mod gw6a_exclusive_group;
// S7a of the Strata engine (ARCHITECTURE.md "Strata as the second engine", (5)): the gateway's
// config carries each Strata instance. One isolated phase per test in `s7a_gateway_strata.rs`.
mod s7a_gateway_strata;
mod s7b_journal;
// SH11a: the launch line. One isolated phase per test.
mod sh11a_launch_line;
// SH7: the rows' engine version and settings. One isolated phase per test.
mod sh7_gateway_marks;
// S7m2 of the Strata engine (ARCHITECTURE.md "Strata as the second engine", (8)): the draws and
// the reads over both engines' folders. One isolated phase per test in `s7m2_strata_reads.rs`.
mod s7m2_strata_reads;
// S7m3 of the Strata engine (ARCHITECTURE.md "Strata as the second engine", (8)): the manager's
// writes of Strata's folder. One isolated phase per test in `s7m3_strata_writes.rs`.
mod s7m3_strata_writes;
// S7m4 of the Strata engine: the model profile verbs over Strata's pool. One isolated phase per
// test in `s7m4_strata_model_profiles.rs`.
mod s7m4_strata_model_profiles;
// S7m5 of the Strata engine: the instance profile verbs follow the engine of their profile. One
// isolated phase per test in `s7m5_strata_instance_profiles.rs`.
mod s7m5_strata_instance_profiles;
// S7m6 of the Strata engine: the Shadow verbs follow the engine of their profile. One isolated
// phase per test in `s7m6_strata_shadow_verbs.rs`.
mod s7m6_strata_shadow_verbs;
// S8d2 of the Strata engine: `StrataScanAs` runs a fake `bin/strata scan` and answers its builds
// over both transports. One isolated phase per test in `s8d2_strata_scan.rs`.
#[cfg(unix)]
mod s8d2_strata_scan;
// S8d3 of the Strata engine: `StartStrataPrepareAs` and the prepare job. One isolated phase per
// test in `s8d3_strata_prepare.rs`.
#[cfg(unix)]
mod s8d3_strata_prepare;
// S8d4 of the Strata engine: the cancel of a running prepare and the discard of a Strata row. One
// isolated phase per test in `s8d4_strata_cancel.rs`.
#[cfg(unix)]
mod s8d4_strata_cancel;
// IA1 (ARCHITECTURE.md "Amendment: the instance profile switch judges the address it leaves"):
// the switch's judgment of the address the instance would have. One isolated phase per test.
mod ia1_switch_address;
// IA2 (ARCHITECTURE.md "Amendment: the instance profile switch judges the address it leaves"):
// the server switch's judgment for each instance that names the profile. One isolated phase per test.
mod ia2_profile_server_address;
// NS2: the manager's `NodeSettings` read and the `ComponentControl` seam.
mod ns2_node_settings;
// NS4: `SetNodeSetting` for `gateway.listen` and `node.engine-ports` (one isolated phase per test).
mod bl2_bind;
// BL5s (brief 66 section 0, P1 and P3): the settings rows carry the choice; one isolated phase per test.
mod bl3_instance_bind;
mod bl3b_readers;
mod bls4_failure;
// FW2: the firewall's rules of Strata's instances; one isolated phase per test.
mod fw2_strata_firewall;

// BLs4 (ARCHITECTURE.md, the BLs4 entry): the list reads no reason, one isolated phase in `bls4_failure.rs`.
#[test]
fn bls4_the_list_reads_one_status_per_row_no_run_and_no_reason() {
    isolated(
        "tests::bls4_the_list_reads_one_status_per_row_no_run_and_no_reason",
        crate::tests::bls4_failure::bls4_the_list_reads_one_status_per_row_no_run_and_no_reason,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn bls4_the_dbus_failure_as_form_answers_a_member() {
    isolated(
        "tests::bls4_the_dbus_failure_as_form_answers_a_member",
        dbus_client::bls4_the_dbus_failure_as_form_answers_a_member,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn bls4_the_dbus_failure_from_a_desktop_is_not_authorized() {
    isolated(
        "tests::bls4_the_dbus_failure_from_a_desktop_is_not_authorized",
        dbus_client::bls4_the_dbus_failure_from_a_desktop_is_not_authorized,
    );
}
mod bl5s_settings_rows;
// BL5u (brief 66 section 0, P2): each instance row carries its urls; one isolated phase per test.
mod bl5u_instance_urls;
mod ns4_set_node_setting;
// GQ2b: the gateway's one setting `gateway` (one isolated phase per test in `gq2b_gateway_setting.rs`).
mod gq2b_gateway_setting;
// GQ2c: the `gateway` row of NodeSettings.
mod gq2c_gateway_row;
mod ns5a_web_listen;
// NS6a: `SetNodeSetting` for `node.models-dir` (one isolated phase per test in `ns6a_models_dir.rs`).
mod ns6a_models_dir;
// NS7a: `SetGatewayEnabled`'s manager verb over the component seam (plain tests: no data root).
mod ns7a_gateway_switch;
// NS2b: the systemd `ComponentControl` and the production wiring.
#[cfg(target_os = "linux")]
mod ns2b_components;
// IP3c (ARCHITECTURE.md "Convergence: idempotent apply, drift and the last good
// render"): the fit split judged per instance, the rendered pair as the last good
// state, the drift of a running instance, and the rows that report both. The rows
// are read over the stream, so this module is Unix, as `pipe_client` is.
#[cfg(unix)]
mod convergence;
mod rekey_instance_e2e;
// M7 (ARCHITECTURE.md "M7, the wire of the profiles"): the re-key wired into start_up.
mod rekey_wire_e2e;
// STEP 31 review (architect, afe791fd): the Shadow migration at the start, after its failures and with no models.ini.
mod shadow_start_e2e;
mod st2_session_idle;
// S6b (ARCHITECTURE.md "S6 decisions" 4): the Strata launch's command runs and its server reads ready.
#[cfg(unix)]
mod strata_launch_e2e;

#[test]
fn au1_tune_grant_e2e() {
    // AU1: the right `tune` is granted to its verbs only (service_tests.rs).
    isolated(
        "tests::au1_tune_grant_e2e",
        crate::manager::service::au1_tune_grant_e2e,
    );
}

#[test]
fn manager_e2e() {
    // ── Manager core (manager/service.rs `Manager`) ──────────────────────
    // Both seams are fakes.
    isolated("tests::manager_e2e", crate::manager::service::manager_e2e);
}

#[test]
fn manager_instance_files_e2e() {
    // ── Manager core: the instance files hold a secret ──────────────────
    isolated(
        "tests::manager_instance_files_e2e",
        crate::manager::service::manager_instance_files_e2e,
    );
}

#[test]
fn manager_withholds_api_key_e2e() {
    // ── Manager core: the API key withheld from a reader without configure
    isolated(
        "tests::manager_withholds_api_key_e2e",
        crate::manager::service::manager_withholds_api_key_e2e,
    );
}

#[test]
fn manager_keeps_api_key_e2e() {
    // ── Manager core: a write that keeps the API key ────────────────────
    isolated(
        "tests::manager_keeps_api_key_e2e",
        crate::manager::service::manager_keeps_api_key_e2e,
    );
}

#[test]
fn manager_engine_dir_e2e() {
    // ── Manager core: the instance files are the engine's ───────────────
    isolated(
        "tests::manager_engine_dir_e2e",
        crate::manager::service::manager_engine_dir_e2e,
    );
}

#[test]
fn manager_waits_e2e() {
    // ── Manager core while polkit waits for a password ──────────────────
    isolated(
        "tests::manager_waits_e2e",
        crate::manager::service::manager_waits_e2e,
    );
}

#[test]
fn manager_checks_e2e() {
    // ── Manager core: the content checks before a write ─────────────────
    isolated(
        "tests::manager_checks_e2e",
        crate::manager::service::manager_checks_e2e,
    );
}

#[test]
fn manager_model_file_check_e2e() {
    // ── Manager core: the model-file check of every write that lands one ──
    isolated(
        "tests::manager_model_file_check_e2e",
        crate::manager::service::manager_model_file_check_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn cm8_1_bus_has_no_instance_warnings() {
    isolated(
        "tests::cm8_1_bus_has_no_instance_warnings",
        dbus_client::cm8_1_bus_has_no_instance_warnings,
    );
}

#[test]
fn manager_devices_e2e() {
    // ── Manager core: the node's device list (Devices and DevicesAs) ──────
    isolated(
        "tests::manager_devices_e2e",
        crate::manager::service::manager_devices_e2e,
    );
}

#[test]
fn manager_memory_check_e2e() {
    // ── Manager core: the GPU memory check of a model profile pool write ──
    isolated(
        "tests::manager_memory_check_e2e",
        crate::manager::service::manager_memory_check_e2e,
    );
}

#[test]
fn manager_pair_memory_check_e2e() {
    // ── Manager core: the same check measured on the server profile's cards ─
    isolated(
        "tests::manager_pair_memory_check_e2e",
        crate::manager::service::manager_pair_memory_check_e2e,
    );
}

#[test]
fn manager_device_bound_check_e2e() {
    // ── Manager core: the device bound for device-draft and mmproj-device ──
    isolated(
        "tests::manager_device_bound_check_e2e",
        crate::manager::service::manager_device_bound_check_e2e,
    );
}

#[test]
fn sg1_strata_model_info_e2e() {
    // SG1: the facts of a Strata model profile, from its `native`.
    isolated(
        "tests::sg1_strata_model_info_e2e",
        crate::manager::service::sg1_strata_model_info_e2e,
    );
}

#[test]
fn manager_model_info_e2e() {
    // ── Manager core: the layer facts of a saved model profile (ModelInfo) ──
    // The memory checks pin `estimated_of`, whose resolution the read shares
    // with this one; each phase proves its own, under a data root of its own.
    isolated(
        "tests::manager_model_info_e2e",
        crate::manager::service::manager_model_info_e2e,
    );
}

#[test]
fn manager_model_tensors_e2e() {
    // ── Manager core: the tensor list of the model info reply (J1) ───────
    isolated(
        "tests::manager_model_tensors_e2e",
        crate::manager::service::manager_model_tensors_e2e,
    );
}

#[test]
fn manager_model_files_e2e() {
    // ── Manager core: the node's models folder listing (ModelFiles, M3) ──
    isolated(
        "tests::manager_model_files_e2e",
        crate::manager::service::manager_model_files_e2e,
    );
}

#[test]
fn manager_model_files_node_setting_e2e() {
    // ── F2a: the node setting's folder, the refusal guard ──
    isolated(
        "tests::manager_model_files_node_setting_e2e",
        crate::manager::service::manager_model_files_node_setting_e2e,
    );
}

#[test]
fn manager_model_files_default_folder_e2e() {
    // ── F2a: the instance folder without the key, the refused value's default ──
    isolated(
        "tests::manager_model_files_default_folder_e2e",
        crate::manager::service::manager_model_files_default_folder_e2e,
    );
}

#[test]
fn manager_model_files_walk_bound_e2e() {
    // ── Manager core: the models walk's bound of entries visited (M3 G2) ──
    isolated(
        "tests::manager_model_files_walk_bound_e2e",
        crate::manager::service::manager_model_files_walk_bound_e2e,
    );
}

#[test]
fn manager_instance_tags_e2e() {
    // ── Manager core: the tags of an instance, and the list with them ────
    isolated(
        "tests::manager_instance_tags_e2e",
        crate::manager::service::manager_instance_tags_e2e,
    );
}

#[test]
fn manager_instance_label_e2e() {
    // ── Manager core: the label of an instance (IL1) ──────────────────────
    isolated(
        "tests::manager_instance_label_e2e",
        crate::manager::service::manager_instance_label_e2e,
    );
}

#[test]
fn n3_server_profile_name_e2e() {
    isolated(
        "tests::n3_server_profile_name_e2e",
        crate::manager::service::manager_server_profile_name_e2e,
    );
}

#[cfg(unix)]
#[test]
fn n3_model_profile_name_e2e() {
    isolated(
        "tests::n3_model_profile_name_e2e",
        crate::manager::service::manager_model_profile_name_e2e,
    );
}

#[cfg(unix)]
#[test]
fn n3_s34e_model_rename_shadow_e2e() {
    isolated(
        "tests::n3_s34e_model_rename_shadow_e2e",
        crate::manager::service::manager_model_profile_rename_shadow_e2e,
    );
}

#[test]
fn n3_instance_profile_name_e2e() {
    isolated(
        "tests::n3_instance_profile_name_e2e",
        crate::manager::service::manager_instance_profile_name_e2e,
    );
}

#[test]
fn n5_server_profile_create_e2e() {
    isolated(
        "tests::n5_server_profile_create_e2e",
        crate::manager::service::manager_n5_server_profile_create_e2e,
    );
}

#[test]
fn n5_instance_profile_create_e2e() {
    isolated(
        "tests::n5_instance_profile_create_e2e",
        crate::manager::service::manager_n5_instance_profile_create_e2e,
    );
}

#[test]
fn n5_model_profile_create_e2e() {
    isolated(
        "tests::n5_model_profile_create_e2e",
        crate::manager::service::manager_n5_model_profile_create_e2e,
    );
}

// S20b-1 (ARCHITECTURE.md "The instance profile copy carries the chosen model
// profiles"): the manager's carrying copy, one test per row of the design's
// red list.
#[test]
fn s20b1_carry_copy_takes_a_subset() {
    isolated(
        "tests::s20b1_carry_copy_takes_a_subset",
        crate::manager::service::manager_s20b1_carry_copy_takes_a_subset,
    );
}

#[test]
fn s20b1_carry_copy_keeps_the_source_order() {
    isolated(
        "tests::s20b1_carry_copy_keeps_the_source_order",
        crate::manager::service::manager_s20b1_carry_copy_keeps_the_source_order,
    );
}

#[test]
fn s20b1_carry_copy_drops_the_source_name() {
    isolated(
        "tests::s20b1_carry_copy_drops_the_source_name",
        crate::manager::service::manager_s20b1_carry_copy_drops_the_source_name,
    );
}

#[test]
fn s20b1_carry_copy_leaves_the_source_bytes() {
    isolated(
        "tests::s20b1_carry_copy_leaves_the_source_bytes",
        crate::manager::service::manager_s20b1_carry_copy_leaves_the_source_bytes,
    );
}

#[test]
fn s20b1_carry_copy_refuses_an_empty_carry() {
    isolated(
        "tests::s20b1_carry_copy_refuses_an_empty_carry",
        crate::manager::service::manager_s20b1_carry_copy_refuses_an_empty_carry,
    );
}

#[test]
fn s20b1_carry_copy_refuses_a_missing_source_before_the_empty_carry() {
    isolated(
        "tests::s20b1_carry_copy_refuses_a_missing_source_before_the_empty_carry",
        crate::manager::service::manager_s20b1_carry_copy_refuses_a_missing_source_before_the_empty_carry,
    );
}

#[test]
fn s20b1_carry_copy_refuses_an_entry_the_source_lacks() {
    isolated(
        "tests::s20b1_carry_copy_refuses_an_entry_the_source_lacks",
        crate::manager::service::manager_s20b1_carry_copy_refuses_an_entry_the_source_lacks,
    );
}

#[test]
fn s20b1_carry_copy_refuses_an_entry_deleted_before_the_lock() {
    isolated(
        "tests::s20b1_carry_copy_refuses_an_entry_deleted_before_the_lock",
        crate::manager::service::manager_s20b1_carry_copy_refuses_an_entry_deleted_before_the_lock,
    );
}

#[test]
fn s20b1_absent_carry_copies_today() {
    isolated(
        "tests::s20b1_absent_carry_copies_today",
        crate::manager::service::manager_s20b1_absent_carry_copies_today,
    );
}

// S20b-2 (DEFECT 2, ARCHITECTURE.md "The instance profile copy carries the
// chosen model profiles" (3) "The wire shape"): the id-drawing create's
// carrying verb, one test per row of the red list.
#[test]
fn s20b2_carry_takes_the_copy_branch_with_an_empty_from() {
    isolated(
        "tests::s20b2_carry_takes_the_copy_branch_with_an_empty_from",
        crate::manager::service::manager_s20b2_carry_takes_the_copy_branch_with_an_empty_from,
    );
}

#[test]
fn manager_server_profile_crud_e2e() {
    // ── Manager core: creating and deleting the node's server profiles ────
    isolated(
        "tests::manager_server_profile_crud_e2e",
        crate::manager::service::manager_server_profile_crud_e2e,
    );
}

#[test]
fn manager_model_profile_create_e2e() {
    // ── Manager core: creating and cloning a model profile ────────────────
    isolated(
        "tests::manager_model_profile_create_e2e",
        crate::manager::service::manager_model_profile_create_e2e,
    );
}

#[test]
fn manager_model_profile_delete_e2e() {
    // ── Manager core: deleting a model profile ────────────────────────────
    isolated(
        "tests::manager_model_profile_delete_e2e",
        crate::manager::service::manager_model_profile_delete_e2e,
    );
}

#[test]
fn manager_instance_crud_e2e() {
    // ── Manager core: creating and removing an instance ───────────────────
    isolated(
        "tests::manager_instance_crud_e2e",
        crate::manager::service::manager_instance_crud_e2e,
    );
}

#[test]
fn manager_instances_file_e2e() {
    // ── Manager core: instances.ini, the instance record, read-only ──────
    isolated(
        "tests::manager_instances_file_e2e",
        crate::manager::service::manager_instances_file_e2e,
    );
}

#[test]
fn manager_existing_id_e2e() {
    // ── Manager core: a verb's existence check reads the record ──────────
    isolated(
        "tests::manager_existing_id_e2e",
        crate::manager::service::manager_existing_id_e2e,
    );
}

#[test]
fn manager_profiles_in_use_e2e() {
    // ── Manager core: the checks follow the profile an instance runs ──────
    isolated(
        "tests::manager_profiles_in_use_e2e",
        crate::manager::service::manager_profiles_in_use_e2e,
    );
}

#[test]
fn manager_render_failure_e2e() {
    // ── Manager core: a render that cannot be written, and its report ─────
    isolated(
        "tests::manager_render_failure_e2e",
        crate::manager::service::manager_render_failure_e2e,
    );
}

#[cfg(not(windows))]
#[test]
fn manager_gt5a_rocm_load_mode_e2e() {
    // ── Manager core: a ROCm instance's render loads with `load-mode = none` ─
    // (GT5a, ARCHITECTURE.md "ROCm instances load models with `load-mode =
    // none`".) Linux only: the render's rule is Linux, and the Windows rule is
    // the cfg lint of `gt5a_windows_gate`.
    isolated(
        "tests::manager_gt5a_rocm_load_mode_e2e",
        crate::manager::service::manager_gt5a_rocm_load_mode_e2e,
    );
}

#[test]
fn manager_ip2_migration_e2e() {
    // ── Manager core: IP2, the migration of the model data model at start ─
    isolated(
        "tests::manager_ip2_migration_e2e",
        crate::manager::service::manager_ip2_migration_e2e,
    );
}

#[test]
fn manager_ip2_resolution_e2e() {
    // ── Manager core: IP2, the resolution through the record after it ────
    isolated(
        "tests::manager_ip2_resolution_e2e",
        crate::manager::service::manager_ip2_resolution_e2e,
    );
}

#[test]
fn manager_ip2_stray_assignments_e2e() {
    // ── Manager core: IP2, the stray assignments.ini deleted at start ────
    isolated(
        "tests::manager_ip2_stray_assignments_e2e",
        crate::manager::service::manager_ip2_stray_assignments_e2e,
    );
}

#[test]
fn manager_ip2_write_refusals_e2e() {
    // ── Manager core: IP2, the refusals of the gone files and moved keys ──
    isolated(
        "tests::manager_ip2_write_refusals_e2e",
        crate::manager::service::manager_ip2_write_refusals_e2e,
    );
}

#[test]
fn manager_ip2_backups_once_e2e() {
    // ── Manager core: IP2 review D1, the backups once and of the old shape ─
    isolated(
        "tests::manager_ip2_backups_once_e2e",
        crate::manager::service::manager_ip2_backups_once_e2e,
    );
}

#[test]
fn manager_ip2_server_profile_port_from_record_e2e() {
    // ── Manager core: IP2 review D2, a profile's port from the record ─────
    isolated(
        "tests::manager_ip2_server_profile_port_from_record_e2e",
        crate::manager::service::manager_ip2_server_profile_port_from_record_e2e,
    );
}

#[test]
fn manager_ip2_backup_atomic_e2e() {
    // ── Manager core: IP2 review D3, no backup at its final name until whole ─
    isolated(
        "tests::manager_ip2_backup_atomic_e2e",
        crate::manager::service::manager_ip2_backup_atomic_e2e,
    );
}

#[test]
fn manager_ip2_crash_mid_migration_e2e() {
    // ── Manager core: IP2 review D4a, a start after a crash mid-migration ──
    isolated(
        "tests::manager_ip2_crash_mid_migration_e2e",
        crate::manager::service::manager_ip2_crash_mid_migration_e2e,
    );
}

#[test]
fn manager_ip2_failed_migration_serves_e2e() {
    // ── Manager core: IP2 review D4b, a failed migration serves the old tree ─
    isolated(
        "tests::manager_ip2_failed_migration_serves_e2e",
        crate::manager::service::manager_ip2_failed_migration_serves_e2e,
    );
}

#[test]
fn manager_ip2_empty_render_e2e() {
    // ── Manager core: IP2 review D5, the render of an instance given nothing ─
    isolated(
        "tests::manager_ip2_empty_render_e2e",
        crate::manager::service::manager_ip2_empty_render_e2e,
    );
}

#[test]
fn manager_ip3a_instance_profiles_e2e() {
    // ── Manager core: IP3a, the instance profile verbs ────────────────────
    // (ARCHITECTURE.md "Instance profiles", slice IP3 part a.)
    isolated(
        "tests::manager_ip3a_instance_profiles_e2e",
        crate::manager::service::manager_ip3a_instance_profiles_e2e,
    );
}

#[test]
fn manager_ip3a_fix_empty_host_address_e2e() {
    // ── Manager core: IP3a review D1, the empty host judged on the profile ─
    isolated(
        "tests::manager_ip3a_fix_empty_host_address_e2e",
        crate::manager::service::manager_ip3a_fix_empty_host_address_e2e,
    );
}

#[test]
fn manager_ip3a_fix_port_of_recordless_e2e() {
    // ── Manager core: IP3a review D2a, the port of a recordless instance ───
    isolated(
        "tests::manager_ip3a_fix_port_of_recordless_e2e",
        crate::manager::service::manager_ip3a_fix_port_of_recordless_e2e,
    );
}

#[test]
fn manager_ip3a_fix_port_of_bff_e2e() {
    // ── Manager core: IP3a review D2b, the web service's port ─────────────
    isolated(
        "tests::manager_ip3a_fix_port_of_bff_e2e",
        crate::manager::service::manager_ip3a_fix_port_of_bff_e2e,
    );
}

#[test]
fn manager_ip3a_fix_no_free_port_e2e() {
    // ── Manager core: IP3a review D3, the port range walked out ───────────
    isolated(
        "tests::manager_ip3a_fix_no_free_port_e2e",
        crate::manager::service::manager_ip3a_fix_no_free_port_e2e,
    );
}

#[test]
fn manager_ip3a_fix_host_control_char_e2e() {
    // ── Manager core: IP3a review D4, a host carrying a control char ──────
    isolated(
        "tests::manager_ip3a_fix_host_control_char_e2e",
        crate::manager::service::manager_ip3a_fix_host_control_char_e2e,
    );
}

#[test]
fn manager_ip3a_fix_principal_gate_e2e() {
    // ── Manager core: IP3a review D5, the principal gate of the write verbs ─
    isolated(
        "tests::manager_ip3a_fix_principal_gate_e2e",
        crate::manager::service::manager_ip3a_fix_principal_gate_e2e,
    );
}

#[test]
fn k1_projector_binding_e2e() {
    // ── K1 (b): the projector binding of `mmproj-url` and `mmproj` ──────────
    isolated(
        "tests::k1_projector_binding_e2e",
        projector_binding::k1_projector_binding_e2e,
    );
}

#[test]
fn k1_projector_stale_pair_e2e() {
    // ── K1 (b), the changed-sections rule: a stale pair blocks only its own section ──
    isolated(
        "tests::k1_projector_stale_pair_e2e",
        projector_binding::k1_projector_stale_pair_e2e,
    );
}

#[test]
fn no_dedup_cache_models_e2e() {
    // ── CM8: no render's `[*]` carries `dedup-cache-models` ──────────────────
    isolated(
        "tests::no_dedup_cache_models_e2e",
        instance_profile_entries::no_dedup_cache_models_e2e,
    );
}

#[test]
fn ip3b_create_model_profile_e2e() {
    // ── Manager core: IP3b 1, `CreateModelProfile` into `models.ini` ──────
    // (ARCHITECTURE.md "Instance profiles", slice IP3 part b: the pool, and the
    // stay keys only of a copy.)
    isolated(
        "tests::ip3b_create_model_profile_e2e",
        instance_profile_entries::ip3b_create_model_profile_e2e,
    );
}

#[test]
fn ip3b_entry_save_e2e() {
    // ── Manager core: IP3b 2, the entry-key save and its render ──────────
    isolated(
        "tests::ip3b_entry_save_e2e",
        instance_profile_entries::ip3b_entry_save_e2e,
    );
}

#[test]
fn ip3b_entry_save_refusals_e2e() {
    // ── Manager core: IP3b 3, the entry save's refusals ──────────────────
    isolated(
        "tests::ip3b_entry_save_refusals_e2e",
        instance_profile_entries::ip3b_entry_save_refusals_e2e,
    );
}

#[test]
fn ip3b_add_remove_e2e() {
    // ── Manager core: IP3b 4, the entry add and remove answer the running ─
    isolated(
        "tests::ip3b_add_remove_e2e",
        instance_profile_entries::ip3b_add_remove_e2e,
    );
}

#[test]
fn ip3b_server_switch_e2e() {
    // ── Manager core: IP3b 5, the server profile switch of a profile ─────
    isolated(
        "tests::ip3b_server_switch_e2e",
        instance_profile_entries::ip3b_server_switch_e2e,
    );
}

#[test]
fn ip3b_entry_memory_e2e() {
    // ── Manager core: IP3b 6, the memory check measures the entry keys ───
    isolated(
        "tests::ip3b_entry_memory_e2e",
        instance_profile_entries::ip3b_entry_memory_e2e,
    );
}

#[test]
fn ip3b_entry_memory_shrink_e2e() {
    // ── Manager core: IP3b 6b, the same check never refuses a shrink ─────
    isolated(
        "tests::ip3b_entry_memory_shrink_e2e",
        instance_profile_entries::ip3b_entry_memory_shrink_e2e,
    );
}

#[test]
fn ip3b_pool_is_one_file_e2e() {
    // ── Manager core: IP3b 7, one pool file, no assignment record ────────
    isolated(
        "tests::ip3b_pool_is_one_file_e2e",
        instance_profile_entries::ip3b_pool_is_one_file_e2e,
    );
}

#[cfg(unix)]
#[test]
fn ip3c_fit_split_e2e() {
    // ── Manager core: IP3c 1, the fit split, the rendered pair, the intrinsic refusal ─
    // (ARCHITECTURE.md "Convergence: idempotent apply, drift and the last good
    // render": the save that fits one instance and not the other.)
    isolated("tests::ip3c_fit_split_e2e", convergence::ip3c_fit_split_e2e);
}

#[cfg(unix)]
#[test]
fn ip3c_drift_e2e() {
    // ── Manager core: IP3c 3, the drift of a running instance, and the save's answer ─
    isolated("tests::ip3c_drift_e2e", convergence::ip3c_drift_e2e);
}

#[cfg(unix)]
#[test]
fn ip3c_not_converged_survives_restart_e2e() {
    // ── Manager core: IP3c 4, not converged and drift survive a manager restart ─
    isolated(
        "tests::ip3c_not_converged_survives_restart_e2e",
        convergence::ip3c_not_converged_survives_restart_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ip3c_saves_answer_convergence_e2e() {
    // ── Manager core: IP3c 7, the five re-rendering saves answer `{running, notConverged}`, over the stream and over D-Bus ─
    isolated(
        "tests::ip3c_saves_answer_convergence_e2e",
        convergence::ip3c_saves_answer_convergence_e2e,
    );
}

#[cfg(unix)]
#[test]
fn ip3c_removal_takes_the_pair_e2e() {
    // ── Manager core: IP3c review 1, the removal takes the whole pair (launch included), the recreation is judged with no file standing ─
    isolated(
        "tests::ip3c_removal_takes_the_pair_e2e",
        convergence::ip3c_removal_takes_the_pair_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ip3c_two_profiles_one_entry_two_card_sets_e2e() {
    // ── Manager core: IP3c review 3, one instance profile on two instances with card sets of their own ─
    isolated(
        "tests::ip3c_two_profiles_one_entry_two_card_sets_e2e",
        convergence::ip3c_two_profiles_one_entry_two_card_sets_e2e,
    );
}

#[cfg(unix)]
#[test]
fn ip3c_states_ask_nothing_e2e() {
    // ── Manager core: IP3c review 4, the instance list asks the probe nothing and the unit state only of drifters ─
    isolated(
        "tests::ip3c_states_ask_nothing_e2e",
        convergence::ip3c_states_ask_nothing_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ip3c_not_converged_reads_ask_nothing_e2e() {
    // ── Manager core: IP3c review 8, the reads of a not-converged instance ask the GPU probe nothing ─
    isolated(
        "tests::ip3c_not_converged_reads_ask_nothing_e2e",
        convergence::ip3c_not_converged_reads_ask_nothing_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ip3c_running_is_drifted_e2e() {
    // ── Manager core: IP3c review 5, a save's `running` is the running instances that now drift ─
    isolated(
        "tests::ip3c_running_is_drifted_e2e",
        convergence::ip3c_running_is_drifted_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ip3c_startup_is_a_fit_check_e2e() {
    // ── Manager core: IP3c review 7, the load-on-startup count is a fit check of the instance ─
    isolated(
        "tests::ip3c_startup_is_a_fit_check_e2e",
        convergence::ip3c_startup_is_a_fit_check_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_e2e() {
    // ── Manager over D-Bus (manager/dbus.rs `ManagerInterface`) ──────────
    // Served peer to peer on a socket pair, no bus.
    isolated(
        "tests::manager_dbus_e2e",
        crate::manager::dbus::manager_dbus_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_waits_e2e() {
    // ── Manager over D-Bus while polkit waits for a password ────────────
    isolated(
        "tests::manager_dbus_waits_e2e",
        crate::manager::dbus::manager_dbus_waits_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_checks_e2e() {
    // ── Manager over D-Bus: a refused write's key and values ─────────────
    isolated(
        "tests::manager_dbus_checks_e2e",
        crate::manager::dbus::manager_dbus_checks_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_server_profiles_e2e() {
    // ── Manager over D-Bus: creating and deleting the node's profiles ────
    isolated(
        "tests::manager_dbus_server_profiles_e2e",
        crate::manager::dbus::manager_dbus_server_profiles_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_model_profiles_e2e() {
    // ── Manager over D-Bus: creating and deleting a model profile ────────
    isolated(
        "tests::manager_dbus_model_profiles_e2e",
        crate::manager::dbus::manager_dbus_model_profiles_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_instance_crud_e2e() {
    // ── Manager over D-Bus: creating and removing an instance ───────────
    isolated(
        "tests::manager_dbus_instance_crud_e2e",
        crate::manager::dbus::manager_dbus_instance_crud_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_ip3a_instance_profiles_e2e() {
    // ── Manager over D-Bus: the instance profile verbs (IP3a) ───────────
    isolated(
        "tests::manager_dbus_ip3a_instance_profiles_e2e",
        crate::manager::dbus::manager_dbus_ip3a_instance_profiles_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_s17b_model_from_e2e() {
    // ── Manager over D-Bus: the model entry copy (S17b) ─────────────────
    isolated(
        "tests::manager_dbus_s17b_model_from_e2e",
        crate::manager::dbus::manager_dbus_s17b_model_from_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_e2e() {
    // ── pai-core's client of the manager over D-Bus ─────────────────────
    // pai_core::client::dbus against the interface, peer to peer, no bus.
    isolated(
        "tests::manager_dbus_client_e2e",
        dbus_client::manager_dbus_client_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_model_profiles_e2e() {
    // ── pai-core's client: creating and deleting a model profile ─────────
    isolated(
        "tests::manager_dbus_client_model_profiles_e2e",
        dbus_client::manager_dbus_client_model_profiles_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_model_profiles_as_e2e() {
    // ── pai-core's client: a member's model profile create and delete ────
    isolated(
        "tests::manager_dbus_client_model_profiles_as_e2e",
        dbus_client::manager_dbus_client_model_profiles_as_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn mt1_tags_dbus_client_e2e() {
    // ── pai-core's D-Bus client: the model profile tags (MT1b) ──────────
    isolated(
        "tests::mt1_tags_dbus_client_e2e",
        dbus_client::mt1_tags_dbus_client_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_instance_profiles_e2e() {
    // ── pai-core's client: the instance profile verbs (IP3a) ────────────
    isolated(
        "tests::manager_dbus_client_instance_profiles_e2e",
        dbus_client::manager_dbus_client_instance_profiles_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_instance_profiles_as_e2e() {
    // ── pai-core's client: a member's instance profile verbs (IP3a) ─────
    isolated(
        "tests::manager_dbus_client_instance_profiles_as_e2e",
        dbus_client::manager_dbus_client_instance_profiles_as_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_model_files_e2e() {
    // ── pai-core's client: the node's models folder over the bus (M3 G1) ──
    isolated(
        "tests::manager_dbus_client_model_files_e2e",
        dbus_client::manager_dbus_client_model_files_e2e,
    );
}

#[test]
fn manager_models_dir_e2e() {
    // ── the node's models folder setting read by ModelsDir (F2b) ──────────
    isolated(
        "tests::manager_models_dir_e2e",
        crate::manager::service::manager_models_dir_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_models_dir_e2e() {
    // ── pai-core's client: the setting's models folder over the bus (F2b) ──
    isolated(
        "tests::manager_dbus_client_models_dir_e2e",
        dbus_client::manager_dbus_client_models_dir_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn rekey_instance_applied_e2e() {
    isolated(
        "tests::rekey_instance_applied_e2e",
        rekey_instance_e2e::rekey_instance_applied_e2e,
    );
}

#[test]
fn rekey_instance_records_e2e() {
    isolated(
        "tests::rekey_instance_records_e2e",
        rekey_instance_e2e::rekey_instance_records_e2e,
    );
}

#[test]
fn rekey_instances_e2e() {
    isolated(
        "tests::rekey_instances_e2e",
        rekey_instance_e2e::rekey_instances_e2e,
    );
}

#[test]
fn dm5_the_rekey_draw_skips_a_strata_instance_id() {
    isolated(
        "tests::dm5_the_rekey_draw_skips_a_strata_instance_id",
        rekey_instance_e2e::dm5_the_rekey_draw_skips_a_strata_instance_id_e2e,
    );
}

#[test]
fn remove_default_e2e() {
    isolated(
        "tests::remove_default_e2e",
        rekey_instance_e2e::remove_default_e2e,
    );
}

#[test]
fn rekey_wire_renders_e2e() {
    isolated(
        "tests::rekey_wire_renders_e2e",
        rekey_wire_e2e::rekey_wire_renders_e2e,
    );
}

#[test]
fn rekey_wire_second_start_e2e() {
    isolated(
        "tests::rekey_wire_second_start_e2e",
        rekey_wire_e2e::rekey_wire_second_start_e2e,
    );
}

#[test]
fn rekey_wire_order_e2e() {
    isolated(
        "tests::rekey_wire_order_e2e",
        rekey_wire_e2e::rekey_wire_order_e2e,
    );
}

#[test]
fn rekey_wire_backups_e2e() {
    isolated(
        "tests::rekey_wire_backups_e2e",
        rekey_wire_e2e::rekey_wire_backups_e2e,
    );
}

#[test]
fn rekey_wire_fill_ids_e2e() {
    isolated(
        "tests::rekey_wire_fill_ids_e2e",
        rekey_wire_e2e::rekey_wire_fill_ids_e2e,
    );
}

#[test]
fn rekey_wire_fill_old_folder_e2e() {
    isolated(
        "tests::rekey_wire_fill_old_folder_e2e",
        rekey_wire_e2e::rekey_wire_fill_old_folder_e2e,
    );
}

#[test]
fn rekey_wire_fill_old_folder_default_guard_e2e() {
    isolated(
        "tests::rekey_wire_fill_old_folder_default_guard_e2e",
        rekey_wire_e2e::rekey_wire_fill_old_folder_default_guard_e2e,
    );
}

#[test]
fn rekey_wire_fill_old_folder_empty_guard_e2e() {
    isolated(
        "tests::rekey_wire_fill_old_folder_empty_guard_e2e",
        rekey_wire_e2e::rekey_wire_fill_old_folder_empty_guard_e2e,
    );
}

#[test]
fn rekey_wire_fill_old_folder_second_start_e2e() {
    isolated(
        "tests::rekey_wire_fill_old_folder_second_start_e2e",
        rekey_wire_e2e::rekey_wire_fill_old_folder_second_start_e2e,
    );
}

#[test]
fn rekey_wire_ids_second_start_e2e() {
    isolated(
        "tests::rekey_wire_ids_second_start_e2e",
        rekey_wire_e2e::rekey_wire_ids_second_start_e2e,
    );
}

#[test]
fn rekey_wire_failed_apply_renders_e2e() {
    isolated(
        "tests::rekey_wire_failed_apply_renders_e2e",
        rekey_wire_e2e::rekey_wire_failed_apply_renders_e2e,
    );
}

#[test]
fn rekey_wire_migrate_failed_e2e() {
    isolated(
        "tests::rekey_wire_migrate_failed_e2e",
        rekey_wire_e2e::rekey_wire_migrate_failed_e2e,
    );
}

#[test]
fn rekey_wire_record_node_backup_e2e() {
    isolated(
        "tests::rekey_wire_record_node_backup_e2e",
        rekey_wire_e2e::rekey_wire_record_node_backup_e2e,
    );
}

#[test]
fn rekey_wire_record_server_e2e() {
    isolated(
        "tests::rekey_wire_record_server_e2e",
        rekey_wire_e2e::rekey_wire_record_server_e2e,
    );
}

#[test]
fn rekey_wire_record_pool_e2e() {
    isolated(
        "tests::rekey_wire_record_pool_e2e",
        rekey_wire_e2e::rekey_wire_record_pool_e2e,
    );
}

#[test]
fn rekey_wire_failed_fill_e2e() {
    isolated(
        "tests::rekey_wire_failed_fill_e2e",
        rekey_wire_e2e::rekey_wire_failed_fill_e2e,
    );
}

#[test]
fn rekey_wire_failed_map_e2e() {
    isolated(
        "tests::rekey_wire_failed_map_e2e",
        rekey_wire_e2e::rekey_wire_failed_map_e2e,
    );
}

#[test]
fn rekey_wire_failed_apply_e2e() {
    isolated(
        "tests::rekey_wire_failed_apply_e2e",
        rekey_wire_e2e::rekey_wire_failed_apply_e2e,
    );
}

#[test]
fn rekey_wire_resume_e2e() {
    isolated(
        "tests::rekey_wire_resume_e2e",
        rekey_wire_e2e::rekey_wire_resume_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_convergence_e2e() {
    // ── pai-core's client: the states of the apply over the bus (IP3c review 6) ──
    isolated(
        "tests::manager_dbus_client_convergence_e2e",
        dbus_client::manager_dbus_client_convergence_e2e,
    );
}

#[cfg(unix)]
#[test]
fn manager_pipe_client_e2e() {
    // ── pai-core's client of the manager over a stream ──────────────────
    // pai_core::client::pipe against manager::pipe::serve_stream, on a
    // Unix socket pair (the named pipe's OS-neutral protocol).
    isolated(
        "tests::manager_pipe_client_e2e",
        pipe_client::manager_pipe_client_e2e,
    );
}

#[cfg(unix)]
#[test]
fn manager_pipe_client_model_profiles_e2e() {
    // ── pai-core's client over a stream: a model profile's life ─────────
    isolated(
        "tests::manager_pipe_client_model_profiles_e2e",
        pipe_client::manager_pipe_client_model_profiles_e2e,
    );
}

#[cfg(unix)]
#[test]
fn mt1_tags_pipe_client_e2e() {
    // ── pai-core's client over a stream: the model profile tags (MT1b) ──
    isolated(
        "tests::mt1_tags_pipe_client_e2e",
        pipe_client::mt1_tags_pipe_client_e2e,
    );
}

#[cfg(unix)]
#[test]
fn manager_pipe_client_instance_profiles_e2e() {
    // ── pai-core's client over a stream: the instance profiles (IP3a) ───
    isolated(
        "tests::manager_pipe_client_instance_profiles_e2e",
        pipe_client::manager_pipe_client_instance_profiles_e2e,
    );
}

#[cfg(unix)]
#[test]
fn manager_pipe_client_models_dir_e2e() {
    // ── pai-core's client over a stream: the setting's models folder (F2b) ─
    isolated(
        "tests::manager_pipe_client_models_dir_e2e",
        pipe_client::manager_pipe_client_models_dir_e2e,
    );
}

#[cfg(unix)]
#[test]
fn manager_pipe_client_model_files_e2e() {
    // ── pai-core's client: the node's models folder over a stream (M3 G1) ─
    isolated(
        "tests::manager_pipe_client_model_files_e2e",
        pipe_client::manager_pipe_client_model_files_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_ip4a_e2e() {
    // ── pai-core's D-Bus client: the apply's rows, and the two new methods ─
    // (ARCHITECTURE.md "Instance profiles", slice IP4 part a: the client decodes
    // `running` and `notConverged` of every write that re-renders, and the entry
    // save and the server profile switch of a profile are client methods.)
    isolated(
        "tests::manager_dbus_client_ip4a_e2e",
        dbus_client::manager_dbus_client_ip4a_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_pipe_client_ip4a_e2e() {
    // ── pai-core's client over a stream: the apply's rows, the new methods ─
    // (IP4a, the same pins as the D-Bus phase above, over the frame.)
    isolated(
        "tests::manager_pipe_client_ip4a_e2e",
        pipe_client::manager_pipe_client_ip4a_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_ip4b_e2e() {
    // ── pai-core's D-Bus client: the row's instance profile and host, and ─
    // the port a create answers (IP4b: the row's two fields appended, the
    // states riding the same read, `CreateInstance` by instance profile).
    isolated(
        "tests::manager_dbus_client_ip4b_e2e",
        dbus_client::manager_dbus_client_ip4b_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_pipe_client_ip4b_e2e() {
    // ── pai-core's client over a stream: the same pins, on the frame ──────
    // (IP4b, the rows of `Instances` and `ListInstances`, and the create.)
    isolated(
        "tests::manager_pipe_client_ip4b_e2e",
        pipe_client::manager_pipe_client_ip4b_e2e,
    );
}

#[test]
fn manager_cp1_copy_profile_e2e() {
    // ── Manager core: copying a server profile and an instance profile ────
    // (ARCHITECTURE.md "Profile copy", slice CP1: the bytes and the refusals
    // of `CopyServerProfile` and `CopyInstanceProfile`, at the core.)
    isolated(
        "tests::manager_cp1_copy_profile_e2e",
        crate::manager::service::manager_cp1_copy_profile_e2e,
    );
}

#[test]
fn manager_copy_check_refused_e2e() {
    isolated(
        "tests::manager_copy_check_refused_e2e",
        crate::manager::service::manager_copy_check_refused_e2e,
    );
}

#[test]
fn manager_copy_check_no_file_e2e() {
    isolated(
        "tests::manager_copy_check_no_file_e2e",
        crate::manager::service::manager_copy_check_no_file_e2e,
    );
}

#[test]
fn manager_copy_check_valid_e2e() {
    isolated(
        "tests::manager_copy_check_valid_e2e",
        crate::manager::service::manager_copy_check_valid_e2e,
    );
}

#[test]
fn manager_copy_check_named_refused_e2e() {
    isolated(
        "tests::manager_copy_check_named_refused_e2e",
        crate::manager::service::manager_copy_check_named_refused_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_cp1_copy_profile_e2e() {
    // ── pai-core's D-Bus client: the copy verbs, plain and `As` (CP1) ─────
    isolated(
        "tests::manager_dbus_client_cp1_copy_profile_e2e",
        dbus_client::manager_dbus_client_cp1_copy_profile_e2e,
    );
}

#[cfg(unix)]
#[test]
fn manager_pipe_client_cp1_copy_profile_e2e() {
    // ── pai-core's client over a stream: the copy verbs, plain and `As` ───
    // (CP1, the same pins as the D-Bus phase, on the frame.)
    isolated(
        "tests::manager_pipe_client_cp1_copy_profile_e2e",
        pipe_client::manager_pipe_client_cp1_copy_profile_e2e,
    );
}

#[cfg(unix)]
#[test]
fn s17b_the_pipe_client_round_trips_the_model_copy() {
    // ── pai-core's client over a stream: the model entry copy (S17b) ─────
    isolated(
        "tests::s17b_the_pipe_client_round_trips_the_model_copy",
        pipe_client::s17b_the_pipe_client_round_trips_the_model_copy,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s17b_the_dbus_client_round_trips_the_model_copy() {
    // ── pai-core's D-Bus client: the model entry copy (S17b) ─────────────
    isolated(
        "tests::s17b_the_dbus_client_round_trips_the_model_copy",
        dbus_client::s17b_the_dbus_client_round_trips_the_model_copy,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s20b2_the_dbus_client_round_trips_the_carrying_copy() {
    // ── pai-core's D-Bus client: the carrying copy's round trip (S20b-2) ──
    isolated(
        "tests::s20b2_the_dbus_client_round_trips_the_carrying_copy",
        dbus_client::s20b2_the_dbus_client_round_trips_the_carrying_copy,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s20b2_the_empty_carry_refusal_round_trips() {
    // ── the empty carry's keyed refusal, both transports (S20b-2) ────────
    isolated(
        "tests::s20b2_the_empty_carry_refusal_round_trips",
        dbus_client::s20b2_the_empty_carry_refusal_round_trips,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s20b2_the_unlisted_carry_refusal_round_trips() {
    // ── the unlisted carry's keyed refusal, both transports (S20b-2) ─────
    isolated(
        "tests::s20b2_the_unlisted_carry_refusal_round_trips",
        dbus_client::s20b2_the_unlisted_carry_refusal_round_trips,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s20b2_the_carrying_copy_as_form() {
    // ── the carrying copy's `As` form, both transports (S20b-2) ──────────
    isolated(
        "tests::s20b2_the_carrying_copy_as_form",
        dbus_client::s20b2_the_carrying_copy_as_form,
    );
}

#[cfg(unix)]
#[test]
fn s20b2_the_pipe_client_round_trips_the_carrying_copy() {
    // ── pai-core's client over a stream: the carrying copy's round trip ──
    // (S20b-2)
    isolated(
        "tests::s20b2_the_pipe_client_round_trips_the_carrying_copy",
        pipe_client::s20b2_the_pipe_client_round_trips_the_carrying_copy,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s20b2_the_dbus_client_round_trips_the_named_carrying_create() {
    // ── pai-core's D-Bus client: the named carrying create's round trip ───
    // (S20b-2, DEFECT 2)
    isolated(
        "tests::s20b2_the_dbus_client_round_trips_the_named_carrying_create",
        dbus_client::s20b2_the_dbus_client_round_trips_the_named_carrying_create,
    );
}

#[cfg(unix)]
#[test]
fn s20b2_the_pipe_client_round_trips_the_named_carrying_create() {
    // ── pai-core's client over a stream: the named carrying create's round
    // trip (S20b-2, DEFECT 2)
    isolated(
        "tests::s20b2_the_pipe_client_round_trips_the_named_carrying_create",
        pipe_client::s20b2_the_pipe_client_round_trips_the_named_carrying_create,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s20b2_the_named_carrying_create_empty_carry_refusal_round_trips() {
    // ── the named carrying create's empty carry refusal, both transports ──
    // (S20b-2, DEFECT 2)
    isolated(
        "tests::s20b2_the_named_carrying_create_empty_carry_refusal_round_trips",
        dbus_client::s20b2_the_named_carrying_create_empty_carry_refusal_round_trips,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s20b2_the_named_carrying_create_unlisted_carry_refusal_round_trips() {
    // ── the named carrying create's unlisted carry refusal, both transports
    // (S20b-2, DEFECT 2)
    isolated(
        "tests::s20b2_the_named_carrying_create_unlisted_carry_refusal_round_trips",
        dbus_client::s20b2_the_named_carrying_create_unlisted_carry_refusal_round_trips,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s20b2_the_named_carrying_create_as_form() {
    // ── the named carrying create's `As` form, both transports (S20b-2,
    // DEFECT 2)
    isolated(
        "tests::s20b2_the_named_carrying_create_as_form",
        dbus_client::s20b2_the_named_carrying_create_as_form,
    );
}

#[test]
fn manager_principal_e2e() {
    // ── Manager core: acting for a signed-in user (the bff names a member)
    isolated(
        "tests::manager_principal_e2e",
        crate::manager::service::manager_principal_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_principal_e2e() {
    // ── Manager over D-Bus: acting for a signed-in user (the `As` methods)
    isolated(
        "tests::manager_dbus_principal_e2e",
        crate::manager::dbus::manager_dbus_principal_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_principal_e2e() {
    // ── pai-core's D-Bus client, acting for a signed-in user ─────────────
    isolated(
        "tests::manager_dbus_client_principal_e2e",
        dbus_client::manager_dbus_client_principal_e2e,
    );
}

#[test]
fn manager_action_log_e2e() {
    // ── Manager core: the log of who acted (one record per guarded call) ──
    isolated(
        "tests::manager_action_log_e2e",
        crate::manager::service::manager_action_log_e2e,
    );
}

#[test]
fn manager_write_file_if_e2e() {
    // ── Manager core: a write that swaps only on the text it expected ────
    isolated(
        "tests::manager_write_file_if_e2e",
        crate::manager::service::manager_write_file_if_e2e,
    );
}

#[test]
fn manager_windows_sync_e2e() {
    // ── Windows: the SCM's services follow instances.ini ─────────────────
    isolated(
        "tests::manager_windows_sync_e2e",
        crate::tests::windows_sync::manager_windows_sync_e2e,
    );
}

#[test]
fn manager_ul1b_create_draws_id_e2e() {
    // ── UL1b: a new instance's id is drawn, 8 lowercase hex, and the section
    //    carries Engine, Port, Label ───────────────────────────────────────
    isolated(
        "tests::manager_ul1b_create_draws_id_e2e",
        crate::manager::service::manager_ul1b_create_draws_id_e2e,
    );
}

#[test]
fn manager_ul1b_draw_clash_e2e() {
    // ── UL1b: a drawn id already in the record is drawn again; a source out
    //    of ids fails the create with nothing written ─────────────────────
    isolated(
        "tests::manager_ul1b_draw_clash_e2e",
        crate::manager::service::manager_ul1b_draw_clash_e2e,
    );
}

#[test]
fn manager_ul1b_create_concurrent_ids_e2e() {
    // ── UL1b: two concurrent creates cannot draw one id (the draw is under
    //    the `writing` lock) ──────────────────────────────────────────────
    isolated(
        "tests::manager_ul1b_create_concurrent_ids_e2e",
        crate::manager::service::manager_ul1b_create_concurrent_ids_e2e,
    );
}

#[test]
fn manager_ul1b_port_unique_per_engine_e2e() {
    // ── UL1b: the port is unique per engine whatever the host, the refusal
    //    naming the holder's display name ─────────────────────────────────
    isolated(
        "tests::manager_ul1b_port_unique_per_engine_e2e",
        crate::manager::service::manager_ul1b_port_unique_per_engine_e2e,
    );
}

#[test]
fn manager_ul1b_row_display_e2e() {
    // ── UL1b: ListInstances rows carry display (the label, else
    //    `<engine> :<port>`) ──────────────────────────────────────────────
    isolated(
        "tests::manager_ul1b_row_display_e2e",
        crate::manager::service::manager_ul1b_row_display_e2e,
    );
}

#[test]
fn manager_ul1b_draw_bound_is_per_create_e2e() {
    // ── UL1b review: the id source's bound is one create's, not the manager's
    //    life: 70 creates over one manager all land ───────────────────────
    isolated(
        "tests::manager_ul1b_draw_bound_is_per_create_e2e",
        crate::manager::service::manager_ul1b_draw_bound_is_per_create_e2e,
    );
}

#[test]
fn manager_ul1b_address_refusal_names_display_e2e() {
    // ── UL1b review: an address refusal names an unlabelled holder
    //    `<engine> :<port>`, on the create and on SetInstanceAddress ──────
    isolated(
        "tests::manager_ul1b_address_refusal_names_display_e2e",
        crate::manager::service::manager_ul1b_address_refusal_names_display_e2e,
    );
}

#[test]
fn manager_ul1b_remove_running_names_display_e2e() {
    // ── UL1b review: removing a running instance names it by its display
    //    name, never its id ───────────────────────────────────────────────
    isolated(
        "tests::manager_ul1b_remove_running_names_display_e2e",
        crate::manager::service::manager_ul1b_remove_running_names_display_e2e,
    );
}

#[test]
fn manager_ul1b_profile_in_use_names_display_e2e() {
    // ── UL1b review: deleting an instance profile in use names its holder by
    //    its display name, labelled and unlabelled ────────────────────────
    isolated(
        "tests::manager_ul1b_profile_in_use_names_display_e2e",
        crate::manager::service::manager_ul1b_profile_in_use_names_display_e2e,
    );
}

#[test]
fn manager_ul1b_proposed_port_skips_unreadable_section_e2e() {
    // ── UL1b review: the port a create proposes is free of every section of
    //    the record, one whose profile reads as nothing included ──────────
    isolated(
        "tests::manager_ul1b_proposed_port_skips_unreadable_section_e2e",
        crate::manager::service::manager_ul1b_proposed_port_skips_unreadable_section_e2e,
    );
}

#[test]
fn manager_ul1b_binding_refusal_names_display_e2e() {
    // UL1b round 6: the address walk names its holder by display name.
    isolated(
        "tests::manager_ul1b_binding_refusal_names_display_e2e",
        crate::manager::service::manager_ul1b_binding_refusal_names_display_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_ul1b_dbus_create_shape_e2e() {
    // ── UL1b review: CreateInstance is (ssssq) answering (sq), and the
    //    retired (sss) body is no call ───────────────────────────────────
    isolated(
        "tests::manager_ul1b_dbus_create_shape_e2e",
        crate::manager::dbus::manager_ul1b_dbus_create_shape_e2e,
    );
}

#[test]
fn n2_save_keeps_the_name_e2e() {
    isolated(
        "tests::n2_save_keeps_the_name_e2e",
        crate::manager::service::n2_save_keeps_the_name_e2e,
    );
}

#[test]
fn n2_models_new_and_removed_sections_e2e() {
    isolated(
        "tests::n2_models_new_and_removed_sections_e2e",
        crate::manager::service::n2_models_new_and_removed_sections_e2e,
    );
}

#[test]
fn n2_unreadable_save_refused_e2e() {
    isolated(
        "tests::n2_unreadable_save_refused_e2e",
        crate::manager::service::n2_unreadable_save_refused_e2e,
    );
}

#[test]
fn n2_copies_drop_the_name_e2e() {
    isolated(
        "tests::n2_copies_drop_the_name_e2e",
        crate::manager::service::n2_copies_drop_the_name_e2e,
    );
}

#[test]
fn nb3_the_readers_go_through_the_view_e2e() {
    // ── NB3: the pool readers read the view of the record and the form ───
    isolated(
        "tests::nb3_the_readers_go_through_the_view_e2e",
        crate::manager::service::nb3_the_readers_go_through_the_view_e2e,
    );
}

#[test]
fn nb4_a_swift_pair_is_split_renamed_and_idempotent_e2e() {
    // ── NB4: the start-time migration to the neutral record ─────────────
    isolated(
        "tests::nb4_a_swift_pair_is_split_renamed_and_idempotent_e2e",
        crate::manager::service::nb4_a_swift_pair_is_split_renamed_and_idempotent_e2e,
    );
}

#[test]
fn nb4_b_the_later_of_two_same_name_sections_is_renamed_e2e() {
    // ── NB4: the start-time migration to the neutral record ─────────────
    isolated(
        "tests::nb4_b_the_later_of_two_same_name_sections_is_renamed_e2e",
        crate::manager::service::nb4_b_the_later_of_two_same_name_sections_is_renamed_e2e,
    );
}

#[test]
fn nb4_c_an_id_in_both_pools_writes_nothing_e2e() {
    // ── NB4: the start-time migration to the neutral record ─────────────
    isolated(
        "tests::nb4_c_an_id_in_both_pools_writes_nothing_e2e",
        crate::manager::service::nb4_c_an_id_in_both_pools_writes_nothing_e2e,
    );
}

#[test]
fn a_profile_created_and_deleted_leaves_nothing_pending_e2e() {
    isolated(
        "tests::a_profile_created_and_deleted_leaves_nothing_pending_e2e",
        crate::manager::service::a_profile_created_and_deleted_leaves_nothing_pending_e2e,
    );
}

#[test]
fn nb4_d_every_render_is_the_same_preset_and_applied_is_restamped_e2e() {
    // ── NB4: the start-time migration to the neutral record ─────────────
    isolated(
        "tests::nb4_d_every_render_is_the_same_preset_and_applied_is_restamped_e2e",
        crate::manager::service::nb4_d_every_render_is_the_same_preset_and_applied_is_restamped_e2e,
    );
}

#[test]
fn nb4_e_a_start_after_a_crash_resumes_e2e() {
    // ── NB4: the start-time migration to the neutral record ─────────────
    isolated(
        "tests::nb4_e_a_start_after_a_crash_resumes_e2e",
        crate::manager::service::nb4_e_a_start_after_a_crash_resumes_e2e,
    );
}

#[test]
fn nb4_g_a_resume_after_a_rename_strips_the_original_name_e2e() {
    // ── NB4 review: the migration's resume, backups and id clash ────────
    isolated(
        "tests::nb4_g_a_resume_after_a_rename_strips_the_original_name_e2e",
        crate::manager::service::nb4_g_a_resume_after_a_rename_strips_the_original_name_e2e,
    );
}

#[test]
fn nb4_h_every_touched_file_has_its_backup_e2e() {
    // ── NB4 review: the migration's resume, backups and id clash ────────
    isolated(
        "tests::nb4_h_every_touched_file_has_its_backup_e2e",
        crate::manager::service::nb4_h_every_touched_file_has_its_backup_e2e,
    );
}

#[test]
fn nb4_i_an_id_clash_in_another_case_stops_too_e2e() {
    // ── NB4 review: the migration's resume, backups and id clash ────────
    isolated(
        "tests::nb4_i_an_id_clash_in_another_case_stops_too_e2e",
        crate::manager::service::nb4_i_an_id_clash_in_another_case_stops_too_e2e,
    );
}

#[test]
fn nb4_j_no_free_name_is_logged_and_stops_the_run_e2e() {
    // ── NB4 review: the migration's resume, backups and id clash ────────
    isolated(
        "tests::nb4_j_no_free_name_is_logged_and_stops_the_run_e2e",
        crate::manager::service::nb4_j_no_free_name_is_logged_and_stops_the_run_e2e,
    );
}

#[test]
fn nb9e_a_the_start_migrates_a_two_pool_tree_e2e() {
    // ── NB9e: the start migrates ────────────────────────────────────────
    isolated(
        "tests::nb9e_a_the_start_migrates_a_two_pool_tree_e2e",
        crate::manager::service::nb9e_a_the_start_migrates_a_two_pool_tree_e2e,
    );
}

#[test]
fn nb9e_b_a_failed_step_1_is_not_followed_by_the_migration_e2e() {
    // ── NB9e: the start migrates ────────────────────────────────────────
    isolated(
        "tests::nb9e_b_a_failed_step_1_is_not_followed_by_the_migration_e2e",
        crate::manager::service::nb9e_b_a_failed_step_1_is_not_followed_by_the_migration_e2e,
    );
}

#[test]
fn nb9e_c_a_failed_rekey_is_not_followed_by_the_migration_e2e() {
    // ── NB9e: the start migrates ────────────────────────────────────────
    isolated(
        "tests::nb9e_c_a_failed_rekey_is_not_followed_by_the_migration_e2e",
        crate::manager::service::nb9e_c_a_failed_rekey_is_not_followed_by_the_migration_e2e,
    );
}

#[test]
fn nb9e_d_a_two_form_profile_survives_later_starts_e2e() {
    // ── NB9e: the start migrates ────────────────────────────────────────
    isolated(
        "tests::nb9e_d_a_two_form_profile_survives_later_starts_e2e",
        crate::manager::service::nb9e_d_a_two_form_profile_survives_later_starts_e2e,
    );
}

#[test]
fn nb9e_e_a_bare_entry_on_a_migrated_tree_is_served_by_the_records_name_e2e() {
    // ── NB9e review: the Shadows around the profiles' migration ─────────
    isolated(
        "tests::nb9e_e_a_bare_entry_on_a_migrated_tree_is_served_by_the_records_name_e2e",
        crate::manager::service::nb9e_e_a_bare_entry_on_a_migrated_tree_is_served_by_the_records_name_e2e,
    );
}

#[test]
fn nb9e_f_a_failed_shadow_migration_is_not_followed_by_the_migration_e2e() {
    // ── NB9e review: the Shadows around the profiles' migration ─────────
    isolated(
        "tests::nb9e_f_a_failed_shadow_migration_is_not_followed_by_the_migration_e2e",
        crate::manager::service::nb9e_f_a_failed_shadow_migration_is_not_followed_by_the_migration_e2e,
    );
}

#[test]
fn nb5_a_a_name_is_taken_across_engines_e2e() {
    // ── NB5: the writers over the record and the forms ──────────────────
    isolated(
        "tests::nb5_a_a_name_is_taken_across_engines_e2e",
        crate::manager::service::nb5_a_a_name_is_taken_across_engines_e2e,
    );
}

#[test]
fn nb5_b_a_create_writes_the_record_then_the_form_e2e() {
    // ── NB5: the writers over the record and the forms ──────────────────
    isolated(
        "tests::nb5_b_a_create_writes_the_record_then_the_form_e2e",
        crate::manager::service::nb5_b_a_create_writes_the_record_then_the_form_e2e,
    );
}

#[test]
fn nb5_c_a_delete_removes_forms_then_record_then_tags_e2e() {
    // ── NB5: the writers over the record and the forms ──────────────────
    isolated(
        "tests::nb5_c_a_delete_removes_forms_then_record_then_tags_e2e",
        crate::manager::service::nb5_c_a_delete_removes_forms_then_record_then_tags_e2e,
    );
}

#[test]
fn nb5_d_a_rename_and_tags_write_the_node_files_e2e() {
    // ── NB5: the writers over the record and the forms ──────────────────
    isolated(
        "tests::nb5_d_a_rename_and_tags_write_the_node_files_e2e",
        crate::manager::service::nb5_d_a_rename_and_tags_write_the_node_files_e2e,
    );
}

#[test]
fn nb5_e_update_model_profile_saves_both_files_under_a_revision_e2e() {
    // ── NB5: the writers over the record and the forms ──────────────────
    isolated(
        "tests::nb5_e_update_model_profile_saves_both_files_under_a_revision_e2e",
        crate::manager::service::nb5_e_update_model_profile_saves_both_files_under_a_revision_e2e,
    );
}

#[test]
fn nb5_f_remove_model_profile_form_refuses_a_shadowed_form_e2e() {
    // ── NB5: the writers over the record and the forms ──────────────────
    isolated(
        "tests::nb5_f_remove_model_profile_form_refuses_a_shadowed_form_e2e",
        crate::manager::service::nb5_f_remove_model_profile_form_refuses_a_shadowed_form_e2e,
    );
}

#[test]
fn nb5_g_a_form_write_is_judged_by_the_neutral_rules_e2e() {
    // ── NB5: the writers over the record and the forms ──────────────────
    isolated(
        "tests::nb5_g_a_form_write_is_judged_by_the_neutral_rules_e2e",
        crate::manager::service::nb5_g_a_form_write_is_judged_by_the_neutral_rules_e2e,
    );
}

#[test]
fn nb5_h_the_record_and_strata_forms_are_judged_e2e() {
    // ── NB5: the writers over the record and the forms ──────────────────
    isolated(
        "tests::nb5_h_the_record_and_strata_forms_are_judged_e2e",
        crate::manager::service::nb5_h_the_record_and_strata_forms_are_judged_e2e,
    );
}

#[test]
fn nb5_i_a_tree_with_no_record_keeps_todays_writes_e2e() {
    // ── NB5: the writers over the record and the forms ──────────────────
    isolated(
        "tests::nb5_i_a_tree_with_no_record_keeps_todays_writes_e2e",
        crate::manager::service::nb5_i_a_tree_with_no_record_keeps_todays_writes_e2e,
    );
}

#[cfg(unix)]
#[test]
fn nb5_pipe_the_new_verbs_e2e() {
    // ── NB5: the new verbs over the stream ──────────────────────────────
    isolated(
        "tests::nb5_pipe_the_new_verbs_e2e",
        pipe_client::nb5_pipe_the_new_verbs_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn nb5_dbus_the_new_verbs_e2e() {
    // ── NB5: the new verbs over the bus ─────────────────────────────────
    isolated(
        "tests::nb5_dbus_the_new_verbs_e2e",
        dbus_client::nb5_dbus_the_new_verbs_e2e,
    );
}

#[test]
fn nb5_j_a_neutral_value_with_a_newline_is_refused_e2e() {
    // ── NB5 review: refusals and the no-record tree ─────────────────────
    isolated(
        "tests::nb5_j_a_neutral_value_with_a_newline_is_refused_e2e",
        crate::manager::service::nb5_j_a_neutral_value_with_a_newline_is_refused_e2e,
    );
}

#[test]
fn nb5_k_a_strata_save_is_judged_by_strata_e2e() {
    // ── NB5 review: refusals and the no-record tree ─────────────────────
    isolated(
        "tests::nb5_k_a_strata_save_is_judged_by_strata_e2e",
        crate::manager::service::nb5_k_a_strata_save_is_judged_by_strata_e2e,
    );
}

#[test]
fn nb5_l_a_create_with_the_old_spelling_is_refused_e2e() {
    // ── NB5 review: refusals and the no-record tree ─────────────────────
    isolated(
        "tests::nb5_l_a_create_with_the_old_spelling_is_refused_e2e",
        crate::manager::service::nb5_l_a_create_with_the_old_spelling_is_refused_e2e,
    );
}

#[test]
fn nb5_m_a_refused_update_leaves_the_record_e2e() {
    // ── NB5 review: refusals and the no-record tree ─────────────────────
    isolated(
        "tests::nb5_m_a_refused_update_leaves_the_record_e2e",
        crate::manager::service::nb5_m_a_refused_update_leaves_the_record_e2e,
    );
}

#[test]
fn nb5_n_a_tree_with_no_record_has_no_record_to_write_e2e() {
    // ── NB5 review: refusals and the no-record tree ─────────────────────
    isolated(
        "tests::nb5_n_a_tree_with_no_record_has_no_record_to_write_e2e",
        crate::manager::service::nb5_n_a_tree_with_no_record_has_no_record_to_write_e2e,
    );
}

#[test]
fn nb5_o_a_record_with_a_shared_name_is_refused_e2e() {
    // ── NB5 review: refusals and the no-record tree ─────────────────────
    isolated(
        "tests::nb5_o_a_record_with_a_shared_name_is_refused_e2e",
        crate::manager::service::nb5_o_a_record_with_a_shared_name_is_refused_e2e,
    );
}

#[test]
fn nb5_p_a_create_over_a_surviving_record_section_replaces_it_e2e() {
    // ── NB5 review: refusals and the no-record tree ─────────────────────
    isolated(
        "tests::nb5_p_a_create_over_a_surviving_record_section_replaces_it_e2e",
        crate::manager::service::nb5_p_a_create_over_a_surviving_record_section_replaces_it_e2e,
    );
}

#[cfg(unix)]
#[test]
fn nb5_q_the_pipe_update_keeps_the_sent_form_order_e2e() {
    // ── NB5: the pipe's pair arrays ─────────────────────────────────────
    isolated(
        "tests::nb5_q_the_pipe_update_keeps_the_sent_form_order_e2e",
        pipe_client::nb5_q_the_pipe_update_keeps_the_sent_form_order_e2e,
    );
}

#[test]
fn nb5_r_a_strata_update_keeps_the_held_name_e2e() {
    // ── NB5 re-review: held names and the record's names ────────────────
    isolated(
        "tests::nb5_r_a_strata_update_keeps_the_held_name_e2e",
        crate::manager::service::nb5_r_a_strata_update_keeps_the_held_name_e2e,
    );
}

#[test]
fn nb5_s_a_record_with_an_invalid_name_is_refused_e2e() {
    // ── NB5 re-review: held names and the record's names ────────────────
    isolated(
        "tests::nb5_s_a_record_with_an_invalid_name_is_refused_e2e",
        crate::manager::service::nb5_s_a_record_with_an_invalid_name_is_refused_e2e,
    );
}

#[cfg(unix)]
#[test]
fn nb6_a_a_prepare_adds_the_strata_form_to_the_same_profile() {
    // ── NB6: the prepare adds a form to the same profile ────────────────
    isolated(
        "tests::nb6_a_a_prepare_adds_the_strata_form_to_the_same_profile",
        s8d3_strata_prepare::nb6_a_a_prepare_adds_the_strata_form_to_the_same_profile,
    );
}

#[cfg(unix)]
#[test]
fn nb6_b_a_profile_with_a_strata_form_is_refused() {
    // ── NB6: the prepare adds a form to the same profile ────────────────
    isolated(
        "tests::nb6_b_a_profile_with_a_strata_form_is_refused",
        s8d3_strata_prepare::nb6_b_a_profile_with_a_strata_form_is_refused,
    );
}

#[cfg(unix)]
#[test]
fn nb6_c_a_neutral_value_strata_refuses_is_refused_before_the_job() {
    // ── NB6: the prepare adds a form to the same profile ────────────────
    isolated(
        "tests::nb6_c_a_neutral_value_strata_refuses_is_refused_before_the_job",
        s8d3_strata_prepare::nb6_c_a_neutral_value_strata_refuses_is_refused_before_the_job,
    );
}

#[cfg(unix)]
#[test]
fn nb6_f_the_source_deleted_during_the_job_writes_nothing() {
    isolated(
        "tests::nb6_f_the_source_deleted_during_the_job_writes_nothing",
        s8d3_strata_prepare::nb6_f_the_source_deleted_during_the_job_writes_nothing,
    );
}

#[cfg(unix)]
#[test]
fn nb6_g_a_value_strata_refuses_during_the_job_writes_nothing() {
    isolated(
        "tests::nb6_g_a_value_strata_refuses_during_the_job_writes_nothing",
        s8d3_strata_prepare::nb6_g_a_value_strata_refuses_during_the_job_writes_nothing,
    );
}

#[cfg(unix)]
#[test]
fn nb6_d_the_pipe_prepare_takes_no_name() {
    // ── NB6: the prepare adds a form to the same profile ────────────────
    isolated(
        "tests::nb6_d_the_pipe_prepare_takes_no_name",
        s8d3_strata_prepare::nb6_d_the_pipe_prepare_takes_no_name,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn nb6_d_the_bus_prepare_takes_no_name() {
    // ── NB6: the prepare adds a form to the same profile ────────────────
    isolated(
        "tests::nb6_d_the_bus_prepare_takes_no_name",
        s8d3_strata_prepare::nb6_d_the_bus_prepare_takes_no_name,
    );
}

#[test]
fn nb6_e_model_info_takes_an_engine_e2e() {
    // ── NB6: ModelInfo by engine ────────────────────────────────────────
    isolated(
        "tests::nb6_e_model_info_takes_an_engine_e2e",
        crate::manager::service::nb6_e_model_info_takes_an_engine_e2e,
    );
}

#[cfg(unix)]
#[test]
fn nb6_pipe_model_info_takes_an_engine_e2e() {
    // ── NB6: ModelInfo by engine over the stream ────────────────────────
    isolated(
        "tests::nb6_pipe_model_info_takes_an_engine_e2e",
        pipe_client::nb6_pipe_model_info_takes_an_engine_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn nb6_dbus_model_info_takes_an_engine_e2e() {
    // ── NB6: ModelInfo by engine over the bus ───────────────────────────
    isolated(
        "tests::nb6_dbus_model_info_takes_an_engine_e2e",
        dbus_client::nb6_dbus_model_info_takes_an_engine_e2e,
    );
}

#[test]
fn n4_profile_names_e2e() {
    // ── N4: the display names of every profile, read quietly ─────────────
    isolated(
        "tests::n4_profile_names_e2e",
        crate::manager::service::n4_profile_names_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_n4_names_e2e() {
    // ── pai-core's D-Bus client: the name verbs and ProfileNames (N4) ────
    isolated(
        "tests::manager_dbus_client_n4_names_e2e",
        dbus_client::manager_dbus_client_n4_names_e2e,
    );
}

#[cfg(unix)]
#[test]
fn manager_pipe_client_n4_names_e2e() {
    // ── pai-core's stream client: the name verbs and ProfileNames (N4b) ──
    isolated(
        "tests::manager_pipe_client_n4_names_e2e",
        pipe_client::manager_pipe_client_n4_names_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_n5t_named_creates_e2e() {
    // ── pai-core's D-Bus client: the three named creates (N5t) ───────────
    isolated(
        "tests::manager_dbus_client_n5t_named_creates_e2e",
        dbus_client::manager_dbus_client_n5t_named_creates_e2e,
    );
}

#[cfg(unix)]
#[test]
fn manager_pipe_client_n5t_named_creates_e2e() {
    // ── pai-core's stream client: the three named creates (N5t) ──────────
    isolated(
        "tests::manager_pipe_client_n5t_named_creates_e2e",
        pipe_client::manager_pipe_client_n5t_named_creates_e2e,
    );
}

#[test]
fn n6_refusals_name_profiles_e2e() {
    // ── N6: the refusals that name a profile answer its display name ─────
    isolated(
        "tests::n6_refusals_name_profiles_e2e",
        crate::manager::service::n6_refusals_name_profiles_e2e,
    );
}

#[test]
fn n6_render_refusals_name_profiles_e2e() {
    // ── N6b: the render refusals of an entry add name the model profile ──
    isolated(
        "tests::n6_render_refusals_name_profiles_e2e",
        crate::manager::service::n6_render_refusals_name_profiles_e2e,
    );
}

#[test]
fn n6_over_memory_names_profile_e2e() {
    // ── N6b: the over-memory refusal names the model profile ─────────────
    isolated(
        "tests::n6_over_memory_names_profile_e2e",
        crate::manager::service::n6_over_memory_names_profile_e2e,
    );
}

#[test]
fn m8_rekeying_refusals_e2e() {
    isolated(
        "tests::m8_rekeying_refusals_e2e",
        rekey_instance_e2e::m8_rekeying_refusals_e2e,
    );
}

#[test]
fn m8_generated_id_avoids_rekey_values_e2e() {
    isolated(
        "tests::m8_generated_id_avoids_rekey_values_e2e",
        rekey_instance_e2e::m8_generated_id_avoids_rekey_values_e2e,
    );
}

#[cfg(unix)]
#[test]
fn m8_pair_copy_is_byte_for_byte_e2e() {
    isolated(
        "tests::m8_pair_copy_is_byte_for_byte_e2e",
        rekey_instance_e2e::m8_pair_copy_is_byte_for_byte_e2e,
    );
}

#[test]
fn m8_start_holds_writing_e2e() {
    isolated(
        "tests::m8_start_holds_writing_e2e",
        crate::manager::service::m8_start_holds_writing_e2e,
    );
}

#[test]
fn mt1_tags_read_e2e() {
    isolated(
        "tests::mt1_tags_read_e2e",
        crate::tests::model_tags::mt1_tags_read_e2e,
    );
}

#[test]
fn mt1_tags_write_e2e() {
    isolated(
        "tests::mt1_tags_write_e2e",
        crate::tests::model_tags::mt1_tags_write_e2e,
    );
}

#[test]
fn mt1_tags_refusals_e2e() {
    isolated(
        "tests::mt1_tags_refusals_e2e",
        crate::tests::model_tags::mt1_tags_refusals_e2e,
    );
}

#[test]
fn mt1_tags_as_e2e() {
    isolated(
        "tests::mt1_tags_as_e2e",
        crate::tests::model_tags::mt1_tags_as_e2e,
    );
}

#[test]
fn mt1_tags_prune_on_delete_e2e() {
    isolated(
        "tests::mt1_tags_prune_on_delete_e2e",
        crate::tests::model_tags::mt1_tags_prune_on_delete_e2e,
    );
}

#[test]
fn mt1_tags_prune_keeps_record_e2e() {
    isolated(
        "tests::mt1_tags_prune_keeps_record_e2e",
        crate::tests::model_tags::mt1_tags_prune_keeps_record_e2e,
    );
}

#[test]
fn mt1_pool_write_prunes_e2e() {
    isolated(
        "tests::mt1_pool_write_prunes_e2e",
        crate::tests::model_tags::mt1_pool_write_prunes_e2e,
    );
}

#[test]
fn mt1_pool_rename_drops_old_tags_e2e() {
    isolated(
        "tests::mt1_pool_rename_drops_old_tags_e2e",
        crate::tests::model_tags::mt1_pool_rename_drops_old_tags_e2e,
    );
}

#[test]
fn mt1_pool_write_prune_failure_e2e() {
    isolated(
        "tests::mt1_pool_write_prune_failure_e2e",
        crate::tests::model_tags::mt1_pool_write_prune_failure_e2e,
    );
}

#[test]
fn mt1_tags_case_takes_pool_spelling_e2e() {
    isolated(
        "tests::mt1_tags_case_takes_pool_spelling_e2e",
        crate::tests::model_tags::mt1_tags_case_takes_pool_spelling_e2e,
    );
}

#[test]
fn mt1_tags_prune_keeps_crlf_e2e() {
    isolated(
        "tests::mt1_tags_prune_keeps_crlf_e2e",
        crate::tests::model_tags::mt1_tags_prune_keeps_crlf_e2e,
    );
}

#[test]
fn mt1_create_tags_e2e() {
    isolated(
        "tests::mt1_create_tags_e2e",
        crate::tests::model_tags::mt1_create_tags_e2e,
    );
}

#[test]
fn mt1_write_file_refuses_tag_record_e2e() {
    isolated(
        "tests::mt1_write_file_refuses_tag_record_e2e",
        crate::tests::model_tags::mt1_write_file_refuses_tag_record_e2e,
    );
}

// M5b (ARCHITECTURE.md "(9) M5"): one isolated phase per test in `hf_token.rs`.
#[test]
fn m5b_a_caller_other_than_the_bff_is_refused_and_writes_nothing() {
    isolated(
        "tests::m5b_a_caller_other_than_the_bff_is_refused_and_writes_nothing",
        crate::tests::hf_token::m5b_a_caller_other_than_the_bff_is_refused_and_writes_nothing,
    );
}

#[test]
fn m5b_a_principal_outside_pai_is_refused_and_the_pair_is_kept() {
    isolated(
        "tests::m5b_a_principal_outside_pai_is_refused_and_the_pair_is_kept",
        crate::tests::hf_token::m5b_a_principal_outside_pai_is_refused_and_the_pair_is_kept,
    );
}

#[test]
fn m5b_a_malformed_principal_is_refused_before_pai_is_asked() {
    isolated(
        "tests::m5b_a_malformed_principal_is_refused_before_pai_is_asked",
        crate::tests::hf_token::m5b_a_malformed_principal_is_refused_before_pai_is_asked,
    );
}

#[test]
fn m5b_a_malformed_record_is_refused_with_nothing_written() {
    isolated(
        "tests::m5b_a_malformed_record_is_refused_with_nothing_written",
        crate::tests::hf_token::m5b_a_malformed_record_is_refused_with_nothing_written,
    );
}

#[test]
fn m5b_a_failed_group_write_leaves_no_file_behind() {
    isolated(
        "tests::m5b_a_failed_group_write_leaves_no_file_behind",
        crate::tests::hf_token::m5b_a_failed_group_write_leaves_no_file_behind,
    );
}

#[test]
fn m5b_a_blocked_first_file_leaves_neither_file() {
    isolated(
        "tests::m5b_a_blocked_first_file_leaves_neither_file",
        crate::tests::hf_token::m5b_a_blocked_first_file_leaves_neither_file,
    );
}

#[test]
fn m5b_set_writes_both_files_with_their_modes_and_the_group() {
    isolated(
        "tests::m5b_set_writes_both_files_with_their_modes_and_the_group",
        crate::tests::hf_token::m5b_set_writes_both_files_with_their_modes_and_the_group,
    );
}

#[test]
fn m5b_set_replaces_what_is_there() {
    isolated(
        "tests::m5b_set_replaces_what_is_there",
        crate::tests::hf_token::m5b_set_replaces_what_is_there,
    );
}

#[test]
fn m5b_clear_removes_both_files_and_is_idempotent() {
    isolated(
        "tests::m5b_clear_removes_both_files_and_is_idempotent",
        crate::tests::hf_token::m5b_clear_removes_both_files_and_is_idempotent,
    );
}

#[test]
fn m5b_hf_credentials_answers_the_bff_only_with_the_record() {
    isolated(
        "tests::m5b_hf_credentials_answers_the_bff_only_with_the_record",
        crate::tests::hf_token::m5b_hf_credentials_answers_the_bff_only_with_the_record,
    );
}

#[test]
fn m5b_hf_credentials_is_none_when_there_is_no_record() {
    isolated(
        "tests::m5b_hf_credentials_is_none_when_there_is_no_record",
        crate::tests::hf_token::m5b_hf_credentials_is_none_when_there_is_no_record,
    );
}

#[test]
fn m5b_refresh_with_no_record_is_changed_and_creates_none() {
    isolated(
        "tests::m5b_refresh_with_no_record_is_changed_and_creates_none",
        crate::tests::hf_token::m5b_refresh_with_no_record_is_changed_and_creates_none,
    );
}

#[test]
fn m5b_refresh_with_a_stale_hash_is_changed_and_writes_nothing() {
    isolated(
        "tests::m5b_refresh_with_a_stale_hash_is_changed_and_writes_nothing",
        crate::tests::hf_token::m5b_refresh_with_a_stale_hash_is_changed_and_writes_nothing,
    );
}

#[test]
fn m5b_refresh_with_the_current_hash_replaces_the_tokens_and_keeps_account_and_client() {
    isolated(
        "tests::m5b_refresh_with_the_current_hash_replaces_the_tokens_and_keeps_account_and_client",
        crate::tests::hf_token::m5b_refresh_with_the_current_hash_replaces_the_tokens_and_keeps_account_and_client,
    );
}

#[test]
fn m5b_refresh_refuses_a_malformed_record_and_writes_nothing() {
    isolated(
        "tests::m5b_refresh_refuses_a_malformed_record_and_writes_nothing",
        crate::tests::hf_token::m5b_refresh_refuses_a_malformed_record_and_writes_nothing,
    );
}

#[test]
fn m5b_the_log_names_the_verb_and_the_file_never_a_value() {
    isolated(
        "tests::m5b_the_log_names_the_verb_and_the_file_never_a_value",
        crate::tests::hf_token::m5b_the_log_names_the_verb_and_the_file_never_a_value,
    );
}
#[test]
fn m5b_a_failed_second_write_leaves_no_temp_and_no_token() {
    isolated(
        "tests::m5b_a_failed_second_write_leaves_no_temp_and_no_token",
        crate::tests::hf_token::m5b_a_failed_second_write_leaves_no_temp_and_no_token,
    );
}
#[test]
fn m5b_a_malformed_record_from_the_bff_writes_one_action_line_each() {
    isolated(
        "tests::m5b_a_malformed_record_from_the_bff_writes_one_action_line_each",
        crate::tests::hf_token::m5b_a_malformed_record_from_the_bff_writes_one_action_line_each,
    );
}

#[test]
fn m5b_refresh_and_credentials_write_their_action_lines() {
    isolated(
        "tests::m5b_refresh_and_credentials_write_their_action_lines",
        crate::tests::hf_token::m5b_refresh_and_credentials_write_their_action_lines,
    );
}

#[cfg(unix)]
#[test]
fn m5b_a_leftover_temp_of_a_wider_mode_is_replaced() {
    isolated(
        "tests::m5b_a_leftover_temp_of_a_wider_mode_is_replaced",
        crate::tests::hf_token::m5b_a_leftover_temp_of_a_wider_mode_is_replaced,
    );
}

#[cfg(unix)]
#[test]
fn m5b_a_symlinked_temp_leaves_its_target_untouched() {
    isolated(
        "tests::m5b_a_symlinked_temp_leaves_its_target_untouched",
        crate::tests::hf_token::m5b_a_symlinked_temp_leaves_its_target_untouched,
    );
}

#[test]
fn m5b_clear_keeps_hf_ini_when_hf_token_cannot_go() {
    isolated(
        "tests::m5b_clear_keeps_hf_ini_when_hf_token_cannot_go",
        crate::tests::hf_token::m5b_clear_keeps_hf_ini_when_hf_token_cannot_go,
    );
}
#[test]
fn m5j_clear_removes_the_temp_files_a_crash_left() {
    isolated(
        "tests::m5j_clear_removes_the_temp_files_a_crash_left",
        crate::tests::hf_token::m5j_clear_removes_the_temp_files_a_crash_left,
    );
}

#[test]
fn m5j_clear_keeps_hf_ini_when_its_temp_cannot_go() {
    isolated(
        "tests::m5j_clear_keeps_hf_ini_when_its_temp_cannot_go",
        crate::tests::hf_token::m5j_clear_keeps_hf_ini_when_its_temp_cannot_go,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn m5b_the_dbus_client_round_trips_the_hf_record() {
    isolated(
        "tests::m5b_the_dbus_client_round_trips_the_hf_record",
        crate::tests::dbus_client::m5b_the_dbus_client_round_trips_the_hf_record,
    );
}

// GW2a (ARCHITECTURE.md "The gateway (R11"): one isolated phase per test in `gw2_api_keys.rs`.
#[test]
fn gw2_create_returns_a_key_of_the_drawn_secret() {
    isolated(
        "tests::gw2_create_returns_a_key_of_the_drawn_secret",
        crate::tests::gw2_api_keys::gw2_create_returns_a_key_of_the_drawn_secret,
    );
}
#[test]
fn gw2_the_record_holds_the_hash_and_never_the_key_text() {
    isolated(
        "tests::gw2_the_record_holds_the_hash_and_never_the_key_text",
        crate::tests::gw2_api_keys::gw2_the_record_holds_the_hash_and_never_the_key_text,
    );
}
#[cfg(unix)]
#[test]
fn gw2_the_record_is_written_0600() {
    isolated(
        "tests::gw2_the_record_is_written_0600",
        crate::tests::gw2_api_keys::gw2_the_record_is_written_0600,
    );
}
#[test]
fn gw2_a_create_leaves_no_temp_file_beside_the_record() {
    isolated(
        "tests::gw2_a_create_leaves_no_temp_file_beside_the_record",
        crate::tests::gw2_api_keys::gw2_a_create_leaves_no_temp_file_beside_the_record,
    );
}
#[test]
fn gw2_an_as_create_records_the_principal_as_created_by() {
    isolated(
        "tests::gw2_an_as_create_records_the_principal_as_created_by",
        crate::tests::gw2_api_keys::gw2_an_as_create_records_the_principal_as_created_by,
    );
}
#[test]
fn gw2_the_key_text_never_reaches_the_action_log() {
    isolated(
        "tests::gw2_the_key_text_never_reaches_the_action_log",
        crate::tests::gw2_api_keys::gw2_the_key_text_never_reaches_the_action_log,
    );
}
#[test]
fn gw2_list_answers_rows_without_the_hash() {
    isolated(
        "tests::gw2_list_answers_rows_without_the_hash",
        crate::tests::gw2_api_keys::gw2_list_answers_rows_without_the_hash,
    );
}
#[test]
fn gw2_list_with_no_record_answers_no_keys() {
    isolated(
        "tests::gw2_list_with_no_record_answers_no_keys",
        crate::tests::gw2_api_keys::gw2_list_with_no_record_answers_no_keys,
    );
}
#[test]
fn gw2_delete_removes_one_key_and_keeps_the_others() {
    isolated(
        "tests::gw2_delete_removes_one_key_and_keeps_the_others",
        crate::tests::gw2_api_keys::gw2_delete_removes_one_key_and_keeps_the_others,
    );
}
#[test]
fn gw2_delete_of_an_unknown_id_is_refused_and_writes_nothing() {
    isolated(
        "tests::gw2_delete_of_an_unknown_id_is_refused_and_writes_nothing",
        crate::tests::gw2_api_keys::gw2_delete_of_an_unknown_id_is_refused_and_writes_nothing,
    );
}
#[test]
fn gw2_create_past_64_keys_is_refused_and_keeps_the_record() {
    isolated(
        "tests::gw2_create_past_64_keys_is_refused_and_keeps_the_record",
        crate::tests::gw2_api_keys::gw2_create_past_64_keys_is_refused_and_keeps_the_record,
    );
}
#[test]
fn gw2_a_corrupt_record_lists_as_an_error_not_as_no_keys() {
    isolated(
        "tests::gw2_a_corrupt_record_lists_as_an_error_not_as_no_keys",
        crate::tests::gw2_api_keys::gw2_a_corrupt_record_lists_as_an_error_not_as_no_keys,
    );
}
#[test]
fn gw2_a_create_over_a_corrupt_record_keeps_its_bytes() {
    isolated(
        "tests::gw2_a_create_over_a_corrupt_record_keeps_its_bytes",
        crate::tests::gw2_api_keys::gw2_a_create_over_a_corrupt_record_keeps_its_bytes,
    );
}
#[test]
fn gw2_an_entropy_failure_is_an_error_and_writes_nothing() {
    isolated(
        "tests::gw2_an_entropy_failure_is_an_error_and_writes_nothing",
        crate::tests::gw2_api_keys::gw2_an_entropy_failure_is_an_error_and_writes_nothing,
    );
}
#[cfg(unix)]
#[test]
fn gw2_a_failed_write_keeps_the_record_as_it_was() {
    isolated(
        "tests::gw2_a_failed_write_keeps_the_record_as_it_was",
        crate::tests::gw2_api_keys::gw2_a_failed_write_keeps_the_record_as_it_was,
    );
}

// GW2a review pins (the creator's account name, the name rule, the bounds): `gw2_api_keys.rs`.
#[test]
fn gw2_a_plain_create_records_the_callers_account_name() {
    isolated(
        "tests::gw2_a_plain_create_records_the_callers_account_name",
        crate::tests::gw2_api_keys::gw2_a_plain_create_records_the_callers_account_name,
    );
}
#[test]
fn gw2_a_plain_create_with_no_account_name_is_refused_and_writes_nothing() {
    isolated("tests::gw2_a_plain_create_with_no_account_name_is_refused_and_writes_nothing", crate::tests::gw2_api_keys::gw2_a_plain_create_with_no_account_name_is_refused_and_writes_nothing);
}
#[test]
fn gw2_a_key_name_the_rules_refuse_is_refused_and_nothing_is_written() {
    isolated("tests::gw2_a_key_name_the_rules_refuse_is_refused_and_nothing_is_written", crate::tests::gw2_api_keys::gw2_a_key_name_the_rules_refuse_is_refused_and_nothing_is_written);
}
#[test]
fn gw2_a_refused_key_name_is_not_held_by_the_error() {
    isolated(
        "tests::gw2_a_refused_key_name_is_not_held_by_the_error",
        crate::tests::gw2_api_keys::gw2_a_refused_key_name_is_not_held_by_the_error,
    );
}
#[test]
fn gw2_a_create_over_an_oversize_record_is_refused_and_keeps_its_bytes() {
    isolated("tests::gw2_a_create_over_an_oversize_record_is_refused_and_keeps_its_bytes", crate::tests::gw2_api_keys::gw2_a_create_over_an_oversize_record_is_refused_and_keeps_its_bytes);
}
#[test]
fn gw2_a_delete_on_a_corrupt_record_is_refused_and_keeps_its_bytes() {
    isolated(
        "tests::gw2_a_delete_on_a_corrupt_record_is_refused_and_keeps_its_bytes",
        crate::tests::gw2_api_keys::gw2_a_delete_on_a_corrupt_record_is_refused_and_keeps_its_bytes,
    );
}
#[test]
fn gw2_a_delete_logs_no_pasted_key() {
    isolated(
        "tests::gw2_a_delete_logs_no_pasted_key",
        crate::tests::gw2_api_keys::gw2_a_delete_logs_no_pasted_key,
    );
}

// GW2a review corrections: `gw2_api_keys.rs`.
#[test]
fn gw2_a_refused_key_name_is_refused_under_its_own_key() {
    isolated(
        "tests::gw2_a_refused_key_name_is_refused_under_its_own_key",
        crate::tests::gw2_api_keys::gw2_a_refused_key_name_is_refused_under_its_own_key,
    );
}
#[test]
fn gw2_list_and_delete_as_a_member_of_pai_are_allowed() {
    isolated(
        "tests::gw2_list_and_delete_as_a_member_of_pai_are_allowed",
        crate::tests::gw2_api_keys::gw2_list_and_delete_as_a_member_of_pai_are_allowed,
    );
}
#[cfg(unix)]
#[test]
fn gw2_a_rewrite_leaves_the_record_0600() {
    isolated(
        "tests::gw2_a_rewrite_leaves_the_record_0600",
        crate::tests::gw2_api_keys::gw2_a_rewrite_leaves_the_record_0600,
    );
}
#[test]
fn gw2_a_creator_the_rules_refuse_is_refused_as_api_key_no_account() {
    isolated(
        "tests::gw2_a_creator_the_rules_refuse_is_refused_as_api_key_no_account",
        crate::tests::gw2_api_keys::gw2_a_creator_the_rules_refuse_is_refused_as_api_key_no_account,
    );
}

// GW2b (ARCHITECTURE.md "The gateway (R11"): the key verbs over both clients, one isolated phase per test.
#[cfg(target_os = "linux")]
#[test]
fn gw2b_the_dbus_client_round_trips_the_keys() {
    isolated(
        "tests::gw2b_the_dbus_client_round_trips_the_keys",
        crate::tests::dbus_client::gw2b_the_dbus_client_round_trips_the_keys,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn gw2b_the_dbus_client_refuses_an_unknown_key_id_as_its_refusal() {
    isolated(
        "tests::gw2b_the_dbus_client_refuses_an_unknown_key_id_as_its_refusal",
        crate::tests::dbus_client::gw2b_the_dbus_client_refuses_an_unknown_key_id_as_its_refusal,
    );
}

#[cfg(unix)]
#[test]
fn gw2b_the_pipe_client_round_trips_the_keys() {
    isolated(
        "tests::gw2b_the_pipe_client_round_trips_the_keys",
        crate::tests::pipe_client::gw2b_the_pipe_client_round_trips_the_keys,
    );
}

#[cfg(unix)]
#[test]
fn gw2b_the_pipe_client_refuses_an_unknown_key_id_as_its_refusal() {
    isolated(
        "tests::gw2b_the_pipe_client_refuses_an_unknown_key_id_as_its_refusal",
        crate::tests::pipe_client::gw2b_the_pipe_client_refuses_an_unknown_key_id_as_its_refusal,
    );
}

// GW9a (ARCHITECTURE.md "GW9, tags"): the answer carries each model's tags.
#[test]
fn gw9a_each_model_carries_its_profiles_tags() {
    isolated(
        "tests::gw9a_each_model_carries_its_profiles_tags",
        crate::tests::gw2d_gateway_config::gw9a_each_model_carries_its_profiles_tags_phase,
    );
}

#[test]
fn gw9a_a_saved_tag_list_changes_the_next_answer() {
    isolated(
        "tests::gw9a_a_saved_tag_list_changes_the_next_answer",
        crate::tests::gw2d_gateway_config::gw9a_a_saved_tag_list_changes_the_next_answer_phase,
    );
}

#[test]
fn gw9a_an_unreadable_tag_record_is_no_tags_and_one_line() {
    isolated(
        "tests::gw9a_an_unreadable_tag_record_is_no_tags_and_one_line",
        crate::tests::gw2d_gateway_config::gw9a_an_unreadable_tag_record_is_no_tags_and_one_line_phase,
    );
}

#[test]
fn gw9a_each_engines_rows_carry_their_own_tags() {
    isolated(
        "tests::gw9a_each_engines_rows_carry_their_own_tags",
        crate::tests::s7a_gateway_strata::gw9a_each_engines_rows_carry_their_own_tags_phase,
    );
}

#[test]
fn gw9a_each_engines_tag_record_is_noted_on_its_own() {
    isolated(
        "tests::gw9a_each_engines_tag_record_is_noted_on_its_own",
        crate::tests::s7a_gateway_strata::gw9a_each_engines_tag_record_is_noted_on_its_own_phase,
    );
}

// GW2b2 (ARCHITECTURE.md "The gateway (R11"): one isolated phase per test in `gw2d_gateway_config.rs`.
#[test]
fn gw2d_the_config_answers_each_instance_with_its_row() {
    isolated(
        "tests::gw2d_the_config_answers_each_instance_with_its_row",
        crate::tests::gw2d_gateway_config::gw2d_the_config_answers_each_instance_with_its_row_phase,
    );
}

#[test]
fn gw2d_same_served_name_of_two_profiles_answers_each_own_original() {
    isolated(
        "tests::gw2d_same_served_name_of_two_profiles_answers_each_own_original",
        crate::tests::gw2d_gateway_config::gw2d_same_served_name_of_two_profiles_answers_each_own_original_phase,
    );
}

#[test]
fn gw2d_two_instances_of_one_profile_answer_one_model_token() {
    isolated(
        "tests::gw2d_two_instances_of_one_profile_answer_one_model_token",
        crate::tests::gw2d_gateway_config::gw2d_two_instances_of_one_profile_answer_one_model_token_phase,
    );
}

#[test]
fn gw2d_the_keys_are_their_id_and_hash_only() {
    isolated(
        "tests::gw2d_the_keys_are_their_id_and_hash_only",
        crate::tests::gw2d_gateway_config::gw2d_the_keys_are_their_id_and_hash_only_phase,
    );
}

#[test]
fn gw2d_no_record_and_no_instances_answer_an_empty_config() {
    isolated(
        "tests::gw2d_no_record_and_no_instances_answer_an_empty_config",
        crate::tests::gw2d_gateway_config::gw2d_no_record_and_no_instances_answer_an_empty_config_phase,
    );
}

#[test]
fn gw2d_a_corrupt_key_record_is_no_keys_and_the_rows_are_answered() {
    isolated(
        "tests::gw2d_a_corrupt_key_record_is_no_keys_and_the_rows_are_answered",
        crate::tests::gw2d_gateway_config::gw2d_a_corrupt_key_record_is_no_keys_and_the_rows_are_answered_phase,
    );
}

#[test]
fn gw2d_an_unreadable_key_record_is_an_error() {
    isolated(
        "tests::gw2d_an_unreadable_key_record_is_an_error",
        crate::tests::gw2d_gateway_config::gw2d_an_unreadable_key_record_is_an_error_phase,
    );
}

#[test]
fn gw2d_a_missing_render_is_a_row_with_no_models() {
    isolated(
        "tests::gw2d_a_missing_render_is_a_row_with_no_models",
        crate::tests::gw2d_gateway_config::gw2d_a_missing_render_is_a_row_with_no_models_phase,
    );
}

#[test]
fn gw2d_an_unresolvable_address_is_no_row() {
    isolated(
        "tests::gw2d_an_unresolvable_address_is_no_row",
        crate::tests::gw2d_gateway_config::gw2d_an_unresolvable_address_is_no_row_phase,
    );
}

#[test]
fn gw2d_an_unknown_state_is_no_row() {
    isolated(
        "tests::gw2d_an_unknown_state_is_no_row",
        crate::tests::gw2d_gateway_config::gw2d_an_unknown_state_is_no_row_phase,
    );
}

#[test]
fn gw2d_a_caller_other_than_the_gateway_is_refused_before_any_file_is_read() {
    isolated(
        "tests::gw2d_a_caller_other_than_the_gateway_is_refused_before_any_file_is_read",
        crate::tests::gw2d_gateway_config::gw2d_a_caller_other_than_the_gateway_is_refused_before_any_file_is_read_phase,
    );
}

#[test]
fn gw2d_the_gateway_account_is_refused_the_key_verbs() {
    isolated(
        "tests::gw2d_the_gateway_account_is_refused_the_key_verbs",
        crate::tests::gw2d_gateway_config::gw2d_the_gateway_account_is_refused_the_key_verbs_phase,
    );
}

#[test]
fn gw2d_the_gateway_account_is_refused_the_configure_verbs() {
    isolated(
        "tests::gw2d_the_gateway_account_is_refused_the_configure_verbs",
        crate::tests::gw2d_gateway_config::gw2d_the_gateway_account_is_refused_the_configure_verbs_phase,
    );
}

#[test]
fn gw2d_the_gateway_account_is_refused_before_the_authority_is_asked() {
    isolated(
        "tests::gw2d_the_gateway_account_is_refused_before_the_authority_is_asked",
        crate::tests::gw2d_gateway_config::gw2d_the_gateway_account_is_refused_before_the_authority_is_asked_phase,
    );
}

#[test]
fn gw2d_the_gateway_listen_port_is_not_proposed_to_an_instance() {
    isolated(
        "tests::gw2d_the_gateway_listen_port_is_not_proposed_to_an_instance",
        crate::tests::gw2d_gateway_config::gw2d_the_gateway_listen_port_is_not_proposed_to_an_instance_phase,
    );
}

#[test]
fn gw2d_no_gateway_ini_leaves_23600_free() {
    isolated(
        "tests::gw2d_no_gateway_ini_leaves_23600_free",
        crate::tests::gw2d_gateway_config::gw2d_no_gateway_ini_leaves_23600_free_phase,
    );
}

#[test]
fn gw2d_a_gateway_ini_without_listen_holds_23600() {
    isolated(
        "tests::gw2d_a_gateway_ini_without_listen_holds_23600",
        crate::tests::gw2d_gateway_config::gw2d_a_gateway_ini_without_listen_holds_23600_phase,
    );
}

#[test]
fn gw2d_an_unparsable_gateway_ini_holds_nothing() {
    isolated(
        "tests::gw2d_an_unparsable_gateway_ini_holds_nothing",
        crate::tests::gw2d_gateway_config::gw2d_an_unparsable_gateway_ini_holds_nothing_phase,
    );
}

#[test]
fn gw2d_an_address_on_the_gateways_port_is_refused_by_set_instance_address() {
    isolated(
        "tests::gw2d_an_address_on_the_gateways_port_is_refused_by_set_instance_address",
        crate::tests::gw2d_gateway_config::gw2d_an_address_on_the_gateways_port_is_refused_by_set_instance_address_phase,
    );
}

#[test]
fn brief47_a_server_file_with_a_bad_nccl_ifname_is_refused() {
    isolated(
        "tests::brief47_a_server_file_with_a_bad_nccl_ifname_is_refused",
        crate::tests::gw2d_gateway_config::brief47_a_server_file_with_a_bad_nccl_ifname_is_refused_phase,
    );
}

#[test]
fn gw2d_a_server_file_save_onto_the_gateways_port_is_refused() {
    isolated(
        "tests::gw2d_a_server_file_save_onto_the_gateways_port_is_refused",
        crate::tests::gw2d_gateway_config::gw2d_a_server_file_save_onto_the_gateways_port_is_refused_phase,
    );
}

#[test]
fn gw2d_a_named_profile_is_answered_by_its_served_name_and_pool_id() {
    isolated(
        "tests::gw2d_a_named_profile_is_answered_by_its_served_name_and_pool_id",
        crate::tests::gw2d_gateway_config::gw2d_a_named_profile_is_answered_by_its_served_name_and_pool_id_phase,
    );
}

#[test]
fn gw2d_a_section_the_pool_no_longer_holds_is_no_model() {
    isolated(
        "tests::gw2d_a_section_the_pool_no_longer_holds_is_no_model",
        crate::tests::gw2d_gateway_config::gw2d_a_section_the_pool_no_longer_holds_is_no_model_phase,
    );
}

#[test]
fn gw2d_the_star_section_is_never_a_model() {
    isolated(
        "tests::gw2d_the_star_section_is_never_a_model",
        crate::tests::gw2d_gateway_config::gw2d_the_star_section_is_never_a_model_phase,
    );
}

#[test]
fn gw2d_an_unnamed_profile_is_answered_by_its_id() {
    isolated(
        "tests::gw2d_an_unnamed_profile_is_answered_by_its_id",
        crate::tests::gw2d_gateway_config::gw2d_an_unnamed_profile_is_answered_by_its_id_phase,
    );
}

#[test]
fn gw2d_a_non_utf8_key_record_is_no_keys_and_the_rows_are_answered() {
    isolated(
        "tests::gw2d_a_non_utf8_key_record_is_no_keys_and_the_rows_are_answered",
        crate::tests::gw2d_gateway_config::gw2d_a_non_utf8_key_record_is_no_keys_and_the_rows_are_answered_phase,
    );
}

#[test]
fn gw2d_an_io_error_on_instances_ini_fails_the_call() {
    isolated(
        "tests::gw2d_an_io_error_on_instances_ini_fails_the_call",
        crate::tests::gw2d_gateway_config::gw2d_an_io_error_on_instances_ini_fails_the_call_phase,
    );
}

#[test]
fn gw2d_an_io_error_on_models_ini_fails_the_call() {
    isolated(
        "tests::gw2d_an_io_error_on_models_ini_fails_the_call",
        crate::tests::gw2d_gateway_config::gw2d_an_io_error_on_models_ini_fails_the_call_phase,
    );
}

#[test]
fn gw2d_an_io_error_on_instance_profiles_ini_fails_the_call() {
    isolated(
        "tests::gw2d_an_io_error_on_instance_profiles_ini_fails_the_call",
        crate::tests::gw2d_gateway_config::gw2d_an_io_error_on_instance_profiles_ini_fails_the_call_phase,
    );
}

#[test]
fn gw2d_an_unresolvable_later_host_keeps_the_row() {
    isolated(
        "tests::gw2d_an_unresolvable_later_host_keeps_the_row",
        crate::tests::gw2d_gateway_config::gw2d_an_unresolvable_later_host_keeps_the_row_phase,
    );
}

#[test]
fn gw2d_a_wildcard_address_is_answered_as_its_loopback() {
    isolated(
        "tests::gw2d_a_wildcard_address_is_answered_as_its_loopback",
        crate::tests::gw2d_gateway_config::gw2d_a_wildcard_address_is_answered_as_its_loopback_phase,
    );
}

#[test]
fn gw2d_the_rows_are_in_raw_id_order() {
    isolated(
        "tests::gw2d_the_rows_are_in_raw_id_order",
        crate::tests::gw2d_gateway_config::gw2d_the_rows_are_in_raw_id_order_phase,
    );
}

#[test]
fn gw2d_the_revision_names_the_answer() {
    isolated(
        "tests::gw2d_the_revision_names_the_answer",
        crate::tests::gw2d_gateway_config::gw2d_the_revision_names_the_answer_phase,
    );
}

// 13f (PLAN.md, the gateway bug of 2026-12-10): the address of an instance
// pending restart comes from its `applied` record's launched address, one phase
// per test in `gw2d_gateway_config.rs`.
#[test]
fn gw2d_pending_restart_answers_the_launched_address() {
    isolated(
        "tests::gw2d_pending_restart_answers_the_launched_address",
        crate::tests::gw2d_gateway_config::gw2d_pending_restart_answers_the_launched_address_phase,
    );
}

#[cfg(unix)]
#[test]
fn gw2d_pending_restart_a_symlinked_applied_answers_the_record_address() {
    isolated(
        "tests::gw2d_pending_restart_a_symlinked_applied_answers_the_record_address",
        crate::tests::gw2d_gateway_config::gw2d_pending_restart_a_symlinked_applied_answers_the_record_address_phase,
    );
}

#[test]
fn gw2d_not_pending_restart_answers_the_record_address() {
    isolated(
        "tests::gw2d_not_pending_restart_answers_the_record_address",
        crate::tests::gw2d_gateway_config::gw2d_not_pending_restart_answers_the_record_address_phase,
    );
}

#[test]
fn gw2d_a_stopped_pending_row_answers_the_record_address() {
    isolated(
        "tests::gw2d_a_stopped_pending_row_answers_the_record_address",
        crate::tests::gw2d_gateway_config::gw2d_a_stopped_pending_row_answers_the_record_address_phase,
    );
}

#[test]
fn gw2d_the_applied_file_carries_the_launched_address() {
    isolated(
        "tests::gw2d_the_applied_file_carries_the_launched_address",
        crate::tests::gw2d_gateway_config::gw2d_the_applied_file_carries_the_launched_address_phase,
    );
}

// NK1 (ARCHITECTURE.md "No key, no header"): `keyless` in the answer, one phase per test in `gw2d_gateway_config.rs`.

#[test]
fn nk1_a_missing_record_is_keyless() {
    isolated(
        "tests::nk1_a_missing_record_is_keyless",
        crate::tests::gw2d_gateway_config::nk1_a_missing_record_is_keyless_phase,
    );
}

#[test]
fn nk1_an_empty_record_is_keyless() {
    isolated(
        "tests::nk1_an_empty_record_is_keyless",
        crate::tests::gw2d_gateway_config::nk1_an_empty_record_is_keyless_phase,
    );
}

#[test]
fn nk1_a_record_with_a_key_is_not_keyless() {
    isolated(
        "tests::nk1_a_record_with_a_key_is_not_keyless",
        crate::tests::gw2d_gateway_config::nk1_a_record_with_a_key_is_not_keyless_phase,
    );
}

#[test]
fn nk1_a_corrupt_record_is_not_keyless() {
    isolated(
        "tests::nk1_a_corrupt_record_is_not_keyless",
        crate::tests::gw2d_gateway_config::nk1_a_corrupt_record_is_not_keyless_phase,
    );
}

#[test]
fn nk1_a_non_utf8_record_is_not_keyless() {
    isolated(
        "tests::nk1_a_non_utf8_record_is_not_keyless",
        crate::tests::gw2d_gateway_config::nk1_a_non_utf8_record_is_not_keyless_phase,
    );
}

#[test]
fn nk1_an_unreadable_record_fails_the_call() {
    isolated(
        "tests::nk1_an_unreadable_record_fails_the_call",
        crate::tests::gw2d_gateway_config::nk1_an_unreadable_record_fails_the_call_phase,
    );
}

#[test]
fn nk1_the_keyless_field_changes_the_revision() {
    isolated(
        "tests::nk1_the_keyless_field_changes_the_revision",
        crate::tests::gw2d_gateway_config::nk1_the_keyless_field_changes_the_revision_phase,
    );
}

#[test]
fn nk1_a_record_over_the_size_bound_is_not_keyless() {
    isolated(
        "tests::nk1_a_record_over_the_size_bound_is_not_keyless",
        crate::tests::gw2d_gateway_config::nk1_a_record_over_the_size_bound_is_not_keyless_phase,
    );
}

#[test]
fn gw2d_a_root_caller_and_a_pai_member_are_refused_the_configuration() {
    isolated(
        "tests::gw2d_a_root_caller_and_a_pai_member_are_refused_the_configuration",
        crate::tests::gw2d_gateway_config::gw2d_a_root_caller_and_a_pai_member_are_refused_the_configuration_phase,
    );
}

#[test]
fn gw2d_the_gateway_account_is_refused_a_quiet_verb_before_the_question() {
    isolated(
        "tests::gw2d_the_gateway_account_is_refused_a_quiet_verb_before_the_question",
        crate::tests::gw2d_gateway_config::gw2d_the_gateway_account_is_refused_a_quiet_verb_before_the_question_phase,
    );
}

#[test]
fn p2_first_create_proposes_23620() {
    isolated(
        "tests::p2_first_create_proposes_23620",
        crate::manager::service::p2_first_create_proposes_23620_e2e,
    );
}

#[test]
fn p2_second_create_proposes_23621() {
    isolated(
        "tests::p2_second_create_proposes_23621",
        crate::manager::service::p2_second_create_proposes_23621_e2e,
    );
}

#[test]
fn p2_proposal_skips_a_port_an_instance_holds() {
    isolated(
        "tests::p2_proposal_skips_a_port_an_instance_holds",
        crate::manager::service::p2_proposal_skips_a_port_an_instance_holds_e2e,
    );
}

#[test]
fn p2_proposal_skips_the_web_service_port() {
    isolated(
        "tests::p2_proposal_skips_the_web_service_port",
        crate::manager::service::p2_proposal_skips_the_web_service_port_e2e,
    );
}

#[test]
fn p2_proposal_skips_the_gateway_port() {
    isolated(
        "tests::p2_proposal_skips_the_gateway_port",
        crate::manager::service::p2_proposal_skips_the_gateway_port_e2e,
    );
}

#[test]
fn p2_a_full_range_refuses_no_free_port() {
    isolated(
        "tests::p2_a_full_range_refuses_no_free_port",
        crate::manager::service::p2_a_full_range_refuses_no_free_port_e2e,
    );
}

#[test]
fn p2_a_bad_engine_ports_refuses_the_proposal_with_its_value() {
    isolated(
        "tests::p2_a_bad_engine_ports_refuses_the_proposal_with_its_value",
        crate::manager::service::p2_a_bad_engine_ports_refuses_the_proposal_with_its_value_e2e,
    );
}

#[test]
fn p2_a_bad_engine_ports_leaves_an_explicit_port_working() {
    isolated(
        "tests::p2_a_bad_engine_ports_leaves_an_explicit_port_working",
        crate::manager::service::p2_a_bad_engine_ports_leaves_an_explicit_port_working_e2e,
    );
}

#[test]
fn p2_an_unreadable_manager_ini_refuses_the_proposal_as_io() {
    isolated(
        "tests::p2_an_unreadable_manager_ini_refuses_the_proposal_as_io",
        crate::manager::service::p2_an_unreadable_manager_ini_refuses_the_proposal_as_io_e2e,
    );
}

#[test]
fn p2_an_explicit_port_outside_the_range_is_created() {
    isolated(
        "tests::p2_an_explicit_port_outside_the_range_is_created",
        crate::manager::service::p2_an_explicit_port_outside_the_range_is_created_e2e,
    );
}

#[test]
fn p2_a_component_port_on_another_address_is_refused_on_create() {
    isolated(
        "tests::p2_a_component_port_on_another_address_is_refused_on_create",
        crate::manager::service::p2_a_component_port_on_another_address_is_refused_on_create_e2e,
    );
}

#[test]
fn p2_the_gateways_port_on_another_address_is_refused_on_create() {
    isolated(
        "tests::p2_the_gateways_port_on_another_address_is_refused_on_create",
        crate::manager::service::p2_the_gateways_port_on_another_address_is_refused_on_create_e2e,
    );
}

#[test]
fn p2_a_component_port_on_another_address_is_refused_on_set_address() {
    isolated(
        "tests::p2_a_component_port_on_another_address_is_refused_on_set_address",
        crate::manager::service::p2_a_component_port_on_another_address_is_refused_on_set_address_e2e,
    );
}

#[test]
fn p2_a_server_file_save_on_another_address_keeps_the_rule() {
    isolated(
        "tests::p2_a_server_file_save_on_another_address_keeps_the_rule",
        crate::manager::service::p2_a_server_file_save_on_another_address_keeps_the_rule_e2e,
    );
}

#[test]
fn p2_an_instance_already_on_a_component_port_is_left_as_it_is() {
    isolated(
        "tests::p2_an_instance_already_on_a_component_port_is_left_as_it_is",
        crate::manager::service::p2_an_instance_already_on_a_component_port_is_left_as_it_is_e2e,
    );
}

#[test]
fn p2_the_gateways_port_on_another_address_is_refused_on_set_address() {
    isolated(
        "tests::p2_the_gateways_port_on_another_address_is_refused_on_set_address",
        crate::manager::service::p2_the_gateways_port_on_another_address_is_refused_on_set_address_e2e,
    );
}

#[test]
fn p2_a_hostname_only_set_address_on_a_component_port_is_refused() {
    isolated(
        "tests::p2_a_hostname_only_set_address_on_a_component_port_is_refused",
        crate::manager::service::p2_a_hostname_only_set_address_on_a_component_port_is_refused_e2e,
    );
}

#[test]
fn p2_a_wildcard_v4_bff_listen_refuses_its_port_on_create() {
    isolated(
        "tests::p2_a_wildcard_v4_bff_listen_refuses_its_port_on_create",
        crate::manager::service::p2_a_wildcard_v4_bff_listen_refuses_its_port_on_create_e2e,
    );
}

#[test]
fn p2_a_wildcard_v6_bff_listen_refuses_its_port_on_create() {
    isolated(
        "tests::p2_a_wildcard_v6_bff_listen_refuses_its_port_on_create",
        crate::manager::service::p2_a_wildcard_v6_bff_listen_refuses_its_port_on_create_e2e,
    );
}

#[test]
fn p2_an_unreadable_bff_ini_holds_nothing() {
    isolated(
        "tests::p2_an_unreadable_bff_ini_holds_nothing",
        crate::manager::service::p2_an_unreadable_bff_ini_holds_nothing_e2e,
    );
}

#[test]
fn p2_the_last_port_of_the_range_is_proposed_when_the_rest_are_held() {
    isolated(
        "tests::p2_the_last_port_of_the_range_is_proposed_when_the_rest_are_held",
        crate::manager::service::p2_the_last_port_of_the_range_is_proposed_when_the_rest_are_held_e2e,
    );
}

// NS2 (ARCHITECTURE.md step 13f): one isolated phase per test in `ns2_node_settings.rs`.
#[test]
fn ns2_the_four_values_are_answered_with_the_line_and_the_effective_value() {
    isolated(
        "tests::ns2_the_four_values_are_answered_with_the_line_and_the_effective_value",
        crate::tests::ns2_node_settings::ns2_the_four_values_are_answered_with_the_line_and_the_effective_value_phase,
    )
}

#[test]
fn ns2_a_node_with_no_files_answers_the_defaults() {
    isolated(
        "tests::ns2_a_node_with_no_files_answers_the_defaults",
        crate::tests::ns2_node_settings::ns2_a_node_with_no_files_answers_the_defaults_phase,
    )
}

#[test]
fn ns2_a_refused_range_and_a_refused_folder_carry_their_reasons() {
    isolated(
        "tests::ns2_a_refused_range_and_a_refused_folder_carry_their_reasons",
        crate::tests::ns2_node_settings::ns2_a_refused_range_and_a_refused_folder_carry_their_reasons_phase,
    )
}

#[test]
fn ns2_a_listen_that_is_no_address_carries_node_listen_invalid() {
    isolated(
        "tests::ns2_a_listen_that_is_no_address_carries_node_listen_invalid",
        crate::tests::ns2_node_settings::ns2_a_listen_that_is_no_address_carries_node_listen_invalid_phase,
    )
}

#[test]
fn ns2_an_unreadable_manager_ini_is_node_file_unreadable() {
    isolated(
        "tests::ns2_an_unreadable_manager_ini_is_node_file_unreadable",
        crate::tests::ns2_node_settings::ns2_an_unreadable_manager_ini_is_node_file_unreadable_phase,
    )
}

#[test]
fn ns2_a_gateway_ini_with_no_unit_is_not_installed() {
    isolated(
        "tests::ns2_a_gateway_ini_with_no_unit_is_not_installed",
        crate::tests::ns2_node_settings::ns2_a_gateway_ini_with_no_unit_is_not_installed_phase,
    )
}

#[test]
fn ns2_a_unit_with_no_gateway_ini_is_not_installed() {
    isolated(
        "tests::ns2_a_unit_with_no_gateway_ini_is_not_installed",
        crate::tests::ns2_node_settings::ns2_a_unit_with_no_gateway_ini_is_not_installed_phase,
    )
}

#[test]
fn ns2_an_installed_gateway_answers_enabled_and_state() {
    isolated(
        "tests::ns2_an_installed_gateway_answers_enabled_and_state",
        crate::tests::ns2_node_settings::ns2_an_installed_gateway_answers_enabled_and_state_phase,
    )
}

#[test]
fn ns2_a_failing_unit_state_fails_the_call() {
    isolated(
        "tests::ns2_a_failing_unit_state_fails_the_call",
        crate::tests::ns2_node_settings::ns2_a_failing_unit_state_fails_the_call_phase,
    )
}

#[test]
fn ns2_the_gateway_account_is_refused_and_nothing_is_read() {
    isolated(
        "tests::ns2_the_gateway_account_is_refused_and_nothing_is_read",
        crate::tests::ns2_node_settings::ns2_the_gateway_account_is_refused_and_nothing_is_read_phase,
    )
}

#[test]
fn ns2_a_caller_with_no_right_is_answered() {
    isolated(
        "tests::ns2_a_caller_with_no_right_is_answered",
        crate::tests::ns2_node_settings::ns2_a_caller_with_no_right_is_answered_phase,
    )
}

#[test]
fn nk2_a_key_gives_no() {
    isolated(
        "tests::nk2_a_key_gives_no",
        crate::tests::ns2_node_settings::nk2_a_key_gives_no_phase,
    )
}

#[test]
fn nk2_no_key_on_all_addresses_gives_network() {
    isolated(
        "tests::nk2_no_key_on_all_addresses_gives_network",
        crate::tests::ns2_node_settings::nk2_no_key_on_all_addresses_gives_network_phase,
    )
}

#[test]
fn nk2_no_key_on_loopback_gives_loopback() {
    isolated(
        "tests::nk2_no_key_on_loopback_gives_loopback",
        crate::tests::ns2_node_settings::nk2_no_key_on_loopback_gives_loopback_phase,
    )
}

#[test]
fn nk2_a_gateway_not_installed_gives_no() {
    isolated(
        "tests::nk2_a_gateway_not_installed_gives_no",
        crate::tests::ns2_node_settings::nk2_a_gateway_not_installed_gives_no_phase,
    )
}

#[test]
fn nk2_an_unresolvable_listen_with_no_key_gives_network() {
    isolated(
        "tests::nk2_an_unresolvable_listen_with_no_key_gives_network",
        crate::tests::ns2_node_settings::nk2_an_unresolvable_listen_with_no_key_gives_network_phase,
    )
}

#[test]
fn nk2_an_unparsable_record_gives_no() {
    isolated(
        "tests::nk2_an_unparsable_record_gives_no",
        crate::tests::ns2_node_settings::nk2_an_unparsable_record_gives_no_phase,
    )
}

#[test]
fn nk2_an_unreadable_key_record_gives_network() {
    isolated(
        "tests::nk2_an_unreadable_key_record_gives_network",
        crate::tests::ns2_node_settings::nk2_an_unreadable_key_record_gives_network_phase,
    )
}

#[test]
fn nk2_a_bind_resolving_to_no_address_gives_network() {
    isolated(
        "tests::nk2_a_bind_resolving_to_no_address_gives_network",
        crate::tests::ns2_node_settings::nk2_a_bind_resolving_to_no_address_gives_network_phase,
    )
}

#[test]
fn nk2_a_mixed_loopback_and_lan_bind_gives_network() {
    isolated(
        "tests::nk2_a_mixed_loopback_and_lan_bind_gives_network",
        crate::tests::ns2_node_settings::nk2_a_mixed_loopback_and_lan_bind_gives_network_phase,
    )
}

#[test]
fn nk2_a_wildcard_listen_gives_network() {
    isolated(
        "tests::nk2_a_wildcard_listen_gives_network",
        crate::tests::ns2_node_settings::nk2_a_wildcard_listen_gives_network_phase,
    )
}

#[test]
fn nk2_an_unreadable_gateway_ini_gives_network() {
    isolated(
        "tests::nk2_an_unreadable_gateway_ini_gives_network",
        crate::tests::ns2_node_settings::nk2_an_unreadable_gateway_ini_gives_network_phase,
    )
}

#[cfg(unix)]
#[test]
fn ns4_the_pipe_client_writes_a_node_setting_and_decodes_its_refusal() {
    isolated(
        "tests::ns4_the_pipe_client_writes_a_node_setting_and_decodes_its_refusal",
        crate::tests::pipe_client::ns4_the_pipe_client_writes_a_node_setting_and_decodes_its_refusal,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ns4_the_dbus_client_writes_a_node_setting() {
    isolated(
        "tests::ns4_the_dbus_client_writes_a_node_setting",
        dbus_client::ns4_the_dbus_client_writes_a_node_setting,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ns2_the_dbus_client_reads_the_node_settings() {
    isolated(
        "tests::ns2_the_dbus_client_reads_the_node_settings",
        dbus_client::ns2_the_dbus_client_reads_the_node_settings,
    );
}

// NS2b: the isolated phases of `ns2b_components.rs` (the rest are plain tests there).
#[cfg(target_os = "linux")]
#[test]
fn ns2b_the_production_manager_reads_the_gateway_unit_through_systemd() {
    isolated(
        "tests::ns2b_the_production_manager_reads_the_gateway_unit_through_systemd",
        crate::tests::ns2b_components::ns2b_the_production_manager_reads_the_gateway_unit_through_systemd_phase,
    )
}

#[cfg(target_os = "linux")]
#[test]
fn ns2b_the_production_manager_with_no_gateway_unit_is_not_installed() {
    isolated(
        "tests::ns2b_the_production_manager_with_no_gateway_unit_is_not_installed",
        crate::tests::ns2b_components::ns2b_the_production_manager_with_no_gateway_unit_is_not_installed_phase,
    )
}

#[cfg(target_os = "linux")]
#[test]
fn ns2b_a_repeated_listen_in_gateway_ini_is_a_refused_file() {
    isolated(
        "tests::ns2b_a_repeated_listen_in_gateway_ini_is_a_refused_file",
        crate::tests::ns2b_components::ns2b_a_repeated_listen_in_gateway_ini_is_a_refused_file_phase,
    )
}

#[cfg(target_os = "linux")]
#[test]
fn ns2b_a_repeated_listen_in_bff_ini_answers_the_last_line() {
    isolated(
        "tests::ns2b_a_repeated_listen_in_bff_ini_answers_the_last_line",
        crate::tests::ns2b_components::ns2b_a_repeated_listen_in_bff_ini_answers_the_last_line_phase,
    )
}

// CM3 (ARCHITECTURE.md "An instance serves only its own model profiles", slice CM3).
#[test]
#[cfg(not(windows))]
fn cm3_1_progress_is_reported_while_the_job_runs() {
    isolated(
        "tests::cm3_1_progress_is_reported_while_the_job_runs",
        cm3_download::cm3_1_progress_is_reported_while_the_job_runs,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_2_a_second_job_is_refused_while_one_runs() {
    isolated(
        "tests::cm3_2_a_second_job_is_refused_while_one_runs",
        cm3_download::cm3_2_a_second_job_is_refused_while_one_runs,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_3_success_places_the_files_and_the_profile_names_them() {
    isolated(
        "tests::cm3_3_success_places_the_files_and_the_profile_names_them",
        cm3_download::cm3_3_success_places_the_files_and_the_profile_names_them,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_4_the_created_profile_has_mmproj_draft_and_spec_type() {
    isolated(
        "tests::cm3_4_the_created_profile_has_mmproj_draft_and_spec_type",
        cm3_download::cm3_4_the_created_profile_has_mmproj_draft_and_spec_type,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_5_success_writes_the_origin_row_keyed_by_the_placed_file() {
    isolated(
        "tests::cm3_5_success_writes_the_origin_row_keyed_by_the_placed_file",
        cm3_download::cm3_5_success_writes_the_origin_row_keyed_by_the_placed_file,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_6_a_path_outside_the_subfolders_creates_nothing() {
    isolated(
        "tests::cm3_6_a_path_outside_the_subfolders_creates_nothing",
        cm3_download::cm3_6_a_path_outside_the_subfolders_creates_nothing,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_7_a_cancel_keeps_the_partial() {
    isolated(
        "tests::cm3_7_a_cancel_keeps_the_partial",
        cm3_download::cm3_7_a_cancel_keeps_the_partial,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_8_a_discard_drops_a_stopped_jobs_partials() {
    isolated(
        "tests::cm3_8_a_discard_drops_a_stopped_jobs_partials",
        cm3_download::cm3_8_a_discard_drops_a_stopped_jobs_partials,
    );
}

#[cfg(windows)]
#[test]
fn cm3_9_on_windows_the_verbs_answer_not_on_this_os() {
    isolated(
        "tests::cm3_9_on_windows_the_verbs_answer_not_on_this_os",
        cm3_download::cm3_9_on_windows_the_verbs_answer_not_on_this_os,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_10_a_result_with_a_newline_or_bracket_creates_nothing() {
    isolated(
        "tests::cm3_10_a_result_with_a_newline_or_bracket_creates_nothing",
        cm3_download::cm3_10_a_result_with_a_newline_or_bracket_creates_nothing,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_11_a_failed_origin_write_creates_no_profile() {
    isolated(
        "tests::cm3_11_a_failed_origin_write_creates_no_profile",
        cm3_download::cm3_11_a_failed_origin_write_creates_no_profile,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_12_a_start_with_no_child_wired_leaves_no_running_job() {
    isolated(
        "tests::cm3_12_a_start_with_no_child_wired_leaves_no_running_job",
        cm3_download::cm3_12_a_start_with_no_child_wired_leaves_no_running_job,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_13_a_panicking_child_ends_its_job_and_frees_the_node() {
    isolated(
        "tests::cm3_13_a_panicking_child_ends_its_job_and_frees_the_node",
        cm3_download::cm3_13_a_panicking_child_ends_its_job_and_frees_the_node,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3_14_a_request_with_a_newline_or_bracket_is_refused_at_start() {
    isolated(
        "tests::cm3_14_a_request_with_a_newline_or_bracket_is_refused_at_start",
        cm3_download::cm3_14_a_request_with_a_newline_or_bracket_is_refused_at_start,
    );
}

// CM3b phases (see cm3b_remove.rs).

#[test]
#[cfg(not(windows))]
fn cm3b_1_the_listing_answers_each_file_with_its_size_and_users() {
    isolated(
        "tests::cm3b_1_the_listing_answers_each_file_with_its_size_and_users",
        cm3b_remove::cm3b_1_the_listing_answers_each_file_with_its_size_and_users,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_2_a_delete_with_no_roles_keeps_the_files() {
    isolated(
        "tests::cm3b_2_a_delete_with_no_roles_keeps_the_files",
        cm3b_remove::cm3b_2_a_delete_with_no_roles_keeps_the_files,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_3_a_delete_with_roles_removes_the_files_the_folders_and_the_rows() {
    isolated(
        "tests::cm3b_3_a_delete_with_roles_removes_the_files_the_folders_and_the_rows",
        cm3b_remove::cm3b_3_a_delete_with_roles_removes_the_files_the_folders_and_the_rows,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_4_a_shared_file_refuses_the_whole_delete() {
    isolated(
        "tests::cm3b_4_a_shared_file_refuses_the_whole_delete",
        cm3b_remove::cm3b_4_a_shared_file_refuses_the_whole_delete,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_5_an_assigned_profile_is_refused_first_and_nothing_is_removed() {
    isolated(
        "tests::cm3b_5_an_assigned_profile_is_refused_first_and_nothing_is_removed",
        cm3b_remove::cm3b_5_an_assigned_profile_is_refused_first_and_nothing_is_removed,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_6_a_file_outside_the_subfolders_is_kept_and_reported_outside() {
    isolated(
        "tests::cm3b_6_a_file_outside_the_subfolders_is_kept_and_reported_outside",
        cm3b_remove::cm3b_6_a_file_outside_the_subfolders_is_kept_and_reported_outside,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_7_a_failed_file_is_reported_and_the_section_stays_removed() {
    isolated(
        "tests::cm3b_7_a_failed_file_is_reported_and_the_section_stays_removed",
        cm3b_remove::cm3b_7_a_failed_file_is_reported_and_the_section_stays_removed,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_8_an_unknown_profile_is_refused_by_both_verbs() {
    isolated(
        "tests::cm3b_8_an_unknown_profile_is_refused_by_both_verbs",
        cm3b_remove::cm3b_8_an_unknown_profile_is_refused_by_both_verbs,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_9_an_unreadable_pool_removes_nothing() {
    isolated(
        "tests::cm3b_9_an_unreadable_pool_removes_nothing",
        cm3b_remove::cm3b_9_an_unreadable_pool_removes_nothing,
    );
}

#[test]
#[cfg(windows)]
fn cm3b_10_on_windows_both_verbs_answer_as_on_linux() {
    isolated(
        "tests::cm3b_10_on_windows_both_verbs_answer_as_on_linux",
        cm3b_remove::cm3b_10_on_windows_both_verbs_answer_as_on_linux,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_11_even_if_shared_removes_a_shared_file() {
    isolated(
        "tests::cm3b_11_even_if_shared_removes_a_shared_file",
        cm3b_remove::cm3b_11_even_if_shared_removes_a_shared_file,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_12_the_listing_answers_deletable_by_the_subfolders() {
    isolated(
        "tests::cm3b_12_the_listing_answers_deletable_by_the_subfolders",
        cm3b_remove::cm3b_12_the_listing_answers_deletable_by_the_subfolders,
    );
}

#[test]
#[cfg(unix)]
fn cm3b_13_a_file_under_a_linked_parent_is_not_deletable_review_d1() {
    isolated(
        "tests::cm3b_13_a_file_under_a_linked_parent_is_not_deletable_review_d1",
        cm3b_remove::cm3b_13_a_file_under_a_linked_parent_is_not_deletable_review_d1,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_14_a_child_failing_as_a_whole_is_reported_per_file_review_d3() {
    isolated(
        "tests::cm3b_14_a_child_failing_as_a_whole_is_reported_per_file_review_d3",
        cm3b_remove::cm3b_14_a_child_failing_as_a_whole_is_reported_per_file_review_d3,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_15_a_reported_removal_not_asked_keeps_its_origin_row_review_s1() {
    isolated(
        "tests::cm3b_15_a_reported_removal_not_asked_keeps_its_origin_row_review_s1",
        cm3b_remove::cm3b_15_a_reported_removal_not_asked_keeps_its_origin_row_review_s1,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_16a_the_shared_refusal_names_the_other_profile_by_its_name() {
    isolated(
        "tests::cm3b_16a_the_shared_refusal_names_the_other_profile_by_its_name",
        cm3b_remove::cm3b_16a_the_shared_refusal_names_the_other_profile_by_its_name,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_16b_the_shared_refusal_names_every_other_profile() {
    isolated(
        "tests::cm3b_16b_the_shared_refusal_names_every_other_profile",
        cm3b_remove::cm3b_16b_the_shared_refusal_names_every_other_profile,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_16c_the_shared_refusal_names_an_unnamed_profile_by_its_id() {
    isolated(
        "tests::cm3b_16c_the_shared_refusal_names_an_unnamed_profile_by_its_id",
        cm3b_remove::cm3b_16c_the_shared_refusal_names_an_unnamed_profile_by_its_id,
    );
}

#[test]
#[cfg(not(windows))]
fn cm3b_16d_an_unshared_file_still_deletes() {
    isolated(
        "tests::cm3b_16d_an_unshared_file_still_deletes",
        cm3b_remove::cm3b_16d_an_unshared_file_still_deletes,
    );
}

#[test]
#[cfg(unix)]
fn cm5_1_start_adopts_the_cache() {
    isolated(
        "tests::cm5_1_start_adopts_the_cache",
        cm5_adopt::cm5_1_start_adopts_the_cache,
    );
}

#[test]
#[cfg(unix)]
fn cm5_2_a_second_start_changes_nothing() {
    isolated(
        "tests::cm5_2_a_second_start_changes_nothing",
        cm5_adopt::cm5_2_a_second_start_changes_nothing,
    );
}

#[test]
#[cfg(unix)]
fn cm5_3_a_running_instance_keeps_its_repository_whole() {
    isolated(
        "tests::cm5_3_a_running_instance_keeps_its_repository_whole",
        cm5_adopt::cm5_3_a_running_instance_keeps_its_repository_whole,
    );
}

#[test]
#[cfg(unix)]
fn cm5_4_a_start_adopts_the_cache_before_the_service_starts() {
    isolated(
        "tests::cm5_4_a_start_adopts_the_cache_before_the_service_starts",
        cm5_adopt::cm5_4_a_start_adopts_the_cache_before_the_service_starts,
    );
}

#[test]
#[cfg(unix)]
fn cm5_5_a_partial_leaves_the_repository_and_its_section_whole() {
    isolated(
        "tests::cm5_5_a_partial_leaves_the_repository_and_its_section_whole",
        cm5_adopt::cm5_5_a_partial_leaves_the_repository_and_its_section_whole,
    );
}

#[test]
#[cfg(unix)]
fn cm5_6_an_activating_instance_keeps_its_repository_whole() {
    isolated(
        "tests::cm5_6_an_activating_instance_keeps_its_repository_whole",
        cm5_adopt::cm5_6_an_activating_instance_keeps_its_repository_whole,
    );
}

#[test]
#[cfg(unix)]
fn cm5_7_a_deactivating_instance_keeps_its_repository_whole() {
    isolated(
        "tests::cm5_7_a_deactivating_instance_keeps_its_repository_whole",
        cm5_adopt::cm5_7_a_deactivating_instance_keeps_its_repository_whole,
    );
}

#[test]
#[cfg(unix)]
fn cm5_8_an_unresolvable_tag_refuses_the_repository_before_the_child_runs() {
    isolated(
        "tests::cm5_8_an_unresolvable_tag_refuses_the_repository_before_the_child_runs",
        cm5_adopt::cm5_8_an_unresolvable_tag_refuses_the_repository_before_the_child_runs,
    );
}

// S8d8a (fe/briefs/99b): the job row's source. The Strata phases live in `s8d3_strata_prepare.rs`.
#[test]
#[cfg(unix)]
fn s8d8a_1_a_failed_prepare_row_names_its_source() {
    isolated(
        "tests::s8d8a_1_a_failed_prepare_row_names_its_source",
        s8d3_strata_prepare::s8d8a_1_a_failed_prepare_row_names_its_source,
    );
}

#[test]
#[cfg(unix)]
fn s8d8a_2_a_done_prepare_row_names_its_source() {
    isolated(
        "tests::s8d8a_2_a_done_prepare_row_names_its_source",
        s8d3_strata_prepare::s8d8a_2_a_done_prepare_row_names_its_source,
    );
}

#[test]
#[cfg(unix)]
fn s8d8a_3_pipe_row_carries_the_source() {
    isolated(
        "tests::s8d8a_3_pipe_row_carries_the_source",
        s8d3_strata_prepare::s8d8a_3_pipe_row_carries_the_source,
    );
}

#[test]
#[cfg(target_os = "linux")]
fn s8d8a_4_dbus_row_carries_the_source() {
    isolated(
        "tests::s8d8a_4_dbus_row_carries_the_source",
        s8d3_strata_prepare::s8d8a_4_dbus_row_carries_the_source,
    );
}

#[test]
#[cfg(unix)]
fn s8d8a_6_a_source_in_another_case_is_stored_canonical() {
    isolated(
        "tests::s8d8a_6_a_source_in_another_case_is_stored_canonical",
        s8d3_strata_prepare::s8d8a_6_a_source_in_another_case_is_stored_canonical,
    );
}

#[test]
#[cfg(not(windows))]
fn s8d8a_5_a_llama_row_carries_no_source() {
    isolated(
        "tests::s8d8a_5_a_llama_row_carries_no_source",
        cm3_download::s8d8a_5_a_llama_row_carries_no_source,
    );
}

// CM6m (fe/briefs/48, section 4): the manager's changes for the bff's download routes.
// Each phase runs as an isolated test here; the phases live in cm3_download.rs.
#[test]
#[cfg(not(windows))]
fn cm6m_1_a_row_carries_the_name_and_the_repository_asked() {
    isolated(
        "tests::cm6m_1_a_row_carries_the_name_and_the_repository_asked",
        cm3_download::cm6m_1_a_row_carries_the_name_and_the_repository_asked,
    );
}

#[test]
#[cfg(not(windows))]
fn nb3_d2_a_start_refuses_a_name_held_only_by_the_record() {
    isolated(
        "tests::nb3_d2_a_start_refuses_a_name_held_only_by_the_record",
        cm3_download::nb3_d2_a_start_refuses_a_name_held_only_by_the_record,
    );
}

#[test]
#[cfg(not(windows))]
fn cm6m_2_a_start_refuses_a_taken_name_before_the_child_runs() {
    isolated(
        "tests::cm6m_2_a_start_refuses_a_taken_name_before_the_child_runs",
        cm3_download::cm6m_2_a_start_refuses_a_taken_name_before_the_child_runs,
    );
}

#[test]
#[cfg(not(windows))]
fn cm6m_3a_discard_drops_a_cancelled_job_from_the_list() {
    isolated(
        "tests::cm6m_3a_discard_drops_a_cancelled_job_from_the_list",
        cm3_download::cm6m_3a_discard_drops_a_cancelled_job_from_the_list,
    );
}

#[test]
#[cfg(not(windows))]
fn cm6m_3b_discard_keeps_a_done_job_listed() {
    isolated(
        "tests::cm6m_3b_discard_keeps_a_done_job_listed",
        cm3_download::cm6m_3b_discard_keeps_a_done_job_listed,
    );
}

#[test]
#[cfg(not(windows))]
fn cm6m_3c_discard_drops_a_failed_job_from_the_list() {
    isolated(
        "tests::cm6m_3c_discard_drops_a_failed_job_from_the_list",
        cm3_download::cm6m_3c_discard_drops_a_failed_job_from_the_list,
    );
}

#[test]
#[cfg(not(windows))]
fn cm6n_1_a_discarded_jobs_id_is_never_issued_again() {
    isolated(
        "tests::cm6n_1_a_discarded_jobs_id_is_never_issued_again",
        cm3_download::cm6n_1_a_discarded_jobs_id_is_never_issued_again,
    );
}

#[test]
#[cfg(not(windows))]
fn cm6n_2_a_discard_removes_the_staging_under_the_jobs_lock() {
    isolated(
        "tests::cm6n_2_a_discard_removes_the_staging_under_the_jobs_lock",
        cm3_download::cm6n_2_a_discard_removes_the_staging_under_the_jobs_lock,
    );
}

#[test]
#[cfg(not(windows))]
fn cm6n_3_a_discard_refuses_while_another_job_runs() {
    isolated(
        "tests::cm6n_3_a_discard_refuses_while_another_job_runs",
        cm3_download::cm6n_3_a_discard_refuses_while_another_job_runs,
    );
}

#[test]
#[cfg(not(windows))]
fn cm6m_4a_model_origin_reads_the_row_of_the_profiles_model_file() {
    isolated(
        "tests::cm6m_4a_model_origin_reads_the_row_of_the_profiles_model_file",
        cm3_download::cm6m_4a_model_origin_reads_the_row_of_the_profiles_model_file,
    );
}

#[test]
#[cfg(not(windows))]
fn cm6m_4b_a_profile_without_an_origin_row_reads_none() {
    isolated(
        "tests::cm6m_4b_a_profile_without_an_origin_row_reads_none",
        cm3_download::cm6m_4b_a_profile_without_an_origin_row_reads_none,
    );
}

#[test]
#[cfg(not(windows))]
fn cm6m_4c_an_unknown_profile_is_refused_not_read_as_none() {
    isolated(
        "tests::cm6m_4c_an_unknown_profile_is_refused_not_read_as_none",
        cm3_download::cm6m_4c_an_unknown_profile_is_refused_not_read_as_none,
    );
}

#[test]
#[cfg(target_os = "linux")]
fn cm6m_wire_dbus_name_repo_and_origin() {
    isolated(
        "tests::cm6m_wire_dbus_name_repo_and_origin",
        cm3_wire::cm6m_wire_dbus_name_repo_and_origin,
    );
}

// ── S8d2: `StrataScanAs` over both transports (s8d2_strata_scan.rs) ──

#[cfg(unix)]
#[test]
fn s8d2_1_pipe_scan_answers_its_builds() {
    isolated(
        "tests::s8d2_1_pipe_scan_answers_its_builds",
        s8d2_strata_scan::s8d2_1_pipe_scan_answers_its_builds,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_2_pipe_exit_5_is_strata_scan_nothing() {
    isolated(
        "tests::s8d2_2_pipe_exit_5_is_strata_scan_nothing",
        s8d2_strata_scan::s8d2_2_pipe_exit_5_is_strata_scan_nothing,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_3_pipe_garbage_is_strata_scan_failed() {
    isolated(
        "tests::s8d2_3_pipe_garbage_is_strata_scan_failed",
        s8d2_strata_scan::s8d2_3_pipe_garbage_is_strata_scan_failed,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_4_pipe_exit_2_is_strata_scan_failed() {
    isolated(
        "tests::s8d2_4_pipe_exit_2_is_strata_scan_failed",
        s8d2_strata_scan::s8d2_4_pipe_exit_2_is_strata_scan_failed,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_5_pipe_an_over_cap_answer_is_refused() {
    isolated(
        "tests::s8d2_5_pipe_an_over_cap_answer_is_refused",
        s8d2_strata_scan::s8d2_5_pipe_an_over_cap_answer_is_refused,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_6_pipe_the_job_sees_only_its_environment() {
    isolated(
        "tests::s8d2_6_pipe_the_job_sees_only_its_environment",
        s8d2_strata_scan::s8d2_6_pipe_the_job_sees_only_its_environment,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_7_pipe_the_scan_argv_is_fixed() {
    isolated(
        "tests::s8d2_7_pipe_the_scan_argv_is_fixed",
        s8d2_strata_scan::s8d2_7_pipe_the_scan_argv_is_fixed,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_8_pipe_no_strata_is_unknown_engine() {
    isolated(
        "tests::s8d2_8_pipe_no_strata_is_unknown_engine",
        s8d2_strata_scan::s8d2_8_pipe_no_strata_is_unknown_engine,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_9b_pipe_the_star_section_is_no_profile_to_scan() {
    isolated(
        "tests::s8d2_9b_pipe_the_star_section_is_no_profile_to_scan",
        s8d2_strata_scan::s8d2_9b_pipe_the_star_section_is_no_profile_to_scan,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_9_pipe_an_unknown_profile_is_refused() {
    isolated(
        "tests::s8d2_9_pipe_an_unknown_profile_is_refused",
        s8d2_strata_scan::s8d2_9_pipe_an_unknown_profile_is_refused,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_10_pipe_a_non_member_is_not_authorized() {
    isolated(
        "tests::s8d2_10_pipe_a_non_member_is_not_authorized",
        s8d2_strata_scan::s8d2_10_pipe_a_non_member_is_not_authorized,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_11_pipe_a_stranger_vouching_is_not_authorized() {
    isolated(
        "tests::s8d2_11_pipe_a_stranger_vouching_is_not_authorized",
        s8d2_strata_scan::s8d2_11_pipe_a_stranger_vouching_is_not_authorized,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_15_pipe_no_child_without_the_switch() {
    isolated(
        "tests::s8d2_15_pipe_no_child_without_the_switch",
        s8d2_strata_scan::s8d2_15_pipe_no_child_without_the_switch,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_16_pipe_the_job_folder_is_removed_after_a_success() {
    isolated(
        "tests::s8d2_16_pipe_the_job_folder_is_removed_after_a_success",
        s8d2_strata_scan::s8d2_16_pipe_the_job_folder_is_removed_after_a_success,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_17_pipe_the_job_folder_is_removed_after_a_failure() {
    isolated(
        "tests::s8d2_17_pipe_the_job_folder_is_removed_after_a_failure",
        s8d2_strata_scan::s8d2_17_pipe_the_job_folder_is_removed_after_a_failure,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_18_pipe_the_job_folder_is_created_0700() {
    isolated(
        "tests::s8d2_18_pipe_the_job_folder_is_created_0700",
        s8d2_strata_scan::s8d2_18_pipe_the_job_folder_is_created_0700,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_19_pipe_two_scans_at_once_each_get_a_folder() {
    isolated(
        "tests::s8d2_19_pipe_two_scans_at_once_each_get_a_folder",
        s8d2_strata_scan::s8d2_19_pipe_two_scans_at_once_each_get_a_folder,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_20_pipe_a_planted_symlink_parent_fails_closed() {
    isolated(
        "tests::s8d2_20_pipe_a_planted_symlink_parent_fails_closed",
        s8d2_strata_scan::s8d2_20_pipe_a_planted_symlink_parent_fails_closed,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_21_pipe_nothing_carries_the_problems() {
    isolated(
        "tests::s8d2_21_pipe_nothing_carries_the_problems",
        s8d2_strata_scan::s8d2_21_pipe_nothing_carries_the_problems,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_22_pipe_an_exit_code_is_the_reason() {
    isolated(
        "tests::s8d2_22_pipe_an_exit_code_is_the_reason",
        s8d2_strata_scan::s8d2_22_pipe_an_exit_code_is_the_reason,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_23_pipe_garbage_is_the_reason() {
    isolated(
        "tests::s8d2_23_pipe_garbage_is_the_reason",
        s8d2_strata_scan::s8d2_23_pipe_garbage_is_the_reason,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_24_pipe_a_relative_model_path_is_refused() {
    isolated(
        "tests::s8d2_24_pipe_a_relative_model_path_is_refused",
        s8d2_strata_scan::s8d2_24_pipe_a_relative_model_path_is_refused,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_25_pipe_a_dash_model_path_is_refused() {
    isolated(
        "tests::s8d2_25_pipe_a_dash_model_path_is_refused",
        s8d2_strata_scan::s8d2_25_pipe_a_dash_model_path_is_refused,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_26_pipe_two_backends_are_ambiguous() {
    isolated(
        "tests::s8d2_26_pipe_two_backends_are_ambiguous",
        s8d2_strata_scan::s8d2_26_pipe_two_backends_are_ambiguous,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_27_pipe_a_profile_without_a_model_is_refused() {
    isolated(
        "tests::s8d2_27_pipe_a_profile_without_a_model_is_refused",
        s8d2_strata_scan::s8d2_27_pipe_a_profile_without_a_model_is_refused,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_28_pipe_exit_0_with_no_builds_is_nothing() {
    isolated(
        "tests::s8d2_28_pipe_exit_0_with_no_builds_is_nothing",
        s8d2_strata_scan::s8d2_28_pipe_exit_0_with_no_builds_is_nothing,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_29_pipe_a_grandchild_is_killed_within_the_bound() {
    isolated(
        "tests::s8d2_29_pipe_a_grandchild_is_killed_within_the_bound",
        s8d2_strata_scan::s8d2_29_pipe_a_grandchild_is_killed_within_the_bound,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_30_pipe_an_over_cap_answer_gives_the_cap_reason() {
    isolated(
        "tests::s8d2_30_pipe_an_over_cap_answer_gives_the_cap_reason",
        s8d2_strata_scan::s8d2_30_pipe_an_over_cap_answer_gives_the_cap_reason,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_32_pipe_a_strata_profile_is_not_a_model_profile() {
    isolated(
        "tests::s8d2_32_pipe_a_strata_profile_is_not_a_model_profile",
        s8d2_strata_scan::s8d2_32_pipe_a_strata_profile_is_not_a_model_profile,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_33_pipe_a_llama_profile_without_a_model_is_refused() {
    isolated(
        "tests::s8d2_33_pipe_a_llama_profile_without_a_model_is_refused",
        s8d2_strata_scan::s8d2_33_pipe_a_llama_profile_without_a_model_is_refused,
    );
}

#[cfg(unix)]
#[test]
fn s8d2_31_pipe_a_child_past_the_bound_gives_the_bound_reason() {
    isolated(
        "tests::s8d2_31_pipe_a_child_past_the_bound_gives_the_bound_reason",
        s8d2_strata_scan::s8d2_31_pipe_a_child_past_the_bound_gives_the_bound_reason,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s8d2_12_dbus_scan_answers_its_builds() {
    isolated(
        "tests::s8d2_12_dbus_scan_answers_its_builds",
        s8d2_strata_scan::s8d2_12_dbus_scan_answers_its_builds,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s8d2_13_dbus_a_non_member_is_not_authorized() {
    isolated(
        "tests::s8d2_13_dbus_a_non_member_is_not_authorized",
        s8d2_strata_scan::s8d2_13_dbus_a_non_member_is_not_authorized,
    );
}

// ── CM3 and CM3b wiring: the verbs on both transports (cm3_wire.rs) ──

#[cfg(target_os = "linux")]
#[test]
fn cm3_wire_dbus_download() {
    isolated(
        "tests::cm3_wire_dbus_download",
        cm3_wire::cm3_wire_dbus_download,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn cm3b_wire_dbus_files() {
    isolated(
        "tests::cm3b_wire_dbus_files",
        cm3_wire::cm3b_wire_dbus_files,
    );
}

#[cfg(unix)]
#[test]
fn cm3_wire_pipe_download() {
    isolated(
        "tests::cm3_wire_pipe_download",
        cm3_wire::cm3_wire_pipe_download,
    );
}

#[cfg(unix)]
#[test]
fn cm3b_wire_pipe_files() {
    isolated(
        "tests::cm3b_wire_pipe_files",
        cm3_wire::cm3b_wire_pipe_files,
    );
}

#[cfg(windows)]
#[test]
fn cm3_wire_windows_not_on_this_os() {
    isolated(
        "tests::cm3_wire_windows_not_on_this_os",
        cm3_wire::cm3_wire_windows_not_on_this_os,
    );
}

#[test]
fn cm4_1_download_keys_are_refused_on_every_write() {
    isolated(
        "tests::cm4_1_download_keys_are_refused_on_every_write",
        cm4_download_keys::cm4_1_download_keys_are_refused_on_every_write,
    );
}

// NS4 (ARCHITECTURE.md step 13f): one isolated phase per test in `ns4_set_node_setting.rs`.
#[test]
fn ns4_a_non_member_is_refused_and_nothing_is_written() {
    isolated(
        "tests::ns4_a_non_member_is_refused_and_nothing_is_written",
        crate::tests::ns4_set_node_setting::ns4_a_non_member_is_refused_and_nothing_is_written_phase,
    );
}

#[test]
fn ns4_the_gateway_account_is_refused_and_nothing_is_written() {
    isolated(
        "tests::ns4_the_gateway_account_is_refused_and_nothing_is_written",
        crate::tests::ns4_set_node_setting::ns4_the_gateway_account_is_refused_and_nothing_is_written_phase,
    );
}

#[test]
fn ns4_a_stale_expected_is_changed_and_nothing_is_written() {
    isolated(
        "tests::ns4_a_stale_expected_is_changed_and_nothing_is_written",
        crate::tests::ns4_set_node_setting::ns4_a_stale_expected_is_changed_and_nothing_is_written_phase,
    );
}

#[test]
fn ns4_a_busy_port_is_node_listen_unavailable_and_nothing_is_written() {
    isolated(
        "tests::ns4_a_busy_port_is_node_listen_unavailable_and_nothing_is_written",
        crate::tests::ns4_set_node_setting::ns4_a_busy_port_is_node_listen_unavailable_and_nothing_is_written_phase,
    );
}

#[test]
fn ns4_no_gateway_ini_is_gateway_not_installed_and_no_file_is_created() {
    isolated(
        "tests::ns4_no_gateway_ini_is_gateway_not_installed_and_no_file_is_created",
        crate::tests::ns4_set_node_setting::ns4_no_gateway_ini_is_gateway_not_installed_and_no_file_is_created_phase,
    );
}

#[test]
fn ns4_a_listen_that_is_no_address_is_invalid() {
    isolated(
        "tests::ns4_a_listen_that_is_no_address_is_invalid",
        crate::tests::ns4_set_node_setting::ns4_a_listen_that_is_no_address_is_invalid_phase,
    );
}

#[test]
fn ns4_an_engine_range_holding_the_gateway_port_is_invalid() {
    isolated(
        "tests::ns4_an_engine_range_holding_the_gateway_port_is_invalid",
        crate::tests::ns4_set_node_setting::ns4_an_engine_range_holding_the_gateway_port_is_invalid_phase,
    );
}

#[test]
fn ns4_the_same_port_at_its_current_holder_passes() {
    isolated(
        "tests::ns4_the_same_port_at_its_current_holder_passes",
        crate::tests::ns4_set_node_setting::ns4_the_same_port_at_its_current_holder_passes_phase,
    );
}

#[test]
fn ns4_a_valid_save_writes_one_line_and_keeps_every_other_byte() {
    isolated(
        "tests::ns4_a_valid_save_writes_one_line_and_keeps_every_other_byte",
        crate::tests::ns4_set_node_setting::ns4_a_valid_save_writes_one_line_and_keeps_every_other_byte_phase,
    );
}

#[test]
fn ns4_an_active_gateway_is_restarted_once_after_a_save() {
    isolated(
        "tests::ns4_an_active_gateway_is_restarted_once_after_a_save",
        crate::tests::ns4_set_node_setting::ns4_an_active_gateway_is_restarted_once_after_a_save_phase,
    );
}

#[test]
fn ns4_an_inactive_gateway_is_not_restarted_after_a_save() {
    isolated(
        "tests::ns4_an_inactive_gateway_is_not_restarted_after_a_save",
        crate::tests::ns4_set_node_setting::ns4_an_inactive_gateway_is_not_restarted_after_a_save_phase,
    );
}

#[test]
fn ns4_the_save_is_recorded_with_the_action_record() {
    isolated(
        "tests::ns4_the_save_is_recorded_with_the_action_record",
        crate::tests::ns4_set_node_setting::ns4_the_save_is_recorded_with_the_action_record_phase,
    );
}

// IA1 (ARCHITECTURE.md "Amendment: the instance profile switch judges the address it leaves"):
// one isolated phase per test in `ia1_switch_address.rs`.
#[test]
fn ia1_a_portless_switch_onto_another_instances_port_is_refused() {
    isolated(
        "tests::ia1_a_portless_switch_onto_another_instances_port_is_refused",
        crate::tests::ia1_switch_address::ia1_a_portless_switch_onto_another_instances_port_is_refused_phase,
    );
}

#[test]
fn ia1_a_portless_switch_onto_the_web_services_port_is_refused() {
    isolated(
        "tests::ia1_a_portless_switch_onto_the_web_services_port_is_refused",
        crate::tests::ia1_switch_address::ia1_a_portless_switch_onto_the_web_services_port_is_refused_phase,
    );
}

#[test]
fn ia1_a_portless_switch_onto_the_gateways_port_is_refused() {
    isolated(
        "tests::ia1_a_portless_switch_onto_the_gateways_port_is_refused",
        crate::tests::ia1_switch_address::ia1_a_portless_switch_onto_the_gateways_port_is_refused_phase,
    );
}

#[test]
fn ia1_an_unresolvable_new_host_is_refused() {
    isolated(
        "tests::ia1_an_unresolvable_new_host_is_refused",
        crate::tests::ia1_switch_address::ia1_an_unresolvable_new_host_is_refused_phase,
    );
}

#[test]
fn ia1_a_section_with_a_port_keeps_it_on_a_switch() {
    isolated(
        "tests::ia1_a_section_with_a_port_keeps_it_on_a_switch",
        crate::tests::ia1_switch_address::ia1_a_section_with_a_port_keeps_it_on_a_switch_phase,
    );
}

#[test]
fn ia1_a_missing_new_server_profile_is_judged_on_nothing() {
    isolated(
        "tests::ia1_a_missing_new_server_profile_is_judged_on_nothing",
        crate::tests::ia1_switch_address::ia1_a_missing_new_server_profile_is_judged_on_nothing_phase,
    );
}

// NS4a review (D1 to D3 and the named gaps): one isolated phase per test in `ns4_set_node_setting.rs`.
#[test]
fn ns4_a_new_ip_on_the_components_own_port_passes() {
    isolated(
        "tests::ns4_a_new_ip_on_the_components_own_port_passes",
        crate::tests::ns4_set_node_setting::ns4_a_new_ip_on_the_components_own_port_passes_phase,
    );
}

#[test]
fn ns4_a_gateway_port_in_the_engines_range_is_refused_and_nothing_is_written() {
    isolated(
        "tests::ns4_a_gateway_port_in_the_engines_range_is_refused_and_nothing_is_written",
        crate::tests::ns4_set_node_setting::ns4_a_gateway_port_in_the_engines_range_is_refused_and_nothing_is_written_phase,
    );
}

#[test]
fn ns4_a_gateway_port_the_web_ui_holds_is_refused_and_nothing_is_written() {
    isolated(
        "tests::ns4_a_gateway_port_the_web_ui_holds_is_refused_and_nothing_is_written",
        crate::tests::ns4_set_node_setting::ns4_a_gateway_port_the_web_ui_holds_is_refused_and_nothing_is_written_phase,
    );
}

#[test]
fn ns4_a_gateway_port_an_instance_holds_is_refused_naming_the_instance() {
    isolated(
        "tests::ns4_a_gateway_port_an_instance_holds_is_refused_naming_the_instance",
        crate::tests::ns4_set_node_setting::ns4_a_gateway_port_an_instance_holds_is_refused_naming_the_instance_phase,
    );
}

#[test]
fn ns4_an_empty_engine_range_with_the_current_line_removes_the_line() {
    isolated(
        "tests::ns4_an_empty_engine_range_with_the_current_line_removes_the_line",
        crate::tests::ns4_set_node_setting::ns4_an_empty_engine_range_with_the_current_line_removes_the_line_phase,
    );
}

#[test]
fn ns4_an_unknown_key_is_refused_and_nothing_is_written() {
    isolated(
        "tests::ns4_an_unknown_key_is_refused_and_nothing_is_written",
        crate::tests::ns4_set_node_setting::ns4_an_unknown_key_is_refused_and_nothing_is_written_phase,
    );
}

#[test]
fn ns4_an_unknown_key_for_a_non_member_is_not_authorized() {
    isolated(
        "tests::ns4_an_unknown_key_for_a_non_member_is_not_authorized",
        crate::tests::ns4_set_node_setting::ns4_an_unknown_key_for_a_non_member_is_not_authorized_phase,
    );
}

#[test]
fn ns4_a_valid_engine_ports_write_changes_one_line() {
    isolated(
        "tests::ns4_a_valid_engine_ports_write_changes_one_line",
        crate::tests::ns4_set_node_setting::ns4_a_valid_engine_ports_write_changes_one_line_phase,
    );
}

#[test]
fn ns4_a_stale_engine_ports_expected_is_changed_and_nothing_is_written() {
    isolated(
        "tests::ns4_a_stale_engine_ports_expected_is_changed_and_nothing_is_written",
        crate::tests::ns4_set_node_setting::ns4_a_stale_engine_ports_expected_is_changed_and_nothing_is_written_phase,
    );
}

#[test]
fn ns4_a_bad_engine_range_with_a_stale_expected_is_its_refusal_not_changed() {
    isolated(
        "tests::ns4_a_bad_engine_range_with_a_stale_expected_is_its_refusal_not_changed",
        crate::tests::ns4_set_node_setting::ns4_a_bad_engine_range_with_a_stale_expected_is_its_refusal_not_changed_phase,
    );
}

#[test]
fn ia1_a_portless_switch_onto_another_host_on_the_engines_port_is_refused() {
    isolated(
        "tests::ia1_a_portless_switch_onto_another_host_on_the_engines_port_is_refused",
        crate::tests::ia1_switch_address::ia1_a_portless_switch_onto_another_host_on_the_engines_port_is_refused_phase,
    );
}

#[test]
fn ia1_the_switched_instance_does_not_judge_its_own_old_address() {
    isolated(
        "tests::ia1_the_switched_instance_does_not_judge_its_own_old_address",
        crate::tests::ia1_switch_address::ia1_the_switched_instance_does_not_judge_its_own_old_address_phase,
    );
}

// IA2 (ARCHITECTURE.md "Amendment: the instance profile switch judges the address it leaves"):
// one isolated phase per test in `ia2_profile_server_address.rs`.
#[test]
fn ia2_a_portless_instance_on_another_instances_port_is_refused() {
    isolated(
        "tests::ia2_a_portless_instance_on_another_instances_port_is_refused",
        crate::tests::ia2_profile_server_address::ia2_a_portless_instance_on_another_instances_port_is_refused_phase,
    );
}

#[test]
fn ia2_a_portless_instance_onto_the_web_services_port_is_refused() {
    isolated(
        "tests::ia2_a_portless_instance_onto_the_web_services_port_is_refused",
        crate::tests::ia2_profile_server_address::ia2_a_portless_instance_onto_the_web_services_port_is_refused_phase,
    );
}

#[test]
fn ia2_a_portless_instance_onto_the_gateways_port_is_refused() {
    isolated(
        "tests::ia2_a_portless_instance_onto_the_gateways_port_is_refused",
        crate::tests::ia2_profile_server_address::ia2_a_portless_instance_onto_the_gateways_port_is_refused_phase,
    );
}

#[test]
fn ia2_an_unresolvable_new_host_is_refused() {
    isolated(
        "tests::ia2_an_unresolvable_new_host_is_refused",
        crate::tests::ia2_profile_server_address::ia2_an_unresolvable_new_host_is_refused_phase,
    );
}

#[test]
fn ia2_a_section_with_a_port_keeps_it_on_a_server_switch() {
    isolated(
        "tests::ia2_a_section_with_a_port_keeps_it_on_a_server_switch",
        crate::tests::ia2_profile_server_address::ia2_a_section_with_a_port_keeps_it_on_a_server_switch_phase,
    );
}

#[test]
fn ia2_an_instance_profile_no_instance_uses_is_accepted() {
    isolated(
        "tests::ia2_an_instance_profile_no_instance_uses_is_accepted",
        crate::tests::ia2_profile_server_address::ia2_an_instance_profile_no_instance_uses_is_accepted_phase,
    );
}

#[test]
fn ia2_a_second_portless_instance_on_another_instances_port_is_refused() {
    isolated(
        "tests::ia2_a_second_portless_instance_on_another_instances_port_is_refused",
        crate::tests::ia2_profile_server_address::ia2_a_second_portless_instance_on_another_instances_port_is_refused_phase,
    );
}

// NS4b (ARCHITECTURE.md step 13f): the `As` form and the empty value's judgment, one isolated phase per test.
#[test]
fn ns4b_a_bff_naming_a_member_writes_and_the_record_names_the_principal() {
    isolated(
        "tests::ns4b_a_bff_naming_a_member_writes_and_the_record_names_the_principal",
        crate::tests::ns4_set_node_setting::ns4b_a_bff_naming_a_member_writes_and_the_record_names_the_principal_phase,
    );
}

#[test]
fn ns4b_a_bff_naming_a_non_member_is_refused_and_nothing_is_written() {
    isolated(
        "tests::ns4b_a_bff_naming_a_non_member_is_refused_and_nothing_is_written",
        crate::tests::ns4_set_node_setting::ns4b_a_bff_naming_a_non_member_is_refused_and_nothing_is_written_phase,
    );
}

#[test]
fn ns4b_an_empty_gateway_listen_judges_the_default_port_against_the_engines_range() {
    isolated(
        "tests::ns4b_an_empty_gateway_listen_judges_the_default_port_against_the_engines_range",
        crate::tests::ns4_set_node_setting::ns4b_an_empty_gateway_listen_judges_the_default_port_against_the_engines_range_phase,
    );
}

#[cfg(unix)]
#[test]
fn ns4b_the_pipe_client_as_form_writes_for_a_member_and_refuses_a_non_member() {
    isolated(
        "tests::ns4b_the_pipe_client_as_form_writes_for_a_member_and_refuses_a_non_member",
        crate::tests::pipe_client::ns4b_the_pipe_client_as_form_writes_for_a_member_and_refuses_a_non_member,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ns4b_the_dbus_client_as_form_writes_for_a_member() {
    isolated(
        "tests::ns4b_the_dbus_client_as_form_writes_for_a_member",
        dbus_client::ns4b_the_dbus_client_as_form_writes_for_a_member,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ns4b_the_dbus_as_form_from_a_desktop_is_not_authorized() {
    isolated(
        "tests::ns4b_the_dbus_as_form_from_a_desktop_is_not_authorized",
        dbus_client::ns4b_the_dbus_as_form_from_a_desktop_is_not_authorized,
    );
}

// NS7b (ARCHITECTURE.md step 13f): the gateway switch over the bus.
#[cfg(target_os = "linux")]
#[test]
fn ns7b_the_dbus_client_as_form_switches_the_gateway_for_a_member() {
    isolated(
        "tests::ns7b_the_dbus_client_as_form_switches_the_gateway_for_a_member",
        dbus_client::ns7b_the_dbus_client_as_form_switches_the_gateway_for_a_member,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ns7b_the_dbus_gateway_switch_from_a_desktop_is_not_authorized() {
    isolated(
        "tests::ns7b_the_dbus_gateway_switch_from_a_desktop_is_not_authorized",
        dbus_client::ns7b_the_dbus_gateway_switch_from_a_desktop_is_not_authorized,
    );
}

#[test]
fn ns4b_an_empty_gateway_listen_with_the_default_port_busy_removes_the_line() {
    isolated(
        "tests::ns4b_an_empty_gateway_listen_with_the_default_port_busy_removes_the_line",
        crate::tests::ns4_set_node_setting::ns4b_an_empty_gateway_listen_with_the_default_port_busy_removes_the_line_phase,
    );
}

// NS5a (ARCHITECTURE.md step 13f, "NS5 as designed on what NS4 built"): one isolated phase per test in `ns5a_web_listen.rs`.
#[test]
fn ns5a_a_valid_save_writes_the_listen_line_and_keeps_the_other_lines() {
    isolated(
        "tests::ns5a_a_valid_save_writes_the_listen_line_and_keeps_the_other_lines",
        crate::tests::ns5a_web_listen::ns5a_a_valid_save_writes_the_listen_line_and_keeps_the_other_lines_phase,
    );
}

#[test]
fn ns5a_a_long_grace_does_not_restart_the_bff_when_the_save_answers() {
    isolated(
        "tests::ns5a_a_long_grace_does_not_restart_the_bff_when_the_save_answers",
        crate::tests::ns5a_web_listen::ns5a_a_long_grace_does_not_restart_the_bff_when_the_save_answers_phase,
    );
}

#[test]
fn ns5a_a_zero_grace_restarts_the_bff_once_after_the_save() {
    isolated(
        "tests::ns5a_a_zero_grace_restarts_the_bff_once_after_the_save",
        crate::tests::ns5a_web_listen::ns5a_a_zero_grace_restarts_the_bff_once_after_the_save_phase,
    );
}

#[test]
fn ns5a_a_port_in_the_engines_range_is_refused_and_nothing_is_written() {
    isolated(
        "tests::ns5a_a_port_in_the_engines_range_is_refused_and_nothing_is_written",
        crate::tests::ns5a_web_listen::ns5a_a_port_in_the_engines_range_is_refused_and_nothing_is_written_phase,
    );
}

#[test]
fn ns5a_the_reserved_gateway_port_is_refused_when_there_is_no_gateway_ini() {
    isolated(
        "tests::ns5a_the_reserved_gateway_port_is_refused_when_there_is_no_gateway_ini",
        crate::tests::ns5a_web_listen::ns5a_the_reserved_gateway_port_is_refused_when_there_is_no_gateway_ini_phase,
    );
}

#[test]
fn ns5a_an_instance_port_is_refused_naming_the_instance() {
    isolated(
        "tests::ns5a_an_instance_port_is_refused_naming_the_instance",
        crate::tests::ns5a_web_listen::ns5a_an_instance_port_is_refused_naming_the_instance_phase,
    );
}

#[test]
fn ns5a_a_port_below_1024_is_node_listen_invalid() {
    isolated(
        "tests::ns5a_a_port_below_1024_is_node_listen_invalid",
        crate::tests::ns5a_web_listen::ns5a_a_port_below_1024_is_node_listen_invalid_phase,
    );
}

#[test]
fn ns5a_a_probe_refusal_is_node_listen_unavailable_and_nothing_is_written() {
    isolated(
        "tests::ns5a_a_probe_refusal_is_node_listen_unavailable_and_nothing_is_written",
        crate::tests::ns5a_web_listen::ns5a_a_probe_refusal_is_node_listen_unavailable_and_nothing_is_written_phase,
    );
}

#[test]
fn ns5a_a_stale_expected_is_changed_and_nothing_is_written() {
    isolated(
        "tests::ns5a_a_stale_expected_is_changed_and_nothing_is_written",
        crate::tests::ns5a_web_listen::ns5a_a_stale_expected_is_changed_and_nothing_is_written_phase,
    );
}

#[test]
fn ns5a_a_value_equal_to_the_line_writes_and_restarts_nothing() {
    isolated(
        "tests::ns5a_a_value_equal_to_the_line_writes_and_restarts_nothing",
        crate::tests::ns5a_web_listen::ns5a_a_value_equal_to_the_line_writes_and_restarts_nothing_phase,
    );
}

#[test]
fn ns5a_an_empty_value_writes_the_install_listen() {
    isolated(
        "tests::ns5a_an_empty_value_writes_the_install_listen",
        crate::tests::ns5a_web_listen::ns5a_an_empty_value_writes_the_install_listen_phase,
    );
}

#[test]
fn ns5a_an_empty_value_is_refused_when_an_instance_holds_the_install_port() {
    isolated(
        "tests::ns5a_an_empty_value_is_refused_when_an_instance_holds_the_install_port",
        crate::tests::ns5a_web_listen::ns5a_an_empty_value_is_refused_when_an_instance_holds_the_install_port_phase,
    );
}

#[test]
fn ns5a_a_bff_with_no_listen_line_moves_to_the_wildcard_on_its_own_port() {
    isolated(
        "tests::ns5a_a_bff_with_no_listen_line_moves_to_the_wildcard_on_its_own_port",
        crate::tests::ns5a_web_listen::ns5a_a_bff_with_no_listen_line_moves_to_the_wildcard_on_its_own_port_phase,
    );
}

#[test]
fn ns5a_a_gateway_with_no_listen_line_moves_to_the_wildcard_on_its_own_port() {
    isolated(
        "tests::ns5a_a_gateway_with_no_listen_line_moves_to_the_wildcard_on_its_own_port",
        crate::tests::ns5a_web_listen::ns5a_a_gateway_with_no_listen_line_moves_to_the_wildcard_on_its_own_port_phase,
    );
}

#[test]
fn ns5a_a_non_member_is_refused_and_nothing_is_written() {
    isolated(
        "tests::ns5a_a_non_member_is_refused_and_nothing_is_written",
        crate::tests::ns5a_web_listen::ns5a_a_non_member_is_refused_and_nothing_is_written_phase,
    );
}

#[test]
fn ns5a_the_gateway_account_is_refused_and_nothing_is_written() {
    isolated(
        "tests::ns5a_the_gateway_account_is_refused_and_nothing_is_written",
        crate::tests::ns5a_web_listen::ns5a_the_gateway_account_is_refused_and_nothing_is_written_phase,
    );
}

#[test]
fn ns5a_a_restart_that_succeeds_is_recorded_as_restart_component_ok() {
    isolated(
        "tests::ns5a_a_restart_that_succeeds_is_recorded_as_restart_component_ok",
        crate::tests::ns5a_web_listen::ns5a_a_restart_that_succeeds_is_recorded_as_restart_component_ok_phase,
    );
}

#[test]
fn ns5a_a_restart_that_fails_is_recorded_with_its_outcome() {
    isolated(
        "tests::ns5a_a_restart_that_fails_is_recorded_with_its_outcome",
        crate::tests::ns5a_web_listen::ns5a_a_restart_that_fails_is_recorded_with_its_outcome_phase,
    );
}

// NS6a (ARCHITECTURE.md step 13f, "NS6 as designed on what NS4, NS5 and CM built"): one isolated phase per test in `ns6a_models_dir.rs`.
// 1a to 1c not on Windows: its production probe makes these checks itself (`windows.rs`), and the
// phases replace the probe with a fake.
#[cfg(not(windows))]
#[test]
fn ns6a_1a_a_relative_path_is_refused_with_no_probe_call() {
    isolated(
        "tests::ns6a_1a_a_relative_path_is_refused_with_no_probe_call",
        crate::tests::ns6a_models_dir::ns6a_1a_a_relative_path_is_refused_with_no_probe_call_phase,
    );
}

#[cfg(not(windows))]
#[test]
fn ns6a_1b_a_semicolon_or_hash_is_refused_with_no_probe_call() {
    isolated(
        "tests::ns6a_1b_a_semicolon_or_hash_is_refused_with_no_probe_call",
        crate::tests::ns6a_models_dir::ns6a_1b_a_semicolon_or_hash_is_refused_with_no_probe_call_phase,
    );
}

#[cfg(not(windows))]
#[test]
fn ns6a_1c_a_missing_folder_or_a_file_is_refused_with_no_probe_call() {
    isolated(
        "tests::ns6a_1c_a_missing_folder_or_a_file_is_refused_with_no_probe_call",
        crate::tests::ns6a_models_dir::ns6a_1c_a_missing_folder_or_a_file_is_refused_with_no_probe_call_phase,
    );
}

#[test]
fn ns6a_2_a_failing_probe_is_no_access_and_nothing_is_written() {
    isolated(
        "tests::ns6a_2_a_failing_probe_is_no_access_and_nothing_is_written",
        crate::tests::ns6a_models_dir::ns6a_2_a_failing_probe_is_no_access_and_nothing_is_written_phase,
    );
}

#[test]
#[cfg(not(windows))]
fn ns6a_3_a_running_download_is_busy_and_nothing_is_written() {
    isolated(
        "tests::ns6a_3_a_running_download_is_busy_and_nothing_is_written",
        crate::tests::ns6a_models_dir::ns6a_3_a_running_download_is_busy_and_nothing_is_written_phase,
    );
}

#[test]
fn ns6a_4_a_stale_expected_is_changed_and_nothing_is_written() {
    isolated(
        "tests::ns6a_4_a_stale_expected_is_changed_and_nothing_is_written",
        crate::tests::ns6a_models_dir::ns6a_4_a_stale_expected_is_changed_and_nothing_is_written_phase,
    );
}

#[test]
fn ns6a_5_a_good_value_is_written_as_one_line_and_takes_effect_at_once() {
    isolated(
        "tests::ns6a_5_a_good_value_is_written_as_one_line_and_takes_effect_at_once",
        crate::tests::ns6a_models_dir::ns6a_5_a_good_value_is_written_as_one_line_and_takes_effect_at_once_phase,
    );
}

#[test]
fn ns6a_6_an_empty_value_removes_the_line_with_no_probe_and_the_default_applies() {
    isolated(
        "tests::ns6a_6_an_empty_value_removes_the_line_with_no_probe_and_the_default_applies",
        crate::tests::ns6a_models_dir::ns6a_6_an_empty_value_removes_the_line_with_no_probe_and_the_default_applies_phase,
    );
}

#[test]
#[cfg(unix)]
fn ns6a_7_a_symlink_to_a_folder_is_stored_as_typed() {
    isolated(
        "tests::ns6a_7_a_symlink_to_a_folder_is_stored_as_typed",
        crate::tests::ns6a_models_dir::ns6a_7_a_symlink_to_a_folder_is_stored_as_typed_phase,
    );
}

#[test]
#[cfg(not(windows))]
fn ns6a_8_a_download_is_discarded_from_its_own_folder_after_the_setting_changed() {
    isolated(
        "tests::ns6a_8_a_download_is_discarded_from_its_own_folder_after_the_setting_changed",
        crate::tests::ns6a_models_dir::ns6a_8_a_download_is_discarded_from_its_own_folder_after_the_setting_changed_phase,
    );
}

#[test]
fn ns6a_9_every_call_writes_one_action_line() {
    isolated(
        "tests::ns6a_9_every_call_writes_one_action_line",
        crate::tests::ns6a_models_dir::ns6a_9_every_call_writes_one_action_line_phase,
    );
}

#[test]
fn ns6a_13_an_empty_value_with_a_stale_expected_is_changed_and_the_file_is_intact() {
    isolated(
        "tests::ns6a_13_an_empty_value_with_a_stale_expected_is_changed_and_the_file_is_intact",
        crate::tests::ns6a_models_dir::ns6a_13_an_empty_value_with_a_stale_expected_is_changed_and_the_file_is_intact_phase,
    );
}

#[test]
#[cfg(not(windows))]
fn ns6a_14_a_busy_save_is_refused_before_the_probe_is_asked() {
    isolated(
        "tests::ns6a_14_a_busy_save_is_refused_before_the_probe_is_asked",
        crate::tests::ns6a_models_dir::ns6a_14_a_busy_save_is_refused_before_the_probe_is_asked_phase,
    );
}

#[test]
fn ns6a_15_a_stale_expected_is_judged_after_the_probe() {
    isolated(
        "tests::ns6a_15_a_stale_expected_is_judged_after_the_probe",
        crate::tests::ns6a_models_dir::ns6a_15_a_stale_expected_is_judged_after_the_probe_phase,
    );
}

#[test]
#[cfg(not(windows))]
fn ns6a_16_an_empty_value_is_allowed_while_a_download_runs() {
    isolated(
        "tests::ns6a_16_an_empty_value_is_allowed_while_a_download_runs",
        crate::tests::ns6a_models_dir::ns6a_16_an_empty_value_is_allowed_while_a_download_runs_phase,
    );
}

#[test]
#[cfg(windows)]
fn ns6w2_on_windows_the_save_writes_and_the_blank_value_removes() {
    isolated(
        "tests::ns6w2_on_windows_the_save_writes_and_the_blank_value_removes",
        crate::tests::ns6a_models_dir::ns6w2_on_windows_the_save_writes_and_the_blank_value_removes_phase,
    );
}

// BL2 (ARCHITECTURE.md step 13f, "Bind addresses as a choice, and a dynamic port"): one isolated phase per test in `bl2_bind.rs`.
#[test]
fn bl2_a_node_interfaces_lists_the_machine_with_no_right_asked() {
    isolated(
        "tests::bl2_a_node_interfaces_lists_the_machine_with_no_right_asked",
        crate::tests::bl2_bind::bl2_a_node_interfaces_lists_the_machine_with_no_right_asked_phase,
    );
}

#[test]
fn bl2_a_an_unreadable_interface_list_is_an_empty_answer() {
    isolated(
        "tests::bl2_a_an_unreadable_interface_list_is_an_empty_answer",
        crate::tests::bl2_bind::bl2_a_an_unreadable_interface_list_is_an_empty_answer_phase,
    );
}

#[test]
fn bl2_b_a_choice_save_writes_bind_and_port_and_removes_listen() {
    isolated(
        "tests::bl2_b_a_choice_save_writes_bind_and_port_and_removes_listen",
        crate::tests::bl2_bind::bl2_b_a_choice_save_writes_bind_and_port_and_removes_listen_phase,
    );
}

#[test]
fn bl2_b_a_choice_save_restarts_the_bff_once_after_the_grace() {
    isolated(
        "tests::bl2_b_a_choice_save_restarts_the_bff_once_after_the_grace",
        crate::tests::bl2_bind::bl2_b_a_choice_save_restarts_the_bff_once_after_the_grace_phase,
    );
}

#[test]
fn bl2_b_a_gateway_choice_save_writes_bind_and_port() {
    isolated(
        "tests::bl2_b_a_gateway_choice_save_writes_bind_and_port",
        crate::tests::bl2_bind::bl2_b_a_gateway_choice_save_writes_bind_and_port_phase,
    );
}

#[test]
fn bl2_c_an_unknown_interface_is_refused_and_writes_nothing() {
    isolated(
        "tests::bl2_c_an_unknown_interface_is_refused_and_writes_nothing",
        crate::tests::bl2_bind::bl2_c_an_unknown_interface_is_refused_and_writes_nothing_phase,
    );
}

#[test]
fn bl2_c_a_loopback_interface_name_is_refused() {
    isolated(
        "tests::bl2_c_a_loopback_interface_name_is_refused",
        crate::tests::bl2_bind::bl2_c_a_loopback_interface_name_is_refused_phase,
    );
}

#[test]
fn bl2_c_all_with_an_interface_is_refused() {
    isolated(
        "tests::bl2_c_all_with_an_interface_is_refused",
        crate::tests::bl2_bind::bl2_c_all_with_an_interface_is_refused_phase,
    );
}

#[test]
fn bl2_c_a_choice_with_no_address_is_refused() {
    isolated(
        "tests::bl2_c_a_choice_with_no_address_is_refused",
        crate::tests::bl2_bind::bl2_c_a_choice_with_no_address_is_refused_phase,
    );
}

#[test]
fn bl2_c_a_port_of_zero_or_plus_eighty_is_refused() {
    isolated(
        "tests::bl2_c_a_port_of_zero_or_plus_eighty_is_refused",
        crate::tests::bl2_bind::bl2_c_a_port_of_zero_or_plus_eighty_is_refused_phase,
    );
}

#[test]
fn bl2_d_an_unknown_name_the_file_holds_passes() {
    isolated(
        "tests::bl2_d_an_unknown_name_the_file_holds_passes",
        crate::tests::bl2_bind::bl2_d_an_unknown_name_the_file_holds_passes_phase,
    );
}

#[test]
fn bl2_d_a_stale_revision_is_changed_and_writes_nothing() {
    isolated(
        "tests::bl2_d_a_stale_revision_is_changed_and_writes_nothing",
        crate::tests::bl2_bind::bl2_d_a_stale_revision_is_changed_and_writes_nothing_phase,
    );
}

#[test]
fn bl2_e_the_literal_form_writes_listen_and_removes_bind_and_port() {
    isolated(
        "tests::bl2_e_the_literal_form_writes_listen_and_removes_bind_and_port",
        crate::tests::bl2_bind::bl2_e_the_literal_form_writes_listen_and_removes_bind_and_port_phase,
    );
}

#[test]
fn bl2_f_the_probe_is_asked_every_resolved_address() {
    isolated(
        "tests::bl2_f_the_probe_is_asked_every_resolved_address",
        crate::tests::bl2_bind::bl2_f_the_probe_is_asked_every_resolved_address_phase,
    );
}

#[test]
fn bl2_f_one_busy_address_refuses_the_whole_choice() {
    isolated(
        "tests::bl2_f_one_busy_address_refuses_the_whole_choice",
        crate::tests::bl2_bind::bl2_f_one_busy_address_refuses_the_whole_choice_phase,
    );
}

#[test]
fn bl2_g_a_non_member_is_refused_and_writes_nothing() {
    isolated(
        "tests::bl2_g_a_non_member_is_refused_and_writes_nothing",
        crate::tests::bl2_bind::bl2_g_a_non_member_is_refused_and_writes_nothing_phase,
    );
}

#[test]
fn bl2_h_the_first_start_converts_a_loopback_listen_in_both_files() {
    isolated(
        "tests::bl2_h_the_first_start_converts_a_loopback_listen_in_both_files",
        crate::tests::bl2_bind::bl2_h_the_first_start_converts_a_loopback_listen_in_both_files_phase,
    );
}

#[test]
fn bl2_h_the_first_start_converts_both_wildcards_to_all() {
    isolated(
        "tests::bl2_h_the_first_start_converts_both_wildcards_to_all",
        crate::tests::bl2_bind::bl2_h_the_first_start_converts_both_wildcards_to_all_phase,
    );
}

#[test]
fn bl2_h_the_first_start_converts_a_held_address_to_its_interface() {
    isolated(
        "tests::bl2_h_the_first_start_converts_a_held_address_to_its_interface",
        crate::tests::bl2_bind::bl2_h_the_first_start_converts_a_held_address_to_its_interface_phase,
    );
}

#[test]
fn bl2_h_a_converted_or_missing_file_is_left_alone() {
    isolated(
        "tests::bl2_h_a_converted_or_missing_file_is_left_alone",
        crate::tests::bl2_bind::bl2_h_a_converted_or_missing_file_is_left_alone_phase,
    );
}

// BL2b (review defects D2 to D4): one isolated phase per test in `bl2_bind.rs`.
#[test]
fn bl2b_d2_a_bff_choice_keeping_its_port_probes_with_the_port_held() {
    isolated(
        "tests::bl2b_d2_a_bff_choice_keeping_its_port_probes_with_the_port_held",
        crate::tests::bl2_bind::bl2b_d2_a_bff_choice_keeping_its_port_probes_with_the_port_held_phase,
    );
}

#[test]
fn bl2b_d2_a_gateway_save_onto_the_bff_port_is_address_in_use() {
    isolated(
        "tests::bl2b_d2_a_gateway_save_onto_the_bff_port_is_address_in_use",
        crate::tests::bl2_bind::bl2b_d2_a_gateway_save_onto_the_bff_port_is_address_in_use_phase,
    );
}

#[test]
fn bl2b_d3_an_empty_expected_on_a_bind_form_file_is_changed() {
    isolated(
        "tests::bl2b_d3_an_empty_expected_on_a_bind_form_file_is_changed",
        crate::tests::bl2_bind::bl2b_d3_an_empty_expected_on_a_bind_form_file_is_changed_phase,
    );
}

#[test]
fn bl2b_d3_a_stale_digest_on_a_bind_form_file_is_changed() {
    isolated(
        "tests::bl2b_d3_a_stale_digest_on_a_bind_form_file_is_changed",
        crate::tests::bl2_bind::bl2b_d3_a_stale_digest_on_a_bind_form_file_is_changed_phase,
    );
}

#[test]
fn bl2_bare_listen_expected_on_a_bind_form_file_is_changed() {
    isolated(
        "tests::bl2_bare_listen_expected_on_a_bind_form_file_is_changed",
        crate::tests::bl2_bind::bl2_bare_listen_expected_on_a_bind_form_file_is_changed_phase,
    );
}

#[test]
fn bl2b_d3_the_revision_is_an_opaque_sha256_of_the_choice_lines() {
    isolated(
        "tests::bl2b_d3_the_revision_is_an_opaque_sha256_of_the_choice_lines",
        crate::tests::bl2_bind::bl2b_d3_the_revision_is_an_opaque_sha256_of_the_choice_lines_phase,
    );
}

#[test]
fn bl2b_d4_an_unheld_listen_stays_byte_identical() {
    isolated(
        "tests::bl2b_d4_an_unheld_listen_stays_byte_identical",
        crate::tests::bl2_bind::bl2b_d4_an_unheld_listen_stays_byte_identical_phase,
    );
}

#[test]
fn bl2b_d4_an_unparsable_listen_stays_byte_identical() {
    isolated(
        "tests::bl2b_d4_an_unparsable_listen_stays_byte_identical",
        crate::tests::bl2_bind::bl2b_d4_an_unparsable_listen_stays_byte_identical_phase,
    );
}

// BL3 (ARCHITECTURE.md step 13f, "Bind addresses as a choice, and a dynamic port", the instances part): one isolated phase per test in `bl3_instance_bind.rs`.
#[test]
fn bl3_a_an_unknown_instance_is_no_instance() {
    isolated(
        "tests::bl3_a_an_unknown_instance_is_no_instance",
        crate::tests::bl3_instance_bind::bl3_a_an_unknown_instance_is_no_instance_phase,
    );
}

#[test]
fn bl3_a_a_stale_revision_is_changed_and_writes_nothing() {
    isolated(
        "tests::bl3_a_a_stale_revision_is_changed_and_writes_nothing",
        crate::tests::bl3_instance_bind::bl3_a_a_stale_revision_is_changed_and_writes_nothing_phase,
    );
}

#[test]
fn bl3_a_a_malformed_choice_is_refused_and_writes_nothing() {
    isolated(
        "tests::bl3_a_a_malformed_choice_is_refused_and_writes_nothing",
        crate::tests::bl3_instance_bind::bl3_a_a_malformed_choice_is_refused_and_writes_nothing_phase,
    );
}

#[test]
fn bl3_a_an_unknown_interface_is_refused() {
    isolated(
        "tests::bl3_a_an_unknown_interface_is_refused",
        crate::tests::bl3_instance_bind::bl3_a_an_unknown_interface_is_refused_phase,
    );
}

#[test]
fn bl3_a_a_dynamic_port_with_a_full_pool_is_no_free_port() {
    isolated(
        "tests::bl3_a_a_dynamic_port_with_a_full_pool_is_no_free_port",
        crate::tests::bl3_instance_bind::bl3_a_a_dynamic_port_with_a_full_pool_is_no_free_port_phase,
    );
}

#[test]
fn bl3_b_an_explicit_bind_writes_bind_and_port_and_removes_hostname() {
    isolated(
        "tests::bl3_b_an_explicit_bind_writes_bind_and_port_and_removes_hostname",
        crate::tests::bl3_instance_bind::bl3_b_an_explicit_bind_writes_bind_and_port_and_removes_hostname_phase,
    );
}

#[test]
fn bl3_b_the_launch_file_carries_the_bind_line() {
    isolated(
        "tests::bl3_b_the_launch_file_carries_the_bind_line",
        crate::tests::bl3_instance_bind::bl3_b_the_launch_file_carries_the_bind_line_phase,
    );
}

#[test]
fn bl3_b_a_dynamic_port_keeps_a_pool_port() {
    isolated(
        "tests::bl3_b_a_dynamic_port_keeps_a_pool_port",
        crate::tests::bl3_instance_bind::bl3_b_a_dynamic_port_keeps_a_pool_port_phase,
    );
}

#[test]
fn bl3_b_a_dynamic_port_redraws_outside_the_pool() {
    isolated(
        "tests::bl3_b_a_dynamic_port_redraws_outside_the_pool",
        crate::tests::bl3_instance_bind::bl3_b_a_dynamic_port_redraws_outside_the_pool_phase,
    );
}

#[test]
fn bl3_b_a_create_with_no_address_is_localhost_and_dynamic() {
    isolated(
        "tests::bl3_b_a_create_with_no_address_is_localhost_and_dynamic",
        crate::tests::bl3_instance_bind::bl3_b_a_create_with_no_address_is_localhost_and_dynamic_phase,
    );
}

#[test]
fn bl3_b_the_pair_digest_moves_for_a_port_and_not_for_the_flag() {
    isolated(
        "tests::bl3_b_the_pair_digest_moves_for_a_port_and_not_for_the_flag",
        crate::tests::bl3_instance_bind::bl3_b_the_pair_digest_moves_for_a_port_and_not_for_the_flag_phase,
    );
}

#[test]
fn bl3_b_set_instance_address_clears_bind_and_dynamic_port() {
    isolated(
        "tests::bl3_b_set_instance_address_clears_bind_and_dynamic_port",
        crate::tests::bl3_instance_bind::bl3_b_set_instance_address_clears_bind_and_dynamic_port_phase,
    );
}

#[test]
fn bl3_c_the_first_start_converts_loopback_and_wildcard_hosts() {
    isolated(
        "tests::bl3_c_the_first_start_converts_loopback_and_wildcard_hosts",
        crate::tests::bl3_instance_bind::bl3_c_the_first_start_converts_loopback_and_wildcard_hosts_phase,
    );
}

#[test]
fn fw1_the_ports_follow_the_binds() {
    isolated(
        "tests::fw1_the_ports_follow_the_binds",
        crate::tests::bl3_instance_bind::fw1_the_ports_follow_the_binds_phase,
    );
}

#[test]
fn fw2_each_backend_has_its_own_ports() {
    isolated(
        "tests::fw2_each_backend_has_its_own_ports",
        fw2_strata_firewall::fw2_each_backend_has_its_own_ports_phase,
    );
}

#[test]
fn fw2_no_strata_beyond_the_loopback_opens_nothing() {
    isolated(
        "tests::fw2_no_strata_beyond_the_loopback_opens_nothing",
        fw2_strata_firewall::fw2_no_strata_beyond_the_loopback_opens_nothing_phase,
    );
}

#[test]
fn fw2_an_unreadable_strata_record_says_nothing() {
    isolated(
        "tests::fw2_an_unreadable_strata_record_says_nothing",
        fw2_strata_firewall::fw2_an_unreadable_strata_record_says_nothing_phase,
    );
}

#[test]
fn fw2_an_unreadable_strata_record_is_logged_once() {
    isolated(
        "tests::fw2_an_unreadable_strata_record_is_logged_once",
        fw2_strata_firewall::fw2_an_unreadable_strata_record_is_logged_once_phase,
    );
}

#[cfg(windows)]
#[test]
fn fw2_each_rule_admits_its_backend_s_python() {
    isolated(
        "tests::fw2_each_rule_admits_its_backend_s_python",
        fw2_strata_firewall::fw2_each_rule_admits_its_backend_s_python_phase,
    );
}

#[test]
fn bl3_c_the_first_start_converts_a_held_host_and_keeps_an_unheld_one() {
    isolated(
        "tests::bl3_c_the_first_start_converts_a_held_host_and_keeps_an_unheld_one",
        crate::tests::bl3_instance_bind::bl3_c_the_first_start_converts_a_held_host_and_keeps_an_unheld_one_phase,
    );
}

// BL3b (ARCHITECTURE.md step 13f): the readers of an instance's address read its Bind; one isolated phase per test in `bl3b_readers.rs`.

#[test]
fn bl3_b_a_clash_with_another_instances_bind_is_address_in_use() {
    isolated(
        "tests::bl3_b_a_clash_with_another_instances_bind_is_address_in_use",
        crate::tests::bl3b_readers::bl3_b_a_clash_with_another_instances_bind_is_address_in_use_phase,
    );
}

#[test]
fn bl3_b_a_clash_with_another_instances_bind_is_address_in_use_by_address() {
    isolated(
        "tests::bl3_b_a_clash_with_another_instances_bind_is_address_in_use_by_address",
        crate::tests::bl3b_readers::bl3_b_a_clash_with_another_instances_bind_is_address_in_use_by_address_phase,
    );
}

#[test]
fn bl3_d2_localhost_backend_is_127_0_0_1() {
    isolated(
        "tests::bl3_d2_localhost_backend_is_127_0_0_1",
        crate::tests::bl3b_readers::bl3_d2_localhost_backend_is_127_0_0_1_phase,
    );
}

#[test]
fn bl3_d2_all_backend_is_127_0_0_1() {
    isolated(
        "tests::bl3_d2_all_backend_is_127_0_0_1",
        crate::tests::bl3b_readers::bl3_d2_all_backend_is_127_0_0_1_phase,
    );
}

#[test]
fn bl3_d2_interface_backend_is_its_first_address() {
    isolated(
        "tests::bl3_d2_interface_backend_is_its_first_address",
        crate::tests::bl3b_readers::bl3_d2_interface_backend_is_its_first_address_phase,
    );
}

#[test]
fn bl3_second_start_moves_no_byte_or_mtime() {
    isolated(
        "tests::bl3_second_start_moves_no_byte_or_mtime",
        crate::tests::bl3b_readers::bl3_second_start_moves_no_byte_or_mtime_phase,
    );
}

// BL3b (the bus verb and its As form): the phase is in `dbus_tests.rs`.
#[cfg(target_os = "linux")]
#[test]
fn bl3b_dbus_instance_bind_e2e() {
    isolated(
        "tests::bl3b_dbus_instance_bind_e2e",
        crate::manager::dbus::bl3b_dbus_instance_bind_e2e,
    );
}

// BL3b (judge_switch, check_address): one isolated phase per test in `bl3b_readers.rs`.
#[test]
fn bl3_b_a_switch_to_an_unresolvable_host_is_judged_on_the_bind() {
    isolated(
        "tests::bl3_b_a_switch_to_an_unresolvable_host_is_judged_on_the_bind",
        crate::tests::bl3b_readers::bl3_b_a_switch_to_an_unresolvable_host_is_judged_on_the_bind_phase,
    );
}

#[test]
fn bl3_b_a_switch_onto_a_wildcard_profile_is_judged_on_the_bind() {
    isolated(
        "tests::bl3_b_a_switch_onto_a_wildcard_profile_is_judged_on_the_bind",
        crate::tests::bl3b_readers::bl3_b_a_switch_onto_a_wildcard_profile_is_judged_on_the_bind_phase,
    );
}

#[test]
fn bl3_b_a_server_profile_save_is_judged_on_another_instances_bind() {
    isolated(
        "tests::bl3_b_a_server_profile_save_is_judged_on_another_instances_bind",
        crate::tests::bl3b_readers::bl3_b_a_server_profile_save_is_judged_on_another_instances_bind_phase,
    );
}

// BL3c (the row's bind and dynamic port, the save's record read, a save colliding with another instance's own Port): one isolated phase per test in `bl3b_readers.rs`.
#[test]
fn bl3c_1_instances_read_the_bind_and_dynamic_port() {
    isolated(
        "tests::bl3c_1_instances_read_the_bind_and_dynamic_port",
        crate::tests::bl3b_readers::bl3c_1_instances_read_the_bind_and_dynamic_port_phase,
    );
}

#[test]
fn bl3c_1_a_section_without_them_reads_empty_and_false() {
    isolated(
        "tests::bl3c_1_a_section_without_them_reads_empty_and_false",
        crate::tests::bl3b_readers::bl3c_1_a_section_without_them_reads_empty_and_false_phase,
    );
}

#[test]
fn bl3c_2_an_unreadable_record_refuses_a_server_profile_save() {
    isolated(
        "tests::bl3c_2_an_unreadable_record_refuses_a_server_profile_save",
        crate::tests::bl3b_readers::bl3c_2_an_unreadable_record_refuses_a_server_profile_save_phase,
    );
}

#[test]
fn bl3c_3_a_save_colliding_with_another_instances_own_port() {
    isolated(
        "tests::bl3c_3_a_save_colliding_with_another_instances_own_port",
        crate::tests::bl3b_readers::bl3c_3_a_save_colliding_with_another_instances_own_port_phase,
    );
}

// BL3e (the readers' edges: an unparseable Bind reads empty, a save with no instances.ini succeeds): one isolated phase per test in `bl3b_readers.rs`.
#[test]
fn bl3e_1_an_unparseable_bind_reads_empty() {
    isolated(
        "tests::bl3e_1_an_unparseable_bind_reads_empty",
        crate::tests::bl3b_readers::bl3e_1_an_unparseable_bind_reads_empty_phase,
    );
}

#[test]
fn bl3e_2_a_server_profile_save_without_an_instances_file_succeeds() {
    isolated(
        "tests::bl3e_2_a_server_profile_save_without_an_instances_file_succeeds",
        crate::tests::bl3b_readers::bl3e_2_a_server_profile_save_without_an_instances_file_succeeds_phase,
    );
}

// BL5s (ARCHITECTURE.md step 13f): the settings rows carry the choice, and the port judged and named.

#[test]
fn bl5s_1a_the_web_row_carries_the_saved_bind_port_and_urls() {
    isolated(
        "tests::bl5s_1a_the_web_row_carries_the_saved_bind_port_and_urls",
        crate::tests::bl5s_settings_rows::bl5s_1a_the_web_row_carries_the_saved_bind_port_and_urls_phase,
    );
}

#[test]
fn bl5s_1b_the_gateway_row_carries_the_saved_bind_port_and_urls() {
    isolated(
        "tests::bl5s_1b_the_gateway_row_carries_the_saved_bind_port_and_urls",
        crate::tests::bl5s_settings_rows::bl5s_1b_the_gateway_row_carries_the_saved_bind_port_and_urls_phase,
    );
}

#[test]
fn bl5s_1c_the_row_bind_is_the_canonical_text() {
    isolated(
        "tests::bl5s_1c_the_row_bind_is_the_canonical_text",
        crate::tests::bl5s_settings_rows::bl5s_1c_the_row_bind_is_the_canonical_text_phase,
    );
}

#[test]
fn bl5s_1d_an_earlier_listen_answers_bind_null_and_legacy() {
    isolated(
        "tests::bl5s_1d_an_earlier_listen_answers_bind_null_and_legacy",
        crate::tests::bl5s_settings_rows::bl5s_1d_an_earlier_listen_answers_bind_null_and_legacy_phase,
    );
}

#[test]
fn bl5s_1e_the_row_revision_is_the_setting_revision() {
    isolated(
        "tests::bl5s_1e_the_row_revision_is_the_setting_revision",
        crate::tests::bl5s_settings_rows::bl5s_1e_the_row_revision_is_the_setting_revision_phase,
    );
}

#[test]
fn bl5s_2a_a_save_with_the_rows_revision_is_accepted() {
    isolated(
        "tests::bl5s_2a_a_save_with_the_rows_revision_is_accepted",
        crate::tests::bl5s_settings_rows::bl5s_2a_a_save_with_the_rows_revision_is_accepted_phase,
    );
}

#[test]
fn bl5s_3a_a_busy_address_names_the_port_not_the_choice() {
    isolated(
        "tests::bl5s_3a_a_busy_address_names_the_port_not_the_choice",
        crate::tests::bl5s_settings_rows::bl5s_3a_a_busy_address_names_the_port_not_the_choice_phase,
    );
}

#[test]
fn bl5s_3b_a_refused_port_names_no_wildcard_and_no_json() {
    isolated(
        "tests::bl5s_3b_a_refused_port_names_no_wildcard_and_no_json",
        crate::tests::bl5s_settings_rows::bl5s_3b_a_refused_port_names_no_wildcard_and_no_json_phase,
    );
}

#[test]
fn bl5s_a_malformed_json_value_is_refused_naming_the_raw_text() {
    isolated(
        "tests::bl5s_a_malformed_json_value_is_refused_naming_the_raw_text",
        crate::tests::bl5s_settings_rows::bl5s_a_malformed_json_value_is_refused_naming_the_raw_text_phase,
    );
}

// BL5u (ARCHITECTURE.md step 13f): the instance rows carry their urls.

#[test]
fn bl5u_1a_a_row_with_no_address_has_no_urls() {
    isolated(
        "tests::bl5u_1a_a_row_with_no_address_has_no_urls",
        crate::tests::bl5u_instance_urls::bl5u_1a_a_row_with_no_address_has_no_urls_phase,
    );
}

#[test]
fn bl5u_1b_bind_all_gives_the_loopback_url_first() {
    isolated(
        "tests::bl5u_1b_bind_all_gives_the_loopback_url_first",
        crate::tests::bl5u_instance_urls::bl5u_1b_bind_all_gives_the_loopback_url_first_phase,
    );
}

#[test]
fn bl5u_1c_bind_localhost_gives_the_ipv4_loopback_first() {
    isolated(
        "tests::bl5u_1c_bind_localhost_gives_the_ipv4_loopback_first",
        crate::tests::bl5u_instance_urls::bl5u_1c_bind_localhost_gives_the_ipv4_loopback_first_phase,
    );
}

#[test]
fn bl5u_1d_an_interface_choice_gives_its_ipv4_url() {
    isolated(
        "tests::bl5u_1d_an_interface_choice_gives_its_ipv4_url",
        crate::tests::bl5u_instance_urls::bl5u_1d_an_interface_choice_gives_its_ipv4_url_phase,
    );
}

#[test]
fn bl5u_1e_an_earlier_hostname_literal_gives_its_url() {
    isolated(
        "tests::bl5u_1e_an_earlier_hostname_literal_gives_its_url",
        crate::tests::bl5u_instance_urls::bl5u_1e_an_earlier_hostname_literal_gives_its_url_phase,
    );
}

// BL5u review leftover: a row whose port is 0, its server profile missing,
// answers no url (the phases in `bl5u_instance_urls.rs`).
#[test]
fn bl5u_1f_a_port_zero_row_answers_no_url() {
    isolated(
        "tests::bl5u_1f_a_port_zero_row_answers_no_url",
        crate::tests::bl5u_instance_urls::bl5u_1f_a_port_zero_row_answers_no_url_phase,
    );
}

#[test]
fn bl5u_1g_a_port_zero_wildcard_hostname_row_answers_no_url() {
    isolated(
        "tests::bl5u_1g_a_port_zero_wildcard_hostname_row_answers_no_url",
        crate::tests::bl5u_instance_urls::bl5u_1g_a_port_zero_wildcard_hostname_row_answers_no_url_phase,
    );
}

#[test]
fn bl5u_1h_a_wildcard_hostname_gives_the_loopback_url() {
    isolated(
        "tests::bl5u_1h_a_wildcard_hostname_gives_the_loopback_url",
        crate::tests::bl5u_instance_urls::bl5u_1h_a_wildcard_hostname_gives_the_loopback_url_phase,
    );
}

#[test]
fn bl5u_1i_an_ipv4_hostname_gives_its_url() {
    isolated(
        "tests::bl5u_1i_an_ipv4_hostname_gives_its_url",
        crate::tests::bl5u_instance_urls::bl5u_1i_an_ipv4_hostname_gives_its_url_phase,
    );
}

#[test]
fn bl5u_1j_a_hostname_that_is_a_name_gives_no_url() {
    isolated(
        "tests::bl5u_1j_a_hostname_that_is_a_name_gives_no_url",
        crate::tests::bl5u_instance_urls::bl5u_1j_a_hostname_that_is_a_name_gives_no_url_phase,
    );
}

#[test]
fn bl5u_1k_bind_wins_over_hostname() {
    isolated(
        "tests::bl5u_1k_bind_wins_over_hostname",
        crate::tests::bl5u_instance_urls::bl5u_1k_bind_wins_over_hostname_phase,
    );
}

// GW5c: the gateway's fifth figure `affinityTtl` (isolated phases in `gq2b_gateway_setting.rs`).
#[test]
fn gw5c_affinity_ttl_refuses_past_its_bounds_and_takes_them() {
    isolated(
        "tests::gw5c_affinity_ttl_refuses_past_its_bounds_and_takes_them",
        crate::tests::gq2b_gateway_setting::gw5c_affinity_ttl_refuses_past_its_bounds_and_takes_them_phase,
    );
}

#[test]
fn gw5c_affinity_ttl_null_removes_and_absent_keeps() {
    isolated(
        "tests::gw5c_affinity_ttl_null_removes_and_absent_keeps",
        crate::tests::gq2b_gateway_setting::gw5c_affinity_ttl_null_removes_and_absent_keeps_phase,
    );
}

// GQ7b: the four keepalive members of the `gateway` write (isolated phases in
// `gq2b_gateway_setting.rs`).
#[test]
fn gq7b_the_keepalive_members_set_keep_and_remove() {
    isolated(
        "tests::gq7b_the_keepalive_members_set_keep_and_remove",
        crate::tests::gq2b_gateway_setting::gq7b_the_keepalive_members_set_keep_and_remove_phase,
    );
}

#[test]
fn gq7b_a_non_boolean_keepalive_and_a_non_integer_figure_are_setting_invalid() {
    isolated(
        "tests::gq7b_a_non_boolean_keepalive_and_a_non_integer_figure_are_setting_invalid",
        crate::tests::gq2b_gateway_setting::gq7b_a_non_boolean_keepalive_and_a_non_integer_figure_are_setting_invalid_phase,
    );
}

#[test]
fn gq7b_the_keepalive_figures_refuse_past_their_bounds_and_take_them() {
    isolated(
        "tests::gq7b_the_keepalive_figures_refuse_past_their_bounds_and_take_them",
        crate::tests::gq2b_gateway_setting::gq7b_the_keepalive_figures_refuse_past_their_bounds_and_take_them_phase,
    );
}

#[test]
fn gq7b_a_keepalive_change_restarts_a_running_gateway_and_no_change_does_not() {
    isolated(
        "tests::gq7b_a_keepalive_change_restarts_a_running_gateway_and_no_change_does_not",
        crate::tests::gq2b_gateway_setting::gq7b_a_keepalive_change_restarts_a_running_gateway_and_no_change_does_not_phase,
    );
}

// GQ2b: `SetNodeSetting("gateway")` and the figures' reading (one isolated phase per test in `gq2b_gateway_setting.rs`).
#[test]
fn gq2b_no_gateway_ini_is_gateway_not_installed_and_no_file_is_created() {
    isolated(
        "tests::gq2b_no_gateway_ini_is_gateway_not_installed_and_no_file_is_created",
        crate::tests::gq2b_gateway_setting::gq2b_no_gateway_ini_is_gateway_not_installed_and_no_file_is_created_phase,
    );
}

#[test]
fn gq2b_a_refused_address_with_valid_figures_writes_nothing() {
    isolated(
        "tests::gq2b_a_refused_address_with_valid_figures_writes_nothing",
        crate::tests::gq2b_gateway_setting::gq2b_a_refused_address_with_valid_figures_writes_nothing_phase,
    );
}

#[test]
fn gq2b_a_valid_address_with_an_out_of_bounds_figure_writes_nothing() {
    isolated(
        "tests::gq2b_a_valid_address_with_an_out_of_bounds_figure_writes_nothing",
        crate::tests::gq2b_gateway_setting::gq2b_a_valid_address_with_an_out_of_bounds_figure_writes_nothing_phase,
    );
}

#[test]
fn gq2b_two_refused_figures_answer_the_first_in_table_order() {
    isolated(
        "tests::gq2b_two_refused_figures_answer_the_first_in_table_order",
        crate::tests::gq2b_gateway_setting::gq2b_two_refused_figures_answer_the_first_in_table_order_phase,
    );
}

#[test]
fn gq2b_a_malformed_value_is_gateway_setting_invalid_and_writes_nothing() {
    isolated(
        "tests::gq2b_a_malformed_value_is_gateway_setting_invalid_and_writes_nothing",
        crate::tests::gq2b_gateway_setting::gq2b_a_malformed_value_is_gateway_setting_invalid_and_writes_nothing_phase,
    );
}

#[test]
fn gq2b_a_stale_revision_is_changed_and_writes_nothing() {
    isolated(
        "tests::gq2b_a_stale_revision_is_changed_and_writes_nothing",
        crate::tests::gq2b_gateway_setting::gq2b_a_stale_revision_is_changed_and_writes_nothing_phase,
    );
}

#[test]
fn gq2b_a_change_to_any_of_the_seven_lines_makes_the_revision_stale() {
    isolated(
        "tests::gq2b_a_change_to_any_of_the_seven_lines_makes_the_revision_stale",
        crate::tests::gq2b_gateway_setting::gq2b_a_change_to_any_of_the_seven_lines_makes_the_revision_stale_phase,
    );
}

#[test]
fn gq2b_each_figure_refuses_past_its_bounds_and_takes_them() {
    isolated(
        "tests::gq2b_each_figure_refuses_past_its_bounds_and_takes_them",
        crate::tests::gq2b_gateway_setting::gq2b_each_figure_refuses_past_its_bounds_and_takes_them_phase,
    );
}

#[test]
fn gq2b_a_save_writes_the_address_and_the_figures_keeping_every_other_byte() {
    isolated(
        "tests::gq2b_a_save_writes_the_address_and_the_figures_keeping_every_other_byte",
        crate::tests::gq2b_gateway_setting::gq2b_a_save_writes_the_address_and_the_figures_keeping_every_other_byte_phase,
    );
}

#[test]
fn gq2b_an_absent_figure_keeps_its_line() {
    isolated(
        "tests::gq2b_an_absent_figure_keeps_its_line",
        crate::tests::gq2b_gateway_setting::gq2b_an_absent_figure_keeps_its_line_phase,
    );
}

#[test]
fn gq2b_a_null_figure_removes_its_line() {
    isolated(
        "tests::gq2b_a_null_figure_removes_its_line",
        crate::tests::gq2b_gateway_setting::gq2b_a_null_figure_removes_its_line_phase,
    );
}

#[test]
fn gq2b_an_active_gateway_is_try_restarted_once_after_the_save() {
    isolated(
        "tests::gq2b_an_active_gateway_is_try_restarted_once_after_the_save",
        crate::tests::gq2b_gateway_setting::gq2b_an_active_gateway_is_try_restarted_once_after_the_save_phase,
    );
}

#[test]
fn gq2b_an_inactive_gateway_is_not_restarted_after_the_save() {
    isolated(
        "tests::gq2b_an_inactive_gateway_is_not_restarted_after_the_save",
        crate::tests::gq2b_gateway_setting::gq2b_an_inactive_gateway_is_not_restarted_after_the_save_phase,
    );
}

#[test]
fn gq2b_a_value_equal_to_the_file_restarts_nothing() {
    isolated(
        "tests::gq2b_a_value_equal_to_the_file_restarts_nothing",
        crate::tests::gq2b_gateway_setting::gq2b_a_value_equal_to_the_file_restarts_nothing_phase,
    );
}

#[test]
fn gq2b_the_bind_probe_runs_only_when_the_address_changes() {
    isolated(
        "tests::gq2b_the_bind_probe_runs_only_when_the_address_changes",
        crate::tests::gq2b_gateway_setting::gq2b_the_bind_probe_runs_only_when_the_address_changes_phase,
    );
}

#[test]
fn gq2b_the_gateway_listen_forms_keep_the_figure_lines() {
    isolated(
        "tests::gq2b_the_gateway_listen_forms_keep_the_figure_lines",
        crate::tests::gq2b_gateway_setting::gq2b_the_gateway_listen_forms_keep_the_figure_lines_phase,
    );
}

#[test]
fn gq2b_the_save_is_one_action_record_without_the_value() {
    isolated(
        "tests::gq2b_the_save_is_one_action_record_without_the_value",
        crate::tests::gq2b_gateway_setting::gq2b_the_save_is_one_action_record_without_the_value_phase,
    );
}

#[test]
fn gq2b_the_read_answers_each_figure_its_line_and_its_effective_value() {
    isolated(
        "tests::gq2b_the_read_answers_each_figure_its_line_and_its_effective_value",
        crate::tests::gq2b_gateway_setting::gq2b_the_read_answers_each_figure_its_line_and_its_effective_value_phase,
    );
}

#[test]
fn gq2b_the_read_revision_is_the_one_the_save_judges() {
    isolated(
        "tests::gq2b_the_read_revision_is_the_one_the_save_judges",
        crate::tests::gq2b_gateway_setting::gq2b_the_read_revision_is_the_one_the_save_judges_phase,
    );
}

#[test]
fn gq2b_a_refused_figure_line_carries_its_reason() {
    isolated(
        "tests::gq2b_a_refused_figure_line_carries_its_reason",
        crate::tests::gq2b_gateway_setting::gq2b_a_refused_figure_line_carries_its_reason_phase,
    );
}

#[test]
fn gq2b_no_gateway_ini_reads_no_figures() {
    isolated(
        "tests::gq2b_no_gateway_ini_reads_no_figures",
        crate::tests::gq2b_gateway_setting::gq2b_no_gateway_ini_reads_no_figures_phase,
    );
}

#[test]
fn gq2b_the_gateway_account_is_refused_the_figures_read() {
    isolated(
        "tests::gq2b_the_gateway_account_is_refused_the_figures_read",
        crate::tests::gq2b_gateway_setting::gq2b_the_gateway_account_is_refused_the_figures_read_phase,
    );
}

#[test]
fn gq2b_a_bind_probe_that_refuses_the_address_writes_nothing() {
    isolated(
        "tests::gq2b_a_bind_probe_that_refuses_the_address_writes_nothing",
        crate::tests::gq2b_gateway_setting::gq2b_a_bind_probe_that_refuses_the_address_writes_nothing_phase,
    );
}

#[test]
fn gq2b_a_stale_revision_with_an_invalid_figure_answers_the_figure() {
    isolated(
        "tests::gq2b_a_stale_revision_with_an_invalid_figure_answers_the_figure",
        crate::tests::gq2b_gateway_setting::gq2b_a_stale_revision_with_an_invalid_figure_answers_the_figure_phase,
    );
}

#[test]
fn gq2b_a_refused_address_with_a_refused_figure_answers_the_address() {
    isolated(
        "tests::gq2b_a_refused_address_with_a_refused_figure_answers_the_address",
        crate::tests::gq2b_gateway_setting::gq2b_a_refused_address_with_a_refused_figure_answers_the_address_phase,
    );
}

#[test]
fn gq2b_the_shape_refusals_are_gateway_setting_invalid() {
    isolated(
        "tests::gq2b_the_shape_refusals_are_gateway_setting_invalid",
        crate::tests::gq2b_gateway_setting::gq2b_the_shape_refusals_are_gateway_setting_invalid_phase,
    );
}

#[test]
fn gq2b_a_null_bind_and_port_remove_their_lines() {
    isolated(
        "tests::gq2b_a_null_bind_and_port_remove_their_lines",
        crate::tests::gq2b_gateway_setting::gq2b_a_null_bind_and_port_remove_their_lines_phase,
    );
}

#[test]
fn gq2b_an_address_save_onto_a_listen_file_removes_listen() {
    isolated(
        "tests::gq2b_an_address_save_onto_a_listen_file_removes_listen",
        crate::tests::gq2b_gateway_setting::gq2b_an_address_save_onto_a_listen_file_removes_listen_phase,
    );
}

// 67 SD.1 (brief 67 Part D, BLs5d): the bus answers the failed run's identity beside its reason.
#[cfg(target_os = "linux")]
#[test]
fn sd1_the_dbus_failure_read_answers_the_run() {
    isolated(
        "tests::sd1_the_dbus_failure_read_answers_the_run",
        dbus_client::sd1_the_dbus_failure_read_answers_the_run,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn sd1_the_dbus_failure_read_leaves_the_run_out_when_there_is_none() {
    isolated(
        "tests::sd1_the_dbus_failure_read_leaves_the_run_out_when_there_is_none",
        dbus_client::sd1_the_dbus_failure_read_leaves_the_run_out_when_there_is_none,
    );
}

// GQ2c: the `gateway` row of NodeSettings (phases in `gq2c_gateway_row.rs`, pipe_client.rs, dbus_client.rs).

#[test]
fn gq2c_the_row_equals_the_figures_read() {
    isolated(
        "tests::gq2c_the_row_equals_the_figures_read",
        crate::tests::gq2c_gateway_row::gq2c_the_row_equals_the_figures_read_phase,
    );
}

#[test]
fn gq2c_a_refused_line_carries_its_reason_in_the_row() {
    isolated(
        "tests::gq2c_a_refused_line_carries_its_reason_in_the_row",
        crate::tests::gq2c_gateway_row::gq2c_a_refused_line_carries_its_reason_in_the_row_phase,
    );
}

#[test]
fn gq2c_no_row_while_not_installed() {
    isolated(
        "tests::gq2c_no_row_while_not_installed",
        crate::tests::gq2c_gateway_row::gq2c_no_row_while_not_installed_phase,
    );
}

#[test]
fn gq2c_an_unreadable_file_answers_no_row_and_says_why() {
    isolated(
        "tests::gq2c_an_unreadable_file_answers_no_row_and_says_why",
        crate::tests::gq2c_gateway_row::gq2c_an_unreadable_file_answers_no_row_and_says_why_phase,
    );
}

#[test]
fn gq2c_the_answer_json_carries_the_row() {
    isolated(
        "tests::gq2c_the_answer_json_carries_the_row",
        crate::tests::gq2c_gateway_row::gq2c_the_answer_json_carries_the_row_phase,
    );
}

#[cfg(unix)]
#[test]
fn gq2c_the_pipe_client_reads_the_row_and_saves_with_its_revision() {
    isolated(
        "tests::gq2c_the_pipe_client_reads_the_row_and_saves_with_its_revision",
        crate::tests::pipe_client::gq2c_the_pipe_client_reads_the_row_and_saves_with_its_revision,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn gq2c_the_dbus_client_reads_the_row() {
    isolated(
        "tests::gq2c_the_dbus_client_reads_the_row",
        dbus_client::gq2c_the_dbus_client_reads_the_row,
    );
}

#[test]
fn sh2g_a_shadow_is_answered_by_its_served_name() {
    isolated(
        "tests::sh2g_a_shadow_is_answered_by_its_served_name",
        crate::tests::gw2d_gateway_config::sh2g_a_shadow_is_answered_by_its_served_name_phase,
    );
}

#[test]
fn s35f_a_switched_off_shadow_is_not_a_gateway_model() {
    isolated(
        "tests::s35f_a_switched_off_shadow_is_not_a_gateway_model",
        crate::tests::gw2d_gateway_config::s35f_a_switched_off_shadow_is_not_a_gateway_model_phase,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn sh2b_bus_shadow_add_e2e() {
    // ── STEP 31 slice 2 (b): the Shadow add over D-Bus ──────────────────
    isolated(
        "tests::sh2b_bus_shadow_add_e2e",
        crate::manager::dbus::sh2b_bus_shadow_add_e2e,
    );
}

#[test]
fn shadow_start_no_models_pool_e2e() {
    isolated(
        "tests::shadow_start_no_models_pool_e2e",
        shadow_start_e2e::shadow_start_no_models_pool_e2e,
    );
}

#[test]
fn shadow_start_failed_rekey_e2e() {
    isolated(
        "tests::shadow_start_failed_rekey_e2e",
        shadow_start_e2e::shadow_start_failed_rekey_e2e,
    );
}

#[test]
fn shadow_start_failed_migration_e2e() {
    isolated(
        "tests::shadow_start_failed_migration_e2e",
        shadow_start_e2e::shadow_start_failed_migration_e2e,
    );
}

#[test]
fn shadow_start_failed_rekey_without_map_renders_e2e() {
    isolated(
        "tests::shadow_start_failed_rekey_without_map_renders_e2e",
        shadow_start_e2e::shadow_start_failed_rekey_without_map_renders_e2e,
    );
}

#[test]
fn shadow_start_failed_migration_then_retry_converts_e2e() {
    isolated(
        "tests::shadow_start_failed_migration_then_retry_converts_e2e",
        shadow_start_e2e::shadow_start_failed_migration_then_retry_converts_e2e,
    );
}

#[test]
fn manager_s4_id_draw_refuses_a_strata_instance_id_e2e() {
    // ── S4.12: the id draw skips an id of the other engine's record ──────
    isolated(
        "tests::manager_s4_id_draw_refuses_a_strata_instance_id_e2e",
        crate::manager::service::manager_s4_id_draw_refuses_a_strata_instance_id_e2e,
    );
}

#[test]
fn s4_8_control_a_port_held_by_the_same_engine_is_refused() {
    // ── S4: the port rule reads Strata's record from the data root ──────
    isolated(
        "tests::s4_8_control_a_port_held_by_the_same_engine_is_refused",
        crate::manager::service::s4_8_control_a_port_held_by_the_same_engine_is_refused_e2e,
    );
}

#[test]
fn s4_9_a_port_held_by_a_strata_instance_is_refused_for_a_llama_instance() {
    // ── S4: the port rule reads Strata's record from the data root ──────
    isolated(
        "tests::s4_9_a_port_held_by_a_strata_instance_is_refused_for_a_llama_instance",
        crate::manager::service::s4_9_a_port_held_by_a_strata_instance_is_refused_for_a_llama_instance_e2e,
    );
}

#[test]
fn s4_10_a_port_held_by_a_llama_instance_is_refused_for_a_strata_instance() {
    // ── S4: the port rule reads Strata's record from the data root ──────
    isolated(
        "tests::s4_10_a_port_held_by_a_llama_instance_is_refused_for_a_strata_instance",
        crate::manager::service::s4_10_a_port_held_by_a_llama_instance_is_refused_for_a_strata_instance_e2e,
    );
}

#[test]
fn s4_13_legacy_section_without_port_holds_its_profile_port() {
    // ── S4 review: the port rule and the id draw keyed on the section's engine ──
    isolated(
        "tests::s4_13_legacy_section_without_port_holds_its_profile_port",
        crate::manager::service::s4_13_legacy_section_without_port_holds_its_profile_port_e2e,
    );
}

#[test]
fn s4_14_strata_section_without_port_never_reads_a_llama_profile() {
    // ── S4 review: the port rule and the id draw keyed on the section's engine ──
    isolated(
        "tests::s4_14_strata_section_without_port_never_reads_a_llama_profile",
        crate::manager::service::s4_14_strata_section_without_port_never_reads_a_llama_profile_e2e,
    );
}

#[test]
fn s4_15a_an_unreadable_strata_record_fails_the_id_draw() {
    // ── S4 review: the port rule and the id draw keyed on the section's engine ──
    isolated(
        "tests::s4_15a_an_unreadable_strata_record_fails_the_id_draw",
        crate::manager::service::s4_15a_an_unreadable_strata_record_fails_the_id_draw_e2e,
    );
}

#[test]
fn s4_15b_an_unreadable_strata_record_fails_the_port_rule() {
    // ── S4 review: the port rule and the id draw keyed on the section's engine ──
    isolated(
        "tests::s4_15b_an_unreadable_strata_record_fails_the_port_rule",
        crate::manager::service::s4_15b_an_unreadable_strata_record_fails_the_port_rule_e2e,
    );
}

#[test]
fn s4_19_strata_is_known_when_its_version_file_is_present() {
    // ── S4: known_engine follows the engine's version file ──────────────
    isolated(
        "tests::s4_19_strata_is_known_when_its_version_file_is_present",
        crate::manager::service::s4_19_strata_is_known_when_its_version_file_is_present_e2e,
    );
}

#[test]
fn s6_13_guard_a_strata_create_is_refused_while_strata_is_absent() {
    // ── S6: a create for strata is refused while Strata is not installed ──
    isolated(
        "tests::s6_13_guard_a_strata_create_is_refused_while_strata_is_absent",
        crate::manager::service::s6_13_guard_a_strata_create_is_refused_while_strata_is_absent_e2e,
    );
}

#[test]
fn s4_20_strata_is_refused_while_its_version_file_is_absent() {
    // ── S4: known_engine follows the engine's version file ──────────────
    isolated(
        "tests::s4_20_strata_is_refused_while_its_version_file_is_absent",
        crate::manager::service::s4_20_strata_is_refused_while_its_version_file_is_absent_e2e,
    );
}

#[cfg(unix)]
#[test]
fn s6b_8_the_launch_command_runs_and_the_server_reads_ready() {
    // S6b.8: the Strata launch's `Command` runs the fake bin/strata; the server reads `Ready`.
    isolated(
        "tests::s6b_8_the_launch_command_runs_and_the_server_reads_ready",
        strata_launch_e2e::s6b_8_the_launch_command_runs_and_the_server_reads_ready,
    );
}

// SA1 (ARCHITECTURE.md, "Strata as the second engine", (10)): the launch's `applied` record.
#[cfg(unix)]
#[test]
fn nb3_d1_a_failed_shadow_write_rolls_back_the_form_not_the_view() {
    isolated(
        "tests::nb3_d1_a_failed_shadow_write_rolls_back_the_form_not_the_view",
        s8d3_strata_prepare::nb3_d1_a_failed_shadow_write_rolls_back_the_form_not_the_view,
    );
}

#[cfg(unix)]
#[test]
fn nb3_the_run_config_carries_the_records_sampling() {
    isolated(
        "tests::nb3_the_run_config_carries_the_records_sampling",
        strata_launch_e2e::nb3_the_run_config_carries_the_records_sampling_phase,
    );
}

#[cfg(unix)]
#[test]
fn nm_kpack_launch_exports_the_archive_path() {
    isolated(
        "tests::nm_kpack_launch_exports_the_archive_path",
        strata_launch_e2e::nm_kpack_launch_exports_the_archive_path_phase,
    );
}

#[cfg(unix)]
#[test]
fn r9700_a_hip_launch_sets_neither_variable() {
    isolated(
        "tests::r9700_a_hip_launch_sets_neither_variable",
        strata_launch_e2e::r9700_a_hip_launch_sets_neither_variable_phase,
    );
}

#[cfg(unix)]
#[test]
fn sa1_1_the_launch_records_its_digest_and_the_address_it_passes() {
    isolated(
        "tests::sa1_1_the_launch_records_its_digest_and_the_address_it_passes",
        strata_launch_e2e::sa1_1_the_launch_records_its_digest_and_the_address_it_passes_phase,
    );
}

#[cfg(unix)]
#[test]
fn sa1_2_a_bind_all_record_writes_the_wildcard() {
    isolated(
        "tests::sa1_2_a_bind_all_record_writes_the_wildcard",
        strata_launch_e2e::sa1_2_a_bind_all_record_writes_the_wildcard_phase,
    );
}

#[cfg(unix)]
#[test]
fn sa1_3_an_unwritable_applied_still_returns_the_command() {
    isolated(
        "tests::sa1_3_an_unwritable_applied_still_returns_the_command",
        strata_launch_e2e::sa1_3_an_unwritable_applied_still_returns_the_command_phase,
    );
}

#[cfg(unix)]
#[test]
fn sa1_4_a_refused_launch_writes_no_applied() {
    isolated(
        "tests::sa1_4_a_refused_launch_writes_no_applied",
        strata_launch_e2e::sa1_4_a_refused_launch_writes_no_applied_phase,
    );
}

#[cfg(unix)]
#[test]
fn sa1_5_removing_a_stopped_strata_instance_removes_its_applied() {
    isolated(
        "tests::sa1_5_removing_a_stopped_strata_instance_removes_its_applied",
        strata_launch_e2e::sa1_5_removing_a_stopped_strata_instance_removes_its_applied_phase,
    );
}

#[cfg(unix)]
#[test]
fn sd2_a_strata_row_reads_pending_restart_when_its_inputs_moved() {
    isolated(
        "tests::sd2_a_strata_row_reads_pending_restart_when_its_inputs_moved",
        strata_launch_e2e::sd2_a_strata_row_reads_pending_restart_when_its_inputs_moved_phase,
    );
}

#[cfg(unix)]
#[test]
fn sd2_a_strata_row_with_no_applied_reads_pending_restart() {
    isolated(
        "tests::sd2_a_strata_row_with_no_applied_reads_pending_restart",
        strata_launch_e2e::sd2_a_strata_row_with_no_applied_reads_pending_restart_phase,
    );
}

#[cfg(unix)]
#[test]
fn sd2_a_learnt_expert_profile_appearing_after_the_launch_is_no_drift() {
    isolated(
        "tests::sd2_a_learnt_expert_profile_appearing_after_the_launch_is_no_drift",
        strata_launch_e2e::sd2_a_learnt_expert_profile_appearing_after_the_launch_is_no_drift_phase,
    );
}

#[cfg(unix)]
#[test]
fn sd2_a_strata_row_whose_backend_is_not_installed_reads_no_drift() {
    isolated(
        "tests::sd2_a_strata_row_whose_backend_is_not_installed_reads_no_drift",
        strata_launch_e2e::sd2_a_strata_row_whose_backend_is_not_installed_reads_no_drift_phase,
    );
}

#[cfg(unix)]
#[test]
fn sd2_a_symlinked_applied_reads_pending_restart() {
    isolated(
        "tests::sd2_a_symlinked_applied_reads_pending_restart",
        strata_launch_e2e::sd2_a_symlinked_applied_reads_pending_restart_phase,
    );
}

#[cfg(unix)]
#[test]
fn sd2_a_bind_all_instance_unchanged_reads_no_drift() {
    isolated(
        "tests::sd2_a_bind_all_instance_unchanged_reads_no_drift",
        strata_launch_e2e::sd2_a_bind_all_instance_unchanged_reads_no_drift_phase,
    );
}

#[cfg(unix)]
#[test]
fn sd2_a_symlinked_applied_reads_pending_restart_for_llama_cpp() {
    isolated(
        "tests::sd2_a_symlinked_applied_reads_pending_restart_for_llama_cpp",
        crate::tests::gw2d_gateway_config::sd2_a_symlinked_applied_reads_pending_restart_for_llama_cpp_phase,
    );
}

#[cfg(unix)]
#[test]
fn sd3_1_a_tags_only_server_save_lists_no_running_instance() {
    isolated(
        "tests::sd3_1_a_tags_only_server_save_lists_no_running_instance",
        strata_launch_e2e::sd3_1_a_tags_only_server_save_lists_no_running_instance_phase,
    );
}

#[cfg(unix)]
#[test]
fn sd3_2_a_save_that_moves_an_input_lists_the_running_instance() {
    isolated(
        "tests::sd3_2_a_save_that_moves_an_input_lists_the_running_instance",
        strata_launch_e2e::sd3_2_a_save_that_moves_an_input_lists_the_running_instance_phase,
    );
}

#[cfg(unix)]
#[test]
fn sd3_3_an_active_instance_with_no_applied_is_not_listed() {
    isolated(
        "tests::sd3_3_an_active_instance_with_no_applied_is_not_listed",
        strata_launch_e2e::sd3_3_an_active_instance_with_no_applied_is_not_listed_phase,
    );
}

#[cfg(unix)]
#[test]
fn pr1_a_stopped_strata_instance_reads_no_pending_restart() {
    isolated(
        "tests::pr1_a_stopped_strata_instance_reads_no_pending_restart",
        strata_launch_e2e::pr1_a_stopped_strata_instance_reads_no_pending_restart_phase,
    );
}

#[test]
fn pr1_a_stopped_llama_cpp_instance_reads_no_pending_restart() {
    isolated(
        "tests::pr1_a_stopped_llama_cpp_instance_reads_no_pending_restart",
        crate::tests::gw2d_gateway_config::pr1_a_stopped_llama_cpp_instance_reads_no_pending_restart_phase,
    );
}

#[test]
fn pr1_an_unreadable_unit_state_reads_no_pending_restart() {
    isolated(
        "tests::pr1_an_unreadable_unit_state_reads_no_pending_restart",
        crate::tests::gw2d_gateway_config::pr1_an_unreadable_unit_state_reads_no_pending_restart_phase,
    );
}

#[test]
fn seam_remove_instance_removes_the_handed_pair_e2e() {
    isolated(
        "tests::seam_remove_instance_removes_the_handed_pair_e2e",
        crate::manager::service::seam_remove_instance_removes_the_handed_pair_e2e,
    );
}

#[cfg(unix)]
#[test]
fn sx1_1_removing_a_stopped_strata_instance_removes_its_state_folder() {
    isolated(
        "tests::sx1_1_removing_a_stopped_strata_instance_removes_its_state_folder",
        strata_launch_e2e::sx1_1_removing_a_stopped_strata_instance_removes_its_state_folder_phase,
    );
}

#[cfg(unix)]
#[test]
fn sx1_2_removing_an_instance_keeps_another_instances_state_folder() {
    isolated(
        "tests::sx1_2_removing_an_instance_keeps_another_instances_state_folder",
        strata_launch_e2e::sx1_2_removing_an_instance_keeps_another_instances_state_folder_phase,
    );
}

#[cfg(unix)]
#[test]
fn sx1_3_a_symlinked_state_folder_is_not_followed() {
    isolated(
        "tests::sx1_3_a_symlinked_state_folder_is_not_followed",
        strata_launch_e2e::sx1_3_a_symlinked_state_folder_is_not_followed_phase,
    );
}

#[cfg(unix)]
#[test]
fn sx1_4_a_missing_state_folder_is_no_error() {
    isolated(
        "tests::sx1_4_a_missing_state_folder_is_no_error",
        strata_launch_e2e::sx1_4_a_missing_state_folder_is_no_error_phase,
    );
}

#[cfg(unix)]
#[test]
fn sx1_5_removing_a_stopped_llama_instance_removes_its_state_folder() {
    isolated(
        "tests::sx1_5_removing_a_stopped_llama_instance_removes_its_state_folder",
        strata_launch_e2e::sx1_5_removing_a_stopped_llama_instance_removes_its_state_folder_phase,
    );
}

#[cfg(unix)]
#[test]
fn sx1_6_a_profiles_own_state_dir_survives_the_removal() {
    isolated(
        "tests::sx1_6_a_profiles_own_state_dir_survives_the_removal",
        strata_launch_e2e::sx1_6_a_profiles_own_state_dir_survives_the_removal_phase,
    );
}

#[cfg(unix)]
#[test]
fn sx1_7_a_state_folder_that_cannot_be_deleted_keeps_the_record() {
    isolated(
        "tests::sx1_7_a_state_folder_that_cannot_be_deleted_keeps_the_record",
        strata_launch_e2e::sx1_7_a_state_folder_that_cannot_be_deleted_keeps_the_record_phase,
    );
}

#[cfg(unix)]
#[test]
fn sx1_8_a_running_instances_state_folder_is_kept() {
    isolated(
        "tests::sx1_8_a_running_instances_state_folder_is_kept",
        strata_launch_e2e::sx1_8_a_running_instances_state_folder_is_kept_phase,
    );
}

// ── HYG: test hygiene, the Strata records come from the redirect (service_tests.rs) ──
#[test]
fn hyg_1_status_reads_the_redirected_strata_record() {
    isolated(
        "tests::hyg_1_status_reads_the_redirected_strata_record",
        crate::manager::service::hyg_1_status_reads_the_redirected_strata_record_e2e,
    );
}

#[test]
fn hyg_2_a_strata_write_asks_the_strata_unit_for_running() {
    isolated(
        "tests::hyg_2_a_strata_write_asks_the_strata_unit_for_running",
        crate::manager::service::hyg_2_a_strata_write_asks_the_strata_unit_for_running_e2e,
    );
}

// ── S6c: the Strata verbs (service_tests.rs) ──
#[test]
fn s6c_1_start_of_a_strata_instance_reaches_its_unit() {
    isolated(
        "tests::s6c_1_start_of_a_strata_instance_reaches_its_unit",
        crate::manager::service::s6c_1_start_of_a_strata_instance_reaches_its_unit_e2e,
    );
}

#[test]
fn s6c_2_stop_status_and_boot_of_a_strata_instance_reach_its_unit_without_the_package() {
    isolated("tests::s6c_2_stop_status_and_boot_of_a_strata_instance_reach_its_unit_without_the_package", crate::manager::service::s6c_2_stop_status_and_boot_of_a_strata_instance_reach_its_unit_without_the_package_e2e);
}

#[test]
fn s6c_3_remove_of_a_strata_instance_takes_its_section_out_of_strata() {
    isolated("tests::s6c_3_remove_of_a_strata_instance_takes_its_section_out_of_strata", crate::manager::service::s6c_3_remove_of_a_strata_instance_takes_its_section_out_of_strata_e2e);
}

#[test]
fn s6c_4_start_of_a_strata_instance_needs_the_package() {
    isolated(
        "tests::s6c_4_start_of_a_strata_instance_needs_the_package",
        crate::manager::service::s6c_4_start_of_a_strata_instance_needs_the_package_e2e,
    );
}

#[test]
fn s6c_5_start_judges_the_render_before_the_service() {
    isolated(
        "tests::s6c_5_start_judges_the_render_before_the_service",
        crate::manager::service::s6c_5_start_judges_the_render_before_the_service_e2e,
    );
}

#[test]
fn s6c_6_guard_llama_instance_verbs_keep_their_unit() {
    isolated(
        "tests::s6c_6_guard_llama_instance_verbs_keep_their_unit",
        crate::manager::service::s6c_6_guard_llama_instance_verbs_keep_their_unit_e2e,
    );
}

#[test]
fn s6c_7_create_writes_the_section_in_strata_record() {
    isolated(
        "tests::s6c_7_create_writes_the_section_in_strata_record",
        crate::manager::service::s6c_7_create_writes_the_section_in_strata_record_e2e,
    );
}

#[test]
fn s6c_8_create_refuses_a_server_profile_that_fails_its_checks() {
    isolated(
        "tests::s6c_8_create_refuses_a_server_profile_that_fails_its_checks",
        crate::manager::service::s6c_8_create_refuses_a_server_profile_that_fails_its_checks_e2e,
    );
}

#[test]
fn s6c_9_a_strata_create_draws_a_free_dynamic_port() {
    isolated(
        "tests::s6c_9_a_strata_create_draws_a_free_dynamic_port",
        crate::manager::service::s6c_9_a_strata_create_draws_a_free_dynamic_port_e2e,
    );
}

#[test]
fn s6c_10_a_strata_bind_is_judged_by_shape_at_create() {
    isolated(
        "tests::s6c_10_a_strata_bind_is_judged_by_shape_at_create",
        crate::manager::service::s6c_10_a_strata_bind_is_judged_by_shape_at_create_e2e,
    );
}

#[test]
fn s6c_11_create_server_profile_for_strata_writes_in_strata() {
    isolated(
        "tests::s6c_11_create_server_profile_for_strata_writes_in_strata",
        crate::manager::service::s6c_11_create_server_profile_for_strata_writes_in_strata_e2e,
    );
}

#[test]
fn s6c_12_create_instance_profile_writes_beside_its_server_profile() {
    isolated("tests::s6c_12_create_instance_profile_writes_beside_its_server_profile", crate::manager::service::s6c_12_create_instance_profile_writes_beside_its_server_profile_e2e);
}

#[test]
fn s6c_13_restart_of_a_strata_instance_reaches_its_unit() {
    isolated(
        "tests::s6c_13_restart_of_a_strata_instance_reaches_its_unit",
        crate::manager::service::s6c_13_restart_of_a_strata_instance_reaches_its_unit_e2e,
    );
}

#[test]
fn s6c_14_restart_judges_the_render_before_the_service() {
    isolated(
        "tests::s6c_14_restart_judges_the_render_before_the_service",
        crate::manager::service::s6c_14_restart_judges_the_render_before_the_service_e2e,
    );
}

#[test]
fn s6c_15_guard_llama_restart_keeps_its_unit() {
    isolated(
        "tests::s6c_15_guard_llama_restart_keeps_its_unit",
        crate::manager::service::s6c_15_guard_llama_restart_keeps_its_unit_e2e,
    );
}

#[test]
fn s6c_16_strata_create_on_a_llama_port_is_refused() {
    isolated(
        "tests::s6c_16_strata_create_on_a_llama_port_is_refused",
        crate::manager::service::s6c_16_strata_create_on_a_llama_port_is_refused_e2e,
    );
}

#[test]
fn s6c_17_llama_create_on_a_strata_port_is_refused() {
    isolated(
        "tests::s6c_17_llama_create_on_a_strata_port_is_refused",
        crate::manager::service::s6c_17_llama_create_on_a_strata_port_is_refused_e2e,
    );
}

#[test]
fn s6c_18_strata_create_on_a_llama_id_is_refused() {
    isolated(
        "tests::s6c_18_strata_create_on_a_llama_id_is_refused",
        crate::manager::service::s6c_18_strata_create_on_a_llama_id_is_refused_e2e,
    );
}

#[test]
fn s6c_19_a_drawn_strata_id_skips_a_llama_id() {
    isolated(
        "tests::s6c_19_a_drawn_strata_id_skips_a_llama_id",
        crate::manager::service::s6c_19_a_drawn_strata_id_skips_a_llama_id_e2e,
    );
}

#[test]
fn s6c_20_unreadable_strata_record_refuses_each_verb() {
    isolated(
        "tests::s6c_20_unreadable_strata_record_refuses_each_verb",
        crate::manager::service::s6c_20_unreadable_strata_record_refuses_each_verb_e2e,
    );
}

#[test]
fn s6c_21_strata_remove_leaves_llama_files_and_state_alone() {
    isolated(
        "tests::s6c_21_strata_remove_leaves_llama_files_and_state_alone",
        crate::manager::service::s6c_21_strata_remove_leaves_llama_files_and_state_alone_e2e,
    );
}

#[test]
fn s6c_22_the_gate_refuses_strata_verbs_as_llama() {
    isolated(
        "tests::s6c_22_the_gate_refuses_strata_verbs_as_llama",
        crate::manager::service::s6c_22_the_gate_refuses_strata_verbs_as_llama_e2e,
    );
}

// ── S7a (ARCHITECTURE.md "Strata as the second engine", (5)): the gateway lists Strata instances ──
#[test]
fn s7b_5_tail_of_a_strata_instance_reads_its_unit() {
    isolated(
        "tests::s7b_5_tail_of_a_strata_instance_reads_its_unit",
        crate::tests::s7b_journal::s7b_5_tail_of_a_strata_instance_reads_its_unit_e2e,
    );
}

#[test]
fn s7b_6_tail_of_an_unrecorded_instance_reads_llama_cpp_unit() {
    isolated(
        "tests::s7b_6_tail_of_an_unrecorded_instance_reads_llama_cpp_unit",
        crate::tests::s7b_journal::s7b_6_tail_of_an_unrecorded_instance_reads_llama_cpp_unit_e2e,
    );
}

#[test]
fn s7b_7_unreadable_strata_record_refuses_the_tail() {
    isolated(
        "tests::s7b_7_unreadable_strata_record_refuses_the_tail",
        crate::tests::s7b_journal::s7b_7_unreadable_strata_record_refuses_the_tail_e2e,
    );
}

#[test]
fn s7a_1_a_strata_instance_without_its_server_profile_keeps_its_row_with_no_models() {
    isolated(
        "tests::s7a_1_a_strata_instance_without_its_server_profile_keeps_its_row_with_no_models",
        crate::tests::s7a_gateway_strata::s7a_1_a_strata_instance_without_its_server_profile_keeps_its_row_with_no_models_phase,
    );
}

#[test]
fn s7a_2_a_strata_instance_with_no_enabled_shadow_keeps_its_row_with_no_models() {
    isolated(
        "tests::s7a_2_a_strata_instance_with_no_enabled_shadow_keeps_its_row_with_no_models",
        crate::tests::s7a_gateway_strata::s7a_2_a_strata_instance_with_no_enabled_shadow_keeps_its_row_with_no_models_phase,
    );
}

#[test]
fn s7a_3_two_enabled_shadows_keep_the_row_with_no_models() {
    isolated(
        "tests::s7a_3_two_enabled_shadows_keep_the_row_with_no_models",
        crate::tests::s7a_gateway_strata::s7a_3_two_enabled_shadows_keep_the_row_with_no_models_phase,
    );
}

#[test]
fn s7a_4_a_strata_instance_is_one_running_row_at_its_record_address() {
    isolated(
        "tests::s7a_4_a_strata_instance_is_one_running_row_at_its_record_address",
        crate::tests::s7a_gateway_strata::s7a_4_a_strata_instance_is_one_running_row_at_its_record_address_phase,
    );
}

#[test]
fn s7a_5_a_stopped_strata_instance_is_a_row_in_state_stopped() {
    isolated(
        "tests::s7a_5_a_stopped_strata_instance_is_a_row_in_state_stopped",
        crate::tests::s7a_gateway_strata::s7a_5_a_stopped_strata_instance_is_a_row_in_state_stopped_phase,
    );
}

#[test]
fn s7a_6_the_shadow_display_name_is_the_served_name() {
    isolated(
        "tests::s7a_6_the_shadow_display_name_is_the_served_name",
        crate::tests::s7a_gateway_strata::s7a_6_the_shadow_display_name_is_the_served_name_phase,
    );
}

#[test]
fn s7a_7_the_model_profile_display_name_is_the_served_name() {
    isolated(
        "tests::s7a_7_the_model_profile_display_name_is_the_served_name",
        crate::tests::s7a_gateway_strata::s7a_7_the_model_profile_display_name_is_the_served_name_phase,
    );
}

#[test]
fn s7a_8_the_original_id_is_the_served_name_when_no_name_is_set() {
    isolated(
        "tests::s7a_8_the_original_id_is_the_served_name_when_no_name_is_set",
        crate::tests::s7a_gateway_strata::s7a_8_the_original_id_is_the_served_name_when_no_name_is_set_phase,
    );
}

#[test]
fn s7a_9_a_strata_and_a_llama_instance_with_one_name_are_both_rows() {
    isolated(
        "tests::s7a_9_a_strata_and_a_llama_instance_with_one_name_are_both_rows",
        crate::tests::s7a_gateway_strata::s7a_9_a_strata_and_a_llama_instance_with_one_name_are_both_rows_phase,
    );
}

#[test]
fn s7a_10_guard_the_llama_row_is_unchanged_with_a_strata_instance() {
    isolated(
        "tests::s7a_10_guard_the_llama_row_is_unchanged_with_a_strata_instance",
        crate::tests::s7a_gateway_strata::s7a_10_guard_the_llama_row_is_unchanged_with_a_strata_instance_phase,
    );
}

#[test]
fn s7a_11_guard_no_strata_record_adds_no_rows() {
    isolated(
        "tests::s7a_11_guard_no_strata_record_adds_no_rows",
        crate::tests::s7a_gateway_strata::s7a_11_guard_no_strata_record_adds_no_rows_phase,
    );
}
#[test]
fn s7a_12_a_strata_section_with_no_port_has_no_row_and_the_call_is_not_refused() {
    isolated(
        "tests::s7a_12_a_strata_section_with_no_port_has_no_row_and_the_call_is_not_refused",
        crate::tests::s7a_gateway_strata::s7a_12_a_strata_section_with_no_port_has_no_row_and_the_call_is_not_refused_phase,
    );
}

#[test]
fn s7a_13_a_strata_section_with_no_bind_has_no_row_and_the_call_is_not_refused() {
    isolated(
        "tests::s7a_13_a_strata_section_with_no_bind_has_no_row_and_the_call_is_not_refused",
        crate::tests::s7a_gateway_strata::s7a_13_a_strata_section_with_no_bind_has_no_row_and_the_call_is_not_refused_phase,
    );
}
#[test]
fn s7a_14_a_strata_section_with_a_non_numeric_port_has_no_row() {
    isolated(
        "tests::s7a_14_a_strata_section_with_a_non_numeric_port_has_no_row",
        crate::tests::s7a_gateway_strata::s7a_14_a_strata_section_with_a_non_numeric_port_has_no_row_phase,
    );
}

#[test]
fn s7a_15_a_strata_bind_resolving_to_no_address_has_no_row() {
    isolated(
        "tests::s7a_15_a_strata_bind_resolving_to_no_address_has_no_row",
        crate::tests::s7a_gateway_strata::s7a_15_a_strata_bind_resolving_to_no_address_has_no_row_phase,
    );
}

#[test]
fn s7a_16_bind_all_gives_the_loopback_row() {
    isolated(
        "tests::s7a_16_bind_all_gives_the_loopback_row",
        crate::tests::s7a_gateway_strata::s7a_16_bind_all_gives_the_loopback_row_phase,
    );
}

#[test]
fn s7a_17_a_strata_section_with_an_invalid_id_is_skipped() {
    isolated(
        "tests::s7a_17_a_strata_section_with_an_invalid_id_is_skipped",
        crate::tests::s7a_gateway_strata::s7a_17_a_strata_section_with_an_invalid_id_is_skipped_phase,
    );
}

#[test]
fn s7a_18_an_unreadable_strata_record_keeps_the_llama_rows() {
    isolated(
        "tests::s7a_18_an_unreadable_strata_record_keeps_the_llama_rows",
        crate::tests::s7a_gateway_strata::s7a_18_an_unreadable_strata_record_keeps_the_llama_rows_phase,
    );
}

#[test]
fn s7a_19_the_served_name_does_not_depend_on_the_install_folder() {
    isolated(
        "tests::s7a_19_the_served_name_does_not_depend_on_the_install_folder",
        crate::tests::s7a_gateway_strata::s7a_19_the_served_name_does_not_depend_on_the_install_folder_phase,
    );
}

// SA2 (ARCHITECTURE.md, "Strata as the second engine", (10)): the gateway reads a Strata `applied`.
#[test]
fn sa2_1_an_active_row_answers_the_port_its_applied_record_names() {
    isolated(
        "tests::sa2_1_an_active_row_answers_the_port_its_applied_record_names",
        crate::tests::s7a_gateway_strata::sa2_1_an_active_row_answers_the_port_its_applied_record_names_phase,
    );
}

#[test]
fn sa2_2_a_wildcard_applied_host_answers_the_loopback() {
    isolated(
        "tests::sa2_2_a_wildcard_applied_host_answers_the_loopback",
        crate::tests::s7a_gateway_strata::sa2_2_a_wildcard_applied_host_answers_the_loopback_phase,
    );
}

#[test]
fn sa2_3_a_stopped_row_answers_the_record_address() {
    isolated(
        "tests::sa2_3_a_stopped_row_answers_the_record_address",
        crate::tests::s7a_gateway_strata::sa2_3_a_stopped_row_answers_the_record_address_phase,
    );
}

#[test]
fn sa2_4_an_active_row_with_no_applied_answers_the_record_address() {
    isolated(
        "tests::sa2_4_an_active_row_with_no_applied_answers_the_record_address",
        crate::tests::s7a_gateway_strata::sa2_4_an_active_row_with_no_applied_answers_the_record_address_phase,
    );
}

#[test]
fn sa2_5_an_active_row_with_a_one_line_applied_answers_the_record_address() {
    isolated(
        "tests::sa2_5_an_active_row_with_a_one_line_applied_answers_the_record_address",
        crate::tests::s7a_gateway_strata::sa2_5_an_active_row_with_a_one_line_applied_answers_the_record_address_phase,
    );
}

#[test]
fn sa2_6_an_active_row_with_a_bad_applied_port_answers_the_record_address() {
    isolated(
        "tests::sa2_6_an_active_row_with_a_bad_applied_port_answers_the_record_address",
        crate::tests::s7a_gateway_strata::sa2_6_an_active_row_with_a_bad_applied_port_answers_the_record_address_phase,
    );
}

#[cfg(unix)]
#[test]
fn sa2_7_a_symlinked_applied_answers_the_record_address() {
    isolated(
        "tests::sa2_7_a_symlinked_applied_answers_the_record_address",
        crate::tests::s7a_gateway_strata::sa2_7_a_symlinked_applied_answers_the_record_address_phase,
    );
}

#[test]
fn s7m2_1_a_strata_name_that_is_not_a_literal_file_is_refused() {
    isolated(
        "tests::s7m2_1_a_strata_name_that_is_not_a_literal_file_is_refused",
        crate::tests::s7m2_strata_reads::s7m2_1_a_strata_name_that_is_not_a_literal_file_is_refused_phase,
    );
}

#[test]
fn s7m2_2_read_file_strata_models_answers_strata_pool() {
    isolated(
        "tests::s7m2_2_read_file_strata_models_answers_strata_pool",
        crate::tests::s7m2_strata_reads::s7m2_2_read_file_strata_models_answers_strata_pool_phase,
    );
}

#[test]
fn s7m2_3_read_file_strata_server_record_and_tags_answer_their_files() {
    isolated(
        "tests::s7m2_3_read_file_strata_server_record_and_tags_answer_their_files",
        crate::tests::s7m2_strata_reads::s7m2_3_read_file_strata_server_record_and_tags_answer_their_files_phase,
    );
}

#[test]
fn s7m2_4_model_profile_draw_skips_a_strata_section() {
    isolated(
        "tests::s7m2_4_model_profile_draw_skips_a_strata_section",
        crate::tests::s7m2_strata_reads::s7m2_4_model_profile_draw_skips_a_strata_section_phase,
    );
}

#[test]
fn s7m2_5_instance_profile_draw_skips_a_strata_profile() {
    isolated(
        "tests::s7m2_5_instance_profile_draw_skips_a_strata_profile",
        crate::tests::s7m2_strata_reads::s7m2_5_instance_profile_draw_skips_a_strata_profile_phase,
    );
}

#[test]
fn s7m2_6_server_profile_draw_skips_a_strata_server_file() {
    isolated(
        "tests::s7m2_6_server_profile_draw_skips_a_strata_server_file",
        crate::tests::s7m2_strata_reads::s7m2_6_server_profile_draw_skips_a_strata_server_file_phase,
    );
}

#[test]
fn s7m2_7_server_profiles_lists_a_strata_row() {
    isolated(
        "tests::s7m2_7_server_profiles_lists_a_strata_row",
        crate::tests::s7m2_strata_reads::s7m2_7_server_profiles_lists_a_strata_row_phase,
    );
}

#[test]
fn s7m2_8_instance_profile_reads_answer_the_strata_pool() {
    isolated(
        "tests::s7m2_8_instance_profile_reads_answer_the_strata_pool",
        crate::tests::s7m2_strata_reads::s7m2_8_instance_profile_reads_answer_the_strata_pool_phase,
    );
}

#[test]
fn s7m2_9_profile_names_cover_both_folders() {
    isolated(
        "tests::s7m2_9_profile_names_cover_both_folders",
        crate::tests::s7m2_strata_reads::s7m2_9_profile_names_cover_both_folders_phase,
    );
}

#[test]
fn s7m2_10_a_strata_row_reports_its_instance_port_and_id() {
    isolated(
        "tests::s7m2_10_a_strata_row_reports_its_instance_port_and_id",
        crate::tests::s7m2_strata_reads::s7m2_10_a_strata_row_reports_its_instance_port_and_id_phase,
    );
}

#[test]
fn s7m2_11_llama_cpp_wins_an_id_clash_in_the_lists() {
    isolated(
        "tests::s7m2_11_llama_cpp_wins_an_id_clash_in_the_lists",
        crate::tests::s7m2_strata_reads::s7m2_11_llama_cpp_wins_an_id_clash_in_the_lists_phase,
    );
}

#[test]
fn s7m2_12_a_strata_server_file_is_withheld_from_a_reader_who_may_not_configure() {
    isolated(
        "tests::s7m2_12_a_strata_server_file_is_withheld_from_a_reader_who_may_not_configure",
        crate::tests::s7m2_strata_reads::s7m2_12_a_strata_server_file_is_withheld_from_a_reader_who_may_not_configure_phase,
    );
}

#[test]
fn s7m2_13_a_shadow_draw_skips_a_strata_section() {
    isolated(
        "tests::s7m2_13_a_shadow_draw_skips_a_strata_section",
        crate::tests::s7m2_strata_reads::s7m2_13_a_shadow_draw_skips_a_strata_section_phase,
    );
}

#[test]
fn s7m2_14_the_rekey_draw_skips_a_strata_section() {
    isolated(
        "tests::s7m2_14_the_rekey_draw_skips_a_strata_section",
        crate::tests::s7m2_strata_reads::s7m2_14_the_rekey_draw_skips_a_strata_section_phase,
    );
}

#[test]
fn s7m3_1_a_strata_pool_save_lands_in_strata_folder() {
    isolated(
        "tests::s7m3_1_a_strata_pool_save_lands_in_strata_folder",
        crate::tests::s7m3_strata_writes::s7m3_1_a_strata_pool_save_lands_in_strata_folder_phase,
    );
}

#[test]
fn s7m3_2_strata_record_and_tags_stay_read_only() {
    isolated(
        "tests::s7m3_2_strata_record_and_tags_stay_read_only",
        crate::tests::s7m3_strata_writes::s7m3_2_strata_record_and_tags_stay_read_only_phase,
    );
}

#[test]
fn s7m3_3_a_strata_server_save_lands_and_keeps_its_name() {
    isolated(
        "tests::s7m3_3_a_strata_server_save_lands_and_keeps_its_name",
        crate::tests::s7m3_strata_writes::s7m3_3_a_strata_server_save_lands_and_keeps_its_name_phase,
    );
}

#[test]
fn s7m3_4_a_strata_server_save_of_an_absent_backend_is_refused() {
    isolated(
        "tests::s7m3_4_a_strata_server_save_of_an_absent_backend_is_refused",
        crate::tests::s7m3_strata_writes::s7m3_4_a_strata_server_save_of_an_absent_backend_is_refused_phase,
    );
}

#[test]
fn s7m3_5_a_pool_save_that_drops_a_section_is_refused() {
    isolated(
        "tests::s7m3_5_a_pool_save_that_drops_a_section_is_refused",
        crate::tests::s7m3_strata_writes::s7m3_5_a_pool_save_that_drops_a_section_is_refused_phase,
    );
}

#[test]
fn s7m3_6_a_pool_save_with_a_value_out_of_range_is_refused() {
    isolated(
        "tests::s7m3_6_a_pool_save_with_a_value_out_of_range_is_refused",
        crate::tests::s7m3_strata_writes::s7m3_6_a_pool_save_with_a_value_out_of_range_is_refused_phase,
    );
}

#[test]
fn s7m3_7_a_stale_compare_and_swap_of_a_strata_pool_is_changed() {
    isolated(
        "tests::s7m3_7_a_stale_compare_and_swap_of_a_strata_pool_is_changed",
        crate::tests::s7m3_strata_writes::s7m3_7_a_stale_compare_and_swap_of_a_strata_pool_is_changed_phase,
    );
}

#[test]
fn s7m3_8_a_strata_pool_save_answers_the_active_instance_it_touched() {
    isolated(
        "tests::s7m3_8_a_strata_pool_save_answers_the_active_instance_it_touched",
        crate::tests::s7m3_strata_writes::s7m3_8_a_strata_pool_save_answers_the_active_instance_it_touched_phase,
    );
}

#[test]
fn s7m3_9_a_stopped_strata_instance_is_not_listed_as_running() {
    isolated(
        "tests::s7m3_9_a_stopped_strata_instance_is_not_listed_as_running",
        crate::tests::s7m3_strata_writes::s7m3_9_a_stopped_strata_instance_is_not_listed_as_running_phase,
    );
}

#[test]
fn s7m3_10_a_strata_pool_save_prunes_strata_tags_only() {
    isolated(
        "tests::s7m3_10_a_strata_pool_save_prunes_strata_tags_only",
        crate::tests::s7m3_strata_writes::s7m3_10_a_strata_pool_save_prunes_strata_tags_only_phase,
    );
}

#[test]
fn s7m3_11_an_unreadable_strata_record_still_lists_the_profile() {
    isolated(
        "tests::s7m3_11_an_unreadable_strata_record_still_lists_the_profile",
        crate::tests::s7m3_strata_writes::s7m3_11_an_unreadable_strata_record_still_lists_the_profile_phase,
    );
}

#[cfg(unix)]
#[test]
fn manager_pipe_client_s7m3_strata_write_e2e() {
    isolated(
        "tests::manager_pipe_client_s7m3_strata_write_e2e",
        pipe_client::manager_pipe_client_s7m3_strata_write_e2e,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_s7m3_strata_write_e2e() {
    isolated(
        "tests::manager_dbus_s7m3_strata_write_e2e",
        dbus_client::manager_dbus_s7m3_strata_write_e2e,
    );
}

#[test]
fn s7m3_12_a_pool_save_is_refused_while_strata_record_is_unreadable() {
    isolated(
        "tests::s7m3_12_a_pool_save_is_refused_while_strata_record_is_unreadable",
        crate::tests::s7m3_strata_writes::s7m3_12_a_pool_save_is_refused_while_strata_record_is_unreadable_phase,
    );
}

#[test]
fn s7m3_13_a_strata_server_save_with_an_api_key_is_refused() {
    isolated(
        "tests::s7m3_13_a_strata_server_save_with_an_api_key_is_refused",
        crate::tests::s7m3_strata_writes::s7m3_13_a_strata_server_save_with_an_api_key_is_refused_phase,
    );
}

#[test]
fn s7m3_14_a_strata_pool_save_is_judged_by_tune() {
    isolated(
        "tests::s7m3_14_a_strata_pool_save_is_judged_by_tune",
        crate::tests::s7m3_strata_writes::s7m3_14_a_strata_pool_save_is_judged_by_tune_phase,
    );
}

#[test]
fn s7m3_15_a_strata_server_save_is_judged_by_configure() {
    isolated(
        "tests::s7m3_15_a_strata_server_save_is_judged_by_configure",
        crate::tests::s7m3_strata_writes::s7m3_15_a_strata_server_save_is_judged_by_configure_phase,
    );
}

#[test]
fn s7m3_16_a_strata_server_name_outside_the_literal_form_is_bad_file_name() {
    isolated(
        "tests::s7m3_16_a_strata_server_name_outside_the_literal_form_is_bad_file_name",
        crate::tests::s7m3_strata_writes::s7m3_16_a_strata_server_name_outside_the_literal_form_is_bad_file_name_phase,
    );
}

#[test]
fn s7m3_17_a_server_profile_save_answers_the_instance_that_runs_it() {
    isolated(
        "tests::s7m3_17_a_server_profile_save_answers_the_instance_that_runs_it",
        crate::tests::s7m3_strata_writes::s7m3_17_a_server_profile_save_answers_the_instance_that_runs_it_phase,
    );
}

// S7m4 of the Strata engine (ARCHITECTURE.md "Strata as the second engine", (8)): the model profile
// verbs over Strata's pool. One isolated phase per test in `s7m4_strata_model_profiles.rs`.
#[test]
fn sh2a_r3_a_hy4_create_with_spec_is_refused() {
    isolated(
        "tests::sh2a_r3_a_hy4_create_with_spec_is_refused",
        crate::tests::s7m4_strata_model_profiles::sh2a_r3_a_hy4_create_with_spec_is_refused_phase,
    );
}

#[test]
fn s7m4_1_a_strata_create_writes_its_section_in_strata_pool() {
    isolated(
        "tests::s7m4_1_a_strata_create_writes_its_section_in_strata_pool",
        crate::tests::s7m4_strata_model_profiles::s7m4_1_a_strata_create_writes_its_section_in_strata_pool_phase,
    );
}

#[test]
fn s7m4_2_a_strata_create_cloning_a_llama_profile_is_refused() {
    isolated(
        "tests::s7m4_2_a_strata_create_cloning_a_llama_profile_is_refused",
        crate::tests::s7m4_strata_model_profiles::s7m4_2_a_strata_create_cloning_a_llama_profile_is_refused_phase,
    );
}

#[test]
fn s7m4_3_a_create_for_an_engine_not_served_is_unknown_engine() {
    isolated(
        "tests::s7m4_3_a_create_for_an_engine_not_served_is_unknown_engine",
        crate::tests::s7m4_strata_model_profiles::s7m4_3_a_create_for_an_engine_not_served_is_unknown_engine_phase,
    );
}

#[test]
fn s7m4_4_a_strata_create_judges_its_values() {
    isolated(
        "tests::s7m4_4_a_strata_create_judges_its_values",
        crate::tests::s7m4_strata_model_profiles::s7m4_4_a_strata_create_judges_its_values_phase,
    );
}

#[test]
fn s7m4_5_a_rename_of_a_strata_profile_lands_in_strata_pool() {
    isolated(
        "tests::s7m4_5_a_rename_of_a_strata_profile_lands_in_strata_pool",
        crate::tests::s7m4_strata_model_profiles::s7m4_5_a_rename_of_a_strata_profile_lands_in_strata_pool_phase,
    );
}

#[test]
fn s7m4_6_a_tag_set_on_a_strata_profile_lands_in_strata_record() {
    isolated(
        "tests::s7m4_6_a_tag_set_on_a_strata_profile_lands_in_strata_record",
        crate::tests::s7m4_strata_model_profiles::s7m4_6_a_tag_set_on_a_strata_profile_lands_in_strata_record_phase,
    );
}

#[test]
fn s7m4_7_a_delete_of_an_assigned_strata_profile_is_refused() {
    isolated(
        "tests::s7m4_7_a_delete_of_an_assigned_strata_profile_is_refused",
        crate::tests::s7m4_strata_model_profiles::s7m4_7_a_delete_of_an_assigned_strata_profile_is_refused_phase,
    );
}

#[test]
fn s7m4_8_a_delete_of_an_unassigned_strata_profile_prunes_its_tags() {
    isolated(
        "tests::s7m4_8_a_delete_of_an_unassigned_strata_profile_prunes_its_tags",
        crate::tests::s7m4_strata_model_profiles::s7m4_8_a_delete_of_an_unassigned_strata_profile_prunes_its_tags_phase,
    );
}

#[cfg(not(windows))]
#[test]
fn s7m4_9_a_delete_with_files_of_a_strata_profile_is_refused() {
    isolated(
        "tests::s7m4_9_a_delete_with_files_of_a_strata_profile_is_refused",
        crate::tests::s7m4_strata_model_profiles::s7m4_9_a_delete_with_files_of_a_strata_profile_is_refused_phase,
    );
}

#[cfg(not(windows))]
#[test]
fn s7m4_10_linked_files_of_a_strata_profile_answer_no_rows() {
    isolated(
        "tests::s7m4_10_linked_files_of_a_strata_profile_answer_no_rows",
        crate::tests::s7m4_strata_model_profiles::s7m4_10_linked_files_of_a_strata_profile_answer_no_rows_phase,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn manager_dbus_client_s7m4_engine_create_e2e() {
    // ── pai-core's D-Bus client: the engine create of S7m4 ───────────────
    isolated(
        "tests::manager_dbus_client_s7m4_engine_create_e2e",
        dbus_client::manager_dbus_client_s7m4_engine_create_e2e,
    );
}

#[cfg(unix)]
#[test]
fn manager_pipe_client_s7m4_engine_create_e2e() {
    // ── pai-core's stream client: the engine create of S7m4 ──────────────
    isolated(
        "tests::manager_pipe_client_s7m4_engine_create_e2e",
        pipe_client::manager_pipe_client_s7m4_engine_create_e2e,
    );
}

#[test]
fn s7m4_13_a_strata_name_outside_the_id_rule_is_refused() {
    isolated(
        "tests::s7m4_13_a_strata_name_outside_the_id_rule_is_refused",
        crate::tests::s7m4_strata_model_profiles::s7m4_13_a_strata_name_outside_the_id_rule_is_refused_phase,
    );
}

#[test]
fn s7m4_14_a_strata_clone_with_an_override_writes_the_key_once() {
    isolated(
        "tests::s7m4_14_a_strata_clone_with_an_override_writes_the_key_once",
        crate::tests::s7m4_strata_model_profiles::s7m4_14_a_strata_clone_with_an_override_writes_the_key_once_phase,
    );
}

#[test]
fn s7m4_15_a_strata_clone_copies_keys_and_tags_not_the_name() {
    isolated(
        "tests::s7m4_15_a_strata_clone_copies_keys_and_tags_not_the_name",
        crate::tests::s7m4_strata_model_profiles::s7m4_15_a_strata_clone_copies_keys_and_tags_not_the_name_phase,
    );
}

#[test]
fn s7m4_16_a_strata_create_with_a_taken_display_name_is_refused() {
    isolated(
        "tests::s7m4_16_a_strata_create_with_a_taken_display_name_is_refused",
        crate::tests::s7m4_strata_model_profiles::s7m4_16_a_strata_create_with_a_taken_display_name_is_refused_phase,
    );
}

#[test]
fn s7m4_17_a_strata_create_with_a_display_name_value_is_refused() {
    isolated(
        "tests::s7m4_17_a_strata_create_with_a_display_name_value_is_refused",
        crate::tests::s7m4_strata_model_profiles::s7m4_17_a_strata_create_with_a_display_name_value_is_refused_phase,
    );
}

#[test]
fn s7m5_1_a_strata_profile_switched_to_a_llama_server_is_refused() {
    isolated(
        "tests::s7m5_1_a_strata_profile_switched_to_a_llama_server_is_refused",
        crate::tests::s7m5_strata_instance_profiles::s7m5_1_a_strata_profile_switched_to_a_llama_server_is_refused_phase,
    );
}

#[test]
fn s7m5_2_a_delete_of_a_strata_profile_in_use_is_refused() {
    isolated(
        "tests::s7m5_2_a_delete_of_a_strata_profile_in_use_is_refused",
        crate::tests::s7m5_strata_instance_profiles::s7m5_2_a_delete_of_a_strata_profile_in_use_is_refused_phase,
    );
}

#[test]
fn s7m5_3_a_create_on_a_strata_server_writes_strata_pool() {
    isolated(
        "tests::s7m5_3_a_create_on_a_strata_server_writes_strata_pool",
        crate::tests::s7m5_strata_instance_profiles::s7m5_3_a_create_on_a_strata_server_writes_strata_pool_phase,
    );
}

#[test]
fn s7m5_4_a_copy_of_a_strata_profile_lands_in_strata_pool() {
    isolated(
        "tests::s7m5_4_a_copy_of_a_strata_profile_lands_in_strata_pool",
        crate::tests::s7m5_strata_instance_profiles::s7m5_4_a_copy_of_a_strata_profile_lands_in_strata_pool_phase,
    );
}

#[test]
fn s7m5_5_a_llama_instance_switched_to_a_strata_profile_is_refused() {
    isolated(
        "tests::s7m5_5_a_llama_instance_switched_to_a_strata_profile_is_refused",
        crate::tests::s7m5_strata_instance_profiles::s7m5_5_a_llama_instance_switched_to_a_strata_profile_is_refused_phase,
    );
}

#[test]
fn s7m5_6_a_strata_id_through_the_llama_delete_is_refused() {
    isolated(
        "tests::s7m5_6_a_strata_id_through_the_llama_delete_is_refused",
        crate::tests::s7m5_strata_instance_profiles::s7m5_6_a_strata_id_through_the_llama_delete_is_refused_phase,
    );
}

#[test]
fn s7m5_7_a_strata_instance_switched_to_a_llama_profile_is_refused() {
    isolated(
        "tests::s7m5_7_a_strata_instance_switched_to_a_llama_profile_is_refused",
        crate::tests::s7m5_strata_instance_profiles::s7m5_7_a_strata_instance_switched_to_a_llama_profile_is_refused_phase,
    );
}

#[test]
fn s7m5_8_a_strata_instance_switched_to_a_strata_profile_lands_in_strata_record() {
    isolated(
        "tests::s7m5_8_a_strata_instance_switched_to_a_strata_profile_lands_in_strata_record",
        crate::tests::s7m5_strata_instance_profiles::s7m5_8_a_strata_instance_switched_to_a_strata_profile_lands_in_strata_record_phase,
    );
}

#[test]
fn s7m5_9_instance_profiles_list_llama_first_then_strata() {
    isolated(
        "tests::s7m5_9_instance_profiles_list_llama_first_then_strata",
        crate::tests::s7m5_strata_instance_profiles::s7m5_9_instance_profiles_list_llama_first_then_strata_phase,
    );
}

#[test]
fn s7m5_10_a_copy_of_a_llama_profile_onto_a_strata_id_is_refused() {
    isolated(
        "tests::s7m5_10_a_copy_of_a_llama_profile_onto_a_strata_id_is_refused",
        crate::tests::s7m5_strata_instance_profiles::s7m5_10_a_copy_of_a_llama_profile_onto_a_strata_id_is_refused_phase,
    );
}

#[test]
fn s7m5_11_a_create_with_a_strata_id_is_refused() {
    isolated(
        "tests::s7m5_11_a_create_with_a_strata_id_is_refused",
        crate::tests::s7m5_strata_instance_profiles::s7m5_11_a_create_with_a_strata_id_is_refused_phase,
    );
}

#[test]
fn s7m5_12_a_strata_create_onto_a_llama_id_is_refused() {
    isolated(
        "tests::s7m5_12_a_strata_create_onto_a_llama_id_is_refused",
        crate::tests::s7m5_strata_instance_profiles::s7m5_12_a_strata_create_onto_a_llama_id_is_refused_phase,
    );
}

#[test]
fn s7m5_13_a_copy_of_a_strata_profile_onto_a_llama_id_is_refused() {
    isolated(
        "tests::s7m5_13_a_copy_of_a_strata_profile_onto_a_llama_id_is_refused",
        crate::tests::s7m5_strata_instance_profiles::s7m5_13_a_copy_of_a_strata_profile_onto_a_llama_id_is_refused_phase,
    );
}

#[test]
fn s7m5_14_a_strata_server_switch_names_the_active_instance() {
    isolated(
        "tests::s7m5_14_a_strata_server_switch_names_the_active_instance",
        crate::tests::s7m5_strata_instance_profiles::s7m5_14_a_strata_server_switch_names_the_active_instance_phase,
    );
}

#[test]
fn s7m5_15_a_strata_instance_switch_names_the_active_instance() {
    isolated(
        "tests::s7m5_15_a_strata_instance_switch_names_the_active_instance",
        crate::tests::s7m5_strata_instance_profiles::s7m5_15_a_strata_instance_switch_names_the_active_instance_phase,
    );
}

#[test]
fn s7m5_16_a_strata_server_switch_lands_in_strata_pool() {
    isolated(
        "tests::s7m5_16_a_strata_server_switch_lands_in_strata_pool",
        crate::tests::s7m5_strata_instance_profiles::s7m5_16_a_strata_server_switch_lands_in_strata_pool_phase,
    );
}

#[test]
fn s7m5_17_a_delete_of_an_unused_strata_profile_removes_its_sections() {
    isolated(
        "tests::s7m5_17_a_delete_of_an_unused_strata_profile_removes_its_sections",
        crate::tests::s7m5_strata_instance_profiles::s7m5_17_a_delete_of_an_unused_strata_profile_removes_its_sections_phase,
    );
}

#[test]
fn s7m5_18_a_rename_of_a_strata_profile_lands_in_strata_pool() {
    isolated(
        "tests::s7m5_18_a_rename_of_a_strata_profile_lands_in_strata_pool",
        crate::tests::s7m5_strata_instance_profiles::s7m5_18_a_rename_of_a_strata_profile_lands_in_strata_pool_phase,
    );
}

#[test]
fn s7m5_19_a_strata_rename_to_a_taken_name_is_refused() {
    isolated(
        "tests::s7m5_19_a_strata_rename_to_a_taken_name_is_refused",
        crate::tests::s7m5_strata_instance_profiles::s7m5_19_a_strata_rename_to_a_taken_name_is_refused_phase,
    );
}

#[test]
fn s7m5_20_a_strata_rename_may_repeat_a_llama_name() {
    isolated(
        "tests::s7m5_20_a_strata_rename_may_repeat_a_llama_name",
        crate::tests::s7m5_strata_instance_profiles::s7m5_20_a_strata_rename_may_repeat_a_llama_name_phase,
    );
}

#[test]
fn s7m5_21_a_rename_of_a_llama_profile_stays_in_llama_pool() {
    isolated(
        "tests::s7m5_21_a_rename_of_a_llama_profile_stays_in_llama_pool",
        crate::tests::s7m5_strata_instance_profiles::s7m5_21_a_rename_of_a_llama_profile_stays_in_llama_pool_phase,
    );
}

#[test]
fn s7m5_22_a_rename_of_an_unknown_profile_is_refused() {
    isolated(
        "tests::s7m5_22_a_rename_of_an_unknown_profile_is_refused",
        crate::tests::s7m5_strata_instance_profiles::s7m5_22_a_rename_of_an_unknown_profile_is_refused_phase,
    );
}

#[test]
fn s7m6_1_a_second_shadow_switched_on_is_refused() {
    isolated(
        "tests::s7m6_1_a_second_shadow_switched_on_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_1_a_second_shadow_switched_on_is_refused_phase,
    );
}

#[test]
fn s7m6_2_a_llama_original_added_to_a_strata_profile_is_refused() {
    isolated(
        "tests::s7m6_2_a_llama_original_added_to_a_strata_profile_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_2_a_llama_original_added_to_a_strata_profile_is_refused_phase,
    );
}

#[test]
fn s7m6_3_an_entry_save_with_ctx_size_is_refused() {
    isolated(
        "tests::s7m6_3_an_entry_save_with_ctx_size_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_3_an_entry_save_with_ctx_size_is_refused_phase,
    );
}

#[test]
fn s7m6_4_an_entry_save_with_enabled_is_refused() {
    isolated(
        "tests::s7m6_4_an_entry_save_with_enabled_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_4_an_entry_save_with_enabled_is_refused_phase,
    );
}

#[test]
fn s7m6_5_an_add_to_a_profile_with_none_on_writes_no_enabled_line() {
    isolated(
        "tests::s7m6_5_an_add_to_a_profile_with_none_on_writes_no_enabled_line",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_5_an_add_to_a_profile_with_none_on_writes_no_enabled_line_phase,
    );
}

#[test]
fn s7m6_6_an_add_to_a_profile_with_one_on_is_written_off() {
    isolated(
        "tests::s7m6_6_an_add_to_a_profile_with_one_on_is_written_off",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_6_an_add_to_a_profile_with_one_on_is_written_off_phase,
    );
}

#[test]
fn s7m6_7_an_entry_save_with_kv_int8_lands() {
    isolated(
        "tests::s7m6_7_an_entry_save_with_kv_int8_lands",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_7_an_entry_save_with_kv_int8_lands_phase,
    );
}

#[test]
fn sp1_an_entry_save_with_spec_and_no_prefill_is_refused() {
    isolated(
        "tests::sp1_an_entry_save_with_spec_and_no_prefill_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::sp1_an_entry_save_with_spec_and_no_prefill_is_refused_phase,
    );
}

#[test]
fn sp1b_an_entry_save_with_spec_and_prefill_lands() {
    isolated(
        "tests::sp1b_an_entry_save_with_spec_and_prefill_lands",
        crate::tests::s7m6_strata_shadow_verbs::sp1b_an_entry_save_with_spec_and_prefill_lands_phase,
    );
}

#[test]
fn s7m6_8_a_remove_of_a_strata_shadow_lands() {
    isolated(
        "tests::s7m6_8_a_remove_of_a_strata_shadow_lands",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_8_a_remove_of_a_strata_shadow_lands_phase,
    );
}

#[test]
fn s7m6_9_switching_a_shadow_on_names_the_running_instance() {
    isolated(
        "tests::s7m6_9_switching_a_shadow_on_names_the_running_instance",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_9_switching_a_shadow_on_names_the_running_instance_phase,
    );
}

#[test]
fn s7m6_10_an_add_draws_an_id_a_strata_profile_holds_again() {
    isolated(
        "tests::s7m6_10_an_add_draws_an_id_a_strata_profile_holds_again",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_10_an_add_draws_an_id_a_strata_profile_holds_again_phase,
    );
}

#[test]
fn s7m6_11_a_strata_add_redraws_a_llama_id() {
    isolated(
        "tests::s7m6_11_a_strata_add_redraws_a_llama_id",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_11_a_strata_add_redraws_a_llama_id_phase,
    );
}

#[test]
fn s7m6_12_a_switch_off_lands() {
    isolated(
        "tests::s7m6_12_a_switch_off_lands",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_12_a_switch_off_lands_phase,
    );
}

#[test]
fn s7m6_13_a_switch_on_of_the_one_on_is_a_no_op() {
    isolated(
        "tests::s7m6_13_a_switch_on_of_the_one_on_is_a_no_op",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_13_a_switch_on_of_the_one_on_is_a_no_op_phase,
    );
}

#[test]
fn s7m6_14_an_add_from_an_off_source_while_one_is_on_is_written_off() {
    isolated(
        "tests::s7m6_14_an_add_from_an_off_source_while_one_is_on_is_written_off",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_14_an_add_from_an_off_source_while_one_is_on_is_written_off_phase,
    );
}

#[test]
fn s7m6_15_an_add_names_the_running_instance() {
    isolated(
        "tests::s7m6_15_an_add_names_the_running_instance",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_15_an_add_names_the_running_instance_phase,
    );
}

#[test]
fn s7m6_16_a_remove_names_the_running_instance() {
    isolated(
        "tests::s7m6_16_a_remove_names_the_running_instance",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_16_a_remove_names_the_running_instance_phase,
    );
}

#[test]
fn s7m6_17b_an_entry_rename_names_the_running_instance() {
    isolated(
        "tests::s7m6_17b_an_entry_rename_names_the_running_instance",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_17b_an_entry_rename_names_the_running_instance_phase,
    );
}

#[test]
fn s7m6_17_an_entry_save_names_the_running_instance() {
    isolated(
        "tests::s7m6_17_an_entry_save_names_the_running_instance",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_17_an_entry_save_names_the_running_instance_phase,
    );
}

#[test]
fn s7m6_18_an_entry_save_with_same_as_moves_the_model() {
    isolated(
        "tests::s7m6_18_an_entry_save_with_same_as_moves_the_model",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_18_an_entry_save_with_same_as_moves_the_model_phase,
    );
}

#[test]
fn s7m6_19_a_refused_remove_writes_nothing() {
    isolated(
        "tests::s7m6_19_a_refused_remove_writes_nothing",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_19_a_refused_remove_writes_nothing_phase,
    );
}

#[test]
fn s7m6_11a_a_strata_add_redraws_an_id_llama_models_hold() {
    isolated(
        "tests::s7m6_11a_a_strata_add_redraws_an_id_llama_models_hold",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_11a_a_strata_add_redraws_an_id_llama_models_hold_phase,
    );
}

#[test]
fn s7m6_11b_a_strata_add_redraws_an_id_llama_profiles_hold() {
    isolated(
        "tests::s7m6_11b_a_strata_add_redraws_an_id_llama_profiles_hold",
        crate::tests::s7m6_strata_shadow_verbs::s7m6_11b_a_strata_add_redraws_an_id_llama_profiles_hold_phase,
    );
}

// ── S8d3: `StartStrataPrepareAs` and the prepare job (s8d3_strata_prepare.rs) ──

#[cfg(unix)]
#[test]
fn s8d3_1_a_run_config_naming_passwd_fails_and_writes_nothing() {
    isolated(
        "tests::s8d3_1_a_run_config_naming_passwd_fails_and_writes_nothing",
        s8d3_strata_prepare::s8d3_1_a_run_config_naming_passwd_fails_and_writes_nothing,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_2_a_done_with_no_run_config_fails_and_writes_nothing() {
    isolated(
        "tests::s8d3_2_a_done_with_no_run_config_fails_and_writes_nothing",
        s8d3_strata_prepare::s8d3_2_a_done_with_no_run_config_fails_and_writes_nothing,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_3_a_second_prepare_while_one_runs_is_download_busy() {
    isolated(
        "tests::s8d3_3_a_second_prepare_while_one_runs_is_download_busy",
        s8d3_strata_prepare::s8d3_3_a_second_prepare_while_one_runs_is_download_busy,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_4_a_download_while_a_prepare_runs_is_download_busy() {
    isolated(
        "tests::s8d3_4_a_download_while_a_prepare_runs_is_download_busy",
        s8d3_strata_prepare::s8d3_4_a_download_while_a_prepare_runs_is_download_busy,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_5_a_prepare_while_a_download_runs_is_download_busy() {
    isolated(
        "tests::s8d3_5_a_prepare_while_a_download_runs_is_download_busy",
        s8d3_strata_prepare::s8d3_5_a_prepare_while_a_download_runs_is_download_busy,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_6_the_child_is_the_terminal_python_on_setup_in_the_terminal_folder() {
    isolated(
        "tests::s8d3_6_the_child_is_the_terminal_python_on_setup_in_the_terminal_folder",
        s8d3_strata_prepare::s8d3_6_the_child_is_the_terminal_python_on_setup_in_the_terminal_folder,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_7_the_options_are_the_install_options_of_the_build() {
    isolated(
        "tests::s8d3_7_the_options_are_the_install_options_of_the_build",
        s8d3_strata_prepare::s8d3_7_the_options_are_the_install_options_of_the_build,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_8_the_child_sees_the_job_folder_as_its_install_dir() {
    isolated(
        "tests::s8d3_8_the_child_sees_the_job_folder_as_its_install_dir",
        s8d3_strata_prepare::s8d3_8_the_child_sees_the_job_folder_as_its_install_dir,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_9_the_job_folder_is_0700_while_the_child_runs() {
    isolated(
        "tests::s8d3_9_the_job_folder_is_0700_while_the_child_runs",
        s8d3_strata_prepare::s8d3_9_the_job_folder_is_0700_while_the_child_runs,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_10_the_job_folder_is_gone_after_done() {
    isolated(
        "tests::s8d3_10_the_job_folder_is_gone_after_done",
        s8d3_strata_prepare::s8d3_10_the_job_folder_is_gone_after_done,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_11_the_job_folder_is_gone_after_a_failure() {
    isolated(
        "tests::s8d3_11_the_job_folder_is_gone_after_a_failure",
        s8d3_strata_prepare::s8d3_11_the_job_folder_is_gone_after_a_failure,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_12_a_nonzero_exit_writes_nothing() {
    isolated(
        "tests::s8d3_12_a_nonzero_exit_writes_nothing",
        s8d3_strata_prepare::s8d3_12_a_nonzero_exit_writes_nothing,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_13_a_run_config_over_1_mib_is_refused() {
    isolated(
        "tests::s8d3_13_a_run_config_over_1_mib_is_refused",
        s8d3_strata_prepare::s8d3_13_a_run_config_over_1_mib_is_refused,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_14_a_non_member_is_not_authorized() {
    isolated(
        "tests::s8d3_14_a_non_member_is_not_authorized",
        s8d3_strata_prepare::s8d3_14_a_non_member_is_not_authorized,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_15_an_unknown_build_is_refused_before_any_job() {
    isolated(
        "tests::s8d3_15_an_unknown_build_is_refused_before_any_job",
        s8d3_strata_prepare::s8d3_15_an_unknown_build_is_refused_before_any_job,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_16_an_unknown_instance_profile_is_refused_before_any_job() {
    isolated(
        "tests::s8d3_16_an_unknown_instance_profile_is_refused_before_any_job",
        s8d3_strata_prepare::s8d3_16_an_unknown_instance_profile_is_refused_before_any_job,
    );
}

#[cfg(unix)]
#[cfg(unix)]
#[test]
fn s8d3_18_a_done_writes_the_profile_and_the_shadow() {
    isolated(
        "tests::s8d3_18_a_done_writes_the_profile_and_the_shadow",
        s8d3_strata_prepare::s8d3_18_a_done_writes_the_profile_and_the_shadow,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_19_progress_and_the_step_reach_the_row() {
    isolated(
        "tests::s8d3_19_progress_and_the_step_reach_the_row",
        s8d3_strata_prepare::s8d3_19_progress_and_the_step_reach_the_row,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_20_a_new_shadow_is_off_while_one_is_on() {
    isolated(
        "tests::s8d3_20_a_new_shadow_is_off_while_one_is_on",
        s8d3_strata_prepare::s8d3_20_a_new_shadow_is_off_while_one_is_on,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_21_protocol_is_20() {
    isolated(
        "tests::s8d3_21_protocol_is_20",
        s8d3_strata_prepare::s8d3_21_protocol_is_20,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s8d3_22_dbus_start_strata_prepare_starts_a_job() {
    isolated(
        "tests::s8d3_22_dbus_start_strata_prepare_starts_a_job",
        s8d3_strata_prepare::s8d3_22_dbus_start_strata_prepare_starts_a_job,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s8d3_23_dbus_row_names_engine_and_phase() {
    isolated(
        "tests::s8d3_23_dbus_row_names_engine_and_phase",
        s8d3_strata_prepare::s8d3_23_dbus_row_names_engine_and_phase,
    );
}

#[cfg(unix)]
#[test]
fn sd107_1_the_row_names_the_shadow_and_the_shadow_carries_the_job_name() {
    isolated(
        "tests::sd107_1_the_row_names_the_shadow_and_the_shadow_carries_the_job_name",
        s8d3_strata_prepare::sd107_1_the_row_names_the_shadow_and_the_shadow_carries_the_job_name,
    );
}

#[cfg(unix)]
#[test]
fn sd107_5_a_taken_shadow_name_gives_the_first_free_cp_suffix() {
    isolated(
        "tests::sd107_5_a_taken_shadow_name_gives_the_first_free_cp_suffix",
        s8d3_strata_prepare::sd107_5_a_taken_shadow_name_gives_the_first_free_cp_suffix,
    );
}

#[cfg(unix)]
#[test]
fn sd107_6_all_hundred_names_taken_falls_back_to_the_drawn_id() {
    isolated(
        "tests::sd107_6_all_hundred_names_taken_falls_back_to_the_drawn_id",
        s8d3_strata_prepare::sd107_6_all_hundred_names_taken_falls_back_to_the_drawn_id,
    );
}

#[cfg(unix)]
#[test]
fn sd107_7_a_name_taken_in_another_case_gives_the_cp_suffix() {
    isolated(
        "tests::sd107_7_a_name_taken_in_another_case_gives_the_cp_suffix",
        s8d3_strata_prepare::sd107_7_a_name_taken_in_another_case_gives_the_cp_suffix,
    );
}

#[cfg(unix)]
#[test]
fn sd107_8_a_name_held_as_an_entry_id_gives_the_cp_suffix() {
    isolated(
        "tests::sd107_8_a_name_held_as_an_entry_id_gives_the_cp_suffix",
        s8d3_strata_prepare::sd107_8_a_name_held_as_an_entry_id_gives_the_cp_suffix,
    );
}

#[cfg(unix)]
#[test]
fn sd107_2_a_row_with_no_shadow_has_no_shadow_name() {
    isolated(
        "tests::sd107_2_a_row_with_no_shadow_has_no_shadow_name",
        s8d3_strata_prepare::sd107_2_a_row_with_no_shadow_has_no_shadow_name,
    );
}

#[cfg(unix)]
#[test]
fn sd107_3_the_pipe_client_reads_the_shadow_name() {
    isolated(
        "tests::sd107_3_the_pipe_client_reads_the_shadow_name",
        s8d3_strata_prepare::sd107_3_the_pipe_client_reads_the_shadow_name,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn sd107_4_the_dbus_client_reads_the_shadow_name() {
    isolated(
        "tests::sd107_4_the_dbus_client_reads_the_shadow_name",
        s8d3_strata_prepare::sd107_4_the_dbus_client_reads_the_shadow_name,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s8d3_24_dbus_row_names_the_shadow() {
    isolated(
        "tests::s8d3_24_dbus_row_names_the_shadow",
        s8d3_strata_prepare::s8d3_24_dbus_row_names_the_shadow,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_25_missing_required_files_are_refused_before_any_job() {
    isolated(
        "tests::s8d3_25_missing_required_files_are_refused_before_any_job",
        s8d3_strata_prepare::s8d3_25_missing_required_files_are_refused_before_any_job,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_26_an_idle_prepare_fails_and_frees_the_node() {
    isolated(
        "tests::s8d3_26_an_idle_prepare_fails_and_frees_the_node",
        s8d3_strata_prepare::s8d3_26_an_idle_prepare_fails_and_frees_the_node,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_27_a_run_config_at_the_cap_is_accepted() {
    isolated(
        "tests::s8d3_27_a_run_config_at_the_cap_is_accepted",
        s8d3_strata_prepare::s8d3_27_a_run_config_at_the_cap_is_accepted,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_28_a_link_to_a_file_outside_is_refused() {
    isolated(
        "tests::s8d3_28_a_link_to_a_file_outside_is_refused",
        s8d3_strata_prepare::s8d3_28_a_link_to_a_file_outside_is_refused,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_29_a_link_to_a_file_under_strata_is_refused() {
    isolated(
        "tests::s8d3_29_a_link_to_a_file_under_strata_is_refused",
        s8d3_strata_prepare::s8d3_29_a_link_to_a_file_under_strata_is_refused,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_30_the_job_folder_named_as_run_config_is_refused() {
    isolated(
        "tests::s8d3_30_the_job_folder_named_as_run_config_is_refused",
        s8d3_strata_prepare::s8d3_30_the_job_folder_named_as_run_config_is_refused,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_31_an_empty_instance_profile_over_the_pipe_is_no_shadow() {
    isolated(
        "tests::s8d3_31_an_empty_instance_profile_over_the_pipe_is_no_shadow",
        s8d3_strata_prepare::s8d3_31_an_empty_instance_profile_over_the_pipe_is_no_shadow,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_32_a_failed_shadow_write_leaves_no_model_profile() {
    isolated(
        "tests::s8d3_32_a_failed_shadow_write_leaves_no_model_profile",
        s8d3_strata_prepare::s8d3_32_a_failed_shadow_write_leaves_no_model_profile,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_16b_the_star_section_is_no_profile_to_prepare() {
    isolated(
        "tests::s8d3_16b_the_star_section_is_no_profile_to_prepare",
        s8d3_strata_prepare::s8d3_16b_the_star_section_is_no_profile_to_prepare,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_32b_a_failed_shadow_write_and_a_failed_restore_fail_as_a_rollback() {
    isolated(
        "tests::s8d3_32b_a_failed_shadow_write_and_a_failed_restore_fail_as_a_rollback",
        s8d3_strata_prepare::s8d3_32b_a_failed_shadow_write_and_a_failed_restore_fail_as_a_rollback,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_33_a_non_member_is_refused_before_the_request_is_judged() {
    isolated(
        "tests::s8d3_33_a_non_member_is_refused_before_the_request_is_judged",
        s8d3_strata_prepare::s8d3_33_a_non_member_is_refused_before_the_request_is_judged,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn s8d3_34_dbus_a_non_member_is_not_authorized() {
    isolated(
        "tests::s8d3_34_dbus_a_non_member_is_not_authorized",
        s8d3_strata_prepare::s8d3_34_dbus_a_non_member_is_not_authorized,
    );
}

#[cfg(unix)]
#[test]
fn s8d3_35_a_failed_profile_write_writes_no_shadow() {
    isolated(
        "tests::s8d3_35_a_failed_profile_write_writes_no_shadow",
        s8d3_strata_prepare::s8d3_35_a_failed_profile_write_writes_no_shadow,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_1_cancel_and_discard_of_an_unknown_job_are_refused() {
    isolated(
        "tests::s8d4_1_cancel_and_discard_of_an_unknown_job_are_refused",
        s8d4_strata_cancel::s8d4_1_cancel_and_discard_of_an_unknown_job_are_refused,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_2_a_non_member_cannot_cancel_or_discard_over_the_pipe() {
    isolated(
        "tests::s8d4_2_a_non_member_cannot_cancel_or_discard_over_the_pipe",
        s8d4_strata_cancel::s8d4_2_a_non_member_cannot_cancel_or_discard_over_the_pipe,
    );
}

#[cfg(unix)]
#[cfg(target_os = "linux")]
#[test]
fn s8d4_3_dbus_a_non_member_cannot_cancel_or_discard() {
    isolated(
        "tests::s8d4_3_dbus_a_non_member_cannot_cancel_or_discard",
        s8d4_strata_cancel::s8d4_3_dbus_a_non_member_cannot_cancel_or_discard,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_4_a_cancel_of_a_running_prepare_ends_the_row_cancelled() {
    isolated(
        "tests::s8d4_4_a_cancel_of_a_running_prepare_ends_the_row_cancelled",
        s8d4_strata_cancel::s8d4_4_a_cancel_of_a_running_prepare_ends_the_row_cancelled,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_5_a_cancel_ends_the_child_and_its_child_within_the_bound() {
    isolated(
        "tests::s8d4_5_a_cancel_ends_the_child_and_its_child_within_the_bound",
        s8d4_strata_cancel::s8d4_5_a_cancel_ends_the_child_and_its_child_within_the_bound,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_6_a_cancel_removes_the_job_folder_and_writes_no_pool() {
    isolated(
        "tests::s8d4_6_a_cancel_removes_the_job_folder_and_writes_no_pool",
        s8d4_strata_cancel::s8d4_6_a_cancel_removes_the_job_folder_and_writes_no_pool,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_7_a_cancel_of_a_done_row_changes_nothing() {
    isolated(
        "tests::s8d4_7_a_cancel_of_a_done_row_changes_nothing",
        s8d4_strata_cancel::s8d4_7_a_cancel_of_a_done_row_changes_nothing,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_8_a_new_prepare_starts_after_a_cancel() {
    isolated(
        "tests::s8d4_8_a_new_prepare_starts_after_a_cancel",
        s8d4_strata_cancel::s8d4_8_a_new_prepare_starts_after_a_cancel,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_9_a_discard_of_a_cancelled_row_removes_its_partials() {
    isolated(
        "tests::s8d4_9_a_discard_of_a_cancelled_row_removes_its_partials",
        s8d4_strata_cancel::s8d4_9_a_discard_of_a_cancelled_row_removes_its_partials,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_10_a_discard_of_a_failed_row_removes_the_partial_files() {
    isolated(
        "tests::s8d4_10_a_discard_of_a_failed_row_removes_the_partial_files",
        s8d4_strata_cancel::s8d4_10_a_discard_of_a_failed_row_removes_the_partial_files,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_11_a_discard_keeps_a_whole_file_and_a_links_target() {
    isolated(
        "tests::s8d4_11_a_discard_keeps_a_whole_file_and_a_links_target",
        s8d4_strata_cancel::s8d4_11_a_discard_keeps_a_whole_file_and_a_links_target,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_12_a_discard_removes_a_leftover_prepare_folder() {
    isolated(
        "tests::s8d4_12_a_discard_removes_a_leftover_prepare_folder",
        s8d4_strata_cancel::s8d4_12_a_discard_removes_a_leftover_prepare_folder,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_13_a_linked_subfolder_keeps_its_targets_partial() {
    isolated(
        "tests::s8d4_13_a_linked_subfolder_keeps_its_targets_partial",
        s8d4_strata_cancel::s8d4_13_a_linked_subfolder_keeps_its_targets_partial,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_14_a_prepare_entry_that_links_a_folder_keeps_the_folder() {
    isolated(
        "tests::s8d4_14_a_prepare_entry_that_links_a_folder_keeps_the_folder",
        s8d4_strata_cancel::s8d4_14_a_prepare_entry_that_links_a_folder_keeps_the_folder,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_15_a_child_ignoring_term_is_gone_within_the_exit_bound() {
    isolated(
        "tests::s8d4_15_a_child_ignoring_term_is_gone_within_the_exit_bound",
        s8d4_strata_cancel::s8d4_15_a_child_ignoring_term_is_gone_within_the_exit_bound,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_16_a_linked_strata_folder_is_refused_and_keeps_the_targets_partial() {
    isolated(
        "tests::s8d4_16_a_linked_strata_folder_is_refused_and_keeps_the_targets_partial",
        s8d4_strata_cancel::s8d4_16_a_linked_strata_folder_is_refused_and_keeps_the_targets_partial,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_17_a_cancel_after_the_done_line_ends_cancelled_and_writes_no_pool() {
    isolated(
        "tests::s8d4_17_a_cancel_after_the_done_line_ends_cancelled_and_writes_no_pool",
        s8d4_strata_cancel::s8d4_17_a_cancel_after_the_done_line_ends_cancelled_and_writes_no_pool,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_18_a_tree_deeper_than_the_cap_is_refused_and_the_row_stays() {
    isolated(
        "tests::s8d4_18_a_tree_deeper_than_the_cap_is_refused_and_the_row_stays",
        s8d4_strata_cancel::s8d4_18_a_tree_deeper_than_the_cap_is_refused_and_the_row_stays,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_19_a_tree_within_the_cap_is_cleaned() {
    isolated(
        "tests::s8d4_19_a_tree_within_the_cap_is_cleaned",
        s8d4_strata_cancel::s8d4_19_a_tree_within_the_cap_is_cleaned,
    );
}

#[cfg(unix)]
#[test]
fn s8d4_20_a_folder_with_300_subfolders_is_cleaned_fully() {
    isolated(
        "tests::s8d4_20_a_folder_with_300_subfolders_is_cleaned_fully",
        s8d4_strata_cancel::s8d4_20_a_folder_with_300_subfolders_is_cleaned_fully,
    );
}

// PLE1 phases (see ple1_files.rs).

#[test]
#[cfg(not(windows))]
fn ple1_1_the_listing_answers_each_ple_file_of_the_comma_list() {
    isolated(
        "tests::ple1_1_the_listing_answers_each_ple_file_of_the_comma_list",
        ple1_files::ple1_1_the_listing_answers_each_ple_file_of_the_comma_list,
    );
}

#[test]
#[cfg(not(windows))]
fn ple1_2_a_delete_with_the_ple_role_removes_every_ple_file() {
    isolated(
        "tests::ple1_2_a_delete_with_the_ple_role_removes_every_ple_file",
        ple1_files::ple1_2_a_delete_with_the_ple_role_removes_every_ple_file,
    );
}

#[test]
#[cfg(not(windows))]
fn ple1_3_a_ple_file_another_profile_names_refuses_the_delete() {
    isolated(
        "tests::ple1_3_a_ple_file_another_profile_names_refuses_the_delete",
        ple1_files::ple1_3_a_ple_file_another_profile_names_refuses_the_delete,
    );
}

#[test]
#[cfg(not(windows))]
fn ple1_4_the_write_path_takes_a_ple_list_and_refuses_a_comment_marker() {
    isolated(
        "tests::ple1_4_the_write_path_takes_a_ple_list_and_refuses_a_comment_marker",
        ple1_files::ple1_4_the_write_path_takes_a_ple_list_and_refuses_a_comment_marker,
    );
}

#[test]
#[cfg(not(windows))]
fn ple1_6_spaces_around_the_comma_are_not_part_of_the_paths() {
    isolated(
        "tests::ple1_6_spaces_around_the_comma_are_not_part_of_the_paths",
        ple1_files::ple1_6_spaces_around_the_comma_are_not_part_of_the_paths,
    );
}

#[test]
#[cfg(not(windows))]
fn ple1_7_a_trailing_or_empty_item_names_no_file() {
    isolated(
        "tests::ple1_7_a_trailing_or_empty_item_names_no_file",
        ple1_files::ple1_7_a_trailing_or_empty_item_names_no_file,
    );
}

#[test]
#[cfg(not(windows))]
fn ple1_8_a_path_named_twice_is_listed_once() {
    isolated(
        "tests::ple1_8_a_path_named_twice_is_listed_once",
        ple1_files::ple1_8_a_path_named_twice_is_listed_once,
    );
}

#[test]
#[cfg(not(windows))]
fn ple1_5_a_ple_file_outside_the_models_folder_is_kept_and_named() {
    isolated(
        "tests::ple1_5_a_ple_file_outside_the_models_folder_is_kept_and_named",
        ple1_files::ple1_5_a_ple_file_outside_the_models_folder_is_kept_and_named,
    );
}

#[test]
fn s6c_23_a_fresh_strata_server_profile_holds_strata_keys() {
    isolated(
        "tests::s6c_23_a_fresh_strata_server_profile_holds_strata_keys",
        crate::manager::service::s6c_23_a_fresh_strata_server_profile_holds_strata_keys_e2e,
    );
}

#[test]
fn s6c_23b_a_write_of_a_fresh_strata_server_profile_is_accepted() {
    isolated(
        "tests::s6c_23b_a_write_of_a_fresh_strata_server_profile_is_accepted",
        crate::manager::service::s6c_23b_a_write_of_a_fresh_strata_server_profile_is_accepted_e2e,
    );
}

#[test]
fn s6c_24a_delete_of_an_absent_strata_profile_leaves_llama_cpp_alone() {
    isolated(
        "tests::s6c_24a_delete_of_an_absent_strata_profile_leaves_llama_cpp_alone",
        crate::manager::service::s6c_24a_delete_of_an_absent_strata_profile_leaves_llama_cpp_alone_e2e,
    );
}

#[test]
fn s6c_24b_delete_of_a_strata_profile_removes_its_file_in_strata() {
    isolated(
        "tests::s6c_24b_delete_of_a_strata_profile_removes_its_file_in_strata",
        crate::manager::service::s6c_24b_delete_of_a_strata_profile_removes_its_file_in_strata_e2e,
    );
}

#[test]
fn s6c_25c_rename_of_an_id_in_both_folders_is_refused() {
    isolated(
        "tests::s6c_25c_rename_of_an_id_in_both_folders_is_refused",
        crate::manager::service::s6c_25c_rename_of_an_id_in_both_folders_is_refused_e2e,
    );
}

#[test]
fn s6c_25b_rename_of_a_strata_profile_writes_strata_file() {
    isolated(
        "tests::s6c_25b_rename_of_a_strata_profile_writes_strata_file",
        crate::manager::service::s6c_25b_rename_of_a_strata_profile_writes_strata_file_e2e,
    );
}

#[test]
fn s6c_26_delete_of_a_strata_profile_in_use_by_a_strata_instance_is_refused() {
    isolated(
        "tests::s6c_26_delete_of_a_strata_profile_in_use_by_a_strata_instance_is_refused",
        crate::manager::service::s6c_26_delete_of_a_strata_profile_in_use_by_a_strata_instance_is_refused_e2e,
    );
}

#[test]
fn s6c_27a_copy_of_a_strata_profile_with_an_out_of_range_key_is_refused() {
    isolated(
        "tests::s6c_27a_copy_of_a_strata_profile_with_an_out_of_range_key_is_refused",
        crate::manager::service::s6c_27a_copy_of_a_strata_profile_with_an_out_of_range_key_is_refused_e2e,
    );
}

#[test]
fn s6c_27b_copy_of_a_strata_profile_with_a_backend_not_installed_is_refused() {
    isolated(
        "tests::s6c_27b_copy_of_a_strata_profile_with_a_backend_not_installed_is_refused",
        crate::manager::service::s6c_27b_copy_of_a_strata_profile_with_a_backend_not_installed_is_refused_e2e,
    );
}

#[test]
fn s6c_28a_a_llama_record_does_not_block_a_strata_delete() {
    isolated(
        "tests::s6c_28a_a_llama_record_does_not_block_a_strata_delete",
        crate::manager::service::s6c_28a_a_llama_record_does_not_block_a_strata_delete_e2e,
    );
}

#[test]
fn s6c_28b_a_strata_record_does_not_block_a_llama_delete() {
    isolated(
        "tests::s6c_28b_a_strata_record_does_not_block_a_llama_delete",
        crate::manager::service::s6c_28b_a_strata_record_does_not_block_a_llama_delete_e2e,
    );
}

#[test]
fn s6c_29_rename_to_a_name_another_strata_profile_holds_is_refused() {
    isolated(
        "tests::s6c_29_rename_to_a_name_another_strata_profile_holds_is_refused",
        crate::manager::service::s6c_29_rename_to_a_name_another_strata_profile_holds_is_refused_e2e,
    );
}

#[test]
fn s6c_30_a_fresh_strata_create_with_two_backends_installed_is_accepted() {
    isolated(
        "tests::s6c_30_a_fresh_strata_create_with_two_backends_installed_is_accepted",
        crate::manager::service::s6c_30_a_fresh_strata_create_with_two_backends_installed_is_accepted_e2e,
    );
}

#[test]
fn s6d1_a_instances_list_a_strata_row_after_the_llama_rows() {
    isolated(
        "tests::s6d1_a_instances_list_a_strata_row_after_the_llama_rows",
        crate::manager::service::s6d1_a_instances_list_a_strata_row_after_the_llama_rows_e2e,
    );
}

#[test]
fn s6d1_b_an_id_in_both_records_is_one_llama_row() {
    isolated(
        "tests::s6d1_b_an_id_in_both_records_is_one_llama_row",
        crate::manager::service::s6d1_b_an_id_in_both_records_is_one_llama_row_e2e,
    );
}

#[test]
fn s6d1_c_a_llama_profile_save_on_a_strata_port_names_the_strata_label() {
    isolated(
        "tests::s6d1_c_a_llama_profile_save_on_a_strata_port_names_the_strata_label",
        crate::manager::service::s6d1_c_a_llama_profile_save_on_a_strata_port_names_the_strata_label_e2e,
    );
}

#[test]
fn s6d1_d_the_failure_read_of_a_strata_id_asks_strata() {
    isolated(
        "tests::s6d1_d_the_failure_read_of_a_strata_id_asks_strata",
        crate::manager::service::s6d1_d_the_failure_read_of_a_strata_id_asks_strata_e2e,
    );
}

#[test]
fn s6d1_e_a_llama_write_of_a_strata_profile_id_is_refused() {
    isolated(
        "tests::s6d1_e_a_llama_write_of_a_strata_profile_id_is_refused",
        crate::manager::service::s6d1_e_a_llama_write_of_a_strata_profile_id_is_refused_e2e,
    );
}

#[test]
fn s6d1_d2_the_unit_reads_of_a_strata_id_ask_strata() {
    isolated(
        "tests::s6d1_d2_the_unit_reads_of_a_strata_id_ask_strata",
        crate::manager::service::s6d1_d2_the_unit_reads_of_a_strata_id_ask_strata_e2e,
    );
}

#[test]
fn s6d2_a_tags_of_a_strata_id_write_its_section() {
    isolated(
        "tests::s6d2_a_tags_of_a_strata_id_write_its_section",
        crate::manager::service::s6d2_a_tags_of_a_strata_id_write_its_section_e2e,
    );
}

#[test]
fn s6d2_b_label_of_a_strata_id_writes_its_section() {
    isolated(
        "tests::s6d2_b_label_of_a_strata_id_writes_its_section",
        crate::manager::service::s6d2_b_label_of_a_strata_id_writes_its_section_e2e,
    );
}

#[test]
fn s6d2_c_address_of_a_strata_id_writes_its_section() {
    isolated(
        "tests::s6d2_c_address_of_a_strata_id_writes_its_section",
        crate::manager::service::s6d2_c_address_of_a_strata_id_writes_its_section_e2e,
    );
}

#[test]
fn s6d2_d_bind_of_a_strata_id_writes_its_section() {
    isolated(
        "tests::s6d2_d_bind_of_a_strata_id_writes_its_section",
        crate::manager::service::s6d2_d_bind_of_a_strata_id_writes_its_section_e2e,
    );
}

#[test]
fn s6d2_e_address_of_a_strata_id_on_a_llama_port_is_refused() {
    isolated(
        "tests::s6d2_e_address_of_a_strata_id_on_a_llama_port_is_refused",
        crate::manager::service::s6d2_e_address_of_a_strata_id_on_a_llama_port_is_refused_e2e,
    );
}

#[test]
fn s6d2_f_bind_of_a_strata_id_on_a_llama_port_is_refused() {
    isolated(
        "tests::s6d2_f_bind_of_a_strata_id_on_a_llama_port_is_refused",
        crate::manager::service::s6d2_f_bind_of_a_strata_id_on_a_llama_port_is_refused_e2e,
    );
}

#[test]
fn s6d2_g_a_llama_compare_write_of_a_strata_profile_id_is_refused() {
    isolated(
        "tests::s6d2_g_a_llama_compare_write_of_a_strata_profile_id_is_refused",
        crate::manager::service::s6d2_g_a_llama_compare_write_of_a_strata_profile_id_is_refused_e2e,
    );
}

#[test]
fn s6d2_h_a_strata_profile_save_passes_when_llama_holds_the_id() {
    isolated(
        "tests::s6d2_h_a_strata_profile_save_passes_when_llama_holds_the_id",
        crate::manager::service::s6d2_h_a_strata_profile_save_passes_when_llama_holds_the_id_e2e,
    );
}

#[test]
fn s6d2_i_the_render_never_writes_a_strata_id_into_llama_folder() {
    isolated(
        "tests::s6d2_i_the_render_never_writes_a_strata_id_into_llama_folder",
        crate::manager::service::s6d2_i_the_render_never_writes_a_strata_id_into_llama_folder_e2e,
    );
}

#[test]
fn dm4_a_a_strata_create_with_a_llama_label_is_refused() {
    isolated(
        "tests::dm4_a_a_strata_create_with_a_llama_label_is_refused",
        crate::manager::service::dm4_a_a_strata_create_with_a_llama_label_is_refused_e2e,
    );
}

#[test]
fn dm4_b_a_llama_create_with_a_strata_label_is_refused() {
    isolated(
        "tests::dm4_b_a_llama_create_with_a_strata_label_is_refused",
        crate::manager::service::dm4_b_a_llama_create_with_a_strata_label_is_refused_e2e,
    );
}

#[test]
fn s6d2_j_relabel_of_a_strata_id_to_a_llama_label_is_refused() {
    isolated(
        "tests::s6d2_j_relabel_of_a_strata_id_to_a_llama_label_is_refused",
        crate::manager::service::s6d2_j_relabel_of_a_strata_id_to_a_llama_label_is_refused_e2e,
    );
}

#[test]
fn s6d2_k_relabel_of_a_llama_id_to_a_strata_label_is_refused() {
    isolated(
        "tests::s6d2_k_relabel_of_a_llama_id_to_a_strata_label_is_refused",
        crate::manager::service::s6d2_k_relabel_of_a_llama_id_to_a_strata_label_is_refused_e2e,
    );
}

#[test]
fn s6d2_l_address_of_an_active_strata_id_answers_it_running() {
    isolated(
        "tests::s6d2_l_address_of_an_active_strata_id_answers_it_running",
        crate::manager::service::s6d2_l_address_of_an_active_strata_id_answers_it_running_e2e,
    );
}

#[test]
fn s6d2_m_bind_of_an_active_strata_id_answers_it_running() {
    isolated(
        "tests::s6d2_m_bind_of_an_active_strata_id_answers_it_running",
        crate::manager::service::s6d2_m_bind_of_an_active_strata_id_answers_it_running_e2e,
    );
}

#[test]
fn s6d2_n_address_of_a_stopped_strata_id_answers_nothing_running() {
    isolated(
        "tests::s6d2_n_address_of_a_stopped_strata_id_answers_nothing_running",
        crate::manager::service::s6d2_n_address_of_a_stopped_strata_id_answers_nothing_running_e2e,
    );
}

#[test]
fn s6d2_o_address_of_a_strata_id_on_its_own_port_is_ok() {
    isolated(
        "tests::s6d2_o_address_of_a_strata_id_on_its_own_port_is_ok",
        crate::manager::service::s6d2_o_address_of_a_strata_id_on_its_own_port_is_ok_e2e,
    );
}

#[test]
fn s6d2_p_address_of_a_strata_id_on_another_strata_port_is_refused() {
    isolated(
        "tests::s6d2_p_address_of_a_strata_id_on_another_strata_port_is_refused",
        crate::manager::service::s6d2_p_address_of_a_strata_id_on_another_strata_port_is_refused_e2e,
    );
}

#[test]
fn s6d2_q_address_of_a_strata_id_with_a_stale_revision_is_changed() {
    isolated(
        "tests::s6d2_q_address_of_a_strata_id_with_a_stale_revision_is_changed",
        crate::manager::service::s6d2_q_address_of_a_strata_id_with_a_stale_revision_is_changed_e2e,
    );
}

#[test]
fn s6d2_r_a_failed_status_read_does_not_fail_a_strata_address_save() {
    isolated(
        "tests::s6d2_r_a_failed_status_read_does_not_fail_a_strata_address_save",
        crate::manager::service::s6d2_r_a_failed_status_read_does_not_fail_a_strata_address_save_e2e,
    );
}

#[test]
fn se1_a_second_display_name_in_a_strata_entry_save_is_refused() {
    isolated(
        "tests::se1_a_second_display_name_in_a_strata_entry_save_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::se1_a_second_display_name_in_a_strata_entry_save_is_refused_phase,
    );
}

#[test]
fn se2_a_control_character_in_a_strata_entry_value_is_refused() {
    isolated(
        "tests::se2_a_control_character_in_a_strata_entry_value_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::se2_a_control_character_in_a_strata_entry_value_is_refused_phase,
    );
}

#[test]
fn se3_a_newline_in_a_strata_display_name_is_refused() {
    isolated(
        "tests::se3_a_newline_in_a_strata_display_name_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::se3_a_newline_in_a_strata_display_name_is_refused_phase,
    );
}

#[test]
fn se4_a_control_character_in_a_llama_entry_value_is_refused() {
    isolated(
        "tests::se4_a_control_character_in_a_llama_entry_value_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::se4_a_control_character_in_a_llama_entry_value_is_refused_phase,
    );
}

#[test]
fn se6_a_control_character_in_a_strata_server_value_is_refused() {
    isolated(
        "tests::se6_a_control_character_in_a_strata_server_value_is_refused",
        crate::manager::service::se6_a_control_character_in_a_strata_server_value_is_refused_e2e,
    );
}

#[test]
fn se6b_a_control_character_in_a_strata_create_name_is_refused() {
    isolated(
        "tests::se6b_a_control_character_in_a_strata_create_name_is_refused",
        crate::manager::service::se6b_a_control_character_in_a_strata_create_name_is_refused_e2e,
    );
}

#[test]
fn nb7_a_a_migrated_save_edits_the_sections_in_place_e2e() {
    // ── NB7: the manager edits the sections in place ────────────────────
    isolated(
        "tests::nb7_a_a_migrated_save_edits_the_sections_in_place_e2e",
        crate::manager::service::nb7_a_a_migrated_save_edits_the_sections_in_place_e2e,
    );
}

#[test]
fn nb7_b_a_save_with_no_record_edits_the_form_in_place_e2e() {
    isolated(
        "tests::nb7_b_a_save_with_no_record_edits_the_form_in_place_e2e",
        crate::manager::service::nb7_b_a_save_with_no_record_edits_the_form_in_place_e2e,
    );
}

#[test]
fn nb9a_a_a_read_of_the_tags_answers_the_nodes_file_e2e() {
    isolated(
        "tests::nb9a_a_a_read_of_the_tags_answers_the_nodes_file_e2e",
        crate::manager::service::nb9a_a_a_read_of_the_tags_answers_the_nodes_file_e2e,
    );
}

#[test]
fn nb9a_b_a_read_of_the_tags_with_no_record_answers_the_engines_file_e2e() {
    isolated(
        "tests::nb9a_b_a_read_of_the_tags_with_no_record_answers_the_engines_file_e2e",
        crate::manager::service::nb9a_b_a_read_of_the_tags_with_no_record_answers_the_engines_file_e2e,
    );
}

#[test]
fn nb9a_c_an_update_refuses_a_value_llama_cpp_cannot_read_e2e() {
    isolated(
        "tests::nb9a_c_an_update_refuses_a_value_llama_cpp_cannot_read_e2e",
        crate::manager::service::nb9a_c_an_update_refuses_a_value_llama_cpp_cannot_read_e2e,
    );
}

#[test]
fn nb9a_d_a_create_refuses_a_value_llama_cpp_cannot_read_e2e() {
    isolated(
        "tests::nb9a_d_a_create_refuses_a_value_llama_cpp_cannot_read_e2e",
        crate::manager::service::nb9a_d_a_create_refuses_a_value_llama_cpp_cannot_read_e2e,
    );
}

#[test]
fn nb9a_e_a_record_write_refuses_a_value_llama_cpp_cannot_read_e2e() {
    isolated(
        "tests::nb9a_e_a_record_write_refuses_a_value_llama_cpp_cannot_read_e2e",
        crate::manager::service::nb9a_e_a_record_write_refuses_a_value_llama_cpp_cannot_read_e2e,
    );
}

#[test]
fn nb9a_f_a_record_write_is_judged_by_strata_for_a_strata_form_e2e() {
    isolated(
        "tests::nb9a_f_a_record_write_is_judged_by_strata_for_a_strata_form_e2e",
        crate::manager::service::nb9a_f_a_record_write_is_judged_by_strata_for_a_strata_form_e2e,
    );
}

#[test]
fn nb9a_g_a_create_and_an_update_are_judged_by_strata_e2e() {
    isolated(
        "tests::nb9a_g_a_create_and_an_update_are_judged_by_strata_e2e",
        crate::manager::service::nb9a_g_a_create_and_an_update_are_judged_by_strata_e2e,
    );
}

#[test]
#[cfg(unix)]
fn nb9a_h_linked_files_name_their_users_from_the_record_e2e() {
    isolated(
        "tests::nb9a_h_linked_files_name_their_users_from_the_record_e2e",
        crate::manager::service::nb9a_h_linked_files_name_their_users_from_the_record_e2e,
    );
}

#[test]
#[cfg(unix)]
fn nb9a_i_the_shared_file_refusal_names_from_the_record_e2e() {
    isolated(
        "tests::nb9a_i_the_shared_file_refusal_names_from_the_record_e2e",
        crate::manager::service::nb9a_i_the_shared_file_refusal_names_from_the_record_e2e,
    );
}

#[test]
fn nb9a_j_a_record_write_keeps_the_held_names_e2e() {
    isolated(
        "tests::nb9a_j_a_record_write_keeps_the_held_names_e2e",
        crate::manager::service::nb9a_j_a_record_write_keeps_the_held_names_e2e,
    );
}

#[test]
fn nb9a_k_a_write_cannot_put_an_unreadable_value_in_the_defaults_e2e() {
    isolated(
        "tests::nb9a_k_a_write_cannot_put_an_unreadable_value_in_the_defaults_e2e",
        crate::manager::service::nb9a_k_a_write_cannot_put_an_unreadable_value_in_the_defaults_e2e,
    );
}

#[test]
fn nb9a_l_a_record_write_cannot_drop_a_name_e2e() {
    isolated(
        "tests::nb9a_l_a_record_write_cannot_drop_a_name_e2e",
        crate::manager::service::nb9a_l_a_record_write_cannot_drop_a_name_e2e,
    );
}

#[test]
fn nb9a_m_a_record_write_with_a_repeated_section_is_refused_e2e() {
    isolated(
        "tests::nb9a_m_a_record_write_with_a_repeated_section_is_refused_e2e",
        crate::manager::service::nb9a_m_a_record_write_with_a_repeated_section_is_refused_e2e,
    );
}

#[test]
fn nb9a_n_a_record_write_names_no_profile_that_has_a_form_e2e() {
    isolated(
        "tests::nb9a_n_a_record_write_names_no_profile_that_has_a_form_e2e",
        crate::manager::service::nb9a_n_a_record_write_names_no_profile_that_has_a_form_e2e,
    );
}

#[test]
fn nb9a_o_a_copy_from_another_letter_case_takes_the_neutral_values_e2e() {
    isolated(
        "tests::nb9a_o_a_copy_from_another_letter_case_takes_the_neutral_values_e2e",
        crate::manager::service::nb9a_o_a_copy_from_another_letter_case_takes_the_neutral_values_e2e,
    );
}

#[test]
fn nb9a_p_a_held_value_does_not_block_an_unrelated_record_edit_e2e() {
    isolated(
        "tests::nb9a_p_a_held_value_does_not_block_an_unrelated_record_edit_e2e",
        crate::manager::service::nb9a_p_a_held_value_does_not_block_an_unrelated_record_edit_e2e,
    );
}

#[test]
fn nb9a_q_a_record_section_with_no_form_is_judged_by_llama_cpp_e2e() {
    isolated(
        "tests::nb9a_q_a_record_section_with_no_form_is_judged_by_llama_cpp_e2e",
        crate::manager::service::nb9a_q_a_record_section_with_no_form_is_judged_by_llama_cpp_e2e,
    );
}

#[test]
fn nb9a_r_a_record_write_with_a_bracket_line_cannot_rename_e2e() {
    isolated(
        "tests::nb9a_r_a_record_write_with_a_bracket_line_cannot_rename_e2e",
        crate::manager::service::nb9a_r_a_record_write_with_a_bracket_line_cannot_rename_e2e,
    );
}

#[test]
fn nb9a_s_a_pool_write_with_a_bracket_line_cannot_rename_e2e() {
    isolated(
        "tests::nb9a_s_a_pool_write_with_a_bracket_line_cannot_rename_e2e",
        crate::manager::service::nb9a_s_a_pool_write_with_a_bracket_line_cannot_rename_e2e,
    );
}

#[test]
fn nb9a_u_a_pool_write_with_a_form_feed_header_keeps_both_names_e2e() {
    isolated(
        "tests::nb9a_u_a_pool_write_with_a_form_feed_header_keeps_both_names_e2e",
        crate::manager::service::nb9a_u_a_pool_write_with_a_form_feed_header_keeps_both_names_e2e,
    );
}

#[test]
fn nb9a_t_a_strata_pool_write_with_a_bracket_line_cannot_rename_e2e() {
    isolated(
        "tests::nb9a_t_a_strata_pool_write_with_a_bracket_line_cannot_rename_e2e",
        crate::manager::service::nb9a_t_a_strata_pool_write_with_a_bracket_line_cannot_rename_e2e,
    );
}

#[test]
fn nb9b_a_a_nameless_pool_still_writes_the_record_e2e() {
    isolated(
        "tests::nb9b_a_a_nameless_pool_still_writes_the_record_e2e",
        crate::manager::service::nb9b_a_a_nameless_pool_still_writes_the_record_e2e,
    );
}

#[test]
fn nb9b_b_a_fresh_node_writes_the_record_once_e2e() {
    isolated(
        "tests::nb9b_b_a_fresh_node_writes_the_record_once_e2e",
        crate::manager::service::nb9b_b_a_fresh_node_writes_the_record_once_e2e,
    );
}

#[test]
fn nb9b_c_a_record_that_cannot_be_written_stops_the_run_e2e() {
    isolated(
        "tests::nb9b_c_a_record_that_cannot_be_written_stops_the_run_e2e",
        crate::manager::service::nb9b_c_a_record_that_cannot_be_written_stops_the_run_e2e,
    );
}

#[cfg(unix)]
#[test]
fn nb9b_d_a_linked_applied_is_left_alone_e2e() {
    isolated(
        "tests::nb9b_d_a_linked_applied_is_left_alone_e2e",
        crate::manager::service::nb9b_d_a_linked_applied_is_left_alone_e2e,
    );
}

#[cfg(unix)]
#[test]
fn nb9b_e_a_fifo_applied_does_not_block_the_migration_e2e() {
    isolated(
        "tests::nb9b_e_a_fifo_applied_does_not_block_the_migration_e2e",
        crate::manager::service::nb9b_e_a_fifo_applied_does_not_block_the_migration_e2e,
    );
}

#[cfg(unix)]
#[test]
fn nb9b_f_a_folder_applied_does_not_stop_the_migration_e2e() {
    isolated(
        "tests::nb9b_f_a_folder_applied_does_not_stop_the_migration_e2e",
        crate::manager::service::nb9b_f_a_folder_applied_does_not_stop_the_migration_e2e,
    );
}

#[test]
fn nb9b_the_rekey_renames_the_record_with_the_forms_e2e() {
    isolated(
        "tests::nb9b_the_rekey_renames_the_record_with_the_forms_e2e",
        rekey_wire_e2e::nb9b_the_rekey_renames_the_record_with_the_forms_e2e,
    );
}

#[test]
fn nb9b_the_rekey_renames_the_node_tags_e2e() {
    isolated(
        "tests::nb9b_the_rekey_renames_the_node_tags_e2e",
        rekey_wire_e2e::nb9b_the_rekey_renames_the_node_tags_e2e,
    );
}

#[test]
fn nb9b_a_record_that_cannot_be_rekeyed_leaves_the_forms_e2e() {
    isolated(
        "tests::nb9b_a_record_that_cannot_be_rekeyed_leaves_the_forms_e2e",
        rekey_wire_e2e::nb9b_a_record_that_cannot_be_rekeyed_leaves_the_forms_e2e,
    );
}

#[test]
fn nb9b_a_record_backup_that_fails_stops_the_rekey_e2e() {
    isolated(
        "tests::nb9b_a_record_backup_that_fails_stops_the_rekey_e2e",
        rekey_wire_e2e::nb9b_a_record_backup_that_fails_stops_the_rekey_e2e,
    );
}

#[test]
fn nb9b_a_crash_between_record_and_form_finishes_at_the_next_start_e2e() {
    isolated(
        "tests::nb9b_a_crash_between_record_and_form_finishes_at_the_next_start_e2e",
        rekey_wire_e2e::nb9b_a_crash_between_record_and_form_finishes_at_the_next_start_e2e,
    );
}

#[test]
fn nb9b_a_rekey_with_no_record_creates_none_e2e() {
    isolated(
        "tests::nb9b_a_rekey_with_no_record_creates_none_e2e",
        rekey_wire_e2e::nb9b_a_rekey_with_no_record_creates_none_e2e,
    );
}

#[cfg(unix)]
#[test]
fn nb9b_g_a_fifo_applied_reads_as_no_record_e2e() {
    isolated(
        "tests::nb9b_g_a_fifo_applied_reads_as_no_record_e2e",
        crate::manager::service::nb9b_g_a_fifo_applied_reads_as_no_record_e2e,
    );
}

#[test]
fn nb9b_the_rekey_names_the_record_and_never_the_form_e2e() {
    isolated(
        "tests::nb9b_the_rekey_names_the_record_and_never_the_form_e2e",
        rekey_wire_e2e::nb9b_the_rekey_names_the_record_and_never_the_form_e2e,
    );
}

#[test]
fn nb9b_the_rekey_keeps_the_record_name_and_never_names_the_form_e2e() {
    isolated(
        "tests::nb9b_the_rekey_keeps_the_record_name_and_never_names_the_form_e2e",
        rekey_wire_e2e::nb9b_the_rekey_keeps_the_record_name_and_never_names_the_form_e2e,
    );
}

#[test]
fn nb9b_the_rekey_names_a_profile_the_record_does_not_hold_e2e() {
    isolated(
        "tests::nb9b_the_rekey_names_a_profile_the_record_does_not_hold_e2e",
        rekey_wire_e2e::nb9b_the_rekey_names_a_profile_the_record_does_not_hold_e2e,
    );
}

#[test]
fn nb9b_h_a_two_form_profile_on_a_migrated_tree_is_accepted_e2e() {
    isolated(
        "tests::nb9b_h_a_two_form_profile_on_a_migrated_tree_is_accepted_e2e",
        crate::manager::service::nb9b_h_a_two_form_profile_on_a_migrated_tree_is_accepted_e2e,
    );
}

#[test]
fn nb9b_i_two_forms_with_two_values_lose_neither_e2e() {
    isolated(
        "tests::nb9b_i_two_forms_with_two_values_lose_neither_e2e",
        crate::manager::service::nb9b_i_two_forms_with_two_values_lose_neither_e2e,
    );
}

#[test]
fn nb9b_a_hand_written_name_survives_the_rekey_and_the_migration_e2e() {
    isolated(
        "tests::nb9b_a_hand_written_name_survives_the_rekey_and_the_migration_e2e",
        rekey_wire_e2e::nb9b_a_hand_written_name_survives_the_rekey_and_the_migration_e2e,
    );
}

#[test]
fn nb9b_a_refused_record_rename_is_logged_and_drops_nothing_e2e() {
    isolated(
        "tests::nb9b_a_refused_record_rename_is_logged_and_drops_nothing_e2e",
        rekey_wire_e2e::nb9b_a_refused_record_rename_is_logged_and_drops_nothing_e2e,
    );
}

// NS6w-2: the probe's refusal is the save's answer.
#[test]
fn ns6w2_the_probes_refusal_is_the_saves_answer() {
    isolated(
        "tests::ns6w2_the_probes_refusal_is_the_saves_answer",
        crate::tests::ns6a_models_dir::ns6w2_the_probes_refusal_is_the_saves_answer_phase,
    );
}

#[test]
fn sp2_a_profile_save_adding_spec_over_no_prefill_is_refused() {
    isolated(
        "tests::sp2_a_profile_save_adding_spec_over_no_prefill_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::sp2_a_profile_save_adding_spec_over_no_prefill_is_refused_phase,
    );
}

#[test]
fn sp2b_a_profile_save_adding_spec_over_a_prefill_lands() {
    isolated(
        "tests::sp2b_a_profile_save_adding_spec_over_a_prefill_lands",
        crate::tests::s7m6_strata_shadow_verbs::sp2b_a_profile_save_adding_spec_over_a_prefill_lands_phase,
    );
}

#[test]
fn sp3_switching_on_with_spec_and_no_prefill_is_refused() {
    isolated(
        "tests::sp3_switching_on_with_spec_and_no_prefill_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::sp3_switching_on_with_spec_and_no_prefill_is_refused_phase,
    );
}

#[test]
fn sp4_a_switched_off_configuration_does_not_block_the_save() {
    isolated(
        "tests::sp4_a_switched_off_configuration_does_not_block_the_save",
        crate::tests::s7m6_strata_shadow_verbs::sp4_a_switched_off_configuration_does_not_block_the_save_phase,
    );
}

#[test]
fn sp5_a_save_of_another_key_with_spec_already_there_passes() {
    isolated(
        "tests::sp5_a_save_of_another_key_with_spec_already_there_passes",
        crate::tests::s7m6_strata_shadow_verbs::sp5_a_save_of_another_key_with_spec_already_there_passes_phase,
    );
}

#[test]
fn sp6_switching_off_with_spec_and_no_prefill_lands() {
    isolated(
        "tests::sp6_switching_off_with_spec_and_no_prefill_lands",
        crate::tests::s7m6_strata_shadow_verbs::sp6_switching_off_with_spec_and_no_prefill_lands_phase,
    );
}

#[test]
fn nm4a_entry_save_judges_a_changed_whole_number() {
    isolated(
        "tests::nm4a_entry_save_judges_a_changed_whole_number",
        crate::tests::s7m6_strata_shadow_verbs::nm4a_entry_save_judges_a_changed_whole_number_phase,
    );
}

#[test]
fn sp7_a_nameless_configuration_is_named_by_its_model_profile() {
    isolated(
        "tests::sp7_a_nameless_configuration_is_named_by_its_model_profile",
        crate::tests::s7m6_strata_shadow_verbs::sp7_a_nameless_configuration_is_named_by_its_model_profile_phase,
    );
}

#[test]
fn gw6a_the_verbs_write_the_two_keys_and_refuse() {
    isolated(
        "tests::gw6a_the_verbs_write_the_two_keys_and_refuse",
        crate::tests::gw6a_exclusive_group::gw6a_the_verbs_write_the_two_keys_and_refuse_phase,
    );
}

#[test]
fn gw6a_a_second_boot_member_of_a_group_is_refused() {
    isolated(
        "tests::gw6a_a_second_boot_member_of_a_group_is_refused",
        crate::tests::gw6a_exclusive_group::gw6a_a_second_boot_member_of_a_group_is_refused_phase,
    );
}

#[test]
fn gw6a_the_rows_carry_group_and_startable() {
    isolated(
        "tests::gw6a_the_rows_carry_group_and_startable",
        crate::tests::gw6a_exclusive_group::gw6a_the_rows_carry_group_and_startable_phase,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn gw6a_the_dbus_client_sets_group_and_gateway_start() {
    isolated(
        "tests::gw6a_the_dbus_client_sets_group_and_gateway_start",
        dbus_client::gw6a_the_dbus_client_sets_group_and_gateway_start,
    );
}

#[cfg(unix)]
#[test]
fn gw6a_the_pipe_client_sets_group_and_gateway_start() {
    isolated(
        "tests::gw6a_the_pipe_client_sets_group_and_gateway_start",
        pipe_client::gw6a_the_pipe_client_sets_group_and_gateway_start,
    );
}

#[test]
fn gw10a_2_the_word_and_who_leaves() {
    isolated(
        "tests::gw10a_2_the_word_and_who_leaves",
        crate::tests::gw10a_turns::gw10a_2_the_word_and_who_leaves_phase,
    );
}

#[test]
fn gw10a_2_one_record_and_the_other_keys_stay() {
    isolated(
        "tests::gw10a_2_one_record_and_the_other_keys_stay",
        crate::tests::gw10a_turns::gw10a_2_one_record_and_the_other_keys_stay_phase,
    );
}

#[test]
fn gw10a_2_a_refusal_writes_nothing() {
    isolated(
        "tests::gw10a_2_a_refusal_writes_nothing",
        crate::tests::gw10a_turns::gw10a_2_a_refusal_writes_nothing_phase,
    );
}

#[cfg(unix)]
#[test]
fn gw10a_2_a_failed_write_puts_the_first_back() {
    isolated(
        "tests::gw10a_2_a_failed_write_puts_the_first_back",
        crate::tests::gw10a_turns::gw10a_2_a_failed_write_puts_the_first_back_phase,
    );
}

#[test]
fn gw10a_1_the_rows_carry_group_and_the_mark() {
    isolated(
        "tests::gw10a_1_the_rows_carry_group_and_the_mark",
        crate::tests::gw10a_turns::gw10a_1_the_rows_carry_group_and_the_mark_phase,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn gw10a_the_dbus_client() {
    isolated(
        "tests::gw10a_the_dbus_client",
        crate::tests::gw10a_turns::gw10a_the_dbus_client_phase,
    );
}

#[cfg(unix)]
#[test]
fn gw10a_the_pipe_client() {
    isolated(
        "tests::gw10a_the_pipe_client",
        crate::tests::gw10a_turns::gw10a_the_pipe_client_phase,
    );
}

#[cfg(target_os = "linux")]
#[test]
fn gw10a_the_dbus_client_reads_an_older_managers_states() {
    isolated(
        "tests::gw10a_the_dbus_client_reads_an_older_managers_states",
        dbus_client::gw10a_the_dbus_client_reads_an_older_managers_states,
    );
}

#[test]
fn cm2_llama_model_change_e2e() {
    isolated(
        "tests::cm2_llama_model_change_e2e",
        instance_profile_entries::cm2_llama_model_change_e2e,
    );
}

#[test]
fn cm2_llama_model_change_refusals_e2e() {
    isolated(
        "tests::cm2_llama_model_change_refusals_e2e",
        instance_profile_entries::cm2_llama_model_change_refusals_e2e,
    );
}

#[test]
fn cm2_strata_a_model_with_no_form_is_refused() {
    isolated(
        "tests::cm2_strata_a_model_with_no_form_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::cm2_strata_a_model_with_no_form_is_refused_phase,
    );
}

#[test]
fn cm2_strata_a_key_the_new_model_does_not_take_is_refused() {
    isolated(
        "tests::cm2_strata_a_key_the_new_model_does_not_take_is_refused",
        crate::tests::s7m6_strata_shadow_verbs::cm2_strata_a_key_the_new_model_does_not_take_is_refused_phase,
    );
}

#[test]
fn cm2_strata_the_same_model_again_judges_nothing() {
    isolated(
        "tests::cm2_strata_the_same_model_again_judges_nothing",
        crate::tests::s7m6_strata_shadow_verbs::cm2_strata_the_same_model_again_judges_nothing_phase,
    );
}

#[test]
fn lt2_each_model_carries_its_use() {
    isolated(
        "tests::lt2_each_model_carries_its_use",
        crate::tests::s7a_gateway_strata::lt2_each_model_carries_its_use_phase,
    );
}

// SW1: the switching figures of the `gateway` write (isolated phases in
// `gq2b_gateway_setting.rs`).
#[test]
fn sw1_a_switch_figure_past_its_range_writes_nothing() {
    isolated(
        "tests::sw1_a_switch_figure_past_its_range_writes_nothing",
        crate::tests::gq2b_gateway_setting::sw1_a_switch_figure_past_its_range_writes_nothing_phase,
    );
}

#[test]
fn sw1_saving_only_switch_figures_writes_them_and_restarts_nothing() {
    isolated(
        "tests::sw1_saving_only_switch_figures_writes_them_and_restarts_nothing",
        crate::tests::gq2b_gateway_setting::sw1_saving_only_switch_figures_writes_them_and_restarts_nothing_phase,
    );
}

#[test]
fn sw1_a_switch_figure_with_another_change_restarts_once() {
    isolated(
        "tests::sw1_a_switch_figure_with_another_change_restarts_once",
        crate::tests::gq2b_gateway_setting::sw1_a_switch_figure_with_another_change_restarts_once_phase,
    );
}

// ST2 (ARCHITECTURE.md "The session's idle limit as a setting"): `st2_session_idle.rs`.
#[test]
fn st2_the_row_answers_the_line_the_minutes_in_use_and_the_reason() {
    isolated(
        "tests::st2_the_row_answers_the_line_the_minutes_in_use_and_the_reason",
        crate::tests::st2_session_idle::st2_the_row_answers_the_line_the_minutes_in_use_and_the_reason_phase,
    );
}

#[test]
fn st2_a_save_changes_that_line_alone_and_restarts_nothing() {
    isolated(
        "tests::st2_a_save_changes_that_line_alone_and_restarts_nothing",
        crate::tests::st2_session_idle::st2_a_save_changes_that_line_alone_and_restarts_nothing_phase,
    );
}

#[test]
fn st2_a_value_out_of_range_or_no_number_writes_nothing() {
    isolated(
        "tests::st2_a_value_out_of_range_or_no_number_writes_nothing",
        crate::tests::st2_session_idle::st2_a_value_out_of_range_or_no_number_writes_nothing_phase,
    );
}

#[test]
fn st2_a_stale_expected_is_changed() {
    isolated(
        "tests::st2_a_stale_expected_is_changed",
        crate::tests::st2_session_idle::st2_a_stale_expected_is_changed_phase,
    );
}

#[test]
fn st2_a_non_member_is_refused() {
    isolated(
        "tests::st2_a_non_member_is_refused",
        crate::tests::st2_session_idle::st2_a_non_member_is_refused_phase,
    );
}

#[test]
fn st2_an_unreadable_bff_ini_fails_the_save() {
    isolated(
        "tests::st2_an_unreadable_bff_ini_fails_the_save",
        crate::tests::st2_session_idle::st2_an_unreadable_bff_ini_fails_the_save_phase,
    );
}

#[test]
fn st2_an_address_save_after_it_is_not_stale() {
    isolated(
        "tests::st2_an_address_save_after_it_is_not_stale",
        crate::tests::st2_session_idle::st2_an_address_save_after_it_is_not_stale_phase,
    );
}

#[test]
fn st2_a_save_over_a_listen_form_file_keeps_its_lines() {
    isolated(
        "tests::st2_a_save_over_a_listen_form_file_keeps_its_lines",
        crate::tests::st2_session_idle::st2_a_save_over_a_listen_form_file_keeps_its_lines_phase,
    );
}

#[test]
fn st2_a_save_with_no_bff_ini_creates_it() {
    isolated(
        "tests::st2_a_save_with_no_bff_ini_creates_it",
        crate::tests::st2_session_idle::st2_a_save_with_no_bff_ini_creates_it_phase,
    );
}

#[test]
fn bom_a_gateway_figure_is_saved_and_read_back() {
    isolated(
        "tests::bom_a_gateway_figure_is_saved_and_read_back",
        crate::tests::bl2_bind::bom_a_gateway_figure_is_saved_and_read_back_phase,
    );
}

#[test]
fn bom_the_start_converts_the_listen_of_the_first_section() {
    isolated(
        "tests::bom_the_start_converts_the_listen_of_the_first_section",
        crate::tests::bl2_bind::bom_the_start_converts_the_listen_of_the_first_section_phase,
    );
}

#[test]
fn bom_a_literal_listen_save_removes_bind_and_port() {
    isolated(
        "tests::bom_a_literal_listen_save_removes_bind_and_port",
        crate::tests::bl2_bind::bom_a_literal_listen_save_removes_bind_and_port_phase,
    );
}

#[test]
fn bom_a_first_model_profile_is_not_created_again() {
    isolated(
        "tests::bom_a_first_model_profile_is_not_created_again",
        crate::tests::bl2_bind::bom_a_first_model_profile_is_not_created_again_phase,
    );
}

#[test]
fn bom_a_first_instance_profile_id_is_not_created_again() {
    isolated(
        "tests::bom_a_first_instance_profile_id_is_not_created_again",
        crate::tests::bl2_bind::bom_a_first_instance_profile_id_is_not_created_again_phase,
    );
}

#[test]
fn bom_a_first_instance_profile_name_is_not_taken_twice() {
    isolated(
        "tests::bom_a_first_instance_profile_name_is_not_taken_twice",
        crate::tests::bl2_bind::bom_a_first_instance_profile_name_is_not_taken_twice_phase,
    );
}

#[test]
fn bom_a_save_keeps_the_held_key_and_the_next_one_too() {
    isolated(
        "tests::bom_a_save_keeps_the_held_key_and_the_next_one_too",
        crate::tests::bl2_bind::bom_a_save_keeps_the_held_key_and_the_next_one_too_phase,
    );
}

#[test]
fn sh1_two_instances_of_one_profile_answer_one_config() {
    isolated(
        "tests::sh1_two_instances_of_one_profile_answer_one_config",
        crate::tests::gw2d_gateway_config::sh1_two_instances_of_one_profile_answer_one_config_phase,
    );
}

#[test]
fn sh1_one_model_in_two_profiles_answers_two_configs() {
    isolated(
        "tests::sh1_one_model_in_two_profiles_answers_two_configs",
        crate::tests::gw2d_gateway_config::sh1_one_model_in_two_profiles_answers_two_configs_phase,
    );
}

#[test]
fn sh1_a_renamed_shadow_keeps_its_config() {
    isolated(
        "tests::sh1_a_renamed_shadow_keeps_its_config",
        crate::tests::gw2d_gateway_config::sh1_a_renamed_shadow_keeps_its_config_phase,
    );
}

#[test]
fn sh1_a_switched_off_shadow_of_the_same_name_lends_no_config() {
    isolated(
        "tests::sh1_a_switched_off_shadow_of_the_same_name_lends_no_config",
        crate::tests::gw2d_gateway_config::sh1_a_switched_off_shadow_of_the_same_name_lends_no_config_phase,
    );
}

#[test]
fn sh1_the_strata_row_carries_the_shadows_config() {
    isolated(
        "tests::sh1_the_strata_row_carries_the_shadows_config",
        crate::tests::s7a_gateway_strata::sh1_the_strata_row_carries_the_shadows_config_phase,
    );
}

#[test]
fn sh7_each_row_says_its_version_and_settings() {
    isolated(
        "tests::sh7_each_row_says_its_version_and_settings",
        crate::tests::sh7_gateway_marks::sh7_each_row_says_its_version_and_settings_phase,
    );
}

#[test]
fn sh7_no_version_file_is_no_version_and_the_settings_stay() {
    isolated(
        "tests::sh7_no_version_file_is_no_version_and_the_settings_stay",
        crate::tests::sh7_gateway_marks::sh7_no_version_file_is_no_version_and_the_settings_stay_phase,
    );
}

#[test]
fn sh7_a_changed_key_is_said_after_the_restart_and_not_before() {
    isolated(
        "tests::sh7_a_changed_key_is_said_after_the_restart_and_not_before",
        crate::tests::sh7_gateway_marks::sh7_a_changed_key_is_said_after_the_restart_and_not_before_phase,
    );
}

#[test]
fn sh7_a_key_of_each_of_the_three_files_is_in_the_settings() {
    isolated(
        "tests::sh7_a_key_of_each_of_the_three_files_is_in_the_settings",
        crate::tests::sh7_gateway_marks::sh7_a_key_of_each_of_the_three_files_is_in_the_settings_phase,
    );
}

#[test]
fn sh7_names_and_labels_are_not_in_the_settings() {
    isolated(
        "tests::sh7_names_and_labels_are_not_in_the_settings",
        crate::tests::sh7_gateway_marks::sh7_names_and_labels_are_not_in_the_settings_phase,
    );
}

#[test]
fn sh7_a_secret_is_not_in_the_settings() {
    isolated(
        "tests::sh7_a_secret_is_not_in_the_settings",
        crate::tests::sh7_gateway_marks::sh7_a_secret_is_not_in_the_settings_phase,
    );
}

#[test]
fn sh7_a_swapped_shadow_is_not_named_before_the_restart() {
    isolated(
        "tests::sh7_a_swapped_shadow_is_not_named_before_the_restart",
        crate::tests::sh7_gateway_marks::sh7_a_swapped_shadow_is_not_named_before_the_restart_phase,
    );
}

#[test]
fn sh7_a_strata_row_says_its_version_and_settings() {
    isolated(
        "tests::sh7_a_strata_row_says_its_version_and_settings",
        crate::tests::sh7_gateway_marks::sh7_a_strata_row_says_its_version_and_settings_phase,
    );
}

#[test]
fn sh7_a_swapped_strata_shadow_is_not_named_before_the_restart() {
    isolated(
        "tests::sh7_a_swapped_strata_shadow_is_not_named_before_the_restart",
        crate::tests::sh7_gateway_marks::sh7_a_swapped_strata_shadow_is_not_named_before_the_restart_phase,
    );
}

#[test]
fn sh7_no_secret_name_in_any_file_moves_the_settings() {
    isolated(
        "tests::sh7_no_secret_name_in_any_file_moves_the_settings",
        crate::tests::sh7_gateway_marks::sh7_no_secret_name_in_any_file_moves_the_settings_phase,
    );
}

#[test]
fn sh7_a_key_that_only_looks_like_a_secrets_is_in_the_settings() {
    isolated(
        "tests::sh7_a_key_that_only_looks_like_a_secrets_is_in_the_settings",
        crate::tests::sh7_gateway_marks::sh7_a_key_that_only_looks_like_a_secrets_is_in_the_settings_phase,
    );
}

#[test]
fn sh7_the_render_writes_who_the_pair_is() {
    isolated(
        "tests::sh7_the_render_writes_who_the_pair_is",
        crate::tests::sh7_gateway_marks::sh7_the_render_writes_who_the_pair_is_phase,
    );
}

#[test]
fn sh7_a_package_installed_under_a_running_engine_is_not_its_version() {
    isolated(
        "tests::sh7_a_package_installed_under_a_running_engine_is_not_its_version",
        crate::tests::sh7_gateway_marks::sh7_a_package_installed_under_a_running_engine_is_not_its_version_phase,
    );
}

#[test]
fn sh7_a_shadow_swapped_for_one_with_the_same_keys_is_the_new_one_at_once() {
    isolated(
        "tests::sh7_a_shadow_swapped_for_one_with_the_same_keys_is_the_new_one_at_once",
        crate::tests::sh7_gateway_marks::sh7_a_shadow_swapped_for_one_with_the_same_keys_is_the_new_one_at_once_phase,
    );
}

#[test]
fn sh7_a_renamed_shadow_not_restarted_has_no_config() {
    isolated(
        "tests::sh7_a_renamed_shadow_not_restarted_has_no_config",
        crate::tests::sh7_gateway_marks::sh7_a_renamed_shadow_not_restarted_has_no_config_phase,
    );
}

#[test]
fn sh7_a_change_the_fit_check_refuses_names_the_last_good_pair() {
    isolated(
        "tests::sh7_a_change_the_fit_check_refuses_names_the_last_good_pair",
        crate::tests::sh7_gateway_marks::sh7_a_change_the_fit_check_refuses_names_the_last_good_pair_phase,
    );
}

#[test]
fn sh7_a_running_instance_with_no_applied_says_nothing() {
    isolated(
        "tests::sh7_a_running_instance_with_no_applied_says_nothing",
        crate::tests::sh7_gateway_marks::sh7_a_running_instance_with_no_applied_says_nothing_phase,
    );
}

#[test]
fn sh7_an_instance_launched_before_the_upgrade_is_named_at_once() {
    isolated(
        "tests::sh7_an_instance_launched_before_the_upgrade_is_named_at_once",
        crate::tests::sh7_gateway_marks::sh7_an_instance_launched_before_the_upgrade_is_named_at_once_phase,
    );
}

#[test]
fn sh7_an_instance_already_waiting_at_the_upgrade_says_nothing() {
    isolated(
        "tests::sh7_an_instance_already_waiting_at_the_upgrade_says_nothing",
        crate::tests::sh7_gateway_marks::sh7_an_instance_already_waiting_at_the_upgrade_says_nothing_phase,
    );
}

#[test]
fn sh7_an_oversized_applied_file_is_refused() {
    isolated(
        "tests::sh7_an_oversized_applied_file_is_refused",
        crate::tests::sh7_gateway_marks::sh7_an_oversized_applied_file_is_refused_phase,
    );
}

#[test]
fn sh7_a_hostile_applied_file_names_nothing() {
    isolated(
        "tests::sh7_a_hostile_applied_file_names_nothing",
        crate::tests::sh7_gateway_marks::sh7_a_hostile_applied_file_names_nothing_phase,
    );
}

#[test]
fn sh7_serves_goes_with_its_instance() {
    isolated(
        "tests::sh7_serves_goes_with_its_instance",
        crate::tests::sh7_gateway_marks::sh7_serves_goes_with_its_instance_phase,
    );
}

#[test]
fn sh7_a_star_key_the_section_sets_again_does_not_count() {
    isolated(
        "tests::sh7_a_star_key_the_section_sets_again_does_not_count",
        crate::tests::sh7_gateway_marks::sh7_a_star_key_the_section_sets_again_does_not_count_phase,
    );
}

#[test]
fn sh7_the_port_bind_and_hostname_are_not_in_the_settings() {
    isolated(
        "tests::sh7_the_port_bind_and_hostname_are_not_in_the_settings",
        crate::tests::sh7_gateway_marks::sh7_the_port_bind_and_hostname_are_not_in_the_settings_phase,
    );
}

#[test]
fn sh7_a_waiting_strata_instance_keeps_what_was_launched() {
    isolated(
        "tests::sh7_a_waiting_strata_instance_keeps_what_was_launched",
        crate::tests::sh7_gateway_marks::sh7_a_waiting_strata_instance_keeps_what_was_launched_phase,
    );
}

#[test]
fn sh7_a_strata_instance_launched_before_the_upgrade() {
    isolated(
        "tests::sh7_a_strata_instance_launched_before_the_upgrade",
        crate::tests::sh7_gateway_marks::sh7_a_strata_instance_launched_before_the_upgrade_phase,
    );
}

#[test]
fn sh11a_the_line_holds_what_applied_holds() {
    isolated(
        "tests::sh11a_the_line_holds_what_applied_holds",
        crate::tests::sh11a_launch_line::sh11a_the_line_holds_what_applied_holds_phase,
    );
}

#[test]
fn sh11a_a_strata_launch_says_its_line() {
    isolated(
        "tests::sh11a_a_strata_launch_says_its_line",
        crate::tests::sh11a_launch_line::sh11a_a_strata_launch_says_its_line_phase,
    );
}

#[test]
fn sh11a_a_pair_that_moved_gives_no_models() {
    isolated(
        "tests::sh11a_a_pair_that_moved_gives_no_models",
        crate::tests::sh11a_launch_line::sh11a_a_pair_that_moved_gives_no_models_phase,
    );
}

#[test]
fn sh11a_an_unwritable_applied_still_gives_the_line() {
    isolated(
        "tests::sh11a_an_unwritable_applied_still_gives_the_line",
        crate::tests::sh11a_launch_line::sh11a_an_unwritable_applied_still_gives_the_line_phase,
    );
}

#[test]
fn ow5_the_line_of_a_file_says_when() {
    isolated(
        "tests::ow5_the_line_of_a_file_says_when",
        crate::tests::sh11a_launch_line::ow5_the_line_of_a_file_says_when_phase,
    );
}

#[test]
fn st1_a_strata_line_of_a_file_says_when() {
    isolated(
        "tests::st1_a_strata_line_of_a_file_says_when",
        crate::tests::sh11a_launch_line::st1_a_strata_line_of_a_file_says_when_phase,
    );
}

#[test]
fn sh11a_the_line_is_printed_before_the_engine_runs() {
    crate::tests::sh11a_launch_line::sh11a_the_line_is_printed_before_the_engine_runs();
}

#[test]
fn sh11a_a_failed_print_still_writes_applied() {
    isolated(
        "tests::sh11a_a_failed_print_still_writes_applied",
        crate::tests::sh11a_launch_line::sh11a_a_failed_print_still_writes_applied_phase,
    );
}
