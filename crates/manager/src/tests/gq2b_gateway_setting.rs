//! GQ2b of "Waiting for a place" (ARCHITECTURE.md, the GQ2 part): the manager's
//! `SetNodeSetting` for the one setting `gateway` (the address and the four
//! figures of `gateway.ini` in one save), the figures' reading, and the
//! `gateway.listen` forms that keep the figure lines.
//!
//! Names the tests assume, the contract for the coder:
//! - `set_node_setting(&Caller, "gateway", <json>, expected)`, the value an object of
//!   `bind`, `port`, `inFlight`, `queueLength`, `queueWait`, `bodySize`; an absent
//!   member keeps its line, `null` removes it; the figures judged with
//!   `pai_core::gateway_cfg::judge_*`; `expected` the revision
//!   `setting_revision("gateway")` answers.
//! - `setting_revision("gateway")`: the SHA-256 of the seven lines (`Bind`, `Port`,
//!   `Listen`, `InFlight`, `QueueLength`, `QueueWait`, `BodySize`).
//! - `Manager::gateway_figures(&Caller)`: the read, `Ok(None)` while no `gateway.ini`
//!   (the `GQ2B STUB` in `service.rs`; the design puts the row in `NodeSettings`, a
//!   field the reply does not carry yet, so this pins the reading alone).
//!
//! Every phase redirects the data root, so each runs as an isolated test
//! (registered in `tests/mod.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{
    ActionLog, Caller, Component, ComponentControl, Manager, ManagerError, ServiceError, UnitState,
};
use pai_core::bind::{Bind, Raw};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";

/// The gateway's file as a bind choice on the shipped port, every figure set.
const BASE: &str = "[Gateway]\nBind = localhost\nPort = 23600\nInFlight = 32\nQueueLength = 256\nQueueWait = 30\nBodySize = 32\n";

/// The component seam's fake: the gateway unit's state and the calls asked.
#[derive(Clone)]
struct FakeComponents {
    state: UnitState,
    asked: Arc<Mutex<Vec<String>>>,
}

impl FakeComponents {
    fn active() -> Self {
        Self {
            state: UnitState::Active,
            asked: Arc::default(),
        }
    }
    fn inactive() -> Self {
        Self {
            state: UnitState::Inactive,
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

fn ip(text: &str) -> IpAddr {
    text.parse().expect("an IP address")
}

/// The machine every phase runs on: a loopback and one private interface.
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
            addrs: vec![ip("192.168.1.5")],
        },
    ]
}

/// A manager whose bind probe binds nothing: no pin takes a real port.
fn mgr(authority: FakeAuthority, components: FakeComponents) -> Mgr {
    Manager::new(FakeService::new(), authority, FakeResolver::lan())
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new())
        .with_components(components)
        .with_interfaces(machine)
        .with_bind_probe(|_, _| true)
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

fn system_exists(name: &str) -> bool {
    crate::paths::system_config_dir().join(name).exists()
}

fn is_refused_with(answer: &Result<(), ManagerError>, key: &str) -> bool {
    matches!(answer, Err(ManagerError::Invalid(r)) if r.key == key)
}

/// The full value: the bind choice of [`BASE`] and its four figures.
fn full() -> serde_json::Value {
    serde_json::json!({
        "bind": "localhost",
        "port": 23600,
        "inFlight": 32,
        "queueLength": 256,
        "queueWait": 30,
        "bodySize": 32
    })
}

/// The `gateway` save of a value (a JSON object as text) against `expected`.
fn save_text(m: &Mgr, value: &str, expected: &str) -> Result<(), ManagerError> {
    m.set_node_setting(&Caller(DESKTOP.into()), "gateway", value, expected)
}

fn save(m: &Mgr, value: &serde_json::Value, expected: &str) -> Result<(), ManagerError> {
    save_text(m, &value.to_string(), expected)
}

fn revision(m: &Mgr) -> String {
    m.setting_revision("gateway")
        .expect("GQ2b: the gateway's section revision")
}

fn parsed() -> pai_core::gateway_cfg::Config {
    pai_core::gateway_cfg::parse(&read_system("gateway.ini")).expect("the gateway.ini parses")
}

// ── Failure paths first ──────────────────────────────────────────────────

/// No `gateway.ini`: `gateway-not-installed`, and no file is created.
pub(crate) fn gq2b_no_gateway_ini_is_gateway_not_installed_and_no_file_is_created_phase() {
    let _dir = fresh_root();
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let answer = save(&m, &full(), "");
    assert!(
        is_refused_with(&answer, "gateway-not-installed"),
        "GQ2b: {answer:?}"
    );
    assert!(!system_exists("gateway.ini"), "GQ2b: no file is created");
}

/// An address the node does not have refuses the whole save: nothing written.
pub(crate) fn gq2b_a_refused_address_with_valid_figures_writes_nothing_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let mut value = full();
    value["bind"] = "nosuch".into();
    let answer = save(&m, &value, &revision(&m));
    assert!(
        is_refused_with(&answer, "bind-interface-unknown"),
        "GQ2b: {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), BASE, "GQ2b: nothing written");
}

