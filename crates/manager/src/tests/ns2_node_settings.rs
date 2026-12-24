//! NS2 of "Settings for PAI's own components" (ARCHITECTURE.md, step 13f):
//! the manager's `NodeSettings` read. No right is asked of a caller (only the
//! gateway's account is refused), and the answer is, for each of the four
//! settings, the line the file holds, the value the reader uses and a keyed
//! reason when the file's value is refused, plus the gateway unit's installed,
//! enabled and state through the `ComponentControl` seam (a fake here).
//!
//! Names the tests assume, the contract for the coder: the seam is
//! `service::{Component, ComponentControl}` wired with `Manager::with_components`
//! (default `NoComponents`: present and inactive, so NS7b's switch is not refused as not installed); `ComponentControl::state` answers
//! `Ok(None)` for a unit the service manager does not have (`not-found`); the read
//! is `Manager::node_settings(&Caller)` answering `pai_core::client::NodeSettingsReply`
//! (the four rows in the order of `node_settings::Setting`, then `gateway` and
//! `gateway_source`). A refused `ModelsDir` is answered with the default folder as
//! its effective value, because that is what the reader uses; a refused range and an
//! unreadable file have no effective value. Every phase redirects the data root.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{
    Caller, Component, ComponentControl, Manager, ManagerError, ServiceError, UnitState,
};
use pai_core::client::{NodeSettingRow, NodeSettingsReply, Reason};
use std::sync::{Arc, Mutex};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const GATEWAY: &str = ":1.77";
const DESKTOP: &str = ":1.42";

/// The seam's fake: what the gateway's unit is, and the calls it was asked.
#[derive(Clone)]
struct FakeComponents {
    state: Result<Option<UnitState>, ServiceError>,
    enabled: bool,
    asked: Arc<Mutex<Vec<String>>>,
}

impl FakeComponents {
    fn unit(state: UnitState, enabled: bool) -> Self {
        Self {
            state: Ok(Some(state)),
            enabled,
            asked: Arc::default(),
        }
    }
    fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("asked").clone()
    }
    fn note(&self, what: &str, c: Component) {
        self.asked
            .lock()
            .expect("asked")
            .push(format!("{what} {c:?}"));
    }
}

impl ComponentControl for FakeComponents {
    fn restart(&self, c: Component) -> Result<(), ServiceError> {
        self.note("restart", c);
        Ok(())
    }
    fn try_restart(&self, c: Component) -> Result<(), ServiceError> {
        self.note("try_restart", c);
        Ok(())
    }
    fn state(&self, c: Component) -> Result<Option<UnitState>, ServiceError> {
        self.note("state", c);
        self.state.clone()
    }
    fn enabled(&self, c: Component) -> Result<bool, ServiceError> {
        self.note("enabled", c);
        Ok(self.enabled)
    }
    fn set_enabled(&self, c: Component, _on: bool) -> Result<(), ServiceError> {
        self.note("set_enabled", c);
        Ok(())
    }
}

fn mgr(authority: FakeAuthority, components: FakeComponents) -> Mgr {
    Manager::new(FakeService::new(), authority, FakeResolver::lan())
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new())
        .with_components(components)
}

fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}

fn write_system(name: &str, text: &str) {
    let dir = crate::paths::system_config_dir();
    std::fs::create_dir_all(&dir).expect("the system config folder");
    std::fs::write(dir.join(name), text).expect("seed a system file");
}

fn read(who: &str, components: FakeComponents) -> Result<NodeSettingsReply, ManagerError> {
    mgr(FakeAuthority::new(true), components).node_settings(&Caller(who.into()))
}

fn row<'a>(reply: &'a NodeSettingsReply, name: &str) -> &'a NodeSettingRow {
    reply
        .settings
        .iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("NS2: no row {name}: {reply:?}"))
}

fn text(s: &str) -> Option<String> {
    Some(s.to_string())
}

fn reason(key: &str, args: &[&str]) -> Option<Reason> {
    Some(Reason {
        key: key.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
    })
}

