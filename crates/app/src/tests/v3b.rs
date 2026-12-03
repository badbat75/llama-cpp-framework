//! V3b: the state folder the restore reads is the one of the chosen instance
//! (ARCHITECTURE.md amendment item 7). Redirects the data tree, so it runs
//! isolated (`tests/mod.rs`).

use crate::server_control::fake::{self, FakeClient};
use pai_core::client::InstanceState;

/// The restore reads the newest dump of the chosen instance's folder, not
/// `default`'s: a dump no model profile matches is refused by name.
pub(crate) fn v3b_restore_reads_the_chosen_instance_state_dir() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let kitchen = crate::paths::instance_state_dir().join("kitchen");
    std::fs::create_dir_all(&kitchen).expect("kitchen state dir");
    let dump = crate::slot_state::state_file_name("Qwen3.8-27B");
    std::fs::write(kitchen.join(&dump), b"dump").expect("kitchen dump");
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_instance("kitchen", "kitchen", 0);
    let cfg = crate::server_cfg::ServerConfig::default();
    let got = fake::scoped(fake::backend(c).for_instance("kitchen"), || {
        crate::slot_state::restore_newest_with(&cfg, &[], || false)
    });
    // `Transfer` has no `Debug`: the answer is matched, not `expect_err`ed.
    let err = match got {
        Err(e) => e,
        Ok(_) => panic!("the chosen instance's dump is the newest: no model profile matches it"),
    };
    assert!(
        err.contains(&dump),
        "the restore read another folder: {err}"
    );
}

/// V3b review: a save reaches the chosen instance's port, not the profile's 8080.
pub(crate) fn v3b_save_reaches_the_chosen_instances_port() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let port = fake::http_stub(&log);
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_instance("default", "default", 1)
        .with_file("server@default.ini", "[Server]\n")
        .with_file("server@kitchen.ini", "[Server]\n");
    let mut c = c;
    let mut kitchen = c.instances[0].clone();
    kitchen.id = "kitchen".into();
    kitchen.port = port;
    c.instances.push(kitchen);
    let cfg = crate::server_cfg::ServerConfig {
        state_dir: Some(dir.path().join("state").display().to_string()),
        ..Default::default()
    };
    fake::scoped(fake::backend(c).for_instance("kitchen"), || {
        crate::slot_state::save_all(&cfg)
    });
    let calls = log.lock().unwrap().clone();
    assert!(
        calls.iter().any(|e| e == "GET /models"),
        "no call reached the chosen port: {calls:?}"
    );
}

/// V3b review: a restore reaches the chosen instance's port.
pub(crate) fn v3b_restore_reaches_the_chosen_instances_port() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let port = fake::http_stub(&log);
    let kitchen_dir = crate::paths::instance_state_dir().join("kitchen");
    std::fs::create_dir_all(&kitchen_dir).expect("kitchen state dir");
    let model = "Qwen3.8-27B";
    std::fs::write(
        kitchen_dir.join(crate::slot_state::state_file_name(model)),
        b"dump",
    )
    .expect("kitchen dump");
    let mut c =
        FakeClient::new(&log, InstanceState::Inactive).with_instance("default", "default", 1);
    let mut kitchen = c.instances[0].clone();
    kitchen.id = "kitchen".into();
    kitchen.port = port;
    c.instances.push(kitchen);
    let cfg = crate::server_cfg::ServerConfig::default();
    let got = fake::scoped(fake::backend(c).for_instance("kitchen"), || {
        crate::slot_state::restore_newest_with(&cfg, &[model.to_string()], || true)
    });
    assert!(got.is_ok(), "restore did not answer: {:?}", got.err());
    let calls = log.lock().unwrap().clone();
    assert!(
        calls
            .iter()
            .any(|e| e.starts_with("POST ") && e.contains("restore")),
        "{calls:?}"
    );
}

/// V3b review: under `Direct` the address is the server file's port.
pub(crate) fn v3b_reach_port_direct_reads_the_config() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let server = crate::paths::server_ini();
    std::fs::create_dir_all(server.parent().unwrap()).expect("config dir");
    std::fs::write(&server, "[Server]\nPort = 8600\nHostname = 192.168.1.20\n")
        .expect("server.ini");
    let got = crate::server_control::fake::scoped(
        crate::server_control::Backend::Direct,
        crate::server_control::reach,
    );
    assert_eq!(
        got,
        Ok(pai_core::http::Endpoint {
            host: "192.168.1.20".into(),
            port: 8600,
        })
    );
}
