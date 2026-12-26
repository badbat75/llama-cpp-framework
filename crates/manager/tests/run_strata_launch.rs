//! S6b (`ARCHITECTURE.md`, "Strata as the second engine", "S6 decisions" 2 to 6): `pai-manager
//! run-instance strata <id>` renders the instance's run config into the runtime folder under the
//! data root, moves the previous engine log aside, and execs `<install>/<backend>/bin/strata serve`.
//!
//! The binary runs as a copy with a fake `bin/strata` (a shell script that records its argv and
//! exits 0), so the exec returns and the argv is read from the file the script wrote. Every run
//! has its own data root (`PRIVATE_AI_DATA_ROOT`, set on the child only). The tests share one
//! process-wide lock from the writes until the run ends (ETXTBSY), as `run_instance_hf.rs` does.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Serializes the sandboxes: see the module comment.
static SERIAL: Mutex<()> = Mutex::new(());

/// The instance's server profile, as the record names it through its instance profile.
const SERVER: &str = "[Server]\nName = Swift\nBackend = hip\nParallel = 2\n";

/// The record of instance `default`: the instance profile `sp`, port 8580, bound to localhost.
const RECORD: &str = "[default]\nInstanceProfile = sp\nPort = 8580\nBind = localhost\n";

/// The instance profile `sp`: its server profile, and one Shadow of the model `swift`.
const PROFILES: &str = "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\n\
display-name = Swift 27B\ngpu = 0,1\nlayer-split = 22\nprefill = 2048\nmax-context = 262144\nkv = int8\n";

/// The model profile pool: `swift`, its files under the data root's models folder.
fn pool(root: &Path) -> String {
    format!(
        "[swift]\npack = {0}/models/swift/pack\nnative = {0}/models/swift/swift.gguf\n\
arch = qwen4exp_q4_lite\nshape = default\n",
        root.display()
    )
}

struct Sandbox {
    _dir: tempfile::TempDir,
    /// The data root the child runs under.
    root: PathBuf,
    /// The copy of `pai-manager`, beside which the run is started.
    bin: PathBuf,
    /// Where the fake `bin/strata` writes its argv.
    argv: PathBuf,
    /// Held until the sandbox is dropped, after the run has ended.
    _serial: MutexGuard<'static, ()>,
}

/// The data root of a sandbox with a complete Strata tree: the install, the config folder with
/// its record, profiles, server profile and pool, and the model files.
fn sandbox() -> Sandbox {
    use std::os::unix::fs::PermissionsExt;
    let serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("root");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("bin dir");
    std::fs::copy(env!("CARGO_BIN_EXE_pai-manager"), bin.join("pai-manager")).expect("copy");
    let argv = dir.path().join("argv.txt");

    // The install: `<root>/opt-strata/hip/{bin/strata, engine/strata, terminal/current, shapes/}`.
    let hip = root.join("opt-strata").join("hip");
    std::fs::create_dir_all(hip.join("bin")).expect("bin folder");
    let fake = hip.join("bin").join("strata");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\nexit 0\n",
            argv.display()
        ),
    )
    .expect("fake bin/strata");
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).expect("mode");
    std::fs::create_dir_all(hip.join("engine")).expect("engine folder");
    std::fs::write(hip.join("engine").join("strata"), "").expect("engine");
    std::fs::create_dir_all(hip.join("terminal").join("0.1.80")).expect("terminal");
    std::os::unix::fs::symlink("0.1.80", hip.join("terminal").join("current")).expect("current");
    std::fs::create_dir_all(
        hip.join("shapes")
            .join("q4_lite")
            .join("engine")
            .join("0.1.80-linux-x86_64-hip-framework"),
    )
    .expect("shape engine folder");

    // The models: the pool's files, under the models folder.
    std::fs::create_dir_all(root.join("models").join("swift").join("pack")).expect("pack");
    std::fs::write(root.join("models").join("swift").join("swift.gguf"), "").expect("gguf");

    // The config folder: the record, the profiles, the server profile and the pool.
    let config = root.join("strata-config");
    std::fs::create_dir_all(&config).expect("config folder");
    std::fs::write(config.join("instances.ini"), RECORD).expect("instances.ini");
    std::fs::write(config.join("instance-profiles.ini"), PROFILES).expect("profiles");
    std::fs::write(config.join("server@srv.ini"), SERVER).expect("server profile");
    std::fs::write(config.join("models.ini"), pool(&root)).expect("models.ini");

    Sandbox {
        _dir: dir,
        root,
        bin,
        argv,
        _serial: serial,
    }
}

