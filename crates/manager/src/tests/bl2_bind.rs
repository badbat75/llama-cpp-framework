//! BL2 of "Bind addresses as a choice, and a dynamic port" (ARCHITECTURE.md,
//! step 13f): the manager's `NodeInterfaces` read, `SetNodeSetting` for
//! `web.listen` and `gateway.listen` as `{"bind", "port"}` (or the literal
//! `ip:port`), and the conversion of the earlier single addresses at the
//! manager's first start (decision 1 (b)).
//!
//! Names the tests assume, the contract for the coder (each one a `BL2 STUB`
//! in production today):
//! - `Manager::with_interfaces(list)`: the interface list the manager reads
//!   (`list` returns `pai_core::bind::Raw`, asked at each judgement and read);
//! - `Manager::node_interfaces(&Caller)`: the interfaces, no right asked;
//! - `Manager::setting_revision(name)`: the `expected` a caller sends with a
//!   listen save (the revision of the section's listen lines, read today);
//! - `Manager::convert_listen_at_start()`: the one-time conversion the start runs.
//!
//! A refusal's answer is checked for its key where the design names it; a port
//! refusal's key is not named, so those pins check the refusal and the file.
//! Every phase redirects the data root, so each runs as an isolated test
//! (registered in `tests/mod.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{
    Caller, Component, ComponentControl, Manager, ManagerError, ServiceError, UnitState,
};
use pai_core::bff_cfg::Setting;
use pai_core::bind::{Bind, Member, NodeAddress, NodeInterface, Raw, Scope};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";

/// The machine every phase runs on: a loopback with IPv4 and IPv6, `eno1` with
/// a private IPv4 and a link-local IPv6, and `enp20s0` down with no address.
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

/// The component seam's fake: the web service's unit, the calls asked.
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
    fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("asked").clone()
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

fn mgr(authority: FakeAuthority, components: FakeComponents) -> Mgr {
    Manager::new(FakeService::new(), authority, FakeResolver::lan())
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new())
        .with_components(components)
        .with_interfaces(machine)
        // A probe that binds nothing: the pins never take a real port.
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