/// A valid address with a figure out of bounds: that figure's key, nothing written,
/// and an active gateway is not restarted.
pub(crate) fn gq2b_a_valid_address_with_an_out_of_bounds_figure_writes_nothing_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let mut value = full();
    value["inFlight"] = 0.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(
        is_refused_with(&answer, "gateway-in-flight-invalid"),
        "GQ2b: {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), BASE, "GQ2b: nothing written");
    assert!(
        !components
            .asked()
            .iter()
            .any(|c| c.starts_with("try_restart")),
        "GQ2b: a refused save restarts nothing"
    );
}

/// Two figures out: the first in the table's order answers (`inFlight` before `bodySize`).
pub(crate) fn gq2b_two_refused_figures_answer_the_first_in_table_order_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let mut value = full();
    value["inFlight"] = 0.into();
    value["bodySize"] = 0.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(
        is_refused_with(&answer, "gateway-in-flight-invalid"),
        "GQ2b: {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), BASE, "GQ2b: nothing written");
}

/// A value of the wrong shape is `gateway-setting-invalid`: a bind without a port,
/// an unknown member, an empty object, text that is no JSON.
pub(crate) fn gq2b_a_malformed_value_is_gateway_setting_invalid_and_writes_nothing_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let mut no_port = full();
    no_port.as_object_mut().expect("object").remove("port");
    let mut unknown = full();
    unknown["colour"] = 1.into();
    for value in [
        no_port.to_string(),
        unknown.to_string(),
        "{}".to_string(),
        "not json".to_string(),
    ] {
        let answer = save_text(&m, &value, &revision(&m));
        assert!(
            is_refused_with(&answer, "gateway-setting-invalid"),
            "GQ2b: {value} is refused: {answer:?}"
        );
    }
    assert_eq!(read_system("gateway.ini"), BASE, "GQ2b: nothing written");
}

/// A revision that is not the section's current one is `Changed`, nothing written.
pub(crate) fn gq2b_a_stale_revision_is_changed_and_writes_nothing_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let answer = save(&m, &full(), "deadbeef");
    assert_eq!(answer, Err(ManagerError::Changed), "GQ2b: {answer:?}");
    assert_eq!(read_system("gateway.ini"), BASE, "GQ2b: nothing written");
}

/// Each of the seven lines moves the section revision: a save against the old one
/// is `Changed`.
pub(crate) fn gq2b_a_change_to_any_of_the_seven_lines_makes_the_revision_stale_phase() {
    let _dir = fresh_root();
    let listen_base = "[Gateway]\nListen = 127.0.0.1:23600\nInFlight = 32\nQueueLength = 256\nQueueWait = 30\nBodySize = 32\n";
    let moves = [
        (BASE, "Bind = localhost", "Bind = all"),
        (BASE, "Port = 23600", "Port = 23601"),
        (BASE, "InFlight = 32", "InFlight = 33"),
        (BASE, "QueueLength = 256", "QueueLength = 257"),
        (BASE, "QueueWait = 30", "QueueWait = 31"),
        (BASE, "BodySize = 32", "BodySize = 33"),
        (
            listen_base,
            "Listen = 127.0.0.1:23600",
            "Listen = 127.0.0.1:23601",
        ),
    ];
    for (base, from, to) in moves {
        write_system("gateway.ini", base);
        let m = mgr(FakeAuthority::new(true), FakeComponents::active());
        let old = revision(&m);
        assert!(!old.is_empty(), "GQ2b: the premise, a revision for {from}");
        write_system("gateway.ini", &base.replacen(from, to, 1));
        let answer = save(&m, &full(), &old);
        assert_eq!(answer, Err(ManagerError::Changed), "GQ2b: {to}: {answer:?}");
    }
}

// ── Each figure's bounds ─────────────────────────────────────────────────

/// Each figure refuses one below and one above its bounds with its own key, and
/// takes both bounds.
pub(crate) fn gq2b_each_figure_refuses_past_its_bounds_and_takes_them_phase() {
    let _dir = fresh_root();
    let cases: [(&str, i64, i64, &str); 4] = [
        ("inFlight", 1, 1024, "gateway-in-flight-invalid"),
        ("queueLength", 0, 4096, "gateway-queue-length-invalid"),
        ("queueWait", 1, 3600, "gateway-queue-wait-invalid"),
        ("bodySize", 1, 1024, "gateway-body-size-invalid"),
    ];
    for (field, low, high, key) in cases {
        for bad in [low - 1, high + 1] {
            write_system("gateway.ini", BASE);
            let m = mgr(FakeAuthority::new(true), FakeComponents::active());
            let mut value = full();
            value[field] = bad.into();
            let answer = save(&m, &value, &revision(&m));
            assert!(
                is_refused_with(&answer, key),
                "GQ2b: {field} = {bad}: {answer:?}"
            );
            assert_eq!(read_system("gateway.ini"), BASE, "GQ2b: {field} = {bad}");
        }
        for good in [low, high] {
            write_system("gateway.ini", BASE);
            let m = mgr(FakeAuthority::new(true), FakeComponents::active());
            let mut value = full();
            value[field] = good.into();
            let answer = save(&m, &value, &revision(&m));
            assert!(answer.is_ok(), "GQ2b: {field} = {good}: {answer:?}");
        }
    }
}

// ── The write ────────────────────────────────────────────────────────────

