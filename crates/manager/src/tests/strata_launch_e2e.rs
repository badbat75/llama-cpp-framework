//! S6b.8 (`ARCHITECTURE.md`, "S6 decisions" 2 and 4): the `Command` the Strata launch builds runs
//! the fake `bin/strata`, and the server it names answers `GET /health` with `loaded: true`, read
//! `Ready` by `strata_health_of`. The data root is redirected, so this runs as an isolated phase.
//! The binary-level pins (argv, run config, log move, refusals) are in `crates/manager/tests/`.
//!
//! SA1 (`ARCHITECTURE.md`, "Strata as the second engine", (10)): the launch records in `applied`
//! the digest of its render and the address it passes (`--host`, `--port`), beside it in the
//! instance's state folder; a refused launch writes none; removing the stopped instance removes it.

use crate::manager::service::fakes::{FakeAuthority, FakeResolver, FakeService};
use crate::manager::service::{applied_file, Caller, Manager, UnitState};
use crate::manager::{strata_health_of, strata_instance_launch, Health};
use sha2::{Digest as _, Sha256};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::sync::Mutex;
use std::time::Duration;

/// A script written and run in this process holds the lock from its write to its run (ETXTBSY).
static EXEC_LOCK: Mutex<()> = Mutex::new(());

/// The reply of a ready server: `GET /health` answers 200 with `loaded: true`.
const READY: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 32\r\n\
Connection: close\r\n\r\n{\"status\": \"ok\", \"loaded\": true}";

/// The Strata profiles of the fixture: instance profile `sp` with one Shadow `swift-27b`.
const PROFILES: &str =
    "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\ndisplay-name = Swift 27B\n\
gpu = 0,1\nlayer-split = 22\nprefill = 2048\nmax-context = 262144\nkv = int8\n";

/// The record of instance `default` bound to `bind` on `port`.
fn record(bind: &str, port: u16) -> String {
    format!("[default]\nInstanceProfile = sp\nPort = {port}\nBind = {bind}\n")
}

/// The fixture under `root`: the record `record_text`, the profiles `profiles`, the server
/// profile, the pool, the model files and the installed backend with its fake `bin/strata`.
fn seed(root: &std::path::Path, record_text: &str, profiles: &str) {
    let config = root.join("strata-config");
    std::fs::create_dir_all(&config).expect("config folder");
    std::fs::write(config.join("instances.ini"), record_text).expect("record");
    std::fs::write(config.join("instance-profiles.ini"), profiles).expect("profiles");
    std::fs::write(
        config.join("server@srv.ini"),
        "[Server]\nName = Swift\nBackend = hip\nParallel = 2\n",
    )
    .expect("server profile");
    std::fs::write(
        config.join("models.ini"),
        format!(
            "[swift]\npack = {0}/models/swift/pack\nnative = {0}/models/swift/swift.gguf\n\
arch = qwen4exp_q4_lite\nshape = default\n",
            root.display()
        ),
    )
    .expect("pool");
    std::fs::create_dir_all(root.join("models").join("swift").join("pack")).expect("pack");
    std::fs::write(root.join("models").join("swift").join("swift.gguf"), "").expect("gguf");
    let hip = root.join("opt-strata").join("hip");
    std::fs::create_dir_all(hip.join("bin")).expect("bin folder");
    let fake = hip.join("bin").join("strata");
    std::fs::write(&fake, "#!/bin/sh\nexit 0\n").expect("fake bin/strata");
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).expect("mode");
    std::fs::create_dir_all(hip.join("engine")).expect("engine folder");
    std::fs::write(hip.join("engine").join("strata"), "").expect("engine");
    std::fs::create_dir_all(hip.join("terminal").join("0.1.80")).expect("terminal");
    // A second seed under the same root (SA1.4) finds the link of the first.
    let _ = std::fs::remove_file(hip.join("terminal").join("current"));
    std::os::unix::fs::symlink("0.1.80", hip.join("terminal").join("current")).expect("current");
    std::fs::create_dir_all(
        hip.join("shapes")
            .join("q4_lite")
            .join("engine")
            .join("0.1.80-linux-x86_64-hip-framework"),
    )
    .expect("shape engine folder");
}

