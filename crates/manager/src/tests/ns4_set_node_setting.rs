//! NS4 of "Settings for PAI's own components" (ARCHITECTURE.md, step 13f): the
//! manager's `SetNodeSetting` for `gateway.listen` and `node.engine-ports`.
//!
//! Names the tests assume, the contract for the coder (none of them exists yet):
//! - `Manager::set_node_setting<W: AsRequester>(&self, who: &W, key: &str,
//!   value: &str, expected: &str) -> Result<(), ManagerError>`, the gate
//!   `configure` (as `set_boot_enabled`), the key the closed list's name;
//! - `expected` is the value the caller read: the file's line value, `""` for none;
//!   another value now is `ManagerError::Changed` with nothing written;
//! - a value equal to the file's current value passes with no probe (the component
//!   already holds that address); any other value is probed by binding it, a bind
//!   that fails is `Invalid` with the key `node-listen-unavailable`;
//! - a missing `gateway.ini` is `Invalid` `gateway-not-installed`, no file created;
//! - an active gateway is restarted once through `ComponentControl::try_restart`
//!   after a save, an inactive one is not; `ComponentControl::state` is asked first;
//! - each call, done or refused, is one `record_action` line (`action`,
//!   `target`, `caller`, `principal`, `outcome`), never the value.
//!
//! Every phase redirects the data root, so each runs as an isolated test
//! (registered in `tests/mod.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{
    ActionLog, Caller, Component, ComponentControl, Manager, ManagerError, Principal, Requester,
    ServiceError, UnitState,
};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";
const GATEWAY: &str = ":1.77";

/// The seam's fake: what the gateway's unit is, and the calls it was asked.
#[derive(Clone)]
struct FakeComponents {
    state: UnitState,
    asked: Arc<Mutex<Vec<String>>>,
}

impl FakeComponents {
    fn active() -> Self {
        Self::unit(UnitState::Active)
    }
    fn inactive() -> Self {
        Self::unit(UnitState::Inactive)
    }
    fn unit(state: UnitState) -> Self {
        Self {
            state,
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
        Ok(Some(self.state))
    }
    fn enabled(&self, c: Component) -> Result<bool, ServiceError> {
        self.note("enabled", c);
        Ok(true)
    }
    fn set_enabled(&self, c: Component, _on: bool) -> Result<(), ServiceError> {
        self.note("set_enabled", c);
        Ok(())
    }
}

/// The action record's sink: the lines in order.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl ActionLog for Log {
    fn record(&self, line: &str) {
        self.0.lock().expect("log").push(line.to_string());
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
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    dir
}

fn write_system(name: &str, text: &str) {
    std::fs::write(crate::paths::system_config_dir().join(name), text).expect("seed a system file");
}

fn read_system(name: &str) -> String {
    std::fs::read_to_string(crate::paths::system_config_dir().join(name)).expect("read a file")
}

fn system_exists(name: &str) -> bool {
    crate::paths::system_config_dir().join(name).exists()
}

/// A loopback port the test holds open: a bind on it fails while the listener lives.
fn held_port() -> (TcpListener, u16) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
    let port = listener.local_addr().expect("local addr").port();
    (listener, port)
}

/// A loopback port nothing holds (bound, read, released).
fn free_port() -> u16 {
    held_port().1
}

fn is_refused_with(answer: &Result<(), ManagerError>, key: &str) -> bool {
    matches!(answer, Err(ManagerError::Invalid(r)) if r.key == key)
}

// ── Failure paths first ──────────────────────────────────────────────────

/// 1a: a caller outside `pai` (no `configure` right) is refused, the file untouched
/// and no unit asked.
pub(crate) fn ns4_a_non_member_is_refused_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Gateway]\nListen = 127.0.0.1:23600\n";
    write_system("gateway.ini", text);
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(false), components.clone());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "127.0.0.1:23605",
        "127.0.0.1:23600",
    );
    assert!(
        matches!(answer, Err(ManagerError::NotAuthorized)),
        "NS4 1a: a non-member is NotAuthorized, got {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), text, "NS4 1a: nothing written");
    assert!(components.asked().is_empty(), "NS4 1a: no unit asked");
}