/// A save writes the address and the four figures together, every other byte kept.
pub(crate) fn gq2b_a_save_writes_the_address_and_the_figures_keeping_every_other_byte_phase() {
    let _dir = fresh_root();
    write_system(
        "gateway.ini",
        "# keep me\n[Gateway]\n; note\nListen = 127.0.0.1:23600\nSource = manager\n\n; tail note\n",
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let value = serde_json::json!({
        "bind": "all", "port": 23600, "inFlight": 16,
        "queueLength": 8, "queueWait": 60, "bodySize": 64
    });
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ2b: the save answers ok: {answer:?}");
    let text = read_system("gateway.ini");
    let got = parsed();
    assert_eq!(got.bind, Some(Bind::All), "GQ2b: Bind = all");
    assert_eq!(got.listen.port(), 23600, "GQ2b: Port = 23600");
    assert_eq!(
        (
            got.in_flight,
            got.queue_length,
            got.queue_wait,
            got.body_size
        ),
        (16, 8, 60, 64),
        "GQ2b: the four figures: {text}"
    );
    assert!(!text.contains("Listen"), "GQ2b: Listen removed: {text}");
    for kept in ["# keep me", "; note", "Source = manager", "; tail note\n"] {
        assert!(text.contains(kept), "GQ2b: {kept:?} kept: {text}");
    }
}

/// An absent member keeps its figure's line.
pub(crate) fn gq2b_an_absent_figure_keeps_its_line_phase() {
    let _dir = fresh_root();
    write_system(
        "gateway.ini",
        "[Gateway]\nBind = localhost\nPort = 23600\nInFlight = 16\n",
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let value = serde_json::json!({"bind": "all", "port": 23601});
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ2b: the save answers ok: {answer:?}");
    assert_eq!(
        parsed().in_flight,
        16,
        "GQ2b: inFlight not in the value keeps its line"
    );
}

/// A `null` member removes its figure's line, so the default applies.
pub(crate) fn gq2b_a_null_figure_removes_its_line_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let mut value = full();
    value["queueWait"] = serde_json::Value::Null;
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ2b: the save answers ok: {answer:?}");
    let text = read_system("gateway.ini");
    assert!(
        !text.contains("QueueWait"),
        "GQ2b: null removes the line: {text}"
    );
    assert_eq!(parsed().queue_wait, 30, "GQ2b: the default applies");
}

/// An active gateway is try-restarted exactly once after a save, never plainly restarted.
pub(crate) fn gq2b_an_active_gateway_is_try_restarted_once_after_the_save_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let mut value = full();
    value["bodySize"] = 64.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ2b: the save answers ok: {answer:?}");
    let asked = components.asked();
    assert_eq!(
        asked
            .iter()
            .filter(|c| c.starts_with("try_restart"))
            .count(),
        1,
        "GQ2b: try-restarted once: {asked:?}"
    );
    assert!(
        !asked.iter().any(|c| c.starts_with("restart ")),
        "GQ2b: no plain restart: {asked:?}"
    );
}

/// An inactive gateway stays stopped after a save.
pub(crate) fn gq2b_an_inactive_gateway_is_not_restarted_after_the_save_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let components = FakeComponents::inactive();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let mut value = full();
    value["bodySize"] = 64.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ2b: the save answers ok: {answer:?}");
    assert!(
        !components
            .asked()
            .iter()
            .any(|c| c.starts_with("try_restart")),
        "GQ2b: an inactive gateway is not restarted"
    );
}

/// A value equal to the file restarts nothing, even while the gateway is active.
pub(crate) fn gq2b_a_value_equal_to_the_file_restarts_nothing_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let answer = save(&m, &full(), &revision(&m));
    assert!(answer.is_ok(), "GQ2b: the save answers ok: {answer:?}");
    assert!(
        !components
            .asked()
            .iter()
            .any(|c| c.starts_with("try_restart") || c.starts_with("restart ")),
        "GQ2b: an unchanged value restarts nothing: {:?}",
        components.asked()
    );
}

/// The bind probe runs for a new address only: a figure-only save probes nothing.
pub(crate) fn gq2b_the_bind_probe_runs_only_when_the_address_changes_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let probes: Arc<Mutex<Vec<SocketAddr>>> = Arc::default();
    let seen = probes.clone();
    let m = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_components(FakeComponents::inactive())
    .with_interfaces(machine)
    .with_bind_probe(move |addr, _| {
        seen.lock().expect("probes").push(addr);
        true
    });
    let mut figures = full();
    figures["bodySize"] = 64.into();
    let answer = save(&m, &figures, &revision(&m));
    assert!(
        answer.is_ok(),
        "GQ2b: the figure save answers ok: {answer:?}"
    );
    assert_eq!(
        probes.lock().expect("probes").len(),
        0,
        "GQ2b: the address is unchanged: no probe"
    );
    let mut address = figures.clone();
    address["bind"] = "all".into();
    let answer = save(&m, &address, &revision(&m));
    assert!(
        answer.is_ok(),
        "GQ2b: the address save answers ok: {answer:?}"
    );
    assert!(
        !probes.lock().expect("probes").is_empty(),
        "GQ2b: a new address is probed"
    );
}