/// The lines of `text` that are not one of the keys `keys` (the `[Section]`
/// header and every other key kept), for a whole-file comparison.
fn lines_without(text: &str, keys: &[&str]) -> Vec<String> {
    text.lines()
        .filter(|l| !keys.iter().any(|k| l.trim_start().starts_with(k)))
        .map(str::to_string)
        .collect()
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

fn restarts(asked: &[String]) -> Vec<&String> {
    asked.iter().filter(|c| c.contains("restart")).collect()
}

/// The `web.listen` save's JSON value.
fn choice(bind: &str, port: u64) -> String {
    serde_json::json!({"bind": bind, "port": port}).to_string()
}

/// A `[Bff]` file holding a bind choice and a port (BL1's form).
const BFF_BIND: &str =
    "# keep me\n[Bff]\nBind = localhost\nPort = 23611\nSource = manager\n\n[Tail]\nx = 2\n";

// ── The read of the interfaces ─────────────────────────────────────────

/// BL2 a: `NodeInterfaces` answers every interface of the machine, the
/// loopback, the IPv6 one and the address-less one kept, each address classed,
/// and asks no right of the caller (the caller is not in `pai`).
pub(crate) fn bl2_a_node_interfaces_lists_the_machine_with_no_right_asked_phase() {
    let _dir = fresh_root();
    let m = mgr(FakeAuthority::new(false), FakeComponents::new());
    let answer = m.node_interfaces(&Caller(DESKTOP.into()));
    assert_eq!(
        answer,
        Ok(vec![
            NodeInterface {
                name: "lo".into(),
                up: true,
                loopback: true,
                addresses: vec![
                    NodeAddress {
                        ip: ip("127.0.0.1"),
                        scope: Scope::Loopback
                    },
                    NodeAddress {
                        ip: ip("::1"),
                        scope: Scope::Loopback
                    },
                ],
            },
            NodeInterface {
                name: "eno1".into(),
                up: true,
                loopback: false,
                addresses: vec![
                    NodeAddress {
                        ip: ip("192.168.1.5"),
                        scope: Scope::Private
                    },
                    NodeAddress {
                        ip: ip("fe80::9"),
                        scope: Scope::LinkLocal
                    },
                ],
            },
            NodeInterface {
                name: "enp20s0".into(),
                up: false,
                loopback: false,
                addresses: vec![],
            },
        ]),
        "BL2 a"
    );
}

/// BL2 a: a failed read of the interfaces (the seam gives none) is an empty
/// list, not an error: the choice then resolves to no address and listens on
/// nothing.
pub(crate) fn bl2_a_an_unreadable_interface_list_is_an_empty_answer_phase() {
    let _dir = fresh_root();
    let m = mgr(FakeAuthority::new(true), FakeComponents::new()).with_interfaces(Vec::new);
    assert_eq!(
        m.node_interfaces(&Caller(DESKTOP.into())),
        Ok(Vec::<NodeInterface>::new()),
        "BL2 a: no interface read answers an empty list"
    );
}

// ── The web.listen save with a choice ──────────────────────────────────

/// BL2 b: a save of `{"bind":"localhost","port":23611}` writes `Bind` and
/// `Port`, removes `Listen`, and keeps every other line of `bff.ini`.
pub(crate) fn bl2_b_a_choice_save_writes_bind_and_port_and_removes_listen_phase() {
    let _dir = fresh_root();
    write_system(
        "bff.ini",
        "# keep me\n[Bff]\n; note\nListen = 127.0.0.1:8590\nSource = manager\n\n[Tail]\nx = 2\n",
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost", 23611),
        &rev,
    );
    assert!(answer.is_ok(), "BL2 b: the save answers ok: {answer:?}");
    let text = read_system("bff.ini");
    assert_eq!(
        pai_core::bff_cfg::parse_bind(&text),
        Ok(Setting::Bind {
            bind: Bind::Members(vec![Member::Localhost]),
            port: 23611,
        }),
        "BL2 b: the file reads as the choice"
    );
    assert_eq!(
        lines_without(&text, &["Bind", "Port", "Listen"]),
        lines_without(
            "# keep me\n[Bff]\n; note\nListen = 127.0.0.1:8590\nSource = manager\n\n[Tail]\nx = 2\n",
            &["Bind", "Port", "Listen"],
        ),
        "BL2 b: every other line kept"
    );
    assert!(!text.contains("Listen"), "BL2 b: Listen removed: {text}");
}

/// BL2 b: the choice's save restarts the web service once, after the grace.
pub(crate) fn bl2_b_a_choice_save_restarts_the_bff_once_after_the_grace_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let components = FakeComponents::new();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("all", 23612),
        &rev,
    );
    assert!(answer.is_ok(), "BL2 b: {answer:?}");
    let asked = wait_for_asked(&components, "restart Bff");
    assert_eq!(restarts(&asked).len(), 1, "BL2 b: one restart: {asked:?}");
}

/// BL2 b: the same save for `gateway.listen` writes `Bind` and `Port` into
/// `gateway.ini` and removes its `Listen`.
pub(crate) fn bl2_b_a_gateway_choice_save_writes_bind_and_port_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23700\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("gateway.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        &choice("all", 23600),
        &rev,
    );
    assert!(
        answer.is_ok(),
        "BL2 b: the gateway save answers ok: {answer:?}"
    );
    let text = read_system("gateway.ini");
    let parsed = pai_core::gateway_cfg::parse(&text).expect("the saved gateway.ini parses");
    assert_eq!(parsed.bind, Some(Bind::All), "BL2 b: Bind = all");
    assert_eq!(parsed.listen.port(), 23600, "BL2 b: Port = 23600");
    assert!(!text.contains("Listen"), "BL2 b: Listen removed: {text}");
}

