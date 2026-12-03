//! M5j of "(9) M5" (ARCHITECTURE.md): `pai-manager run-instance` prints the
//! keyed `hf-token-not-set` line only when the instance starts without a token
//! for a reason the administrator can act on. With no `hf-token` file and none
//! of `HF_TOKEN`, `MODEL_ENDPOINT`, `HF_ENDPOINT` set, nothing is printed.
//!
//! The binary runs as a copy beside a fake `llama-server` (a shell script that
//! exits 0), so `paths::llama_server_exe` finds it and the launch's `exec`
//! returns: an exit of 0 proves the launch got through to the line. Every run
//! has its own data root (`PRIVATE_AI_DATA_ROOT`, set on the child only).
//!
//! The tests run in parallel, and a fork that inherits a descriptor still open
//! for writing on the copied binary or the fake script makes the exec fail with
//! ETXTBSY. So every sandbox holds one process-wide lock from its writes until
//! its run has ended.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The text of `hf-token-not-set` in `crates/core/strings/cli.toml`.
const NOTE: &str = "llama-server starts with no Hugging Face token";

/// An expiry far past any test clock (2100-01-01, Unix seconds).
const LATER: i64 = 4_102_444_800;

/// Serializes the sandboxes: see the module comment.
static SERIAL: Mutex<()> = Mutex::new(());

struct Sandbox {
    _dir: tempfile::TempDir,
    /// The data root the child runs under.
    root: PathBuf,
    /// The copy of `pai-manager` and the fake `llama-server` beside it.
    bin: PathBuf,
    /// Held until the sandbox is dropped, after the run has ended.
    _serial: MutexGuard<'static, ()>,
}

fn sandbox() -> Sandbox {
    use std::os::unix::fs::PermissionsExt;
    let serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("root");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("bin dir");
    std::fs::copy(env!("CARGO_BIN_EXE_pai-manager"), bin.join("pai-manager")).expect("copy");
    let server = bin.join("llama-server");
    std::fs::write(&server, "#!/bin/sh\nexit 0\n").expect("fake llama-server");
    std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).expect("mode");
    // The instance's files in the engine's config folder (`engine-config`
    // under the data root), and the framework's folder for the token file.
    let engine = root.join("engine-config");
    std::fs::create_dir_all(&engine).expect("engine config dir");
    std::fs::create_dir_all(root.join("system-config")).expect("system config dir");
    // The launch runs in the data root (`<root>/private-ai` under the redirect):
    // a missing directory fails the exec before the fake server runs.
    std::fs::create_dir_all(root.join("private-ai")).expect("data root");
    std::fs::write(
        engine.join("instances.ini"),
        "[default]\nServerProfile = default\n",
    )
    .expect("instances.ini");
    std::fs::write(engine.join("server@default.ini"), "[Server]\nPort = 8081\n")
        .expect("server@default.ini");
    std::fs::write(
        engine.join("models@default.ini"),
        "[Qwen3.8-27B]\nmodel = /m/Qwen3.8-27B-Q8_0.gguf\n",
    )
    .expect("models@default.ini");
    Sandbox {
        _dir: dir,
        root,
        bin,
        _serial: serial,
    }
}

/// `pai-manager run-instance default` under the sandbox, the three guard
/// variables removed unless `set` names them, killed after a deadline.
fn run_instance(sb: &Sandbox, set: &[(&str, &str)]) -> (Option<i32>, String) {
    let mut cmd = Command::new(sb.bin.join("pai-manager"));
    cmd.args(["run-instance", "default"])
        .env("PRIVATE_AI_DATA_ROOT", &sb.root)
        .env("HOME", &sb.root)
        .env(
            "DBUS_SYSTEM_BUS_ADDRESS",
            format!("unix:path={}", sb.root.join("no-bus").display()),
        )
        .env_remove("HF_TOKEN")
        .env_remove("MODEL_ENDPOINT")
        .env_remove("HF_ENDPOINT")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in set {
        cmd.env(name, value);
    }
    let mut child = cmd.spawn().expect("spawn pai-manager");
    let deadline = Instant::now() + Duration::from_secs(60);
    while child.try_wait().expect("try_wait").is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("run-instance: still running after 60 s");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().expect("output");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Writes the framework's `hf-token` file, expiring at `expires_at`.
fn token_file(sb: &Sandbox, expires_at: i64) {
    let text = format!("[Hf]\nAccessToken = hf_oauth_RUNTEST.1\nExpiresAt = {expires_at}\n");
    std::fs::write(sb.root.join("system-config").join("hf-token"), text).expect("hf-token");
}

/// Restores a folder's mode when dropped, so the sandbox can be removed even
/// when the test panics.
struct Restore(PathBuf);

impl Drop for Restore {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
    }
}

