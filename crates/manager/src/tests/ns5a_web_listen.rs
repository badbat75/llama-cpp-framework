//! NS5a of "Settings for PAI's own components" (ARCHITECTURE.md, step 13f,
//! "NS5 as designed on what NS4 built"): the manager's `SetNodeSetting` for
//! `web.listen`, its probe, its write and the restart of the web service.
//!
//! Names the tests assume, the contract for the coder:
//! - `Manager::set_node_setting` answers `Ok` for `web.listen` (the closed list's
//!   `Setting::WebListen`, today answered `Io(Unsupported)`);
//! - `Manager::with_component_grace(self, Duration) -> Self`: the wait before the
//!   restart of a component the save moved (a long grace: `restart` not yet called
//!   when the save answers; zero: `restart(Bff)` called once, on a thread of its
//!   own). The stub trait at the foot of this file stands in until the coder adds
//!   the builder: delete it then;
//! - a refusal writes nothing and calls no restart; an empty value writes
//!   `Listen = 127.0.0.1:23601` (judged as that value);
//! - the probe judges the effective address of a file with no `Listen` line (the
//!   bff on 8590, the gateway on 23600), for both components;
//! - the restart's record is one action line `action="restart_component"` naming
//!   the component (`bff`) and its outcome.
//!
//! Every phase redirects the data root, so each runs as an isolated test
//! (registered in `tests/mod.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{
    ActionLog, Caller, Component, ComponentControl, Manager, ManagerError, ServiceError, UnitState,
};
use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";
const GATEWAY: &str = ":1.77";

/// The seam's fake: what the web service's unit is, the calls it was asked, and
/// whether a restart fails.
#[derive(Clone)]
struct FakeComponents {
    state: UnitState,
    restart_fails: bool,
    asked: Arc<Mutex<Vec<String>>>,
}