/// The value of `flag` on the launch's argv (`--host`, `--port`).
fn argv_value(cmd: &std::process::Command, flag: &str) -> String {
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let at = args
        .iter()
        .position(|a| a == flag)
        .unwrap_or_else(|| panic!("{flag} is on the argv: {args:?}"));
    args.get(at + 1)
        .cloned()
        .unwrap_or_else(|| panic!("{flag} has a value: {args:?}"))
}

/// The lines of instance `default`'s `applied` file, trimmed.
fn applied_lines() -> Vec<String> {
    let file = applied_file("default").expect("a valid id");
    std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("{}: {e}", file.display()))
        .lines()
        .map(|l| l.trim().to_string())
        .collect()
}

/// The lowercase hex SHA-256 of the file at `path`.
fn sha256_hex(path: &std::path::Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// S6b.8: the launch's command runs the server and the server reads `Ready`.
pub(crate) fn s6b_8_the_launch_command_runs_and_the_server_reads_ready() {
    let _lock = EXEC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let root = dir.path();

    // The server's port: a loopback listener of this test answers the one request.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listener");
    let port = listener.local_addr().expect("address").port();
    let server = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(READY.as_bytes());
        }
    });

    // The record is bound to the listener's port.
    seed(root, &record("localhost", port), PROFILES);

    let (_exe, mut cmd) = strata_instance_launch("default").expect("the Strata launch");
    let status = cmd.status().expect("the launch command runs");
    assert!(status.success(), "the fake bin/strata exits 0: {status}");
    let read = strata_health_of("127.0.0.1", port, Duration::from_secs(5));
    assert!(matches!(read, Health::Ready), "the server reads ready");
    server.join().expect("listener thread");
}

/// SA1.1: the launch leaves `applied` with three lines: the SHA-256 of `run@default.json`, then
/// the `--host` and the `--port` its argv passes.
pub(crate) fn sa1_1_the_launch_records_its_digest_and_the_address_it_passes_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23630), PROFILES);

    let (_exe, cmd) = strata_instance_launch("default").expect("the Strata launch");
    let lines = applied_lines();
    assert_eq!(
        lines.len(),
        3,
        "SA1.1: applied holds three lines: {lines:?}"
    );
    assert_eq!(
        lines[0].len(),
        64,
        "SD1: line 1 is a SHA-256 in hex: {lines:?}"
    );
    assert!(
        lines[0]
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
        "SD1: line 1 is lowercase hex: {lines:?}"
    );
    assert_ne!(
        lines[0],
        sha256_hex(&crate::paths::strata_run_config("default")),
        "SD1: line 1 is the digest of the inputs, no longer the SHA-256 of the render (SA1.1 superseded)"
    );
    assert_eq!(
        lines[1],
        argv_value(&cmd, "--host"),
        "SA1.1: line 2 is the host the argv passes"
    );
    assert_eq!(
        lines[2],
        argv_value(&cmd, "--port"),
        "SA1.1: line 3 is the port the argv passes"
    );
    assert_eq!(lines[2], "23630", "SA1.1: the port is the record's");
}

/// SA1.2: `Bind = all` writes the wildcard on line 2, the host the argv passes.
pub(crate) fn sa1_2_a_bind_all_record_writes_the_wildcard_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("all", 23631), PROFILES);

    let (_exe, cmd) = strata_instance_launch("default").expect("the Strata launch");
    let lines = applied_lines();
    assert_eq!(
        lines.len(),
        3,
        "SA1.2: applied holds three lines: {lines:?}"
    );
    assert_eq!(
        lines[1],
        argv_value(&cmd, "--host"),
        "SA1.2: line 2 is the host the argv passes"
    );
    let host: std::net::IpAddr = lines[1]
        .parse()
        .unwrap_or_else(|e| panic!("SA1.2: line 2 is an address: {e}"));
    assert!(
        host.is_unspecified(),
        "SA1.2: Bind = all writes the wildcard on line 2: {host}"
    );
}