// ── Refusals: nothing written, nothing restarted ───────────────────────

/// BL2 c: a choice naming an interface the machine does not have is refused
/// with `bind-interface-unknown`; nothing is written.
pub(crate) fn bl2_c_an_unknown_interface_is_refused_and_writes_nothing_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let components = FakeComponents::new();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("eno9", 23612),
        &rev,
    );
    assert!(
        is_refused_with(&answer, "bind-interface-unknown"),
        "BL2 c: {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), BFF_BIND, "BL2 c: nothing written");
    assert!(
        restarts(&components.asked()).is_empty(),
        "BL2 c: no restart"
    );
}

/// BL2 c: the loopback interface is never named; `lo` is refused with
/// `bind-loopback-interface`.
pub(crate) fn bl2_c_a_loopback_interface_name_is_refused_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("lo", 23612),
        &rev,
    );
    assert!(
        is_refused_with(&answer, "bind-loopback-interface"),
        "BL2 c: {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), BFF_BIND, "BL2 c: nothing written");
}

/// BL2 c: `all` never combines with an interface; `all, eno1` is `bind-invalid`.
pub(crate) fn bl2_c_all_with_an_interface_is_refused_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("all, eno1", 23612),
        &rev,
    );
    assert!(
        is_refused_with(&answer, "bind-invalid"),
        "BL2 c: {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), BFF_BIND, "BL2 c: nothing written");
}

/// BL2 c: a choice that resolves to no address now (`enp20s0` is down and holds
/// none) is `bind-no-address`; nothing is written.
pub(crate) fn bl2_c_a_choice_with_no_address_is_refused_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("enp20s0", 23612),
        &rev,
    );
    assert!(
        is_refused_with(&answer, "bind-no-address"),
        "BL2 c: {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), BFF_BIND, "BL2 c: nothing written");
}

/// BL2 c: a port of 0 and the text `+80` are refused, and nothing is written.
pub(crate) fn bl2_c_a_port_of_zero_or_plus_eighty_is_refused_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let components = FakeComponents::new();
    let m = mgr(FakeAuthority::new(true), components.clone());
    let rev = m.setting_revision("web.listen").expect("the revision");
    for value in [
        choice("localhost", 0),
        r#"{"bind":"localhost","port":"+80"}"#.to_string(),
    ] {
        let answer = m.set_node_setting(&Caller(DESKTOP.into()), "web.listen", &value, &rev);
        assert!(answer.is_err(), "BL2 c: {value} is refused: {answer:?}");
    }
    assert_eq!(read_system("bff.ini"), BFF_BIND, "BL2 c: nothing written");
    assert!(
        restarts(&components.asked()).is_empty(),
        "BL2 c: no restart"
    );
    // The same caller's valid choice, with the same revision, is accepted: the
    // refusals above are for the values, not for the save's shape.
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost", 23612),
        &rev,
    );
    assert!(
        answer.is_ok(),
        "BL2 c: a valid choice is accepted: {answer:?}"
    );
}

/// BL2 d: an unknown name the file already holds passes: an unplugged NIC must
/// not block a port change.
pub(crate) fn bl2_d_an_unknown_name_the_file_holds_passes_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", "[Bff]\nBind = localhost, wlan9\nPort = 23611\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost, wlan9", 23612),
        &rev,
    );
    assert!(answer.is_ok(), "BL2 d: the port change passes: {answer:?}");
    assert_eq!(
        pai_core::bff_cfg::parse_bind(&read_system("bff.ini")),
        Ok(Setting::Bind {
            bind: Bind::Members(vec![Member::Localhost, Member::Interface("wlan9".into()),]),
            port: 23612,
        }),
        "BL2 d"
    );
}