/// Sets `path`'s mode to 0000. Returns `false` when the process can still read
/// through it (root ignores the mode): the caller then has nothing to pin.
fn lock_out(path: &Path, probe: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).expect("mode 0000");
    if std::fs::metadata(probe).is_ok() {
        eprintln!("skipped: this process reads a 0000 folder (root)");
        return false;
    }
    true
}

/// With no `hf-token` file and no guard variable set, the instance starts
/// without a token, and that is not something to report.
#[test]
fn no_token_file_and_no_guard_variable_prints_nothing() {
    let sb = sandbox();
    let (code, stderr) = run_instance(&sb, &[]);
    assert_eq!(code, Some(0), "the launch got through: {stderr}");
    assert!(!stderr.contains(NOTE), "{stderr}");
}

/// An administrator's own `HF_ENDPOINT` keeps the token out, and that is what
/// the line is for: it is printed even with no token file.
#[test]
fn an_own_hf_endpoint_with_no_token_file_still_prints_the_note() {
    let sb = sandbox();
    let (code, stderr) = run_instance(&sb, &[("HF_ENDPOINT", "https://mirror.invalid")]);
    assert_eq!(code, Some(0), "the launch got through: {stderr}");
    assert!(stderr.contains(NOTE), "{stderr}");
}

/// Each of the three guard variables, set with no token file, prints the line.
#[test]
fn each_guard_variable_with_no_token_file_prints_the_note() {
    for name in ["HF_TOKEN", "MODEL_ENDPOINT", "HF_ENDPOINT"] {
        let sb = sandbox();
        let (code, stderr) = run_instance(&sb, &[(name, "set-by-the-administrator")]);
        assert_eq!(code, Some(0), "{name}: the launch got through: {stderr}");
        assert!(stderr.contains(NOTE), "{name}: {stderr}");
    }
}

/// A valid `hf-token` file, with no guard variable, starts the instance with
/// its token and prints nothing.
#[test]
fn a_valid_token_file_prints_nothing() {
    let sb = sandbox();
    token_file(&sb, LATER);
    let (code, stderr) = run_instance(&sb, &[]);
    assert_eq!(code, Some(0), "the launch got through: {stderr}");
    assert!(!stderr.contains(NOTE), "{stderr}");
}

/// An `hf-token` file whose token has run out is an unset case the line still
/// reports.
#[test]
fn an_expired_token_file_still_prints_the_note() {
    let sb = sandbox();
    token_file(&sb, 1);
    let (code, stderr) = run_instance(&sb, &[]);
    assert_eq!(code, Some(0), "the launch got through: {stderr}");
    assert!(stderr.contains(NOTE), "{stderr}");
}

/// An `hf-token` file the process cannot read is an unset case: the line is
/// printed, the token is not used.
#[test]
fn an_unreadable_token_file_still_prints_the_note() {
    use std::os::unix::fs::PermissionsExt;
    let sb = sandbox();
    token_file(&sb, LATER);
    let file = sb.root.join("system-config").join("hf-token");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).expect("mode 0000");
    let _restore = Restore(file.clone());
    if std::fs::read(&file).is_ok() {
        eprintln!("skipped: this process reads a 0000 file (root)");
        return;
    }
    let (code, stderr) = run_instance(&sb, &[]);
    assert_eq!(code, Some(0), "the launch got through: {stderr}");
    assert!(stderr.contains(NOTE), "{stderr}");
}

/// A `system-config` folder the process cannot enter (mode 0000) with a token
/// file inside: the file cannot be read, so the line is printed. A stat error
/// must not read as "no file" and silence it.
#[test]
fn an_unreadable_system_config_folder_still_prints_the_note() {
    let sb = sandbox();
    token_file(&sb, LATER);
    let folder = sb.root.join("system-config");
    let _restore = Restore(folder.clone());
    if !lock_out(&folder, &folder.join("hf-token")) {
        return;
    }
    let (code, stderr) = run_instance(&sb, &[]);
    assert_eq!(code, Some(0), "the launch got through: {stderr}");
    assert!(stderr.contains(NOTE), "{stderr}");
}
