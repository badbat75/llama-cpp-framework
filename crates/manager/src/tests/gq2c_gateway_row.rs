//! GQ2c of "Waiting for a place" (ARCHITECTURE.md, the GQ2 part): the `gateway`
//! row of `NodeSettings` (each figure's line and effective value, the section
//! revision, the first refused line's reason), empty while not installed.
//!
//! Names the tests assume, the contract for the coder:
//! - `NodeSettingsReply::gateway_row: Option<GatewayFigures>`, filled by
//!   `Manager::node_settings` with what `Manager::gateway_figures` answers, and
//!   `None` while the gateway is not installed (no `gateway.ini`).
//! - On the wire (JSON of `node_settings_json`, one document for the pipe and
//!   D-Bus) the row is `settings.gateway`, absent while not installed. NodeSettings
//!   has no `As` form (no right is asked); the `As` form that carries the row's
//!   revision is `SetNodeSettingAs("gateway", ..)`, pinned in the pipe phase.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager};

const DESKTOP: &str = ":1.42";

fn mgr() -> Manager<FakeService, FakeAuthority, FakeResolver> {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
}

fn seed(text: &str) {
    let dir = crate::paths::system_config_dir();
    std::fs::create_dir_all(&dir).expect("the system config folder");
    std::fs::write(dir.join("gateway.ini"), text).expect("seed gateway.ini");
}

/// An installed gateway: the reply's row is the figures' read, line for line.
pub(crate) fn gq2c_the_row_equals_the_figures_read_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed("[Gateway]\nBind = localhost\nPort = 23600\nInFlight = 16\nBodySize = 64\n");
    let m = mgr();
    let reply = m.node_settings(&Caller(DESKTOP.into())).expect("answered");
    let figures = m
        .gateway_figures(&Caller(DESKTOP.into()))
        .expect("the read")
        .expect("installed");
    assert_eq!(figures.in_flight.value.as_deref(), Some("16"));
    assert_eq!(
        reply.gateway_row,
        Some(figures),
        "GQ2c: the row is gateway_figures"
    );
}

/// A refused line reaches the row as the reason, with the figure in use the default.
pub(crate) fn gq2c_a_refused_line_carries_its_reason_in_the_row_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed("[Gateway]\nBind = localhost\nPort = 23600\nQueueWait = 0\n");
    let reply = mgr()
        .node_settings(&Caller(DESKTOP.into()))
        .expect("answered");
    let row = reply.gateway_row.expect("GQ2c: the row");
    assert_eq!(row.queue_wait.effective, 30);
    assert_eq!(
        row.reason.map(|r| r.key),
        Some("gateway-queue-wait-invalid".to_string())
    );
}

/// No `gateway.ini`: no row, and the `gateway.listen` row stays as it was.
pub(crate) fn gq2c_no_row_while_not_installed_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let reply = mgr()
        .node_settings(&Caller(DESKTOP.into()))
        .expect("answered");
    assert_eq!(reply.gateway_row, None, "GQ2c: empty while not installed");
    assert!(reply.settings.iter().any(|r| r.name == "gateway.listen"));
    let doc = pai_core::client::node_settings_json(&reply);
    assert!(doc["settings"].get("gateway").is_none(), "GQ2c: {doc}");
}

/// A `gateway.ini` that is not UTF-8 (brief 124 GS124.8): the gateway stays
/// installed, there is no row, and `gateway.listen` says why.
pub(crate) fn gq2c_an_unreadable_file_answers_no_row_and_says_why_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = crate::paths::system_config_dir();
    std::fs::create_dir_all(&config).expect("the system config folder");
    std::fs::write(config.join("gateway.ini"), [0xff, 0xfe, 0x00]).expect("seed gateway.ini");
    let reply = mgr()
        .node_settings(&Caller(DESKTOP.into()))
        .expect("answered");
    assert!(reply.gateway.installed, "GS124.8: installed");
    assert_eq!(reply.gateway_row, None, "GS124.8: no row");
    let listen = reply
        .settings
        .iter()
        .find(|r| r.name == "gateway.listen")
        .expect("the listen row");
    let reason = listen.reason.as_ref().expect("GS124.8: a reason");
    assert_eq!(reason.key, "node-file-unreadable");
    assert_eq!(reason.args, ["gateway.ini"]);
}

/// The JSON a manager answers carries the row under `settings.gateway` with the
/// revision the save judges (what both transports send).
pub(crate) fn gq2c_the_answer_json_carries_the_row_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    seed("[Gateway]\nBind = localhost\nPort = 23600\nInFlight = 16\n");
    let m = mgr();
    let reply = m.node_settings(&Caller(DESKTOP.into())).expect("answered");
    let doc = pai_core::client::node_settings_json(&reply);
    assert_eq!(
        doc["settings"]["gateway"]["inFlight"],
        serde_json::json!({"value": "16", "effective": 16})
    );
    assert_eq!(
        doc["settings"]["gateway"]["revision"],
        serde_json::json!(m.setting_revision("gateway").expect("revision"))
    );
}
