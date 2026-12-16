//! S6b.8 (`ARCHITECTURE.md`, "S6 decisions" 2 and 4): the `Command` the Strata launch builds runs
//! the fake `bin/strata`, and the server it names answers `GET /health` with `loaded: true`, read
//! `Ready` by `strata_health_of`. The data root is redirected, so this runs as an isolated phase.
//! The binary-level pins (argv, run config, log move, refusals) are in `crates/manager/tests/`.

use crate::manager::{strata_health_of, strata_instance_launch, Health};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::sync::Mutex;
use std::time::Duration;

/// A script written and run in this process holds the lock from its write to its run (ETXTBSY).
static EXEC_LOCK: Mutex<()> = Mutex::new(());

/// The reply of a ready server: `GET /health` answers 200 with `loaded: true`.
const READY: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 32\r\n\
Connection: close\r\n\r\n{\"status\": \"ok\", \"loaded\": true}";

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

    // The fixture: the record bound to the listener's port, the profiles, the server profile, the
    // pool, the model files and the installed backend with its fake `bin/strata`.
    let config = root.join("strata-config");
    std::fs::create_dir_all(&config).expect("config folder");
    std::fs::write(
        config.join("instances.ini"),
        format!("[default]\nInstanceProfile = sp\nPort = {port}\nBind = localhost\n"),
    )
    .expect("record");
    std::fs::write(
        config.join("instance-profiles.ini"),
        "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\ndisplay-name = Swift 27B\n\
gpu = 0,1\nlayer-split = 22\nprefill = 2048\nmax-context = 262144\nkv = int8\n",
    )
    .expect("profiles");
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
    std::os::unix::fs::symlink("0.1.80", hip.join("terminal").join("current")).expect("current");
    std::fs::create_dir_all(
        hip.join("shapes")
            .join("q4_lite")
            .join("engine")
            .join("0.1.80-linux-x86_64-hip-framework"),
    )
    .expect("shape engine folder");

    let (_exe, mut cmd) = strata_instance_launch("default").expect("the Strata launch");
    let status = cmd.status().expect("the launch command runs");
    assert!(status.success(), "the fake bin/strata exits 0: {status}");
    let read = strata_health_of("127.0.0.1", port, Duration::from_secs(5));
    assert!(matches!(read, Health::Ready), "the server reads ready");
    server.join().expect("listener thread");
}