/// The `gateway.listen` forms write through the same file and keep the figure lines.
pub(crate) fn gq2b_the_gateway_listen_forms_keep_the_figure_lines_phase() {
    let _dir = fresh_root();
    write_system(
        "gateway.ini",
        "[Gateway]\nListen = 127.0.0.1:23600\nInFlight = 16\nBodySize = 8\n",
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let choice = serde_json::json!({"bind": "all", "port": 23601}).to_string();
    let rev = m.setting_revision("gateway.listen").expect("the revision");
    let answer = m.set_node_setting(&Caller(DESKTOP.into()), "gateway.listen", &choice, &rev);
    assert!(
        answer.is_ok(),
        "GQ2b: the choice form answers ok: {answer:?}"
    );
    let text = read_system("gateway.ini");
    assert!(
        text.contains("InFlight = 16") && text.contains("BodySize = 8"),
        "GQ2b: the choice form keeps the figure lines: {text}"
    );
    let rev = m.setting_revision("gateway.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "127.0.0.1:23602",
        &rev,
    );
    assert!(
        answer.is_ok(),
        "GQ2b: the literal form answers ok: {answer:?}"
    );
    let text = read_system("gateway.ini");
    assert!(
        text.contains("InFlight = 16") && text.contains("BodySize = 8"),
        "GQ2b: the literal form keeps the figure lines: {text}"
    );
    assert_eq!(parsed().bind, None, "GQ2b: the literal form removes Bind");
}

/// A save is one action record: the setting and the caller named, never the value.
pub(crate) fn gq2b_the_save_is_one_action_record_without_the_value_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let log = Log::default();
    let m = mgr(FakeAuthority::new(true), FakeComponents::active()).with_log(log.clone());
    let mut value = full();
    value["inFlight"] = 1000.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ2b: the save answers ok: {answer:?}");
    let lines = log.0.lock().expect("log").clone();
    let saves: Vec<&String> = lines
        .iter()
        .filter(|l| l.contains(r#"action="set_node_setting" target="gateway""#))
        .collect();
    assert_eq!(saves.len(), 1, "GQ2b: one record for the save: {lines:?}");
    assert!(
        !lines.join("\n").contains("1000") && !lines.join("\n").contains("inFlight"),
        "GQ2b: the record never holds the value: {lines:?}"
    );
}

// ── The read ─────────────────────────────────────────────────────────────

/// Each figure answers its line and the figure in use: the default when no line.
pub(crate) fn gq2b_the_read_answers_each_figure_its_line_and_its_effective_value_phase() {
    let _dir = fresh_root();
    write_system(
        "gateway.ini",
        "[Gateway]\nBind = localhost\nPort = 23600\nInFlight = 16\nQueueWait = 60\nBodySize = 64\n",
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let figures = m
        .gateway_figures(&Caller(DESKTOP.into()))
        .expect("GQ2b: the read answers")
        .expect("GQ2b: an installed gateway has figures");
    assert_eq!(
        (
            figures.in_flight.value.as_deref(),
            figures.in_flight.effective
        ),
        (Some("16"), 16),
        "GQ2b: InFlight as written"
    );
    assert_eq!(
        (
            figures.queue_length.value.as_deref(),
            figures.queue_length.effective
        ),
        (None, 256),
        "GQ2b: no QueueLength line: the default is in use"
    );
    assert_eq!(
        (
            figures.queue_wait.value.as_deref(),
            figures.queue_wait.effective
        ),
        (Some("60"), 60),
        "GQ2b: QueueWait as written"
    );
    assert_eq!(
        (
            figures.body_size.value.as_deref(),
            figures.body_size.effective
        ),
        (Some("64"), 64),
        "GQ2b: BodySize as written"
    );
    assert_eq!(figures.reason, None, "GQ2b: no refused line");
}

/// The read's section revision is the one a save judges: the same value as
/// `setting_revision("gateway")`, and not empty.
pub(crate) fn gq2b_the_read_revision_is_the_one_the_save_judges_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let figures = m
        .gateway_figures(&Caller(DESKTOP.into()))
        .expect("GQ2b: the read answers")
        .expect("GQ2b: an installed gateway has figures");
    assert!(!figures.revision.is_empty(), "GQ2b: a revision");
    assert_eq!(figures.revision, revision(&m), "GQ2b: the save's revision");
}

/// A refused figure line answers the section's reason, keyed as its field.
pub(crate) fn gq2b_a_refused_figure_line_carries_its_reason_phase() {
    let _dir = fresh_root();
    write_system(
        "gateway.ini",
        "[Gateway]\nBind = localhost\nPort = 23600\nQueueWait = 0\n",
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let figures = m
        .gateway_figures(&Caller(DESKTOP.into()))
        .expect("GQ2b: the read answers")
        .expect("GQ2b: an installed gateway has figures");
    assert_eq!(
        figures.reason.map(|r| r.key),
        Some("gateway-queue-wait-invalid".to_string()),
        "GQ2b: the refused line's reason"
    );
}

/// No `gateway.ini`: no figures, not an error.
pub(crate) fn gq2b_no_gateway_ini_reads_no_figures_phase() {
    let _dir = fresh_root();
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    assert_eq!(
        m.gateway_figures(&Caller(DESKTOP.into())),
        Ok(None),
        "GQ2b: not installed, no figures"
    );
}

/// The gateway's own account is refused the figures' read, as `node_settings`
/// refuses it, before any file is read.
pub(crate) fn gq2b_the_gateway_account_is_refused_the_figures_read_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let gateway = Caller(DESKTOP.into());
    let m = mgr(
        FakeAuthority::new(true).gateway(&gateway),
        FakeComponents::active(),
    );
    assert_eq!(
        m.gateway_figures(&gateway).map(|_| ()),
        Err(ManagerError::NotAuthorized),
        "GQ2b: the gateway's account reads no figures"
    );
}

/// A bind probe that refuses the new address refuses the save, and writes nothing.
pub(crate) fn gq2b_a_bind_probe_that_refuses_the_address_writes_nothing_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_components(FakeComponents::active())
    .with_interfaces(machine)
    .with_bind_probe(|_, _| false);
    let mut value = full();
    value["bind"] = "all".into();
    let answer = save(&m, &value, &revision(&m));
    assert!(
        is_refused_with(&answer, "node-listen-unavailable"),
        "GQ2b: a refused probe refuses the save: {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), BASE, "GQ2b: nothing written");
}

/// A stale revision with an invalid figure answers the figure's key: the figures
/// are judged before the revision.
pub(crate) fn gq2b_a_stale_revision_with_an_invalid_figure_answers_the_figure_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let mut value = full();
    value["queueWait"] = 0.into();
    let answer = save(&m, &value, "deadbeef");
    assert!(
        is_refused_with(&answer, "gateway-queue-wait-invalid"),
        "GQ2b: {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), BASE, "GQ2b: nothing written");
}

/// A refused address with a refused figure answers the address's key: the address
/// is judged first.
pub(crate) fn gq2b_a_refused_address_with_a_refused_figure_answers_the_address_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let mut value = full();
    value["bind"] = "nosuch".into();
    value["inFlight"] = 0.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(
        is_refused_with(&answer, "bind-interface-unknown"),
        "GQ2b: {answer:?}"
    );
    assert_eq!(read_system("gateway.ini"), BASE, "GQ2b: nothing written");
}

/// Values of the wrong shape are `gateway-setting-invalid`: a port without a bind,
/// a null bind with a port, a float or a string figure, an array as the value.
pub(crate) fn gq2b_the_shape_refusals_are_gateway_setting_invalid_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let mut port_only = full();
    port_only.as_object_mut().expect("object").remove("bind");
    let mut null_bind = full();
    null_bind["bind"] = serde_json::Value::Null;
    let mut float_figure = full();
    float_figure["inFlight"] = serde_json::json!(1.5);
    let mut text_figure = full();
    text_figure["queueLength"] = "256".into();
    for value in [
        port_only.to_string(),
        null_bind.to_string(),
        float_figure.to_string(),
        text_figure.to_string(),
        "[1,2]".to_string(),
    ] {
        let answer = save_text(&m, &value, &revision(&m));
        assert!(
            is_refused_with(&answer, "gateway-setting-invalid"),
            "GQ2b: {value} is refused: {answer:?}"
        );
    }
    assert_eq!(read_system("gateway.ini"), BASE, "GQ2b: nothing written");
}