/// The four values, as each file writes them, and what the readers use.
pub(crate) fn ns2_the_four_values_are_answered_with_the_line_and_the_effective_value_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", "[Bff]\nListen = 0.0.0.0:23601\n");
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23650\n");
    // An absolute path of the OS: any other is refused.
    let models = if cfg!(windows) {
        r"D:\models"
    } else {
        "/srv/models"
    };
    write_system(
        "manager.ini",
        &format!("[Node]\nEnginePorts = 23700-23710\nModelsDir = {models}\n"),
    );
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
    let names: Vec<&str> = reply.settings.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "web.listen",
            "gateway.listen",
            "node.engine-ports",
            "node.models-dir",
            "web.session-idle"
        ],
        "NS2: the settings, always, in the design's order"
    );
    let want = |value: &str, effective: &str| NodeSettingRow {
        name: String::new(),
        value: text(value),
        effective: text(effective),
        reason: None,
        bind: None,
        port: None,
        legacy: None,
        revision: None,
        urls: Vec::new(),
    };
    // BL5s: an earlier single address is no choice (`bind` and `urls` stay
    // empty); its row answers the port it listens on, the literal as `legacy`
    // and the setting's revision, the value `expected` of a save sends back.
    let m = mgr(
        FakeAuthority::new(true),
        FakeComponents::unit(UnitState::Active, true),
    );
    for (name, value, effective) in [
        ("web.listen", "0.0.0.0:23601", "0.0.0.0:23601"),
        ("gateway.listen", "127.0.0.1:23650", "127.0.0.1:23650"),
        ("node.engine-ports", "23700-23710", "23700-23710"),
        ("node.models-dir", models, models),
    ] {
        let got = row(&reply, name);
        let mut expected = NodeSettingRow {
            name: name.into(),
            ..want(value, effective)
        };
        if name.ends_with(".listen") {
            expected.port = effective
                .parse::<std::net::SocketAddr>()
                .ok()
                .map(|a| a.port());
            expected.legacy = text(value);
            expected.revision = Some(m.setting_revision(name).expect("the revision"));
        }
        assert_eq!(got, &expected, "NS2: {name}");
    }
    assert_eq!(reply.gateway_source, "manager");
}

/// No file at all: no line, the defaults effective, the gateway not installed.
pub(crate) fn ns2_a_node_with_no_files_answers_the_defaults_phase() {
    let _dir = fresh_root();
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
    assert_eq!(
        row(&reply, "web.listen"),
        &NodeSettingRow {
            name: "web.listen".into(),
            value: None,
            effective: text("127.0.0.1:8590"),
            reason: None,
            bind: None,
            port: None,
            legacy: None,
            revision: None,
            urls: Vec::new(),
        },
        "NS2: no bff.ini, the bff's default (DEFAULT_LISTEN) applies"
    );
    assert_eq!(
        row(&reply, "node.engine-ports"),
        &NodeSettingRow {
            name: "node.engine-ports".into(),
            value: None,
            effective: text("23620-23699"),
            reason: None,
            bind: None,
            port: None,
            legacy: None,
            revision: None,
            urls: Vec::new(),
        }
    );
    assert_eq!(
        row(&reply, "node.models-dir"),
        &NodeSettingRow {
            name: "node.models-dir".into(),
            value: None,
            effective: Some(crate::paths::default_models_dir().display().to_string()),
            reason: None,
            bind: None,
            port: None,
            legacy: None,
            revision: None,
            urls: Vec::new(),
        }
    );
}

/// A refused range and a refused folder: the value as written, the keyed reason.
pub(crate) fn ns2_a_refused_range_and_a_refused_folder_carry_their_reasons_phase() {
    let _dir = fresh_root();
    write_system(
        "manager.ini",
        "[Node]\nEnginePorts = 23710-23700\nModelsDir = relative/models\n",
    );
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
    assert_eq!(
        row(&reply, "node.engine-ports"),
        &NodeSettingRow {
            name: "node.engine-ports".into(),
            value: text("23710-23700"),
            effective: None,
            reason: reason("engine-ports-invalid", &["23710-23700"]),
            bind: None,
            port: None,
            legacy: None,
            revision: None,
            urls: Vec::new(),
        },
        "NS2: no create can pick a port from a refused range: nothing applies"
    );
    assert_eq!(
        row(&reply, "node.models-dir"),
        &NodeSettingRow {
            name: "node.models-dir".into(),
            value: text("relative/models"),
            effective: Some(crate::paths::default_models_dir().display().to_string()),
            reason: reason("node-models-dir-refused", &["relative/models"]),
            bind: None,
            port: None,
            legacy: None,
            revision: None,
            urls: Vec::new(),
        },
        "NS2: the reader falls back to the default folder"
    );
}