/// SA1.3 (failure): an `applied` that cannot be written (a directory in its place) does not stop
/// the launch: it still returns the `Command`. A day-one green guard: nothing is written today.
pub(crate) fn sa1_3_an_unwritable_applied_still_returns_the_command_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23632), PROFILES);
    let file = applied_file("default").expect("a valid id");
    std::fs::create_dir_all(&file).expect("a directory in applied's place");

    let launched = strata_instance_launch("default");
    assert!(
        launched.is_ok(),
        "SA1.3: an applied that cannot be written does not refuse the launch: {:?}",
        launched.err()
    );
    assert!(
        file.is_dir(),
        "SA1.3: the directory in applied's place is left as it was"
    );
}

/// SA1.4 (failure): a refused launch writes no `applied`. The control of the same phase: once the
/// second Shadow is taken away the launch succeeds and writes it, so the refusal is the cause.
pub(crate) fn sa1_4_a_refused_launch_writes_no_applied_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let two_shadows = format!("{PROFILES}\n[sp/other]\nsame-as = swift\n");
    seed(dir.path(), &record("localhost", 23633), &two_shadows);

    let refused = strata_instance_launch("default");
    assert!(
        refused.is_err(),
        "SA1.4: two switched-on Shadows refuse the launch"
    );
    let file = applied_file("default").expect("a valid id");
    assert!(
        !file.exists(),
        "SA1.4: a refused launch writes no applied record"
    );

    seed(dir.path(), &record("localhost", 23633), PROFILES);
    let launched = strata_instance_launch("default");
    assert!(
        launched.is_ok(),
        "SA1.4 control: one Shadow launches: {:?}",
        launched.err()
    );
    assert!(
        file.is_file(),
        "SA1.4 control: the launch that goes on writes applied"
    );
}

/// SA1.5: removing a stopped Strata instance removes its `applied` with the record's section.
pub(crate) fn sa1_5_removing_a_stopped_strata_instance_removes_its_applied_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23634), PROFILES);
    let file = applied_file("default").expect("a valid id");
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("the state folder");
    std::fs::write(&file, "0123abcd\n127.0.0.1\n23634\n").expect("applied");

    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    let mgr = Manager::new(service, FakeAuthority::new(true), FakeResolver::lan());
    mgr.remove_instance(&Caller(":1.42".into()), "default")
        .expect("the stopped instance is removed");
    assert!(
        !file.exists(),
        "SA1.5: removing the instance removes its applied record"
    );
}

/// The stopped Strata instance `default` under a redirected root, removed through the manager.
fn remove_stopped_default(
    root: &std::path::Path,
) -> Result<(), crate::manager::service::ManagerError> {
    seed(root, &record("localhost", 23635), PROFILES);
    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    let mgr = Manager::new(service, FakeAuthority::new(true), FakeResolver::lan());
    mgr.remove_instance(&Caller(":1.42".into()), "default")
}

/// SX1.1: removing a stopped Strata instance removes its whole state folder (the learnt
/// `expert-profile.bin`, `strata/`, the log, `applied`).
pub(crate) fn sx1_1_removing_a_stopped_strata_instance_removes_its_state_folder_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let state = crate::paths::instance_state_dir().join("default");
    std::fs::create_dir_all(state.join("strata").join("cache")).expect("nested folder");
    std::fs::write(state.join("expert-profile.bin"), "learnt").expect("profile");
    std::fs::write(state.join("strata").join("cache").join("x.bin"), "x").expect("nested");
    std::fs::write(state.join("strata.log"), "log").expect("log");
    std::fs::write(state.join("applied"), "0123abcd\n127.0.0.1\n23635\n").expect("applied");

    remove_stopped_default(dir.path()).expect("the stopped instance is removed");
    assert!(
        !state.exists(),
        "SX1.1: the state folder of the removed instance is gone"
    );
}

/// SX1.2: another instance's state folder stays.
pub(crate) fn sx1_2_removing_an_instance_keeps_another_instances_state_folder_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let root = crate::paths::instance_state_dir();
    let mine = root.join("default");
    let other = root.join("0123abcd");
    for folder in [&mine, &other] {
        std::fs::create_dir_all(folder).expect("state folder");
        std::fs::write(folder.join("expert-profile.bin"), "learnt").expect("profile");
    }

    remove_stopped_default(dir.path()).expect("the stopped instance is removed");
    assert!(
        !mine.exists(),
        "SX1.2 control: the removed instance's folder is gone"
    );
    assert!(
        other.join("expert-profile.bin").is_file(),
        "SX1.2: another instance's state folder stays"
    );
}