/// 1b: the gateway's own account is refused even when it holds the right.
pub(crate) fn ns4_the_gateway_account_is_refused_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Gateway]\nListen = 127.0.0.1:23600\n";
    write_system("gateway.ini", text);
    let authority = FakeAuthority::new(true).gateway(&Caller(GATEWAY.into()));
    let components = FakeComponents::active();
    let m = mgr(authority, components.clone());
    let answer = m.set_node_setting(
        &Caller(GATEWAY.into()),
        "gateway.listen",
        "127.0.0.1:23605",
        "127.0.0.1:23600",
    );
    assert!(
        matches!(answer, Err(ManagerError::NotAuthorized)),
        "NS4 1b: the gateway's account is NotAuthorized, got {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), text, "NS4 1b: nothing written");
    assert!(components.asked().is_empty(), "NS4 1b: no unit asked");
}

/// 2: a stale `expected` (the page's read is no longer the file's line) is `Changed`.
pub(crate) fn ns4_a_stale_expected_is_changed_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Gateway]\nListen = 127.0.0.1:23600\n";
    write_system("gateway.ini", text);
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "127.0.0.1:23605",
        "127.0.0.1:23999",
    );
    assert!(
        matches!(answer, Err(ManagerError::Changed)),
        "NS4 2: a stale expected is Changed, got {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), text, "NS4 2: nothing written");
}

/// 3a: an address another process holds is `node-listen-unavailable`, nothing written.
pub(crate) fn ns4_a_busy_port_is_node_listen_unavailable_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Gateway]\nListen = 127.0.0.1:23600\n";
    write_system("gateway.ini", text);
    let (_holder, port) = held_port();
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:23600",
    );
    assert!(
        is_refused_with(&answer, "node-listen-unavailable"),
        "NS4 3a: a busy port is node-listen-unavailable, got {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), text, "NS4 3a: nothing written");
}

/// 4: no `gateway.ini` (the package is not installed): `gateway-not-installed`, and
/// no file is created, even with the unit known to the service manager.
pub(crate) fn ns4_no_gateway_ini_is_gateway_not_installed_and_no_file_is_created_phase() {
    let _dir = fresh_root();
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "127.0.0.1:23605",
        "",
    );
    assert!(
        is_refused_with(&answer, "gateway-not-installed"),
        "NS4 4: no gateway.ini is gateway-not-installed, got {answer:?}"
    );
    assert!(
        !system_exists("gateway.ini"),
        "NS4 4: no gateway.ini is created"
    );
}

/// 8a: a value that is no address (a host name) is the NS1 check's refusal, as `Invalid`.
pub(crate) fn ns4_a_listen_that_is_no_address_is_invalid_phase() {
    let _dir = fresh_root();
    let text = "[Gateway]\nListen = 127.0.0.1:23600\n";
    write_system("gateway.ini", text);
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "localhost:23605",
        "127.0.0.1:23600",
    );
    assert!(
        is_refused_with(&answer, "node-listen-invalid"),
        "NS4 8a: a host name is node-listen-invalid, got {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), text, "NS4 8a: nothing written");
}

/// 8b: an engines' range holding the gateway's port is the NS1 check's refusal.
pub(crate) fn ns4_an_engine_range_holding_the_gateway_port_is_invalid_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23650\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "node.engine-ports",
        "23600-23700",
        "",
    );
    assert!(
        is_refused_with(&answer, "engine-ports-hold-component"),
        "NS4 8b: a range holding the gateway's port is engine-ports-hold-component, got {answer:?}"
    );
    assert!(
        !system_exists("manager.ini"),
        "NS4 8b: a refused range writes no manager.ini"
    );
}

// ── The write, the probe and the restart ─────────────────────────────────