/// BL2 d: a stale revision is `Changed`, and nothing is written. The file is
/// changed by hand after the read, so the revision read is no longer current.
pub(crate) fn bl2_d_a_stale_revision_is_changed_and_writes_nothing_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("web.listen").expect("the revision");
    let edited = BFF_BIND.replace("Port = 23611", "Port = 23699");
    write_system("bff.ini", &edited);
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost", 23612),
        &rev,
    );
    assert!(
        matches!(answer, Err(ManagerError::Changed)),
        "BL2 d: {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), edited, "BL2 d: the hand edit kept");
}

/// BL2 e: the literal `ip:port` form still writes `Listen` and removes `Bind`
/// and `Port`: the way back to an earlier single address.
pub(crate) fn bl2_e_the_literal_form_writes_listen_and_removes_bind_and_port_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        "127.0.0.1:23612",
        &rev,
    );
    assert!(answer.is_ok(), "BL2 e: {answer:?}");
    let text = read_system("bff.ini");
    assert!(text.contains("Listen = 127.0.0.1:23612"), "BL2 e: {text}");
    assert!(!text.contains("Bind ="), "BL2 e: Bind removed: {text}");
    assert!(!text.contains("Port ="), "BL2 e: Port removed: {text}");
}

// ── The probe ──────────────────────────────────────────────────────────

/// BL2 f: the probe is asked every address the choice resolves to, on the new
/// port: `localhost` resolves to `127.0.0.1` and `::1`.
pub(crate) fn bl2_f_the_probe_is_asked_every_resolved_address_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let asked: Arc<Mutex<Vec<SocketAddr>>> = Arc::default();
    let seen = asked.clone();
    let m =
        mgr(FakeAuthority::new(true), FakeComponents::new()).with_bind_probe(move |addr, _held| {
            seen.lock().expect("asked").push(addr);
            true
        });
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost", 23612),
        &rev,
    );
    assert!(answer.is_ok(), "BL2 f: {answer:?}");
    let probed = asked.lock().expect("asked").clone();
    for want in ["127.0.0.1:23612", "[::1]:23612"] {
        let want: SocketAddr = want.parse().expect("a socket address");
        assert!(probed.contains(&want), "BL2 f: {want} probed: {probed:?}");
    }
}

/// BL2 f: one busy address refuses the whole choice (`node-listen-unavailable`),
/// and nothing is written.
pub(crate) fn bl2_f_one_busy_address_refuses_the_whole_choice_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new())
        .with_bind_probe(|addr, _held| !addr.ip().is_ipv6());
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost", 23612),
        &rev,
    );
    assert!(
        is_refused_with(&answer, "node-listen-unavailable"),
        "BL2 f: {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), BFF_BIND, "BL2 f: nothing written");
}

// ── The caller ─────────────────────────────────────────────────────────

/// BL2 g: a caller outside `pai` is refused, and nothing is written.
pub(crate) fn bl2_g_a_non_member_is_refused_and_writes_nothing_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(false), FakeComponents::new());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost", 23612),
        BFF_BIND,
    );
    assert!(
        matches!(answer, Err(ManagerError::NotAuthorized)),
        "BL2 g: {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), BFF_BIND, "BL2 g: nothing written");
    // The same save by a member of `pai` is accepted: the refusal is the caller's.
    let member = mgr(FakeAuthority::new(true), FakeComponents::new());
    let answer = member.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost", 23612),
        BFF_BIND,
    );
    assert!(
        answer.is_ok(),
        "BL2 g: a member's save is accepted: {answer:?}"
    );
}

// ── The first start's conversion ───────────────────────────────────────