/// SX1.3: a state folder that is a symlink to a directory elsewhere is not followed.
pub(crate) fn sx1_3_a_symlinked_state_folder_is_not_followed_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(outside.join("sub")).expect("outside");
    std::fs::write(outside.join("keep.txt"), "k").expect("file");
    std::fs::write(outside.join("sub").join("deep.txt"), "d").expect("nested file");
    let root = crate::paths::instance_state_dir();
    std::fs::create_dir_all(&root).expect("state root");
    std::os::unix::fs::symlink(&outside, root.join("default")).expect("link");

    let removed = remove_stopped_default(dir.path());
    assert!(removed.is_ok(), "SX1.3: the removal goes on: {removed:?}");
    assert!(
        outside.join("keep.txt").is_file() && outside.join("sub").join("deep.txt").is_file(),
        "SX1.3: the link's target keeps its files"
    );
    assert!(
        std::fs::symlink_metadata(root.join("default")).is_err(),
        "SX1.3: the link itself goes with the instance"
    );
}

/// SX1.4: a missing state folder is no error.
pub(crate) fn sx1_4_a_missing_state_folder_is_no_error_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let state = crate::paths::instance_state_dir().join("default");
    assert!(!state.exists(), "the fixture has no state folder");
    let removed = remove_stopped_default(dir.path());
    assert!(
        removed.is_ok(),
        "SX1.4: no state folder, no error: {removed:?}"
    );
}

/// The stopped llama.cpp instance `default` of the redirected root, its server profile `own`
/// (`profile_ini`), removed through the manager.
fn remove_stopped_llama(profile_ini: &str) -> Result<(), crate::manager::service::ManagerError> {
    let config = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&config).expect("engine config dir");
    std::fs::write(
        config.join("instances.ini"),
        "[default]\nServerProfile = own\nPort = 8581\n",
    )
    .expect("record");
    std::fs::write(config.join("server@own.ini"), profile_ini).expect("server profile");
    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    let mgr = Manager::new(service, FakeAuthority::new(true), FakeResolver::lan());
    mgr.remove_instance(&Caller(":1.42".into()), "default")
}

/// SX1.5: removing a stopped llama.cpp instance removes its `state/<id>` too, the slot files in it.
pub(crate) fn sx1_5_removing_a_stopped_llama_instance_removes_its_state_folder_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let state = crate::paths::instance_state_dir().join("default");
    std::fs::create_dir_all(&state).expect("state folder");
    std::fs::write(state.join("slot0.llamastate"), "kv").expect("slot file");

    let removed = remove_stopped_llama("[Server]\nName = Own\n");
    assert!(
        removed.is_ok(),
        "SX1.5: the instance is removed: {removed:?}"
    );
    assert!(
        !state.exists(),
        "SX1.5: the llama.cpp instance's state folder is gone"
    );
}

/// SX1.6: a StateDir the server profile names elsewhere is never touched. The default folder
/// goes (the positive control), the profile's own survives.
pub(crate) fn sx1_6_a_profiles_own_state_dir_survives_the_removal_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let own = dir.path().join("users-own-folder");
    std::fs::create_dir_all(own.join("sub")).expect("own folder");
    std::fs::write(own.join("keep.llamastate"), "kv").expect("own file");
    std::fs::write(own.join("sub").join("deep"), "d").expect("own nested file");
    let state = crate::paths::instance_state_dir().join("default");
    std::fs::create_dir_all(&state).expect("state folder");
    std::fs::write(state.join("slot0.llamastate"), "kv").expect("slot file");

    let profile = format!("[Server]\nName = Own\nStateDir = {}\n", own.display());
    let removed = remove_stopped_llama(&profile);
    assert!(
        removed.is_ok(),
        "SX1.6: the instance is removed: {removed:?}"
    );
    assert!(
        !state.exists(),
        "SX1.6 control: the default state folder is gone"
    );
    assert!(
        own.join("keep.llamastate").is_file() && own.join("sub").join("deep").is_file(),
        "SX1.6: the profile's own StateDir keeps its files"
    );
}