impl FakeComponents {
    fn active() -> Self {
        Self::unit(UnitState::Active, false)
    }
    fn inactive() -> Self {
        Self::unit(UnitState::Inactive, false)
    }
    fn failing_restart() -> Self {
        Self::unit(UnitState::Active, true)
    }
    fn unit(state: UnitState, restart_fails: bool) -> Self {
        Self {
            state,
            restart_fails,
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
        if self.restart_fails {
            return Err(ServiceError("restart refused by the fake".into()));
        }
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

/// A manager whose restarts wait `grace` after a save.
fn mgr_with_grace(components: FakeComponents, grace: Duration) -> Mgr {
    mgr(FakeAuthority::new(true), components).with_component_grace(grace)
}

/// A grace no test waits out: the restart is never reached inside a pin.
const LONG_GRACE: Duration = Duration::from_secs(3600);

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

fn seed_instances_ini(text: &str) {
    let path = crate::paths::instances_ini();
    std::fs::create_dir_all(path.parent().expect("the engine config folder")).expect("the folder");
    std::fs::write(path, text).expect("seed instances.ini");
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

/// Waits, bounded, until a call containing `what` is recorded; returns the calls.
fn wait_for_asked(components: &FakeComponents, what: &str) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let asked = components.asked();
        if asked.iter().any(|c| c.contains(what)) || Instant::now() >= deadline {
            return asked;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Waits, bounded, until an action line containing `what` is recorded.
fn wait_for_line(log: &Log, what: &str) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let lines = log.0.lock().expect("log").clone();
        if lines.iter().any(|l| l.contains(what)) || Instant::now() >= deadline {
            return lines;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn restarts(asked: &[String]) -> Vec<&String> {
    asked.iter().filter(|c| c.contains("restart")).collect()
}

// ── The write and the restart ────────────────────────────────────────────

/// 1a: a valid save writes the `Listen` line and keeps every other line of bff.ini.
pub(crate) fn ns5a_a_valid_save_writes_the_listen_line_and_keeps_the_other_lines_phase() {
    let _dir = fresh_root();
    let port = free_port();
    write_system(
        "bff.ini",
        "# keep me\n[Bff]\n; note\nListen = 127.0.0.1:8590\nSource = manager\n\n[Tail]\nx = 2\n",
    );
    let m = mgr_with_grace(FakeComponents::active(), LONG_GRACE);
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:8590",
    );
    assert!(
        answer.is_ok(),
        "NS5a 1a: a valid save answers ok: {answer:?}"
    );
    assert_eq!(
        read_system("bff.ini"),
        format!(
            "# keep me\n[Bff]\n; note\nListen = 127.0.0.1:{port}\nSource = manager\n\n[Tail]\nx = 2\n"
        ),
        "NS5a 1a: one Listen line changed, every other line kept"
    );
}

/// 1b: with a long grace the save answers before the web service is restarted.
pub(crate) fn ns5a_a_long_grace_does_not_restart_the_bff_when_the_save_answers_phase() {
    let _dir = fresh_root();
    let port = free_port();
    write_system("bff.ini", "[Bff]\nListen = 127.0.0.1:8590\n");
    let components = FakeComponents::active();
    let m = mgr_with_grace(components.clone(), LONG_GRACE);
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:8590",
    );
    assert!(answer.is_ok(), "NS5a 1b: the save answers ok: {answer:?}");
    assert!(
        restarts(&components.asked()).is_empty(),
        "NS5a 1b: no restart before the grace ends: {:?}",
        components.asked()
    );
}

/// 1c: with zero grace the web service is restarted exactly once after the save.
pub(crate) fn ns5a_a_zero_grace_restarts_the_bff_once_after_the_save_phase() {
    let _dir = fresh_root();
    let port = free_port();
    write_system("bff.ini", "[Bff]\nListen = 127.0.0.1:8590\n");
    let components = FakeComponents::active();
    let m = mgr_with_grace(components.clone(), Duration::ZERO);
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:8590",
    );
    assert!(answer.is_ok(), "NS5a 1c: the save answers ok: {answer:?}");
    let asked = wait_for_asked(&components, "restart Bff");
    assert_eq!(
        asked.iter().filter(|c| *c == "restart Bff").count(),
        1,
        "NS5a 1c: restart(Bff) called exactly once: {asked:?}"
    );
}

// ── Refusals: nothing written, no restart ────────────────────────────────

/// 2a: an address inside the engines' range is `node-port-in-engine-range`.
pub(crate) fn ns5a_a_port_in_the_engines_range_is_refused_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Bff]\nListen = 127.0.0.1:8590\n";
    write_system("bff.ini", text);
    let components = FakeComponents::active();
    let m = mgr_with_grace(components.clone(), Duration::ZERO);
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        "127.0.0.1:23650",
        "127.0.0.1:8590",
    );
    assert!(
        is_refused_with(&answer, "node-port-in-engine-range"),
        "NS5a 2a: a port in the engines' range is refused, got {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), text, "NS5a 2a: nothing written");
    assert!(
        restarts(&components.asked()).is_empty(),
        "NS5a 2a: no restart: {:?}",
        components.asked()
    );
}

/// 2b: the gateway's port, the reserved 23600 when there is no gateway.ini, is
/// `AddressInUse`, nothing written.
pub(crate) fn ns5a_the_reserved_gateway_port_is_refused_when_there_is_no_gateway_ini_phase() {
    let _dir = fresh_root();
    let text = "[Bff]\nListen = 127.0.0.1:8590\n";
    write_system("bff.ini", text);
    let components = FakeComponents::active();
    let m = mgr_with_grace(components.clone(), Duration::ZERO);
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        "127.0.0.1:23600",
        "127.0.0.1:8590",
    );
    assert!(
        matches!(answer, Err(ManagerError::AddressInUse(_))),
        "NS5a 2b: the reserved gateway port is AddressInUse, got {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), text, "NS5a 2b: nothing written");
    assert!(
        restarts(&components.asked()).is_empty(),
        "NS5a 2b: no restart: {:?}",
        components.asked()
    );
}

/// 2c: an instance's port is `AddressInUse` naming the instance by its display name.
pub(crate) fn ns5a_an_instance_port_is_refused_naming_the_instance_phase() {
    let _dir = fresh_root();
    let text = "[Bff]\nListen = 127.0.0.1:8590\n";
    write_system("bff.ini", text);
    seed_instances_ini("[1a2b3c4d]\nInstanceProfile = default\nPort = 23605\n");
    let components = FakeComponents::active();
    let m = mgr_with_grace(components.clone(), Duration::ZERO);
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        "127.0.0.1:23605",
        "127.0.0.1:8590",
    );
    assert!(
        matches!(&answer, Err(ManagerError::AddressInUse(name)) if name == "llama.cpp :23605"),
        "NS5a 2c: an instance's port is AddressInUse naming it, got {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), text, "NS5a 2c: nothing written");
    assert!(
        restarts(&components.asked()).is_empty(),
        "NS5a 2c: no restart: {:?}",
        components.asked()
    );
}

/// 2d: a port below 1024 is `node-listen-invalid`.
pub(crate) fn ns5a_a_port_below_1024_is_node_listen_invalid_phase() {
    let _dir = fresh_root();
    let text = "[Bff]\nListen = 127.0.0.1:8590\n";
    write_system("bff.ini", text);
    let components = FakeComponents::active();
    let m = mgr_with_grace(components.clone(), Duration::ZERO);
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        "127.0.0.1:80",
        "127.0.0.1:8590",
    );
    assert!(
        is_refused_with(&answer, "node-listen-invalid"),
        "NS5a 2d: a port below 1024 is node-listen-invalid, got {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), text, "NS5a 2d: nothing written");
    assert!(
        restarts(&components.asked()).is_empty(),
        "NS5a 2d: no restart: {:?}",
        components.asked()
    );
}

/// 2e: a stale `expected` is `Changed`, nothing written, no restart.
pub(crate) fn ns5a_a_stale_expected_is_changed_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Bff]\nListen = 127.0.0.1:8590\n";
    write_system("bff.ini", text);
    let components = FakeComponents::active();
    let m = mgr_with_grace(components.clone(), Duration::ZERO);
    let port = free_port();
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:9999",
    );
    assert!(
        matches!(answer, Err(ManagerError::Changed)),
        "NS5a 2e: a stale expected is Changed, got {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), text, "NS5a 2e: nothing written");
    assert!(
        restarts(&components.asked()).is_empty(),
        "NS5a 2e: no restart: {:?}",
        components.asked()
    );
}