/// BL2 h: at the first start a `Listen = 127.0.0.1:8590` in `bff.ini` and in
/// `gateway.ini` converts to `Bind = localhost` with the same port, and the
/// `Listen` line goes.
pub(crate) fn bl2_h_the_first_start_converts_a_loopback_listen_in_both_files_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", "[Bff]\nListen = 127.0.0.1:8590\n");
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23600\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    m.convert_listen_at_start();
    assert_eq!(
        pai_core::bff_cfg::parse_bind(&read_system("bff.ini")),
        Ok(Setting::Bind {
            bind: Bind::Members(vec![Member::Localhost]),
            port: 8590,
        }),
        "BL2 h: bff.ini converted"
    );
    let gateway = pai_core::gateway_cfg::parse(&read_system("gateway.ini"))
        .expect("the converted gateway.ini parses");
    assert_eq!(
        gateway.bind,
        Some(Bind::Members(vec![Member::Localhost])),
        "BL2 h: gateway.ini converted"
    );
    assert_eq!(gateway.listen.port(), 23600, "BL2 h: the port kept");
}

/// BL2 h: the wildcard literals, `0.0.0.0` and `[::]`, convert to `all`.
pub(crate) fn bl2_h_the_first_start_converts_both_wildcards_to_all_phase() {
    for listen in ["0.0.0.0:23601", "[::]:23601"] {
        let _dir = fresh_root();
        write_system("bff.ini", &format!("[Bff]\nListen = {listen}\n"));
        let m = mgr(FakeAuthority::new(true), FakeComponents::new());
        m.convert_listen_at_start();
        assert_eq!(
            pai_core::bff_cfg::parse_bind(&read_system("bff.ini")),
            Ok(Setting::Bind {
                bind: Bind::All,
                port: 23601,
            }),
            "BL2 h: {listen} converts to all"
        );
    }
}

/// BL2 h: a literal an interface holds converts to that interface by name.
pub(crate) fn bl2_h_the_first_start_converts_a_held_address_to_its_interface_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", "[Bff]\nListen = 192.168.1.5:23601\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    m.convert_listen_at_start();
    assert_eq!(
        pai_core::bff_cfg::parse_bind(&read_system("bff.ini")),
        Ok(Setting::Bind {
            bind: Bind::Members(vec![Member::Interface("eno1".into())]),
            port: 23601,
        }),
        "BL2 h: the held address converts to eno1"
    );
}

/// BL2 h: a file that already holds `Bind` is not converted again, and a
/// missing file is not created.
pub(crate) fn bl2_h_a_converted_or_missing_file_is_left_alone_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    m.convert_listen_at_start();
    assert_eq!(
        read_system("bff.ini"),
        BFF_BIND,
        "BL2 h: converted file untouched"
    );
    assert!(
        !crate::paths::system_config_dir()
            .join("gateway.ini")
            .exists(),
        "BL2 h: no gateway.ini created for a missing one"
    );
}

// ── BL2b: the review's defects D2 to D4 ────────────────────────────────

/// BL2b D2: a bff choice save that keeps the bff's port and only changes `Bind`
/// probes with that port held: the probe is told the held address on 23601
/// (the file's `Port`), not the default 8590.
pub(crate) fn bl2b_d2_a_bff_choice_keeping_its_port_probes_with_the_port_held_phase() {
    let _dir = fresh_root();
    write_system(
        "bff.ini",
        "[Bff]\nBind = localhost\nPort = 23601\nSource = manager\n",
    );
    let seen: Arc<Mutex<Vec<Option<SocketAddr>>>> = Arc::default();
    let log = seen.clone();
    let m = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_components(FakeComponents::new())
    .with_interfaces(machine)
    .with_bind_probe(move |_, held| {
        log.lock().expect("seen").push(held);
        true
    })
    .with_component_grace(Duration::ZERO);
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("all", 23601),
        &rev,
    );
    assert!(answer.is_ok(), "BL2b D2: the port kept passes: {answer:?}");
    let held = seen.lock().expect("seen").clone();
    assert!(!held.is_empty(), "BL2b D2: the probe was asked");
    for h in held {
        assert_eq!(
            h.map(|a| a.port()),
            Some(23601),
            "BL2b D2: the bff's own port 23601 is the held one"
        );
    }
}