/// SX1.7: a removal that cannot delete the state folder answers `Io` and keeps the record's
/// section. The failure is a nested folder the process may not write into, which a root process
/// is not stopped by: there the phase has nothing to pin and returns.
pub(crate) fn sx1_7_a_state_folder_that_cannot_be_deleted_keeps_the_record_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let state = crate::paths::instance_state_dir().join("default");
    let locked = state.join("locked");
    std::fs::create_dir_all(&locked).expect("nested folder");
    std::fs::write(locked.join("f"), "x").expect("nested file");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).expect("mode");
    let stopped_by_mode = std::fs::write(locked.join("probe"), "x").is_err();
    let removed = remove_stopped_llama("[Server]\nName = Own\n");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).expect("mode back");
    if !stopped_by_mode {
        return;
    }
    assert!(
        matches!(removed, Err(crate::manager::service::ManagerError::Io(_))),
        "SX1.7: an undeletable state folder answers Io: {removed:?}"
    );
    let record = std::fs::read_to_string(crate::paths::engine_config_dir().join("instances.ini"))
        .expect("record");
    assert!(
        record.contains("[default]"),
        "SX1.7: the record's section stays: {record}"
    );
}

/// SX1.8: a running instance is refused and its state folder is kept.
pub(crate) fn sx1_8_a_running_instances_state_folder_is_kept_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let state = crate::paths::instance_state_dir().join("default");
    std::fs::create_dir_all(&state).expect("state folder");
    std::fs::write(state.join("slot0.llamastate"), "kv").expect("slot file");
    let config = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&config).expect("engine config dir");
    std::fs::write(
        config.join("instances.ini"),
        "[default]\nServerProfile = own\nPort = 8581\n",
    )
    .expect("record");
    let mut service = FakeService::new();
    service.state = UnitState::Active;
    let mgr = Manager::new(service, FakeAuthority::new(true), FakeResolver::lan());
    let refused = mgr.remove_instance(&Caller(":1.42".into()), "default");
    assert!(
        refused.is_err(),
        "SX1.8: a running instance is not removed: {refused:?}"
    );
    assert!(
        state.join("slot0.llamastate").is_file(),
        "SX1.8: its state folder is kept"
    );
}

/// SD2 (the Strata row reads the drift; `ARCHITECTURE.md`, "Strata as the second engine", (10) and decision 3 of the S6d list: a
/// drift read for Strata compares the digest `applied` holds on line 1 with its inputs): after a
/// launch, the Strata row of `instances()` reads `pending_restart` false while the inputs are the
/// ones the launch rendered, and true once a Shadow key the render carries has moved.
pub(crate) fn sd2_a_strata_row_reads_pending_restart_when_its_inputs_moved_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23640), PROFILES);
    let (_exe, _cmd) = strata_instance_launch("default").expect("the Strata launch");

    let mgr = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    );
    let pending = |mgr: &Manager<FakeService, FakeAuthority, FakeResolver>| {
        mgr.instances()
            .into_iter()
            .find(|row| row.id == "default" && row.engine == "strata")
            .map(|row| row.pending_restart)
            .expect("SD1: the Strata row is listed")
    };
    assert!(
        !pending(&mgr),
        "SD1 control: the inputs are the launched ones, so no restart is pending"
    );

    let moved = PROFILES.replace("prefill = 2048", "prefill = 4096");
    assert_ne!(moved, PROFILES, "SD1: the fixture moved a render key");
    std::fs::write(
        dir.path()
            .join("strata-config")
            .join("instance-profiles.ini"),
        moved,
    )
    .expect("the moved profile");
    assert!(
        pending(&mgr),
        "SD1: a Shadow key the render carries moved after the launch, so the row reads pending restart"
    );
}

/// Whether the Strata row of instance `default` reads `pending_restart`.
fn strata_row_pending() -> bool {
    let mgr = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    );
    mgr.instances()
        .into_iter()
        .find(|row| row.id == "default" && row.engine == "strata")
        .map(|row| row.pending_restart)
        .expect("SD2: the Strata row is listed")
}