/// A bind and a port both null remove their lines; the figures are kept.
pub(crate) fn gq2b_a_null_bind_and_port_remove_their_lines_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let mut value = full();
    value["bind"] = serde_json::Value::Null;
    value["port"] = serde_json::Value::Null;
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ2b: the save answers ok: {answer:?}");
    let text = read_system("gateway.ini");
    assert!(
        !text
            .lines()
            .any(|line| line.starts_with("Bind") || line.starts_with("Port")),
        "GQ2b: Bind and Port removed: {text}"
    );
    assert!(text.contains("InFlight = 32"), "GQ2b: figures kept: {text}");
}

/// An address save onto a file holding `Listen` removes the `Listen` line.
pub(crate) fn gq2b_an_address_save_onto_a_listen_file_removes_listen_phase() {
    let _dir = fresh_root();
    write_system(
        "gateway.ini",
        "[Gateway]\nListen = 127.0.0.1:23600\nInFlight = 32\nQueueLength = 256\nQueueWait = 30\nBodySize = 32\n",
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let mut value = full();
    value["bind"] = "all".into();
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ2b: the save answers ok: {answer:?}");
    let text = read_system("gateway.ini");
    assert!(!text.contains("Listen"), "GQ2b: Listen removed: {text}");
    assert_eq!(parsed().bind, Some(Bind::All), "GQ2b: Bind = all");
}

// ── GW5c: the fifth figure, `affinityTtl` ────────────────────────────────

/// `affinityTtl` refuses 59 and 86401 with its own key and leaves the file as
/// it was, and takes 60 and 86400 (written as `AffinityTtl`, read back by the
/// gateway's own parse).
pub(crate) fn gw5c_affinity_ttl_refuses_past_its_bounds_and_takes_them_phase() {
    let _dir = fresh_root();
    for bad in [59_i64, 86401] {
        write_system("gateway.ini", BASE);
        let m = mgr(FakeAuthority::new(true), FakeComponents::active());
        let mut value = full();
        value["affinityTtl"] = bad.into();
        let answer = save(&m, &value, &revision(&m));
        assert!(
            is_refused_with(&answer, "gateway-affinity-ttl-invalid"),
            "GW5c: affinityTtl = {bad}: {answer:?}"
        );
        assert_eq!(
            read_system("gateway.ini"),
            BASE,
            "GW5c: {bad} writes nothing"
        );
    }
    for good in [60_u32, 86400] {
        write_system("gateway.ini", BASE);
        let m = mgr(FakeAuthority::new(true), FakeComponents::active());
        let mut value = full();
        value["affinityTtl"] = good.into();
        let answer = save(&m, &value, &revision(&m));
        assert!(answer.is_ok(), "GW5c: affinityTtl = {good}: {answer:?}");
        assert_eq!(parsed().affinity_ttl, good, "GW5c: {good} is written");
    }
}

/// A `null` `affinityTtl` removes its line (the default applies again), and a
/// save that leaves the member out keeps the line.
pub(crate) fn gw5c_affinity_ttl_null_removes_and_absent_keeps_phase() {
    let _dir = fresh_root();
    let seeded = format!("{BASE}AffinityTtl = 7200\n");
    write_system("gateway.ini", &seeded);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    assert_eq!(parsed().affinity_ttl, 7200, "GW5c: the seed is read");
    let answer = save(&m, &full(), &revision(&m));
    assert!(answer.is_ok(), "GW5c: {answer:?}");
    assert_eq!(
        parsed().affinity_ttl,
        7200,
        "GW5c: an absent member keeps its line"
    );
    let mut value = full();
    value["affinityTtl"] = serde_json::Value::Null;
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GW5c: {answer:?}");
    assert!(
        !read_system("gateway.ini").contains("AffinityTtl"),
        "GW5c: null removes the line"
    );
    assert_eq!(parsed().affinity_ttl, 3600, "GW5c: the default applies");
}

// ── GQ7b: the four keepalive members of the `gateway` write ──────────────

/// `keepalive`, `keepaliveIdle`, `keepaliveInterval` and `keepaliveCount`
/// set their lines (`Keepalive = true` or `false`, the three figures as
/// whole numbers), an absent member keeps its line and `null` removes it,
/// the design's defaults then applying.
pub(crate) fn gq7b_the_keepalive_members_set_keep_and_remove_phase() {
    let _dir = fresh_root();
    let seeded = format!(
        "{BASE}Keepalive = false\nKeepaliveIdle = 37\nKeepaliveInterval = 7\nKeepaliveCount = 5\n"
    );
    write_system("gateway.ini", &seeded);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    let seed = parsed();
    assert!(!seed.keepalive, "GQ7b: the seed's switch is read");
    assert_eq!(seed.keepalive_idle, 37, "GQ7b: the seed's idle time");
    assert_eq!(seed.keepalive_interval, 7, "GQ7b: the seed's interval");
    assert_eq!(seed.keepalive_count, 5, "GQ7b: the seed's count");
    // An absent member keeps its line.
    let answer = save(&m, &full(), &revision(&m));
    assert!(answer.is_ok(), "GQ7b: {answer:?}");
    assert_eq!(read_system("gateway.ini"), seeded, "GQ7b: the lines stay");
    // `null` removes all four, the defaults then apply.
    let mut value = full();
    value["keepalive"] = serde_json::Value::Null;
    value["keepaliveIdle"] = serde_json::Value::Null;
    value["keepaliveInterval"] = serde_json::Value::Null;
    value["keepaliveCount"] = serde_json::Value::Null;
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ7b: {answer:?}");
    let text = read_system("gateway.ini");
    for key in [
        "Keepalive",
        "KeepaliveIdle",
        "KeepaliveInterval",
        "KeepaliveCount",
    ] {
        assert!(!text.contains(key), "GQ7b: {key} removed: {text}");
    }
    let bare = parsed();
    assert!(bare.keepalive, "GQ7b: the switch's default");
    assert_eq!(bare.keepalive_idle, 30, "GQ7b: the idle time's default");
    assert_eq!(bare.keepalive_interval, 10, "GQ7b: the interval's default");
    assert_eq!(bare.keepalive_count, 3, "GQ7b: the count's default");
    // A value sets the lines: `Keepalive = true`, the figures as written.
    let mut value = full();
    value["keepalive"] = true.into();
    value["keepaliveIdle"] = 41.into();
    value["keepaliveInterval"] = 11.into();
    value["keepaliveCount"] = 6.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ7b: {answer:?}");
    let text = read_system("gateway.ini");
    assert!(text.contains("Keepalive = true"), "GQ7b: {text}");
    assert!(text.contains("KeepaliveIdle = 41"), "GQ7b: {text}");
    assert!(text.contains("KeepaliveInterval = 11"), "GQ7b: {text}");
    assert!(text.contains("KeepaliveCount = 6"), "GQ7b: {text}");
    let set = parsed();
    assert!(set.keepalive, "GQ7b: true is read");
    assert_eq!(set.keepalive_idle, 41, "GQ7b: the idle time as written");
    assert_eq!(set.keepalive_interval, 11, "GQ7b: the interval as written");
    assert_eq!(set.keepalive_count, 6, "GQ7b: the count as written");
}

/// A `keepalive` that is no JSON boolean and a figure that is no whole
/// number are `gateway-setting-invalid`, nothing written: the first boolean
/// member refuses as a figure refuses. (A day-one green guard where the
/// member is not read yet: the write refuses every unknown member already;
/// the guard pins the shape refusals of the members the write will take.)
pub(crate) fn gq7b_a_non_boolean_keepalive_and_a_non_integer_figure_are_setting_invalid_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let m = mgr(FakeAuthority::new(true), FakeComponents::active());
    for bad in [
        serde_json::json!("false"),
        serde_json::json!("true"),
        serde_json::json!(1),
        serde_json::json!([]),
        serde_json::json!({}),
    ] {
        let mut value = full();
        value["keepalive"] = bad.clone();
        let answer = save(&m, &value, &revision(&m));
        assert!(
            is_refused_with(&answer, "gateway-setting-invalid"),
            "GQ7b: keepalive = {bad}: {answer:?}"
        );
    }
    let figures: [(&str, serde_json::Value); 4] = [
        ("keepaliveIdle", serde_json::json!(1.5)),
        ("keepaliveIdle", serde_json::json!("30")),
        ("keepaliveInterval", serde_json::json!([])),
        ("keepaliveCount", serde_json::json!({})),
    ];
    for (member, bad) in figures {
        let mut value = full();
        let shown = bad.to_string();
        value[member] = bad;
        let answer = save(&m, &value, &revision(&m));
        assert!(
            is_refused_with(&answer, "gateway-setting-invalid"),
            "GQ7b: {member} = {shown}: {answer:?}"
        );
    }
    assert_eq!(read_system("gateway.ini"), BASE, "GQ7b: nothing written");
}