/// 2f: a value equal to the file's line answers ok, writes nothing, restarts nothing.
pub(crate) fn ns5a_a_value_equal_to_the_line_writes_and_restarts_nothing_phase() {
    let _dir = fresh_root();
    let text = "[Bff]\nListen = 127.0.0.1:9000\n";
    write_system("bff.ini", text);
    let components = FakeComponents::active();
    let m = mgr_with_grace(components.clone(), Duration::ZERO);
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        "127.0.0.1:9000",
        "127.0.0.1:9000",
    );
    assert!(
        answer.is_ok(),
        "NS5a 2f: the same value answers ok: {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), text, "NS5a 2f: nothing written");
    assert!(
        restarts(&components.asked()).is_empty(),
        "NS5a 2f: no restart: {:?}",
        components.asked()
    );
}

// ── The empty value ──────────────────────────────────────────────────────

/// 3a: an empty value writes the install address `Listen = 127.0.0.1:23601`.
pub(crate) fn ns5a_an_empty_value_writes_the_install_listen_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", "[Bff]\nListen = 127.0.0.1:9000\n");
    // The probe answers "free" and records the address it was asked: no real port is bound.
    let asked: Arc<Mutex<Vec<SocketAddr>>> = Arc::default();
    let record = asked.clone();
    let m =
        mgr_with_grace(FakeComponents::active(), LONG_GRACE).with_bind_probe(move |addr, _held| {
            record.lock().expect("asked").push(addr);
            true
        });
    let answer = m.set_node_setting(&Caller(DESKTOP.into()), "web.listen", "", "127.0.0.1:9000");
    assert!(
        answer.is_ok(),
        "NS5a 3a: the empty value answers ok: {answer:?}"
    );
    let probed: SocketAddr = "127.0.0.1:23601".parse().expect("an address");
    assert!(
        asked.lock().expect("asked").contains(&probed),
        "NS5a 3a: the install address is probed: {:?}",
        asked.lock().expect("asked")
    );
    assert_eq!(
        read_system("bff.ini"),
        "[Bff]\nListen = 127.0.0.1:23601\n",
        "NS5a 3a: the install address is written"
    );
}