/// SD2: an instance that never launched has no `applied`; its row reads pending restart, as
/// llama.cpp's rule does for a readable pair with no record.
pub(crate) fn sd2_a_strata_row_with_no_applied_reads_pending_restart_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23641), PROFILES);
    assert!(
        !applied_file("default").expect("a valid id").exists(),
        "SD2 control: the instance never launched, so it has no applied"
    );
    assert!(
        strata_row_pending(),
        "SD2: no applied reads pending restart"
    );
}

/// SD2: the engine writes `expert-profile.bin` after the launch; that is no input, so no drift.
pub(crate) fn sd2_a_learnt_expert_profile_appearing_after_the_launch_is_no_drift_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23642), PROFILES);
    let (_exe, _cmd) = strata_instance_launch("default").expect("the Strata launch");
    assert!(!strata_row_pending(), "SD2 control: nothing moved yet");
    let state = crate::paths::instance_state_dir().join("default");
    std::fs::create_dir_all(&state).expect("state folder");
    std::fs::write(state.join("expert-profile.bin"), b"learnt").expect("learnt file");
    assert!(
        !strata_row_pending(),
        "SD2: a learnt expert-profile.bin is not drift"
    );
}

/// SD2: a gather miss (the backend is no longer installed) answers no drift, not pending.
pub(crate) fn sd2_a_strata_row_whose_backend_is_not_installed_reads_no_drift_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23643), PROFILES);
    let (_exe, _cmd) = strata_instance_launch("default").expect("the Strata launch");
    assert!(
        !strata_row_pending(),
        "SD2 control: the backend is installed"
    );
    std::fs::remove_dir_all(dir.path().join("opt-strata").join("hip")).expect("uninstall");
    assert!(
        !strata_row_pending(),
        "SD2: a backend that is not installed is a gather miss, so no drift"
    );
}

/// SD2 hardening (both engines read `applied` without following a link): a Strata `applied` that
/// is a symbolic link to a file holding the right digest is not read, so the row reads pending.
pub(crate) fn sd2_a_symlinked_applied_reads_pending_restart_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23644), PROFILES);
    let (_exe, _cmd) = strata_instance_launch("default").expect("the Strata launch");
    assert!(
        !strata_row_pending(),
        "SD2 control: the launched file reads no drift"
    );
    let file = applied_file("default").expect("a valid id");
    let target = dir.path().join("elsewhere");
    std::fs::copy(&file, &target).expect("the right digest, elsewhere");
    std::fs::remove_file(&file).expect("remove applied");
    std::os::unix::fs::symlink(&target, &file).expect("applied as a link");
    assert!(
        strata_row_pending(),
        "SD2: a symlinked applied is not read, so it reads as no record: pending"
    );
}

/// SD2: `Bind = all` launched and unchanged reads no drift (the read resolves the host as the
/// launch does).
pub(crate) fn sd2_a_bind_all_instance_unchanged_reads_no_drift_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("all", 23645), PROFILES);
    let (_exe, cmd) = strata_instance_launch("default").expect("the Strata launch");
    let host: std::net::IpAddr = argv_value(&cmd, "--host").parse().expect("an address");
    assert!(
        host.is_unspecified(),
        "SD2 control: the launch passed the wildcard: {host}"
    );
    assert!(
        !strata_row_pending(),
        "SD2: Bind = all, launched and unchanged, reads no drift"
    );
}

/// The manager of the SD3 phases: the bff's account vouching for `alice`, every unit Active.
fn sd3_save(file: &str, new: &str, old: &str) -> Vec<String> {
    use crate::manager::service::{Principal, Requester};
    let caller = Caller(":1.9".into());
    let alice = Requester {
        caller: caller.clone(),
        principal: Some(Principal("alice".into())),
    };
    let mgr = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&caller),
        FakeResolver::lan(),
    )
    .with_group(crate::manager::service::fakes::FakeGroup::new())
    .with_passwords(crate::manager::service::fakes::FakePasswords::new());
    mgr.write_file_if(&alice, file, new, old)
        .unwrap_or_else(|e| panic!("SD3: the save lands: {e:?}"))
        .running
}

const SD3_SERVER: &str = "[Server]\nName = Swift\nBackend = hip\nParallel = 2\n";