/// BL2b D2: a gateway save onto the bff's port 23601 is refused as an address in
/// use, and nothing is written.
pub(crate) fn bl2b_d2_a_gateway_save_onto_the_bff_port_is_address_in_use_phase() {
    let _dir = fresh_root();
    write_system(
        "bff.ini",
        "[Bff]\nBind = localhost\nPort = 23601\nSource = manager\n",
    );
    let gateway = "[Gateway]\nListen = 127.0.0.1:23600\n";
    write_system("gateway.ini", gateway);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("gateway.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway.listen",
        "127.0.0.1:23601",
        &rev,
    );
    assert!(
        matches!(answer, Err(ManagerError::AddressInUse(_))),
        "BL2b D2: the bff holds 23601: {answer:?}"
    );
    assert_eq!(
        read_system("gateway.ini"),
        gateway,
        "BL2b D2: nothing written"
    );
}

/// BL2b D3: an empty `expected` on a bind-form `bff.ini` is `Changed` and writes
/// nothing: the file's `Listen` is absent, which must not match an empty
/// revision.
pub(crate) fn bl2b_d3_an_empty_expected_on_a_bind_form_file_is_changed_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost", 23612),
        "",
    );
    assert!(
        matches!(answer, Err(ManagerError::Changed)),
        "BL2b D3: an empty revision is stale: {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), BFF_BIND, "BL2b D3: nothing written");
}

/// BL2b D3 (guard, green today): a stale digest-shaped `expected` on a bind-form
/// file is `Changed` and writes nothing.
pub(crate) fn bl2b_d3_a_stale_digest_on_a_bind_form_file_is_changed_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        &choice("localhost", 23612),
        &"a".repeat(64),
    );
    assert!(
        matches!(answer, Err(ManagerError::Changed)),
        "BL2b D3: a stale revision: {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), BFF_BIND, "BL2b D3: nothing written");
}

/// BL2 leftover: the NS4 form of `expected`, the section's own `Listen` value,
/// is accepted only while the file holds no `Bind`. A hand-edited file holding
/// both a `Bind` and a `Listen` line refuses a literal save sending the bare
/// Listen value as `Changed`, the file untouched: the revision is the only
/// current form on a bind-form file.
pub(crate) fn bl2_bare_listen_expected_on_a_bind_form_file_is_changed_phase() {
    let _dir = fresh_root();
    // A hand-edited state: `Bind` and a `Listen` line together, which no
    // manager write holds (the bind form removes `Listen`, the literal form
    // removes `Bind` and `Port`).
    let seeded = "[Bff]\nBind = localhost\nListen = 127.0.0.1:23611\n";
    write_system("bff.ini", seeded);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        "127.0.0.1:23612",
        "127.0.0.1:23611",
    );
    assert!(
        matches!(answer, Err(ManagerError::Changed)),
        "BL2: the bare Listen value on a bind-form file is stale: {answer:?}"
    );
    assert_eq!(read_system("bff.ini"), seeded, "BL2: nothing written");
}

/// BL2b D3: the revision is a SHA-256 hex of the section's `Bind`, `Port` and
/// `Listen` lines, not the file's text: 64 lowercase hex digits, unmoved by a
/// line outside those three, moved by a `Port` edit.
pub(crate) fn bl2b_d3_the_revision_is_an_opaque_sha256_of_the_choice_lines_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", BFF_BIND);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("web.listen").expect("the revision");
    assert_eq!(rev.len(), 64, "BL2b D3: a SHA-256 hex: {rev}");
    assert!(
        rev.chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
        "BL2b D3: lowercase hex: {rev}"
    );
    assert_ne!(rev, BFF_BIND, "BL2b D3: not the file's text");
    write_system("bff.ini", &BFF_BIND.replace("# keep me", "# keep me too"));
    assert_eq!(
        m.setting_revision("web.listen").expect("the revision"),
        rev,
        "BL2b D3: a comment edit does not move it"
    );
    write_system("bff.ini", &BFF_BIND.replace("Port = 23611", "Port = 23699"));
    assert_ne!(
        m.setting_revision("web.listen").expect("the revision"),
        rev,
        "BL2b D3: a Port edit moves it"
    );
}