/// 3b: the empty value is judged as the install address: an instance holding
/// 23601 refuses it, nothing written.
pub(crate) fn ns5a_an_empty_value_is_refused_when_an_instance_holds_the_install_port_phase() {
    let _dir = fresh_root();
    let text = "[Bff]\nListen = 127.0.0.1:9000\n";
    write_system("bff.ini", text);
    seed_instances_ini("[1a2b3c4d]\nInstanceProfile = default\nPort = 23601\n");
    let m = mgr_with_grace(FakeComponents::active(), Duration::ZERO);
    let answer = m.set_node_setting(&Caller(DESKTOP.into()), "web.listen", "", "127.0.0.1:9000");
    assert!(
        matches!(&answer, Err(ManagerError::AddressInUse(name)) if name == "llama.cpp :23601"),
        "NS5a 3b: the install port held by an instance is AddressInUse, got {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), text, "NS5a 3b: nothing written");
}

// ── The probe of a file with no `Listen` line ────────────────────────────

/// 4a: a bff.ini with no `Listen` (the bff on 8590) moved to the wildcard on the
/// same port passes while the test holds 127.0.0.1:8590.
pub(crate) fn ns5a_a_bff_with_no_listen_line_moves_to_the_wildcard_on_its_own_port_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", "[Bff]\nSource = manager\n");
    // The bff's own port 8590 is in use (held by the component), any address on it;
    // port 0 and other ports are free. The old wildcard probe on 8590 is refused.
    let asked: Arc<Mutex<Vec<SocketAddr>>> = Arc::default();
    let record = asked.clone();
    let m =
        mgr_with_grace(FakeComponents::active(), LONG_GRACE).with_bind_probe(move |addr, _held| {
            record.lock().expect("asked").push(addr);
            addr.port() != 8590
        });
    let answer = m.set_node_setting(&Caller(DESKTOP.into()), "web.listen", "0.0.0.0:8590", "");
    assert!(
        !asked.lock().expect("asked").is_empty(),
        "NS5a 4a: the new address is judged by the probe"
    );
    assert!(
        answer.is_ok(),
        "NS5a 4a: the bff's own port is not node-listen-unavailable: {answer:?}"
    );
    assert_eq!(
        read_system("bff.ini"),
        "[Bff]\nSource = manager\nListen = 0.0.0.0:8590\n",
        "NS5a 4a: the one line written (appended at the section's end)"
    );
}

/// 4b: the same for gateway.listen on 23600 (a gateway.ini with no `Listen`).
pub(crate) fn ns5a_a_gateway_with_no_listen_line_moves_to_the_wildcard_on_its_own_port_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nSource = manager\n");
    // The gateway's own port 23600 is in use (held by the component), any address on it.
    let asked: Arc<Mutex<Vec<SocketAddr>>> = Arc::default();
    let record = asked.clone();
    let m = mgr_with_grace(FakeComponents::inactive(), LONG_GRACE).with_bind_probe(
        move |addr, _held| {
            record.lock().expect("asked").push(addr);
            addr.port() != 23600
        },
    );
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "0.0.0.0:23600",
        "",
    );
    assert!(
        !asked.lock().expect("asked").is_empty(),
        "NS5a 4b: the new address is judged by the probe"
    );
    assert!(
        answer.is_ok(),
        "NS5a 4b: the gateway's own port is not node-listen-unavailable: {answer:?}"
    );
    assert_eq!(
        read_system("gateway.ini"),
        "[Gateway]\nSource = manager\nListen = 0.0.0.0:23600\n",
        "NS5a 4b: the one line written (appended at the section's end)"
    );
}

// ── Who may save ─────────────────────────────────────────────────────────

/// 5a: a caller outside `pai` is refused, nothing written, no restart.
pub(crate) fn ns5a_a_non_member_is_refused_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Bff]\nListen = 127.0.0.1:8590\n";
    write_system("bff.ini", text);
    let components = FakeComponents::active();
    let m = Manager::new(
        FakeService::new(),
        FakeAuthority::new(false),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_components(components.clone())
    .with_component_grace(Duration::ZERO);
    let port = free_port();
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:8590",
    );
    assert!(
        matches!(answer, Err(ManagerError::NotAuthorized)),
        "NS5a 5a: a non-member is NotAuthorized, got {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), text, "NS5a 5a: nothing written");
    assert!(
        restarts(&components.asked()).is_empty(),
        "NS5a 5a: no restart: {:?}",
        components.asked()
    );
}

/// 5b: the gateway's own account is refused even when it holds the right.
pub(crate) fn ns5a_the_gateway_account_is_refused_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Bff]\nListen = 127.0.0.1:8590\n";
    write_system("bff.ini", text);
    let authority = FakeAuthority::new(true).gateway(&Caller(GATEWAY.into()));
    let components = FakeComponents::active();
    let m = mgr(authority, components.clone()).with_component_grace(Duration::ZERO);
    let port = free_port();
    let answer = m.set_node_setting(
        &Caller(GATEWAY.into()),
        "web.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:8590",
    );
    assert!(
        matches!(answer, Err(ManagerError::NotAuthorized)),
        "NS5a 5b: the gateway's account is NotAuthorized, got {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), text, "NS5a 5b: nothing written");
    assert!(
        restarts(&components.asked()).is_empty(),
        "NS5a 5b: no restart: {:?}",
        components.asked()
    );
}