/// Each of the three figures refuses one below and one above its bounds with
/// its own key, writes nothing and restarts nothing; the bounds themselves
/// are taken and written. Two figures out, the first in the table's order
/// answers; the stickiness TTL, before the keepalive members, answers first.
pub(crate) fn gq7b_the_keepalive_figures_refuse_past_their_bounds_and_take_them_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let cases: [(&str, i64, &str); 6] = [
        ("keepaliveIdle", 9, "gateway-keepalive-idle-invalid"),
        ("keepaliveIdle", 7201, "gateway-keepalive-idle-invalid"),
        ("keepaliveInterval", 0, "gateway-keepalive-interval-invalid"),
        (
            "keepaliveInterval",
            301,
            "gateway-keepalive-interval-invalid",
        ),
        ("keepaliveCount", 0, "gateway-keepalive-count-invalid"),
        ("keepaliveCount", 128, "gateway-keepalive-count-invalid"),
    ];
    for (member, bad, key) in cases {
        let mut value = full();
        value[member] = bad.into();
        let answer = save(&m, &value, &revision(&m));
        assert!(
            is_refused_with(&answer, key),
            "GQ7b: {member} = {bad}: {answer:?}"
        );
        assert_eq!(
            read_system("gateway.ini"),
            BASE,
            "GQ7b: {bad} writes nothing"
        );
    }
    assert!(
        !components
            .asked()
            .iter()
            .any(|c| c.starts_with("try_restart")),
        "GQ7b: a refused save restarts nothing"
    );
    // The bounds themselves are taken, each written and read back.
    for (member, good) in [
        ("keepaliveIdle", 10_i64),
        ("keepaliveIdle", 7200),
        ("keepaliveInterval", 1),
        ("keepaliveInterval", 300),
        ("keepaliveCount", 1),
        ("keepaliveCount", 127),
    ] {
        write_system("gateway.ini", BASE);
        let mut value = full();
        value[member] = good.into();
        let answer = save(&m, &value, &revision(&m));
        assert!(answer.is_ok(), "GQ7b: {member} = {good}: {answer:?}");
        let set = parsed();
        let held = match member {
            "keepaliveIdle" => set.keepalive_idle,
            "keepaliveInterval" => set.keepalive_interval,
            _ => set.keepalive_count,
        };
        assert_eq!(held, good as u32, "GQ7b: {member} = {good} is written");
    }
    // The table's order: the stickiness TTL answers before the keepalive
    // members, and the idle time before the count.
    let mut value = full();
    value["affinityTtl"] = 59.into();
    value["keepaliveIdle"] = 9.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(
        is_refused_with(&answer, "gateway-affinity-ttl-invalid"),
        "GQ7b: the TTL answers first: {answer:?}"
    );
    let mut value = full();
    value["keepaliveInterval"] = 0.into();
    value["keepaliveCount"] = 0.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(
        is_refused_with(&answer, "gateway-keepalive-interval-invalid"),
        "GQ7b: the interval before the count: {answer:?}"
    );
}