/// BL2b D4: a `Listen` no interface holds stays byte-identical in both files
/// when the first start converts them.
pub(crate) fn bl2b_d4_an_unheld_listen_stays_byte_identical_phase() {
    let _dir = fresh_root();
    let bff = "# keep me\n[Bff]\n; note\nListen = 203.0.113.9:23601\nSource = manager\n";
    let gateway = "[Gateway]\r\nListen = 203.0.113.9:23600\r\n";
    write_system("bff.ini", bff);
    write_system("gateway.ini", gateway);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    m.convert_listen_at_start();
    assert_eq!(
        read_system("bff.ini"),
        bff,
        "BL2b D4: bff.ini byte-identical"
    );
    assert_eq!(
        read_system("gateway.ini"),
        gateway,
        "BL2b D4: gateway.ini byte-identical"
    );
}

/// BL2b D4 (guard, green today): an unparsable `Listen` stays byte-identical in
/// both files when the first start converts them.
pub(crate) fn bl2b_d4_an_unparsable_listen_stays_byte_identical_phase() {
    let _dir = fresh_root();
    let bff = "# keep me\n[Bff]\n; note\nListen = not-an-address\nSource = manager\n";
    let gateway = "[Gateway]\nListen = 127.0.0.1:99999\n";
    write_system("bff.ini", bff);
    write_system("gateway.ini", gateway);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    m.convert_listen_at_start();
    assert_eq!(
        read_system("bff.ini"),
        bff,
        "BL2b D4: bff.ini byte-identical"
    );
    assert_eq!(
        read_system("gateway.ini"),
        gateway,
        "BL2b D4: gateway.ini byte-identical"
    );
}

// ── A file that starts with a byte order mark ──────────────────────────

/// A figure saved into a `gateway.ini` whose first line is `[Gateway]` behind a
/// byte order mark is changed in place and read back.
pub(crate) fn bom_a_gateway_figure_is_saved_and_read_back_phase() {
    let _dir = fresh_root();
    write_system(
        "gateway.ini",
        "\u{feff}[Gateway]\nBind = localhost\nPort = 23600\nInFlight = 32\n",
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("gateway").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "gateway",
        r#"{"inFlight":16}"#,
        &rev,
    );
    assert!(answer.is_ok(), "the save answers ok: {answer:?}");
    let text = read_system("gateway.ini");
    assert_eq!(
        text,
        "\u{feff}[Gateway]\nBind = localhost\nPort = 23600\nInFlight = 16\n"
    );
    let read = pai_core::gateway_cfg::figures(&text).in_flight;
    assert_eq!(read.effective, 16, "the read gives the saved figure");
}

/// The start conversion sees the `Listen` of a first section behind a byte
/// order mark and converts it in place.
pub(crate) fn bom_the_start_converts_the_listen_of_the_first_section_phase() {
    let _dir = fresh_root();
    write_system("bff.ini", "\u{feff}[Bff]\nListen = 127.0.0.1:8590\n");
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    m.convert_listen_at_start();
    assert_eq!(
        read_system("bff.ini"),
        "\u{feff}[Bff]\nBind = localhost\nPort = 8590\n"
    );
}

/// A literal address saved over the bind form removes `Bind` and `Port` from a
/// first section behind a byte order mark.
pub(crate) fn bom_a_literal_listen_save_removes_bind_and_port_phase() {
    let _dir = fresh_root();
    write_system(
        "bff.ini",
        "\u{feff}[Bff]\nBind = localhost\nPort = 23611\nSource = manager\n",
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let rev = m.setting_revision("web.listen").expect("the revision");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        "127.0.0.1:23612",
        &rev,
    );
    assert!(answer.is_ok(), "the save answers ok: {answer:?}");
    assert_eq!(
        read_system("bff.ini"),
        "\u{feff}[Bff]\nSource = manager\nListen = 127.0.0.1:23612\n"
    );
}