/// 3b: the same port at its current holder passes: the value is the file's own
/// line, so nothing new is bound even while the test holds the port.
pub(crate) fn ns4_the_same_port_at_its_current_holder_passes_phase() {
    let _dir = fresh_root();
    let (_holder, port) = held_port();
    let current = format!("127.0.0.1:{port}");
    write_system("gateway.ini", &format!("[Gateway]\nListen = {current}\n"));
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        &current,
        &current,
    );
    assert!(
        answer.is_ok(),
        "NS4 3b: the current holder's own address passes, got {answer:?}"
    );
}

/// 5: a valid save writes exactly one effective line and keeps every other byte.
pub(crate) fn ns4_a_valid_save_writes_one_line_and_keeps_every_other_byte_phase() {
    let _dir = fresh_root();
    let port = free_port();
    write_system(
        "gateway.ini",
        "# keep me\n[Gateway]\n; note\nListen = 127.0.0.1:23600\nSource = manager\n\n[Tail]\nx = 2\n",
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:23600",
    );
    assert!(answer.is_ok(), "NS4 5: a valid save answers ok: {answer:?}");
    assert_eq!(
        read_system("gateway.ini"),
        format!(
            "# keep me\n[Gateway]\n; note\nListen = 127.0.0.1:{port}\nSource = manager\n\n[Tail]\nx = 2\n"
        ),
        "NS4 5: one Listen line changed, every other byte kept"
    );
}

/// 6a: an active gateway is restarted once after a save (`try_restart`, no `restart`).
pub(crate) fn ns4_an_active_gateway_is_restarted_once_after_a_save_phase() {
    let _dir = fresh_root();
    let port = free_port();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23600\n");
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:23600",
    );
    assert!(answer.is_ok(), "NS4 6a: the save answers ok: {answer:?}");
    let asked = components.asked();
    assert_eq!(
        asked
            .iter()
            .filter(|c| c.starts_with("try_restart"))
            .count(),
        1,
        "NS4 6a: an active gateway is try-restarted once: {asked:?}"
    );
    assert!(
        !asked.iter().any(|c| c.starts_with("restart ")),
        "NS4 6a: no plain restart: {asked:?}"
    );
}

/// 6b: an inactive gateway stays stopped: no `try_restart` after the save.
pub(crate) fn ns4_an_inactive_gateway_is_not_restarted_after_a_save_phase() {
    let _dir = fresh_root();
    let port = free_port();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23600\n");
    let components = FakeComponents::inactive();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:23600",
    );
    assert!(answer.is_ok(), "NS4 6b: the save answers ok: {answer:?}");
    let asked = components.asked();
    assert!(
        !asked.iter().any(|c| c.starts_with("try_restart")),
        "NS4 6b: an inactive gateway is not restarted: {asked:?}"
    );
}

/// 7: a save is one action record, naming the setting and the caller, never the value.
pub(crate) fn ns4_the_save_is_recorded_with_the_action_record_phase() {
    let _dir = fresh_root();
    let port = free_port();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23600\n");
    let log = Log::default();
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive()).with_log(log.clone());
    let new_value = format!("127.0.0.1:{port}");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        &new_value,
        "127.0.0.1:23600",
    );
    assert!(answer.is_ok(), "NS4 7: the save answers ok: {answer:?}");
    let lines = log.0.lock().expect("log").clone();
    assert!(
        lines.contains(
            &r#"action="set_node_setting" target="gateway.listen" caller=":1.42" principal=- account="operator" outcome=ok"#
                .to_string()
        ),
        "NS4 7: one record line for the save: {lines:?}"
    );
    assert!(
        !lines.join("\n").contains(&new_value),
        "NS4 7: the record never holds the value: {lines:?}"
    );
}

// ── Review defects of NS4a (D1 to D3) and the gaps the review named ──────

fn seed_manager_ini(text: &str) {
    write_system("manager.ini", text);
}

fn seed_instances_ini(text: &str) {
    let path = crate::paths::instances_ini();
    std::fs::create_dir_all(path.parent().expect("the engine config folder")).expect("the folder");
    std::fs::write(path, text).expect("seed instances.ini");
}