/// SD3.1: a `Tags`-only save of the server profile of an Active, launched instance is a write the
/// engine never sees: no running row. The second save, a `Parallel` move, is the positive control.
pub(crate) fn sd3_1_a_tags_only_server_save_lists_no_running_instance_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23650), PROFILES);
    let (_exe, _cmd) = strata_instance_launch("default").expect("the Strata launch");
    let tagged = format!("{SD3_SERVER}Tags = fast\n");
    let running = sd3_save("strata/server@srv.ini", &tagged, SD3_SERVER);
    assert!(
        running.is_empty(),
        "SD3: a Tags-only save moves no input, so no restart is offered: {running:?}"
    );
    let moved = tagged.replace("Parallel = 2", "Parallel = 3");
    let running = sd3_save("strata/server@srv.ini", &moved, &tagged);
    assert_eq!(
        running,
        vec!["default".to_string()],
        "SD3 control: a Parallel move after the launch is offered"
    );
}

/// SD3.2: a pool save that moves an input of the Shadow's model profile lists the Active,
/// launched instance. A day-one green guard: today's rule also lists it.
pub(crate) fn sd3_2_a_save_that_moves_an_input_lists_the_running_instance_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23651), PROFILES);
    let (_exe, _cmd) = strata_instance_launch("default").expect("the Strata launch");
    let pool_file = dir.path().join("strata-config").join("models.ini");
    let old = std::fs::read_to_string(&pool_file).expect("pool");
    let new = format!("{old}temperature = 0.9\n");
    let running = sd3_save("strata/models.ini", &new, &old);
    assert_eq!(
        running,
        vec!["default".to_string()],
        "SD3: a model profile key the render carries moved after the launch"
    );
}

/// SD3.3: an Active instance with no `applied` (the engine started outside the launch) is not
/// offered a restart by a save: a record is required, as llama.cpp's `pair_moved` requires one.
pub(crate) fn sd3_3_an_active_instance_with_no_applied_is_not_listed_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23652), PROFILES);
    assert!(
        !applied_file("default").expect("a valid id").exists(),
        "SD3 control: the instance never recorded a launch"
    );
    let moved = SD3_SERVER.replace("Parallel = 2", "Parallel = 3");
    let running = sd3_save("strata/server@srv.ini", &moved, SD3_SERVER);
    assert!(
        running.is_empty(),
        "SD3: no applied means no write moved the instance: {running:?}"
    );
}

/// PR1 (decision PR): a stopped Strata instance whose inputs moved reads no pending restart in
/// `instances()`; the same instance Active reads it.
pub(crate) fn pr1_a_stopped_strata_instance_reads_no_pending_restart_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23660), PROFILES);
    let (_exe, _cmd) = strata_instance_launch("default").expect("the Strata launch");
    let moved = PROFILES.replace("prefill = 2048", "prefill = 4096");
    std::fs::write(
        dir.path()
            .join("strata-config")
            .join("instance-profiles.ini"),
        moved,
    )
    .expect("the moved profile");
    let row_with = |service: FakeService| {
        Manager::new(service, FakeAuthority::new(true), FakeResolver::lan())
            .instances()
            .into_iter()
            .find(|row| row.id == "default" && row.engine == "strata")
            .map(|row| row.pending_restart)
            .expect("PR1: the Strata row is listed")
    };
    assert!(
        row_with(FakeService::new()),
        "PR1 control: the Active instance whose inputs moved reads pending restart"
    );
    let mut stopped = FakeService::new();
    stopped.state = UnitState::Inactive;
    assert!(
        !row_with(stopped),
        "PR1: a stopped Strata instance whose inputs moved reads no pending restart"
    );
}

/// NB3: the Strata launch reads the model profile through the view: the record's sampling keys
/// reach `run@<id>.json`'s `sampling` object.
pub(crate) fn nb3_the_run_config_carries_the_records_sampling_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23632), PROFILES);
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    std::fs::write(
        crate::paths::model_profiles_ini(),
        "[swift]\ntemperature = 0.3\ntop-k = 20\n",
    )
    .expect("the record");
    strata_instance_launch("default").expect("the Strata launch");
    let render = std::fs::read_to_string(crate::paths::strata_run_config("default"))
        .expect("the run config");
    let json: serde_json::Value = serde_json::from_str(&render).expect("JSON");
    assert_eq!(json["sampling"]["temperature"], 0.3, "{render}");
    assert_eq!(json["sampling"]["top_k"], 20, "{render}");
}