/// A keepalive change restarts an active gateway once, the switch and a
/// figure alike; a value equal to the file restarts nothing, and an inactive
/// gateway is not restarted.
pub(crate) fn gq7b_a_keepalive_change_restarts_a_running_gateway_and_no_change_does_not_phase() {
    let _dir = fresh_root();
    // The switch changed: an active gateway try-restarted once, never plainly.
    write_system("gateway.ini", &format!("{BASE}Keepalive = false\n"));
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let mut value = full();
    value["keepalive"] = true.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ7b: the save answers ok: {answer:?}");
    let asked = components.asked();
    assert_eq!(
        asked
            .iter()
            .filter(|c| c.starts_with("try_restart"))
            .count(),
        1,
        "GQ7b: try-restarted once: {asked:?}"
    );
    assert!(
        !asked.iter().any(|c| c.starts_with("restart ")),
        "GQ7b: no plain restart: {asked:?}"
    );
    // A figure changed restarts as well.
    write_system("gateway.ini", &format!("{BASE}KeepaliveIdle = 37\n"));
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let mut value = full();
    value["keepaliveIdle"] = 41.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ7b: the save answers ok: {answer:?}");
    assert_eq!(
        components
            .asked()
            .iter()
            .filter(|c| c.starts_with("try_restart"))
            .count(),
        1,
        "GQ7b: a figure change try-restarts once: {:?}",
        components.asked()
    );
    // The value equal to the file restarts nothing, even while active.
    write_system("gateway.ini", &format!("{BASE}Keepalive = true\n"));
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let mut value = full();
    value["keepalive"] = true.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ7b: the save answers ok: {answer:?}");
    assert!(
        !components
            .asked()
            .iter()
            .any(|c| c.starts_with("try_restart") || c.starts_with("restart ")),
        "GQ7b: an unchanged value restarts nothing: {:?}",
        components.asked()
    );
    // An inactive gateway is not restarted on a change.
    write_system("gateway.ini", &format!("{BASE}Keepalive = false\n"));
    let components = FakeComponents::inactive();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let mut value = full();
    value["keepalive"] = true.into();
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "GQ7b: the save answers ok: {answer:?}");
    assert!(
        !components
            .asked()
            .iter()
            .any(|c| c.starts_with("try_restart")),
        "GQ7b: an inactive gateway is not restarted"
    );
}