/// A `Listen` that is no `ip:port` is answered as written with its reason.
pub(crate) fn ns2_a_listen_that_is_no_address_carries_node_listen_invalid_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", "[Bff]\nListen = myhost:80\n");
    write_system("gateway.ini", "[Gateway]\nListen = not-an-address\n");
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
    for (name, value) in [
        ("web.listen", "myhost:80"),
        ("gateway.listen", "not-an-address"),
    ] {
        let got = row(&reply, name);
        assert_eq!(got.value, text(value), "NS2: {name} as the file writes it");
        assert_eq!(
            got.reason,
            reason("node-listen-invalid", &[value]),
            "NS2: {name}"
        );
    }
}

/// An unreadable `manager.ini` (here a folder in its place): both node rows say
/// so with the file's name, and nothing is effective.
pub(crate) fn ns2_an_unreadable_manager_ini_is_node_file_unreadable_phase() {
    let _dir = fresh_root();
    std::fs::create_dir_all(crate::paths::manager_ini()).expect("a folder named manager.ini");
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
    for name in ["node.engine-ports", "node.models-dir"] {
        let got = row(&reply, name);
        assert_eq!(
            got.reason,
            reason("node-file-unreadable", &["manager.ini"]),
            "NS2: {name}"
        );
        assert_eq!(got.effective, None, "NS2: {name}");
        assert_eq!(got.value, None, "NS2: {name}");
    }
}

/// `gateway.ini` present but the unit `not-found`: not installed, and the listen
/// row holds nothing.
pub(crate) fn ns2_a_gateway_ini_with_no_unit_is_not_installed_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23650\n");
    let components = FakeComponents {
        state: Ok(None),
        enabled: false,
        asked: Arc::default(),
    };
    let reply = read(DESKTOP, components).expect("answered");
    assert!(!reply.gateway.installed, "NS2: a unit not-found");
    assert_eq!(
        row(&reply, "gateway.listen"),
        &NodeSettingRow {
            name: "gateway.listen".into(),
            value: None,
            effective: None,
            reason: None,
            bind: None,
            port: None,
            legacy: None,
            revision: None,
            urls: Vec::new(),
        },
        "NS2: not installed, the listen row is {{null, null, null}}"
    );
}

/// A unit that exists but no `gateway.ini`: not installed either.
pub(crate) fn ns2_a_unit_with_no_gateway_ini_is_not_installed_phase() {
    let _dir = fresh_root();
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
    assert!(!reply.gateway.installed, "NS2: no gateway.ini");
    assert_eq!(row(&reply, "gateway.listen").effective, None);
}

/// Installed: enabled and the state in `InstanceState`'s words; a gateway whose
/// listen the file leaves out is effective at its default.
pub(crate) fn ns2_an_installed_gateway_answers_enabled_and_state_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nSource = manager\n");
    for (state, word, enabled) in [
        (UnitState::Active, "active", true),
        (UnitState::Inactive, "inactive", false),
        (UnitState::Failed, "failed", false),
    ] {
        let reply = read(DESKTOP, FakeComponents::unit(state, enabled)).expect("answered");
        assert!(reply.gateway.installed, "NS2: {word}");
        assert_eq!(reply.gateway.state, word, "NS2: the unit's state word");
        assert_eq!(reply.gateway.enabled, enabled, "NS2: {word}");
        assert_eq!(
            row(&reply, "gateway.listen"),
            &NodeSettingRow {
                name: "gateway.listen".into(),
                value: None,
                effective: text("127.0.0.1:23600"),
                reason: None,
                bind: None,
                port: None,
                legacy: None,
                revision: None,
                urls: Vec::new(),
            },
            "NS2: no Listen line, the gateway's default"
        );
    }
}

/// The service manager failing the state read fails the call, not a silent
/// "not installed" (assumed: `ManagerError::Service`).
pub(crate) fn ns2_a_failing_unit_state_fails_the_call_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nSource = manager\n");
    let components = FakeComponents {
        state: Err(ServiceError("bus gone".into())),
        enabled: false,
        asked: Arc::default(),
    };
    assert_eq!(
        read(DESKTOP, components),
        Err(ManagerError::Service(ServiceError("bus gone".into())))
    );
}