/// A model profile behind a byte order mark, first in `models.ini`, is seen by
/// a create: neither its id nor its name can be taken again.
pub(crate) fn bom_a_first_model_profile_is_not_created_again_phase() {
    let _dir = fresh_root();
    let pool = "\u{feff}[first]\nmodel = /models/a.gguf\n";
    let path = seed_engine("models.ini", pool);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let who = Caller(DESKTOP.into());
    let values = [("model".to_string(), "/models/b.gguf".to_string())];

    let by_id = m.create_model_profile(&who, "first", "", &values);
    assert!(
        is_refused_with(&by_id, "model-profile-name-taken"),
        "by id: {by_id:?}"
    );
    let by_name = m.create_model_profile_named(&who, "first", "", &values);
    assert!(
        matches!(&by_name, Err(ManagerError::Invalid(r)) if r.key == "profile-name-taken"),
        "by name: {by_name:?}"
    );
    assert_eq!(std::fs::read_to_string(path).expect("the pool"), pool);
}

/// The instance profile pool, the same: a create under the id of its first
/// section behind a byte order mark is refused as existing.
pub(crate) fn bom_a_first_instance_profile_id_is_not_created_again_phase() {
    let _dir = fresh_root();
    seed_engine("server@s1.ini", "[Server]\n");
    let pool = "\u{feff}[first]\nServerProfile = s1\n";
    let path = seed_engine("instance-profiles.ini", pool);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());

    let answer = m.create_instance_profile(&Caller(DESKTOP.into()), "first", "s1");
    assert!(
        matches!(answer, Err(ManagerError::InstanceProfileExists(_))),
        "by id: {answer:?}"
    );
    assert_eq!(std::fs::read_to_string(path).expect("the pool"), pool);
}

/// And a create under the name of that first instance profile is refused.
pub(crate) fn bom_a_first_instance_profile_name_is_not_taken_twice_phase() {
    let _dir = fresh_root();
    seed_engine("server@s1.ini", "[Server]\n");
    let pool = "\u{feff}[first]\nServerProfile = s1\nName = Alpha\n";
    let path = seed_engine("instance-profiles.ini", pool);
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());

    let answer = m.create_instance_profile_named(&Caller(DESKTOP.into()), "Alpha", "s1", "", None);
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r)) if r.key == "profile-name-taken"),
        "by name: {answer:?}"
    );
    assert_eq!(std::fs::read_to_string(path).expect("the pool"), pool);
}

fn seed_engine(name: &str, text: &str) -> std::path::PathBuf {
    let dir = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&dir).expect("engine config dir");
    let path = dir.join(name);
    std::fs::write(&path, text).expect("seed a file");
    path
}

/// A save of a server profile behind a byte order mark, with no key line, keeps
/// the held key in the one `[Server]`, and the next save does too.
pub(crate) fn bom_a_save_keeps_the_held_key_and_the_next_one_too_phase() {
    let _dir = fresh_root();
    let path = seed_engine(
        "server@s1.ini",
        "\u{feff}[Server]\nPort = 8090\nOpencodeApiKey = sk-made-up-0000\n",
    );
    let m = mgr(FakeAuthority::new(true), FakeComponents::new());
    let sent = "\u{feff}[Server]\nPort = 8090\n\n[Extra]\nFoo = 1\n";
    let want =
        "\u{feff}[Server]\nPort = 8090\nOpencodeApiKey = sk-made-up-0000\n\n[Extra]\nFoo = 1\n";
    for save in ["first save", "next save"] {
        let answer = m.write_file(&Caller(DESKTOP.into()), "server@s1.ini", sent, true);
        assert!(answer.is_ok(), "{save}: {answer:?}");
        let held = std::fs::read_to_string(&path).expect("the profile");
        assert_eq!(held, want, "{save}");
    }
}