// ── The restart's record ─────────────────────────────────────────────────

/// 6a: a restart that succeeds is one `restart_component` record naming the bff, `outcome=ok`.
pub(crate) fn ns5a_a_restart_that_succeeds_is_recorded_as_restart_component_ok_phase() {
    let _dir = fresh_root();
    let port = free_port();
    write_system("bff.ini", "[Bff]\nListen = 127.0.0.1:8590\n");
    let log = Log::default();
    let m = mgr_with_grace(FakeComponents::active(), Duration::ZERO).with_log(log.clone());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:8590",
    );
    assert!(answer.is_ok(), "NS5a 6a: the save answers ok: {answer:?}");
    let lines = wait_for_line(&log, "restart_component");
    let record = lines
        .iter()
        .find(|l| l.contains("action=\"restart_component\""))
        .unwrap_or_else(|| panic!("NS5a 6a: no restart_component record: {lines:?}"));
    assert!(
        record.contains("bff") && record.contains("outcome=ok"),
        "NS5a 6a: the record names the bff and its outcome ok: {record}"
    );
    assert!(
        record.contains(r#" account="operator" "#),
        "NS5a 6a: the record names the caller's account, as the authority gives it: {record}"
    );
}

/// 6b: a restart that fails is recorded with its outcome, not as ok.
pub(crate) fn ns5a_a_restart_that_fails_is_recorded_with_its_outcome_phase() {
    let _dir = fresh_root();
    let port = free_port();
    write_system("bff.ini", "[Bff]\nListen = 127.0.0.1:8590\n");
    let log = Log::default();
    let m = mgr_with_grace(FakeComponents::failing_restart(), Duration::ZERO).with_log(log.clone());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &format!("127.0.0.1:{port}"),
        "127.0.0.1:8590",
    );
    assert!(answer.is_ok(), "NS5a 6b: the save answers ok: {answer:?}");
    let lines = wait_for_line(&log, "restart_component");
    let record = lines
        .iter()
        .find(|l| l.contains("action=\"restart_component\""))
        .unwrap_or_else(|| panic!("NS5a 6b: no restart_component record: {lines:?}"));
    assert!(
        record.contains("bff") && !record.contains("outcome=ok"),
        "NS5a 6b: the record names the bff and a failed outcome: {record}"
    );
    assert!(
        record.contains(r#" account="operator" "#),
        "NS5a 6b: the failed restart's record names the caller's account too: {record}"
    );
}

/// 3c: a valid new `web.listen` the bind probe refuses is `node-listen-unavailable`:
/// nothing written, no restart, and the probe judged the bff's effective address
/// (the file's `Listen` line here, 127.0.0.1:9000).
pub(crate) fn ns5a_a_probe_refusal_is_node_listen_unavailable_and_nothing_is_written_phase() {
    let _dir = fresh_root();
    let text = "[Bff]\nListen = 127.0.0.1:9000\n";
    write_system("bff.ini", text);
    let new_value = format!("127.0.0.1:{}", free_port());
    let held_seen: Arc<Mutex<Vec<Option<SocketAddr>>>> = Arc::default();
    let record = held_seen.clone();
    let components = FakeComponents::active();
    let m =
        mgr_with_grace(components.clone(), Duration::ZERO).with_bind_probe(move |_addr, held| {
            record.lock().expect("held").push(held);
            false
        });
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &new_value,
        "127.0.0.1:9000",
    );
    assert!(
        is_refused_with(&answer, "node-listen-unavailable"),
        "NS5a 3c: a refused probe answers node-listen-unavailable, got {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), text, "NS5a 3c: nothing written");
    assert!(
        restarts(&components.asked()).is_empty(),
        "NS5a 3c: no restart: {:?}",
        components.asked()
    );
    let want: SocketAddr = "127.0.0.1:9000".parse().expect("an address");
    assert_eq!(
        *held_seen.lock().expect("held"),
        vec![Some(want)],
        "NS5a 3c: the probe is asked with the bff's effective address as held"
    );
}