/// NM precondition (kpack, ARCHITECTURE.md "The shape engines", option (c)): the Strata launch's
/// `Command` exports `ROCM_KPACK_PATH` naming the installed backend's kpack archives under the
/// install root. The exact archive subfolder and list format are an open fact NM5's start confirms,
/// so the pin is that the variable is set and names the backend's install folder.
pub(crate) fn nm_kpack_launch_exports_the_archive_path_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23670), PROFILES);
    let hip = crate::paths::strata_install_dir()
        .expect("the install root")
        .join("hip");
    std::fs::create_dir_all(hip.join(".kpack")).expect("kpack folder");

    let (_exe, cmd) = strata_instance_launch("default").expect("the Strata launch");
    let mut kpack: Option<String> = None;
    for (key, val) in cmd.get_envs() {
        if key.to_str() == Some("ROCM_KPACK_PATH") {
            kpack = val.map(|v| v.to_string_lossy().into_owned());
        }
    }
    let value = kpack.unwrap_or_else(|| {
        panic!("NM kpack: the launch exports ROCM_KPACK_PATH");
    });
    assert!(
        value.contains(&hip.display().to_string()),
        "NM kpack: the value names the backend's archive folder under {}: {value}",
        hip.display()
    );
}

/// The two variables by which the manager's own environment chooses the R9700 path.
const R9700_VARS: [&str; 2] = ["STRATA_R9700_Q4", "STRATA_R9700_Q4_EXACT"];

/// What the launch of `default` puts on its `Command` for `STRATA_R9700_Q4_EXACT`: `None` when it
/// does not touch the variable, else the value set (`None` inside for a removal).
fn launched_r9700_exact() -> Option<Option<String>> {
    let (_exe, cmd) = strata_instance_launch("default").expect("the Strata launch");
    let entry = cmd
        .get_envs()
        .find(|(key, _)| key.to_str() == Some("STRATA_R9700_Q4_EXACT"))
        .map(|(_, val)| val.map(|v| v.to_string_lossy().into_owned()));
    entry
}

/// R9700: a `hip` launch exports `STRATA_R9700_Q4_EXACT=1`. Runs as an isolated phase, so the
/// environment it changes is its own process's.
pub(crate) fn r9700_a_hip_launch_exports_the_exact_path_phase() {
    for var in R9700_VARS {
        std::env::remove_var(var);
    }
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23671), PROFILES);
    assert_eq!(
        launched_r9700_exact(),
        Some(Some("1".to_string())),
        "R9700: the hip launch exports STRATA_R9700_Q4_EXACT=1"
    );
}

/// R9700: either variable in the manager's own environment (a unit drop-in), whatever its value,
/// leaves the command's `STRATA_R9700_Q4_EXACT` untouched, so the inherited choice wins.
pub(crate) fn r9700_the_managers_own_choice_is_left_alone_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed(dir.path(), &record("localhost", 23672), PROFILES);
    for chosen in R9700_VARS {
        for var in R9700_VARS {
            std::env::remove_var(var);
        }
        std::env::set_var(chosen, "0");
        assert_eq!(
            launched_r9700_exact(),
            None,
            "R9700: with {chosen} set the launch leaves STRATA_R9700_Q4_EXACT alone"
        );
    }
}

/// R9700: a `cuda` launch does not get the variable.
pub(crate) fn r9700_a_cuda_launch_does_not_get_the_exact_path_phase() {
    for var in R9700_VARS {
        std::env::remove_var(var);
    }
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let root = dir.path();
    seed(root, &record("localhost", 23673), PROFILES);
    // The same installed backend and server profile, as `cuda`.
    let install = root.join("opt-strata");
    std::fs::rename(install.join("hip"), install.join("cuda")).expect("cuda backend");
    std::fs::write(
        root.join("strata-config").join("server@srv.ini"),
        "[Server]\nName = Swift\nBackend = cuda\nParallel = 2\n",
    )
    .expect("server profile");
    assert_eq!(
        launched_r9700_exact(),
        None,
        "R9700: the cuda launch does not set STRATA_R9700_Q4_EXACT"
    );
}