/// `pai-manager run-instance strata default` under the sandbox, killed after a deadline.
fn run_strata(sb: &Sandbox) -> (Option<i32>, String) {
    let mut child = Command::new(sb.bin.join("pai-manager"))
        .args(["run-instance", "strata", "default"])
        .env("PRIVATE_AI_DATA_ROOT", &sb.root)
        .env("HOME", &sb.root)
        .env(
            "DBUS_SYSTEM_BUS_ADDRESS",
            format!("unix:path={}", sb.root.join("no-bus").display()),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn pai-manager");
    let deadline = Instant::now() + Duration::from_secs(60);
    while child.try_wait().expect("try_wait").is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("run-instance strata: still running after 60 s");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().expect("output");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The run config `run-instance` writes for instance `default`.
fn run_config(sb: &Sandbox) -> PathBuf {
    sb.root
        .join("strata-run")
        .join("default")
        .join("run@default.json")
}

/// The engine's log folder, `<root>/engine-state/default`.
fn state_dir(sb: &Sandbox) -> PathBuf {
    sb.root.join("engine-state").join("default")
}

/// S6b.1: the launch renders `run@default.json` into the runtime folder under the data root,
/// readable by its owner only (0600), and gets through to the exec.
#[test]
fn s6b_1_the_run_config_is_written_under_the_redirect_as_0600() {
    use std::os::unix::fs::PermissionsExt;
    let sb = sandbox();
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(0), "the launch reaches the exec: {stderr}");
    let file = run_config(&sb);
    assert!(file.is_file(), "the run config is at {}", file.display());
    let mode = std::fs::metadata(&file)
        .expect("metadata")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "the run config is 0600");
    let text = std::fs::read_to_string(&file).expect("run config");
    assert!(
        text.contains("8580"),
        "the run config names the record's port: {text}"
    );
}

/// S6b.2: the exec's argv is `serve --profile <run config> --host <h> --port <p> --offline
/// --shutdown-timeout <s>`, in that order, with no `--quiet`; the timeout is 30 when the server
/// profile leaves it unset, and the host is `127.0.0.1` for a record bound to `localhost`.
#[test]
fn s6b_2_the_exec_takes_serve_with_the_run_config_host_port_and_timeout_in_order() {
    let sb = sandbox();
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(0), "the launch reaches the exec: {stderr}");
    let argv = std::fs::read_to_string(&sb.argv).expect("the fake bin/strata wrote its argv");
    let got: Vec<&str> = argv.lines().collect();
    let profile = run_config(&sb).display().to_string();
    assert_eq!(
        got,
        [
            "serve",
            "--profile",
            profile.as_str(),
            "--host",
            "127.0.0.1",
            "--port",
            "8580",
            "--offline",
            "--shutdown-timeout",
            "30",
        ]
    );
}

/// S6b.3: a non-empty `strata.log` of the previous run is moved to `strata.previous.log` before
/// the exec, so the new run starts with no log of its own.
#[test]
fn s6b_3_a_non_empty_previous_log_is_moved_aside_before_the_exec() {
    let sb = sandbox();
    std::fs::create_dir_all(state_dir(&sb)).expect("state folder");
    std::fs::write(state_dir(&sb).join("strata.log"), "previous run\n").expect("log");
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(0), "the launch reaches the exec: {stderr}");
    assert_eq!(
        std::fs::read_to_string(state_dir(&sb).join("strata.previous.log")).expect("previous log"),
        "previous run\n"
    );
    assert!(!state_dir(&sb).join("strata.log").exists());
}

