//! V3c: `pai` dials the instance's hostname (its record's, V3b) instead of
//! 127.0.0.1. The stub listens on an address of its own (`127.0.0.2`, which
//! Linux routes to the loopback), so a client still dialling 127.0.0.1 reaches
//! nothing. Redirects the data tree, so it runs isolated (`tests/mod.rs`).

#[cfg(target_os = "linux")]
use crate::server_control::fake::{self, FakeClient};
#[cfg(target_os = "linux")]
use pai_core::client::InstanceState;
#[cfg(target_os = "linux")]
use std::io::{Read, Write};

/// A llama-server stand-in bound to `host` only. It answers `GET /models` with
/// no model and records each request as `"<METHOD> <path>"` in `log`.
#[cfg(target_os = "linux")]
fn stub_on(host: &str, log: &fake::Log) -> u16 {
    let listener = std::net::TcpListener::bind((host, 0)).expect("bind the record's host");
    let port = listener.local_addr().expect("addr").port();
    let log = log.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let head = String::from_utf8_lossy(&raw).to_string();
            let mut parts = head.lines().next().unwrap_or("").split(' ');
            let request = format!(
                "{} {}",
                parts.next().unwrap_or(""),
                parts.next().unwrap_or("")
            );
            log.lock().unwrap().push(request);
            let body = r#"{"data":[]}"#;
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    port
}

/// Under the manager, the save of the chosen instance reaches the hostname its
/// record names, on the port the record names.
#[cfg(target_os = "linux")]
pub(crate) fn v3c_save_dials_the_record_hostname() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let port = stub_on("127.0.0.2", &log);
    let mut c =
        FakeClient::new(&log, InstanceState::Inactive).with_instance("default", "default", port);
    c.instances[0].hostname = Some("127.0.0.2".into());
    let cfg = crate::server_cfg::ServerConfig {
        state_dir: Some(dir.path().join("state").display().to_string()),
        ..Default::default()
    };
    fake::scoped(fake::backend(c).for_instance("default"), || {
        crate::slot_state::save_all(&cfg)
    });
    let calls = log.lock().unwrap().clone();
    assert!(
        calls.iter().any(|e| e == "GET /models"),
        "the save did not dial the record's hostname 127.0.0.2: {calls:?}"
    );
}

/// macOS (`Direct`, no manager): the save dials the `Hostname` of `server.ini`,
/// the same file the port comes from.
#[cfg(target_os = "linux")]
pub(crate) fn v3c_direct_save_dials_the_server_ini_hostname() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let port = stub_on("127.0.0.2", &log);
    let server = crate::paths::server_ini();
    std::fs::create_dir_all(server.parent().unwrap()).expect("config dir");
    std::fs::write(
        &server,
        format!("[Server]\nPort = {port}\nHostname = 127.0.0.2\n"),
    )
    .expect("server.ini");
    let cfg = crate::server_cfg::ServerConfig {
        state_dir: Some(dir.path().join("state").display().to_string()),
        ..Default::default()
    };
    fake::scoped(crate::server_control::Backend::Direct, || {
        crate::slot_state::save_all(&cfg)
    });
    let calls = log.lock().unwrap().clone();
    assert!(
        calls.iter().any(|e| e == "GET /models"),
        "the direct save did not dial server.ini's hostname: {calls:?}"
    );
}

/// Under the manager, the restore of the chosen instance reaches the hostname
/// its record names, on the port the record names.
#[cfg(target_os = "linux")]
pub(crate) fn v3c_restore_dials_the_record_hostname() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let port = stub_on("127.0.0.2", &log);
    let mut c =
        FakeClient::new(&log, InstanceState::Inactive).with_instance("default", "default", port);
    c.instances[0].hostname = Some("127.0.0.2".into());
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).expect("state dir");
    let model = "Qwen3.8-27B";
    std::fs::write(
        state.join(crate::slot_state::state_file_name(model)),
        b"dump",
    )
    .expect("dump");
    let cfg = crate::server_cfg::ServerConfig {
        state_dir: Some(state.display().to_string()),
        ..Default::default()
    };
    fake::scoped(fake::backend(c).for_instance("default"), || {
        crate::slot_state::restore_newest_with(&cfg, &[model.to_string()], || true)
    })
    .ok();
    let calls = log.lock().unwrap().clone();
    assert!(
        calls
            .iter()
            .any(|e| e.starts_with("POST ") && e.contains("restore")),
        "the restore did not dial the record's hostname 127.0.0.2: {calls:?}"
    );
}