/// D1: the component keeps its port and takes a new IP: the new address is probed
/// on port 0 (the port is its own, held by the test), so the save passes and the
/// one line changes.
pub(crate) fn ns4_a_new_ip_on_the_components_own_port_passes_phase() {
    let _dir = fresh_root();
    let (_holder, port) = held_port();
    write_system(
        "gateway.ini",
        &format!("[Gateway]\nListen = 127.0.0.1:{port}\n"),
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        &format!("0.0.0.0:{port}"),
        &format!("127.0.0.1:{port}"),
    );
    assert!(
        answer.is_ok(),
        "D1: a new IP on the same port passes, got {answer:?}"
    );
    assert_eq!(
        read_system("gateway.ini"),
        format!("[Gateway]\nListen = 0.0.0.0:{port}\n"),
        "D1: one line written"
    );
}

/// D2 (engines' range): the gateway's port inside `EnginePorts` is
/// `node-port-in-engine-range` (NS1's check), nothing written.
pub(crate) fn ns4_a_gateway_port_in_the_engines_range_is_refused_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Gateway]\nListen = 127.0.0.1:23600\n";
    write_system("gateway.ini", text);
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "127.0.0.1:23650",
        "127.0.0.1:23600",
    );
    assert!(
        is_refused_with(&answer, "node-port-in-engine-range"),
        "D2: a port in the engines' range is node-port-in-engine-range, got {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), text, "D2: nothing written");
}

/// D2 (web UI): the gateway's port the web UI (`bff.ini`) holds is refused as
/// `AddressInUse` (NS1's `InUse`), nothing written.
pub(crate) fn ns4_a_gateway_port_the_web_ui_holds_is_refused_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Gateway]\nListen = 127.0.0.1:23600\n";
    write_system("gateway.ini", text);
    write_system("bff.ini", "[Bff]\nListen = 127.0.0.1:23601\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "127.0.0.1:23601",
        "127.0.0.1:23600",
    );
    assert!(
        matches!(answer, Err(ManagerError::AddressInUse(_))),
        "D2: the web UI's port is AddressInUse, got {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), text, "D2: nothing written");
}

/// D2 (instances): the gateway's port an instance's record holds is
/// `AddressInUse` naming the instance by its display name (`ids::instance_display`:
/// the label, else `<engine> :<port>`), nothing written.
pub(crate) fn ns4_a_gateway_port_an_instance_holds_is_refused_naming_the_instance_phase() {
    let _dir = fresh_root();
    let text = "[Gateway]\nListen = 127.0.0.1:23600\n";
    write_system("gateway.ini", text);
    seed_instances_ini("[1a2b3c4d]\nInstanceProfile = default\nPort = 23605\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "127.0.0.1:23605",
        "127.0.0.1:23600",
    );
    assert!(
        matches!(&answer, Err(ManagerError::AddressInUse(name)) if name == "llama.cpp :23605"),
        "D2: an instance's port is AddressInUse naming its display name, got {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), text, "D2: nothing written");
}

/// D3: an empty range with `expected` the current line removes the line; the
/// section stays, the default applies. Not `engine-ports-invalid`.
pub(crate) fn ns4_an_empty_engine_range_with_the_current_line_removes_the_line_phase() {
    let _dir = fresh_root();
    seed_manager_ini("[Node]\nEnginePorts = 23700-23710\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "node.engine-ports",
        "",
        "23700-23710",
    );
    assert!(
        answer.is_ok(),
        "D3: an empty range removes the line, got {answer:?}"
    );
    let text = read_system("manager.ini");
    assert!(
        !text.contains("EnginePorts"),
        "D3: the line is removed: {text:?}"
    );
    assert!(text.contains("[Node]"), "D3: the section stays: {text:?}");
}

/// An unknown key is refused by the closed list (`node-setting-unknown`) for a
/// member, and nothing is written or created.
pub(crate) fn ns4_an_unknown_key_is_refused_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(&Caller(DESKTOP.into()), "bogus", "x", "");
    assert!(
        is_refused_with(&answer, "node-setting-unknown"),
        "an unknown key is node-setting-unknown, got {answer:?}"
    );
    assert!(
        !system_exists("gateway.ini"),
        "an unknown key writes no gateway.ini"
    );
    assert!(
        !system_exists("manager.ini"),
        "an unknown key writes no manager.ini"
    );
}