/// The gateway's account is refused before any file or unit is read.
pub(crate) fn ns2_the_gateway_account_is_refused_and_nothing_is_read_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", "[Bff]\nListen = 0.0.0.0:23601\n");
    let components = FakeComponents::unit(UnitState::Active, true);
    let manager = mgr(
        FakeAuthority::new(true).gateway(&Caller(GATEWAY.into())),
        components.clone(),
    );
    assert_eq!(
        manager.node_settings(&Caller(GATEWAY.into())),
        Err(ManagerError::NotAuthorized)
    );
    assert_eq!(
        components.asked(),
        Vec::<String>::new(),
        "NS2: no unit asked"
    );
}

/// No right is asked: a caller polkit would refuse every action is answered.
pub(crate) fn ns2_a_caller_with_no_right_is_answered_phase() {
    let _dir = fresh_root();
    let manager = mgr(
        FakeAuthority::new(false).quietly(false),
        FakeComponents::unit(UnitState::Active, true),
    );
    let reply = manager
        .node_settings(&Caller(DESKTOP.into()))
        .expect("NS2: a read with no right asked");
    assert_eq!(reply.settings.len(), 5);
}

// ── NK2: the gateway's `open` word, computed from the same keyless rule ──

/// A record with one key, in the shape `api_keys` writes (a valid hash, its id).
const NK2_KEY_RECORD: &str = "[1a2b3c4d]\nName = ci\nSha256 = ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\nCreated = 1800000000\nCreatedBy = admin\n";

/// NK2: a key on the node gives `no`, whatever the gateway listens on.
pub(crate) fn nk2_a_key_gives_no_phase() {
    let _dir = fresh_root();
    write_system("gateway-keys.ini", NK2_KEY_RECORD);
    for gateway in [
        "[Gateway]\nBind = all\n",
        "[Gateway]\nListen = 127.0.0.1:23600\n",
    ] {
        write_system("gateway.ini", gateway);
        let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
        assert_eq!(reply.gateway.open, "no", "NK2: a key, with {gateway:?}");
    }
}

/// NK2: no key and the gateway on the wildcard address: `network`.
pub(crate) fn nk2_no_key_on_all_addresses_gives_network_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nBind = all\n");
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
    assert_eq!(
        row(&reply, "gateway.listen").effective.as_deref(),
        Some("0.0.0.0:23600"),
        "NK2: the premise, the wildcard is the listen address"
    );
    assert_eq!(reply.gateway.open, "network", "NK2: no key, Bind = all");
}

/// NK2: no key and every listen address loopback, IPv4 or IPv6: `loopback`.
pub(crate) fn nk2_no_key_on_loopback_gives_loopback_phase() {
    let _dir = fresh_root();
    for listen in ["127.0.0.1:23600", "[::1]:23600"] {
        write_system("gateway.ini", &format!("[Gateway]\nListen = {listen}\n"));
        let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
        assert_eq!(
            row(&reply, "gateway.listen").effective.as_deref(),
            Some(listen),
            "NK2: the premise, the listen address"
        );
        assert_eq!(reply.gateway.open, "loopback", "NK2: no key on {listen}");
    }
}

/// NK2: a gateway not installed (no `gateway.ini`, or no unit) is `no`, with no
/// key and a wildcard listen that would otherwise say `network`.
pub(crate) fn nk2_a_gateway_not_installed_gives_no_phase() {
    let _dir = fresh_root();
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
    assert!(!reply.gateway.installed, "NK2: the premise, no gateway.ini");
    assert_eq!(reply.gateway.open, "no", "NK2: no gateway.ini, no key");
    write_system("gateway.ini", "[Gateway]\nBind = all\n");
    let components = FakeComponents {
        state: Ok(None),
        enabled: false,
        asked: Arc::default(),
    };
    let reply = read(DESKTOP, components).expect("answered");
    assert!(!reply.gateway.installed, "NK2: the premise, no unit");
    assert_eq!(reply.gateway.open, "no", "NK2: no unit, Bind = all, no key");
}

/// NK2: no key and a listen the manager cannot resolve is `network` (unknown
/// errs toward the warning).
pub(crate) fn nk2_an_unresolvable_listen_with_no_key_gives_network_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nListen = nowhere:23600\n");
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
    assert!(
        reply.gateway.installed,
        "NK2: the premise, the file is there"
    );
    assert_eq!(
        row(&reply, "gateway.listen").effective,
        None,
        "NK2: the premise, the listen resolves to no address"
    );
    assert_eq!(reply.gateway.open, "network", "NK2: unresolvable, no key");
}

