//! BL5s of "Bind addresses as a choice, and a dynamic port" (ARCHITECTURE.md,
//! step 13f; brief `fe/briefs/66-bind-choice.md` section 0, P1 and P3): the
//! `web.listen` and `gateway.listen` rows of `NodeSettings` carry the saved
//! choice (`bind`, `port`, `legacy`, `revision`, `urls`), a save whose
//! `expected` is the row's `revision` is accepted, and a `{bind, port}` save
//! judges its port on the chosen addresses, naming the port (not the JSON, not
//! `0.0.0.0`) in its refusal.
//!
//! The rows are read as the JSON `pai_core::client::node_settings_json` gives
//! (the document the bff serves), so these pins name the wire keys and not the
//! Rust fields. Every phase redirects the data root and runs as an isolated
//! test (registered in `tests/mod.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{
    Caller, Component, ComponentControl, Manager, ManagerError, ServiceError, UnitState,
};
use pai_core::bind::Raw;
use serde_json::Value;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";

/// The machine: a loopback with IPv4 and IPv6, `eno1` with a private IPv4 and a
/// link-local IPv6, `enp20s0` down with no address.
fn machine() -> Vec<Raw> {
    vec![
        Raw {
            name: "lo".into(),
            up: true,
            loopback: true,
            addrs: vec![ip("127.0.0.1"), ip("::1")],
        },
        Raw {
            name: "eno1".into(),
            up: true,
            loopback: false,
            addrs: vec![ip("192.168.1.5"), ip("fe80::9")],
        },
        Raw {
            name: "enp20s0".into(),
            up: false,
            loopback: false,
            addrs: vec![],
        },
    ]
}

fn ip(text: &str) -> IpAddr {
    text.parse().expect("an IP address")
}

/// The component seam's fake: the calls asked, nothing restarted for real.
#[derive(Clone)]
struct FakeComponents {
    asked: Arc<Mutex<Vec<String>>>,
}

impl FakeComponents {
    fn new() -> Self {
        Self {
            asked: Arc::default(),
        }
    }
}

impl ComponentControl for FakeComponents {
    fn restart(&self, c: Component) -> Result<(), ServiceError> {
        self.asked
            .lock()
            .expect("asked")
            .push(format!("restart {c:?}"));
        Ok(())
    }
    fn try_restart(&self, c: Component) -> Result<(), ServiceError> {
        self.asked
            .lock()
            .expect("asked")
            .push(format!("try_restart {c:?}"));
        Ok(())
    }
    fn state(&self, _c: Component) -> Result<Option<UnitState>, ServiceError> {
        Ok(Some(UnitState::Active))
    }
    fn enabled(&self, _c: Component) -> Result<bool, ServiceError> {
        Ok(true)
    }
    fn set_enabled(&self, _c: Component, _on: bool) -> Result<(), ServiceError> {
        Ok(())
    }
}

fn mgr(authority: FakeAuthority) -> Mgr {
    Manager::new(FakeService::new(), authority, FakeResolver::lan())
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new())
        .with_components(FakeComponents::new())
        .with_interfaces(machine)
        .with_bind_probe(|_, _| true)
        .with_component_grace(Duration::ZERO)
}

fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    dir
}

fn write_system(name: &str, text: &str) {
    std::fs::write(crate::paths::system_config_dir().join(name), text).expect("seed a file");
}

fn read_system(name: &str) -> String {
    std::fs::read_to_string(crate::paths::system_config_dir().join(name)).expect("read a file")
}

/// A `[Bff]` file holding a bind choice and a port (BL1's form).
const BFF_BIND: &str = "[Bff]\nBind = localhost\nPort = 23611\nSource = manager\n";

/// The `web.listen` save's JSON value.
fn choice(bind: &str, port: u64) -> String {
    serde_json::json!({"bind": bind, "port": port}).to_string()
}

/// The `NodeSettings` read of `m`, as the JSON document the bff serves.
fn settings_json(m: &Mgr) -> Value {
    let reply = m
        .node_settings(&Caller(DESKTOP.into()))
        .expect("the node settings read");
    pai_core::client::node_settings_json(&reply)
}

// ── P1: the rows carry the saved choice ────────────────────────────────

/// BL5s 1a: the `web.listen` row answers the saved `Bind` as its canonical text
/// and its `Port` as a number, and its `urls` lead with the loopback url.
pub(crate) fn bl5s_1a_the_web_row_carries_the_saved_bind_port_and_urls_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(false));
    let doc = settings_json(&m);
    let web = &doc["settings"]["web.listen"];
    assert_eq!(web["bind"], "localhost", "BL5s 1a: bind, got {web}");
    assert_eq!(web["port"], 23611, "BL5s 1a: port, got {web}");
    assert_eq!(
        web["urls"][0], "http://127.0.0.1:23611/",
        "BL5s 1a: urls lead with the loopback url, got {web}"
    );
}

/// BL5s 1b: the `gateway.listen` row answers its file's `Bind` and `Port`, and
/// its urls list the interface's IPv4 url.
pub(crate) fn bl5s_1b_the_gateway_row_carries_the_saved_bind_port_and_urls_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nBind = eno1\nPort = 23612\n");
    let m = mgr(FakeAuthority::new(false));
    let doc = settings_json(&m);
    let gateway = &doc["settings"]["gateway.listen"];
    assert_eq!(gateway["bind"], "eno1", "BL5s 1b: bind, got {gateway}");
    assert_eq!(gateway["port"], 23612, "BL5s 1b: port, got {gateway}");
    let urls: Vec<&str> = gateway["urls"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    assert!(
        urls.contains(&"http://192.168.1.5:23612/"),
        "BL5s 1b: the interface's url, got {gateway}"
    );
}