/// S6b.4: an empty `strata.log` is not moved: there is nothing to keep.
#[test]
fn s6b_4_an_empty_previous_log_is_not_moved() {
    let sb = sandbox();
    std::fs::create_dir_all(state_dir(&sb)).expect("state folder");
    std::fs::write(state_dir(&sb).join("strata.log"), "").expect("log");
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(0), "the launch reaches the exec: {stderr}");
    assert!(!state_dir(&sb).join("strata.previous.log").exists());
}

/// S6b.5: an instance with no record in Strata's `instances.ini` is `NoConfig`: the start
/// fails with the no-configuration line, writes no run config and execs nothing.
#[test]
fn s6b_5_an_instance_with_no_strata_record_is_refused_with_no_config() {
    let sb = sandbox();
    std::fs::write(
        sb.root.join("strata-config").join("instances.ini"),
        "[other]\nInstanceProfile = sp\nPort = 8580\nBind = localhost\n",
    )
    .expect("instances.ini");
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains("has no configuration"), "{stderr}");
    assert!(!run_config(&sb).exists(), "nothing is written");
    assert!(!sb.argv.exists(), "nothing is exec'd");
}

/// S6b.6: two Shadows switched on are refused before anything is written or exec'd: the
/// refusal is the one-model line.
#[test]
fn s6b_6_two_shadows_switched_on_are_refused_before_the_exec() {
    let sb = sandbox();
    let two =
        format!("{PROFILES}\n[sp/swift-b]\nsame-as = swift\ndisplay-name = Swift B\ngpu = 0\n");
    std::fs::write(
        sb.root.join("strata-config").join("instance-profiles.ini"),
        two,
    )
    .expect("profiles");
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains("serves one model"), "{stderr}");
    assert!(!run_config(&sb).exists(), "nothing is written");
    assert!(!sb.argv.exists(), "nothing is exec'd");
}

/// S6b.7: a runtime folder that cannot be made (a file sits where `strata-run` goes) fails the
/// start with no exec, and leaves the file as it is. Day-one guard: the stub also fails without
/// an exec.
#[test]
fn s6b_7_an_unmakeable_run_config_folder_fails_without_the_exec() {
    let sb = sandbox();
    let blocker = sb.root.join("strata-run");
    std::fs::write(&blocker, "not a folder").expect("blocker");
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(!sb.argv.exists(), "nothing is exec'd");
    assert_eq!(
        std::fs::read_to_string(&blocker).expect("blocker"),
        "not a folder"
    );
}

/// Rewrites one file of the sandbox's config folder.
fn put(sb: &Sandbox, name: &str, text: &str) {
    std::fs::write(sb.root.join("strata-config").join(name), text).expect("rewrite");
}

/// S6b.9: no enabled Shadow in the instance profile is refused as holding no model profile.
#[test]
fn s6b_9_a_profile_with_no_shadow_is_refused_as_holding_no_model_profile() {
    let sb = sandbox();
    put(&sb, "instance-profiles.ini", "[sp]\nServerProfile = srv\n");
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains("holds no model profile"), "{stderr}");
    assert!(!sb.argv.exists(), "nothing is exec'd");
}

/// S6b.10: a server profile file that is missing is refused as no configuration.
#[test]
fn s6b_10_a_missing_server_profile_file_is_refused_as_no_configuration() {
    let sb = sandbox();
    std::fs::remove_file(sb.root.join("strata-config").join("server@srv.ini")).expect("remove");
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains("has no configuration"), "{stderr}");
    assert!(!sb.argv.exists(), "nothing is exec'd");
}

/// S6b.11: a model pool with no section for the Shadow's `same-as` is refused as no
/// configuration.
#[test]
fn s6b_11_a_pool_with_no_section_for_the_shadow_is_refused_as_no_configuration() {
    let sb = sandbox();
    put(&sb, "models.ini", "[other]\nshape = default\n");
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains("has no configuration"), "{stderr}");
    assert!(!sb.argv.exists(), "nothing is exec'd");
}