/// The gate comes before the key: a non-member naming an unknown key is
/// `NotAuthorized`, not the key's refusal.
pub(crate) fn ns4_an_unknown_key_for_a_non_member_is_not_authorized_phase() {
    let _dir = fresh_root();
    let m = mgr(FakeAuthority::new(false), FakeComponents::inactive());
    let answer = m.set_node_setting(&Caller(DESKTOP.into()), "bogus", "x", "");
    assert!(
        matches!(answer, Err(ManagerError::NotAuthorized)),
        "the gate first: a non-member is NotAuthorized, got {answer:?}"
    );
}

/// A valid `node.engine-ports` write changes its one line, every other byte kept.
pub(crate) fn ns4_a_valid_engine_ports_write_changes_one_line_phase() {
    let _dir = fresh_root();
    seed_manager_ini("[Node]\nEnginePorts = 23700-23710\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "node.engine-ports",
        "23720-23730",
        "23700-23710",
    );
    assert!(answer.is_ok(), "a valid range is saved, got {answer:?}");
    assert_eq!(
        read_system("manager.ini"),
        "[Node]\nEnginePorts = 23720-23730\n",
        "one line changed"
    );
}

/// A stale `expected` on `node.engine-ports` is `Changed`, nothing written.
pub(crate) fn ns4_a_stale_engine_ports_expected_is_changed_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Node]\nEnginePorts = 23700-23710\n";
    seed_manager_ini(text);
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "node.engine-ports",
        "23720-23730",
        "23600-23610",
    );
    assert!(
        matches!(answer, Err(ManagerError::Changed)),
        "a stale expected is Changed, got {answer:?}"
    );
    assert_eq!(read_system("manager.ini"), text, "nothing written");
}

/// A bad range with a stale `expected` answers the value's refusal
/// (`engine-ports-invalid`), not `Changed`: the value is judged first.
pub(crate) fn ns4_a_bad_engine_range_with_a_stale_expected_is_its_refusal_not_changed_phase() {
    let _dir = fresh_root();
    let text = "[Node]\nEnginePorts = 23700-23710\n";
    seed_manager_ini(text);
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "node.engine-ports",
        "9-1",
        "23600-23610",
    );
    assert!(
        is_refused_with(&answer, "engine-ports-invalid"),
        "a bad range is engine-ports-invalid, not Changed, got {answer:?}"
    );
    assert_eq!(read_system("manager.ini"), text, "nothing written");
}

// ── NS4b: the `As` form (a principal the bff vouches for) and the empty value ──

/// The bff's account in these tests (the authority taking it for the bff).
const BFF: &str = ":1.9";

/// The bff calling for `principal`, the `As` form's requester.
fn as_principal(principal: &str) -> Requester {
    Requester {
        caller: Caller(BFF.into()),
        principal: Some(Principal(principal.into())),
    }
}