/// NK2: a record that does not parse is `no`, even with the gateway on the
/// wildcard: the closed reading, as the gateway itself reads it.
pub(crate) fn nk2_an_unparsable_record_gives_no_phase() {
    let _dir = fresh_root();
    write_system(
        "gateway-keys.ini",
        "[1a2b3c4d]\nName = ci\nSha256 = ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\nCreated = yesterday\nCreatedBy = admin\n",
    );
    write_system("gateway.ini", "[Gateway]\nBind = all\n");
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
    assert_eq!(
        reply.gateway.open, "no",
        "NK2: a record that does not parse"
    );
}

/// A raw interface with one address, for the bind judgements of NK2.
fn nk2_iface(name: &str, addr: &str) -> pai_core::bind::Raw {
    pai_core::bind::Raw {
        name: name.into(),
        up: true,
        loopback: false,
        addrs: vec![addr.parse().expect("an address")],
    }
}

/// NK2: a key record that exists but cannot be read answers `network` and the
/// NodeSettings call still succeeds (the read does not fail on the key).
pub(crate) fn nk2_an_unreadable_key_record_gives_network_phase() {
    let _dir = fresh_root();
    // A directory where the record file is: it exists and cannot be read as one.
    std::fs::create_dir_all(crate::paths::system_config_dir().join("gateway-keys.ini"))
        .expect("a directory at the key record");
    write_system("gateway.ini", "[Gateway]\nBind = all\n");
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true))
        .expect("NK2: an unreadable key record must not fail the read");
    assert_eq!(
        reply.gateway.open, "network",
        "NK2: an unreadable key record"
    );
}

/// NK2: a `Bind` that resolves to no address (its interface is not present)
/// is `network`: nothing is known to be loopback.
pub(crate) fn nk2_a_bind_resolving_to_no_address_gives_network_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nBind = eth9\n");
    let reply = mgr(
        FakeAuthority::new(true),
        FakeComponents::unit(UnitState::Active, true),
    )
    .with_interfaces(|| vec![nk2_iface("eth0", "192.168.1.5")])
    .node_settings(&Caller(DESKTOP.into()))
    .expect("NK2: a read with a Bind that resolves to nothing");
    assert!(
        reply.gateway.installed,
        "NK2: the premise, the file is there"
    );
    assert_eq!(
        reply.gateway.open, "network",
        "NK2: a Bind resolving to no address"
    );
}

/// NK2: a `Bind` of loopback and a LAN interface opens a LAN address too, so
/// `network` (every address must be loopback for `loopback`, not any one).
pub(crate) fn nk2_a_mixed_loopback_and_lan_bind_gives_network_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nBind = localhost, eth0\n");
    let reply = mgr(
        FakeAuthority::new(true),
        FakeComponents::unit(UnitState::Active, true),
    )
    .with_interfaces(|| vec![nk2_iface("eth0", "192.168.1.5")])
    .node_settings(&Caller(DESKTOP.into()))
    .expect("NK2: a read with a mixed Bind");
    assert_eq!(
        reply.gateway.open, "network",
        "NK2: a loopback and a LAN address together"
    );
}

/// NK2: a wildcard `Listen`, IPv6 `[::]` or IPv4 `0.0.0.0`, is `network`.
pub(crate) fn nk2_a_wildcard_listen_gives_network_phase() {
    let _dir = fresh_root();
    for listen in ["[::]:23600", "0.0.0.0:23600"] {
        write_system("gateway.ini", &format!("[Gateway]\nListen = {listen}\n"));
        let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true)).expect("answered");
        assert_eq!(reply.gateway.open, "network", "NK2: Listen {listen}");
    }
}

/// NK2: a `gateway.ini` that exists but cannot be read is `network` (unknown
/// errs toward the warning), and the read still answers the gateway as installed.
pub(crate) fn nk2_an_unreadable_gateway_ini_gives_network_phase() {
    let _dir = fresh_root();
    std::fs::create_dir_all(crate::paths::system_config_dir().join("gateway.ini"))
        .expect("a directory at the gateway file");
    let reply = read(DESKTOP, FakeComponents::unit(UnitState::Active, true))
        .expect("NK2: an unreadable gateway.ini must not fail the read");
    assert!(
        reply.gateway.installed,
        "NK2: the premise, the file is there"
    );
    assert_eq!(
        reply.gateway.open, "network",
        "NK2: an unreadable gateway.ini"
    );
}