/// S6b.12: a Bind naming two addresses is refused as one address is needed. The choice is
/// `localhost` and an interface of this machine that holds an address: `localhost` names no
/// interface, the interface holds one already (so the launch does not wait), and together they
/// resolve to at least two addresses. A bare `localhost` is one address, and a duplicate member
/// does not parse. Skips only on a machine whose every interface but `lo` is address-less.
#[test]
fn s6b_12_a_bind_naming_two_addresses_is_refused() {
    let Some(iface) = pai_core::bind::machine_interfaces()
        .into_iter()
        .find(|i| i.name != "lo" && !i.addrs.is_empty())
    else {
        eprintln!("skipped: no interface other than lo holds an address");
        return;
    };
    let sb = sandbox();
    put(
        &sb,
        "instances.ini",
        &format!(
            "[default]\nInstanceProfile = sp\nPort = 8580\nBind = localhost, {}\n",
            iface.name
        ),
    );
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains("listens on one address"), "{stderr}");
    assert!(!sb.argv.exists(), "nothing is exec'd");
}

/// S6b.13: `Bind = all` gives the wildcard host in the argv, not a loopback one.
#[test]
fn s6b_13_bind_all_gives_the_wildcard_host_in_the_argv() {
    let sb = sandbox();
    put(
        &sb,
        "instances.ini",
        "[default]\nInstanceProfile = sp\nPort = 8580\nBind = all\n",
    );
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(0), "the launch reaches the exec: {stderr}");
    let argv = std::fs::read_to_string(&sb.argv).expect("argv");
    let lines: Vec<&str> = argv.lines().collect();
    let at = lines.iter().position(|l| *l == "--host").expect("--host");
    let host: std::net::IpAddr = lines[at + 1].parse().expect("a literal host");
    assert!(host.is_unspecified(), "the wildcard host, got {host}");
}

/// S6b.14: two backend packages installed and no `Backend` in the server profile is refused.
#[test]
fn s6b_14_two_backends_and_no_backend_name_is_refused_as_unset() {
    let sb = sandbox();
    install_backend(&sb, "cpu");
    put(
        &sb,
        "server@srv.ini",
        "[Server]\nName = Swift\nParallel = 2\n",
    );
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains("names no Backend"), "{stderr}");
    assert!(!sb.argv.exists(), "nothing is exec'd");
}

/// S6b.15: a `Backend` the node does not have installed is refused as not installed.
#[test]
fn s6b_15_a_backend_that_is_not_installed_is_refused() {
    let sb = sandbox();
    put(
        &sb,
        "server@srv.ini",
        "[Server]\nName = Swift\nBackend = cuda\n",
    );
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        stderr.contains("The Strata backend cuda is not installed on this node"),
        "{stderr}"
    );
    assert!(!sb.argv.exists(), "nothing is exec'd");
}

/// S6b.16: a stale run config left at mode 0644 is replaced by one at 0600.
#[test]
fn s6b_16_a_stale_run_config_at_0644_is_replaced_at_0600() {
    use std::os::unix::fs::PermissionsExt;
    let sb = sandbox();
    let file = run_config(&sb);
    std::fs::create_dir_all(file.parent().expect("folder")).expect("folder");
    std::fs::write(&file, "stale\n").expect("stale");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).expect("mode");
    let (code, stderr) = run_strata(&sb);
    assert_eq!(code, Some(0), "the launch reaches the exec: {stderr}");
    let text = std::fs::read_to_string(&file).expect("run config");
    assert_ne!(text, "stale\n", "the stale file is replaced");
    let mode = std::fs::metadata(&file)
        .expect("metadata")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "the replacement is 0600");
}