/// NS4b 1a: the bff vouching for a `pai` member writes the setting; the action
/// record names the principal and never the value.
pub(crate) fn ns4b_a_bff_naming_a_member_writes_and_the_record_names_the_principal_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23600\n");
    let port = free_port();
    let log = Log::default();
    let authority = FakeAuthority::new(true).bff(&Caller(BFF.into()));
    let m = mgr(authority, FakeComponents::inactive()).with_log(log.clone());
    let new_value = format!("127.0.0.1:{port}");
    let answer = m.set_node_setting(
        &as_principal("alice"),
        "gateway.listen",
        &new_value,
        "127.0.0.1:23600",
    );
    assert!(
        answer.is_ok(),
        "NS4b 1a: the bff's write for a member answers ok: {answer:?}"
    );
    assert_eq!(
        read_system("gateway.ini"),
        format!("[Gateway]\nListen = 127.0.0.1:{port}\n"),
        "NS4b 1a: the one line is written"
    );
    let lines = log.0.lock().expect("log").clone();
    assert!(
        lines.iter().any(|l| l.contains("set_node_setting")
            && l.contains("gateway.listen")
            && l.contains("principal=\"alice\"")
            && l.contains("outcome=ok")),
        "NS4b 1a: one record names the principal: {lines:?}"
    );
    assert!(
        !lines.join("\n").contains(&new_value),
        "NS4b 1a: the record never holds the value: {lines:?}"
    );
}

/// NS4b 1b: the bff vouching for a name outside `pai` is `NotAuthorized`, the file
/// untouched and no unit asked.
pub(crate) fn ns4b_a_bff_naming_a_non_member_is_refused_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Gateway]\nListen = 127.0.0.1:23600\n";
    write_system("gateway.ini", text);
    let components = FakeComponents::inactive();
    let authority = FakeAuthority::new(true).bff(&Caller(BFF.into()));
    let m = mgr(authority, components.clone());
    let answer = m.set_node_setting(
        &as_principal("bob"),
        "gateway.listen",
        "127.0.0.1:23605",
        "127.0.0.1:23600",
    );
    assert!(
        matches!(answer, Err(ManagerError::NotAuthorized)),
        "NS4b 1b: a name outside pai is NotAuthorized, got {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), text, "NS4b 1b: nothing written");
    assert!(components.asked().is_empty(), "NS4b 1b: no unit asked");
}

/// NS4b 4: an empty `gateway.listen` removes the line, and the default it falls
/// back to (127.0.0.1:23600) is judged first against the engines' range. The
/// file's current line (24601) lies outside the range, so only the default can
/// be the refusal: `node-port-in-engine-range` naming 23600, nothing written.
pub(crate) fn ns4b_an_empty_gateway_listen_judges_the_default_port_against_the_engines_range_phase()
{
    let _dir = fresh_root();
    let text = "[Gateway]\nListen = 127.0.0.1:24601\n";
    write_system("gateway.ini", text);
    seed_manager_ini("[Node]\nEnginePorts = 23600-23699\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "",
        "127.0.0.1:24601",
    );
    let refusal = match &answer {
        Err(ManagerError::Invalid(r)) => r.clone(),
        other => panic!("NS4b 4: the default is judged and refused, got {other:?}"),
    };
    assert_eq!(
        refusal.key, "node-port-in-engine-range",
        "NS4b 4: the key names the range"
    );
    assert!(
        refusal.values.iter().any(|v| v == "23600"),
        "NS4b 4: the refusal names the default port: {:?}",
        refusal.values
    );
    assert_eq!(read_system("gateway.ini"), text, "NS4b 4: nothing written");
}

/// NS4b 5: an empty `gateway.listen` removes the line without probing the default
/// port: 127.0.0.1:23600 is held here by a listener, outside the engines' range and
/// the web UI's port, and the save is Ok with the line gone. No bind of the default.
pub(crate) fn ns4b_an_empty_gateway_listen_with_the_default_port_busy_removes_the_line_phase() {
    let _dir = fresh_root();
    let held = match TcpListener::bind("127.0.0.1:23600") {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("skipped: 127.0.0.1:23600 is taken on this host ({e})");
            return;
        }
    };
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23605\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::inactive());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "",
        "127.0.0.1:23605",
    );
    assert!(
        answer.is_ok(),
        "NS4b 5: the removal is not probed, so a busy default is no refusal: {answer:?}"
    );
    assert!(
        !read_system("gateway.ini").contains("Listen"),
        "NS4b 5: the line is removed: {:?}",
        read_system("gateway.ini")
    );
    drop(held);
}