// ── SW1: the nine switching figures of the `gateway` write ───────────────

/// Member, key, lowest, highest.
const SW1: [(&str, &str, i64, i64); 9] = [
    ("switchStay", "SwitchStay", 0, 86400),
    ("switchIdle", "SwitchIdle", 0, 3600),
    ("switchCooling", "SwitchCooling", 30, 86400),
    ("switchStop", "SwitchStop", 340, 510),
    ("switchStart", "SwitchStart", 60, 670),
    ("switchWait", "SwitchWait", 10, 3600),
    ("switchHeld", "SwitchHeld", 1, 256),
    ("switchClose", "SwitchClose", 5, 60),
    ("switchRetryAfter", "SwitchRetryAfter", 1, 3600),
];

fn restarts(components: &FakeComponents) -> Vec<String> {
    components
        .asked()
        .into_iter()
        .filter(|c| c.starts_with("try_restart") || c.starts_with("restart "))
        .collect()
}

/// A value past either bound is `gateway-switch-invalid` with the member, the
/// bounds and what was given: nothing written, nothing restarted.
pub(crate) fn sw1_a_switch_figure_past_its_range_writes_nothing_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(true), components.clone());
    for (member, _, low, high) in SW1 {
        for bad in [low - 1, high + 1] {
            let mut value = serde_json::json!({ "inFlight": 16 });
            value[member] = bad.into();
            let answer = save(&m, &value, &revision(&m));
            let Err(ManagerError::Invalid(r)) = &answer else {
                panic!("SW1: {member} = {bad}: {answer:?}");
            };
            assert_eq!(r.key, "gateway-switch-invalid", "SW1: {member} = {bad}");
            assert_eq!(
                r.values,
                [
                    member.to_string(),
                    low.to_string(),
                    high.to_string(),
                    bad.to_string()
                ],
                "SW1: {member} = {bad}"
            );
            assert_eq!(read_system("gateway.ini"), BASE, "SW1: nothing written");
        }
        let mut value = serde_json::json!({});
        value[member] = "30".into();
        let answer = save(&m, &value, &revision(&m));
        assert!(
            is_refused_with(&answer, "gateway-setting-invalid"),
            "SW1: {member} a string: {answer:?}"
        );
    }
    assert_eq!(read_system("gateway.ini"), BASE, "SW1: nothing written");
    assert!(restarts(&components).is_empty(), "SW1: nothing restarted");
}

/// A save of switching figures alone writes, keeps and removes their lines
/// (both bounds taken) and leaves a running gateway alone.
pub(crate) fn sw1_saving_only_switch_figures_writes_them_and_restarts_nothing_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(true), components.clone());
    for (member, key, low, high) in SW1 {
        for good in [low, high] {
            let mut value = serde_json::json!({});
            value[member] = good.into();
            let answer = save(&m, &value, &revision(&m));
            assert!(answer.is_ok(), "SW1: {member} = {good}: {answer:?}");
            let text = read_system("gateway.ini");
            assert!(text.contains(&format!("{key} = {good}")), "SW1: {text}");
        }
    }
    let held = read_system("gateway.ini");
    let answer = save(
        &m,
        &serde_json::json!({ "switchStay": 86400 }),
        &revision(&m),
    );
    assert!(answer.is_ok(), "SW1: {answer:?}");
    assert_eq!(
        read_system("gateway.ini"),
        held,
        "SW1: the other lines stay"
    );
    for (member, key, ..) in SW1 {
        let mut value = serde_json::json!({});
        value[member] = serde_json::Value::Null;
        let answer = save(&m, &value, &revision(&m));
        assert!(answer.is_ok(), "SW1: {member} = null: {answer:?}");
        let text = read_system("gateway.ini");
        assert!(
            !text.contains(&format!("{key} =")),
            "SW1: {key} removed: {text}"
        );
    }
    assert!(
        restarts(&components).is_empty(),
        "SW1: no restart: {:?}",
        components.asked()
    );
}

/// A save that changes another line beside a switching figure restarts a
/// running gateway once.
pub(crate) fn sw1_a_switch_figure_with_another_change_restarts_once_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", BASE);
    let components = FakeComponents::active();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let value = serde_json::json!({ "switchStay": 77, "inFlight": 16 });
    let answer = save(&m, &value, &revision(&m));
    assert!(answer.is_ok(), "SW1: {answer:?}");
    let text = read_system("gateway.ini");
    assert!(text.contains("SwitchStay = 77"), "SW1: {text}");
    assert!(text.contains("InFlight = 16"), "SW1: {text}");
    assert_eq!(
        restarts(&components),
        ["try_restart Gateway"],
        "SW1: restarted once"
    );
}