/// BL5s 1c: a bind choice the file holds in another order reads back in the
/// canonical text (members joined by `, `, in the order written).
pub(crate) fn bl5s_1c_the_row_bind_is_the_canonical_text_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", "[Bff]\nBind = eno1,localhost\nPort = 23611\n");
    let m = mgr(FakeAuthority::new(false));
    let doc = settings_json(&m);
    assert_eq!(
        doc["settings"]["web.listen"]["bind"], "eno1, localhost",
        "BL5s 1c: the canonical text, got {doc}"
    );
}

/// BL5s 1d: an earlier single `Listen` answers `bind` null and the literal as
/// `legacy`, so the page can say what the file holds.
pub(crate) fn bl5s_1d_an_earlier_listen_answers_bind_null_and_legacy_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", "[Bff]\nListen = 127.0.0.1:23601\n");
    let m = mgr(FakeAuthority::new(false));
    let doc = settings_json(&m);
    let web = &doc["settings"]["web.listen"];
    assert!(web["bind"].is_null(), "BL5s 1d: bind is null, got {web}");
    assert_eq!(
        web["legacy"], "127.0.0.1:23601",
        "BL5s 1d: legacy is the Listen literal, got {web}"
    );
}

/// BL5s 1e: the row's `revision` is the one `setting_revision` answers, the
/// `expected` a save sends back. Nothing else is the revision.
pub(crate) fn bl5s_1e_the_row_revision_is_the_setting_revision_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(false));
    let doc = settings_json(&m);
    let revision = doc["settings"]["web.listen"]["revision"].clone();
    let want = m.setting_revision("web.listen").expect("the revision");
    assert_eq!(
        revision.as_str(),
        Some(want.as_str()),
        "BL5s 1e: the row's revision is the setting revision, got {revision}"
    );
}

// ── 2: a save whose expected is the row's revision is accepted ─────────

/// BL5s 2a: the revision the row answers, sent back as `expected`, is accepted:
/// the choice is written, no `Changed`.
pub(crate) fn bl5s_2a_a_save_with_the_rows_revision_is_accepted_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true));
    let doc = settings_json(&m);
    let revision = doc["settings"]["web.listen"]["revision"]
        .as_str()
        .expect("BL5s 2a: the row carries its revision")
        .to_string();
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("eno1", 23611),
        &revision,
    );
    assert!(answer.is_ok(), "BL5s 2a: the save is accepted: {answer:?}");
    assert!(
        read_system("bff.ini").contains("Bind = eno1"),
        "BL5s 2a: the choice is written"
    );
}

// ── 3 (P3): the port is judged on the chosen addresses, and named ──────

/// BL5s 3a: one busy address refuses the whole choice with `node-listen-unavailable`
/// whose argument is the PORT the page sent, not the JSON value.
pub(crate) fn bl5s_3a_a_busy_address_names_the_port_not_the_choice_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true)).with_bind_probe(|addr, _| !addr.ip().is_ipv6());
    // The revision is the current one (the setting's own), so only the probe's
    // refusal decides the answer.
    let revision = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost", 23612),
        &revision,
    );
    match answer {
        Err(ManagerError::Invalid(r)) => {
            assert_eq!(r.key, "node-listen-unavailable", "BL5s 3a: key");
            assert_eq!(
                r.values,
                vec!["23612".to_string()],
                "BL5s 3a: the argument is the port, got {:?}",
                r.values
            );
        }
        other => panic!("BL5s 3a: a busy address is refused, got {other:?}"),
    }
    assert_eq!(read_system("bff.ini"), BFF_BIND, "BL5s 3a: nothing written");
}

/// BL5s 3b: a port the component may not take (below 1024) is refused without
/// naming the wildcard the port is judged as, nor the JSON value.
pub(crate) fn bl5s_3b_a_refused_port_names_no_wildcard_and_no_json_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true));
    let revision = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost", 80),
        &revision,
    );
    let Err(ManagerError::Invalid(r)) = answer else {
        panic!("BL5s 3b: a port of 80 is refused, got {answer:?}");
    };
    assert!(
        r.values
            .iter()
            .all(|v| !v.contains("0.0.0.0") && !v.contains('{')),
        "BL5s 3b: the refusal names no wildcard literal and no JSON, got {:?}",
        r.values
    );
    assert_eq!(read_system("bff.ini"), BFF_BIND, "BL5s 3b: nothing written");
}

// ── BL5s leftover: a malformed value names the raw text ─────────────────

/// BL5s leftover: a `web.listen` value that is no JSON object at all is
/// refused `node-listen-invalid` naming the RAW text, judged before the
/// `expected`: the revision here is the file's own, so only the malformed value
/// decides the answer, and nothing is written.
pub(crate) fn bl5s_a_malformed_json_value_is_refused_naming_the_raw_text_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true));
    let revision = m.setting_revision("web.listen").expect("the revision");
    let raw = "{\"bind\":";
    let answer = m.set_node_setting(&Caller(DESKTOP.into()), "web.listen", raw, &revision);
    let Err(ManagerError::Invalid(r)) = answer else {
        panic!("BL5s leftover: a malformed value is refused, got {answer:?}");
    };
    assert_eq!(
        r.key, "node-listen-invalid",
        "BL5s leftover: the key of a listen save whose value is no address"
    );
    assert_eq!(
        r.values,
        vec![raw.to_string()],
        "BL5s leftover: the argument is the raw text, got {:?}",
        r.values
    );
    assert_eq!(
        read_system("bff.ini"),
        BFF_BIND,
        "BL5s leftover: nothing written"
    );
}