/// S6b.17: a log move that fails refuses the start (the Windows launcher's rule: the log is
/// opened first and a failure fails the launch), execs nothing and leaves the log as it was.
/// Positive control: the same instance starts once the folder is writable again. A root
/// process ignores the mode, so the refusal half is skipped there.
#[test]
fn s6b_17_a_failed_log_move_refuses_the_start_and_leaves_the_log() {
    use std::os::unix::fs::PermissionsExt;
    let sb = sandbox();
    let state = state_dir(&sb);
    std::fs::create_dir_all(&state).expect("state folder");
    std::fs::write(state.join("strata.log"), "previous run\n").expect("log");
    let (code, stderr) = run_strata(&sb);
    assert_eq!(
        code,
        Some(0),
        "positive control, the launch reaches the exec: {stderr}"
    );
    std::fs::remove_file(&sb.argv).expect("argv of the control");

    std::fs::write(state.join("strata.log"), "previous run\n").expect("log");
    std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o555)).expect("mode");
    let writable = std::fs::write(state.join("probe"), "").is_ok();
    let (code, stderr) = run_strata(&sb);
    std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o755)).expect("restore");
    if writable {
        eprintln!("skipped: running as root, the mode does not stop a rename");
        return;
    }
    assert_eq!(
        code,
        Some(1),
        "a failed log move refuses the start: {stderr}"
    );
    assert!(
        stderr.contains(&state.join("strata.log").display().to_string()),
        "the refusal names the log file: {stderr}"
    );
    assert!(!sb.argv.exists(), "nothing is exec'd");
    assert_eq!(
        std::fs::read_to_string(state.join("strata.log")).expect("log"),
        "previous run\n"
    );
}

/// S6b.18: an interface named in `Bind` that holds no address makes the launch wait (the
/// launcher's wait, BL3b, 30 s on Linux) instead of refusing at once: after 2 s the process is
/// still running. Then it is killed and reaped. Red today (the start is refused in ~20 ms);
/// green when the launch waits.
#[test]
fn s6b_18_a_bind_naming_an_absent_interface_waits_instead_of_refusing() {
    let sb = sandbox();
    put(
        &sb,
        "instances.ini",
        "[default]\nInstanceProfile = sp\nPort = 8580\nBind = nonexistent0\n",
    );
    let mut child = Command::new(sb.bin.join("pai-manager"))
        .args(["run-instance", "strata", "default"])
        .env("PRIVATE_AI_DATA_ROOT", &sb.root)
        .env("HOME", &sb.root)
        .env(
            "DBUS_SYSTEM_BUS_ADDRESS",
            format!("unix:path={}", sb.root.join("no-bus").display()),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn pai-manager");
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut early = None;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().expect("try_wait") {
            early = Some(status);
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if early.is_none() {
        let _ = child.kill();
    }
    let _ = child.wait();
    assert!(
        early.is_none(),
        "the launch waits for the interface, it is still running after 2 s (exited {early:?})"
    );
    assert!(!sb.argv.exists(), "nothing is exec'd");
}

/// Installs one more backend package with its engine, beside the hip one.
fn install_backend(sb: &Sandbox, name: &str) {
    let bin = sb.root.join("opt-strata").join(name).join("bin");
    std::fs::create_dir_all(&bin).expect("backend bin");
    std::fs::write(bin.join("strata"), "#!/bin/sh\nexit 0\n").expect("backend engine");
}

/// ST1 guard: on Linux the launch line goes to standard output as before, with no `at` (the
/// journal has each line's time).
#[test]
fn st1_the_launch_line_on_linux_is_on_standard_output_with_no_time() {
    let sb = sandbox();
    let out = Command::new(sb.bin.join("pai-manager"))
        .args(["run-instance", "strata", "default"])
        .env("PRIVATE_AI_DATA_ROOT", &sb.root)
        .env("HOME", &sb.root)
        .env(
            "DBUS_SYSTEM_BUS_ADDRESS",
            format!("unix:path={}", sb.root.join("no-bus").display()),
        )
        .stdin(Stdio::null())
        .output()
        .expect("pai-manager");
    let said = String::from_utf8_lossy(&out.stdout);
    let line = said.lines().next().expect("a launch line");
    let line: serde_json::Value = serde_json::from_str(line).expect(&said);
    let keys: Vec<&String> = line.as_object().expect("an object").keys().collect();
    assert_eq!(line["event"], "launch", "{said}");
    assert!(!keys.iter().any(|k| *k == "at"), "{said}");
}
