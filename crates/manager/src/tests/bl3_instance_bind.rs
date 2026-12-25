//! BL3 of "Bind addresses as a choice, and a dynamic port" (ARCHITECTURE.md,
//! step 13f, the instances part): an instance's `Bind` and `DynamicPort` in its
//! `instances.ini` section, the verb that sets them, the dynamic port's draw
//! from the engine pool, the create default (`localhost`, dynamic), the first
//! start's conversion of an earlier `Hostname`, and `SetInstanceAddress`
//! clearing both keys.
//!
//! Names the tests assume, the contract for the coder (each one a `BL3 STUB`
//! in production today):
//! - `Manager::set_instance_bind(who, instance, bind, port, dynamic, revision)`:
//!   `port` is ignored when `dynamic`; the answer is `Affected`.
//! - `Manager::convert_listen_at_start()` also converts the `Hostname` of each
//!   instance section that holds no `Bind` (the same rule as `Listen`).
//! - The launch file `launch@<id>.ini` gains a `Bind = <canonical>` line.
//!
//! The launch's `--host` list is pinned in `pai-core` (`bind_tests.rs`). Each
//! phase redirects the data root, so each runs as an isolated test (registered
//! in `tests/mod.rs`). The transports (D-Bus, pipe) are not pinned here yet.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Manager, ManagerError, Requester};
use pai_core::bind::Raw;
use std::net::IpAddr;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";
/// The instance the verbs move. Its section names the pool profile below.
const LAB: &str = "1a2b3c4d";
/// A second instance holding a pool port.
const DESK: &str = "2b3c4d5e";
/// A third instance, for a second held port.
const ALT: &str = "6f7a8b9c";
/// The instance profile of every section, and its server profile.
const POOL: &str = "3c4d5e6f";
const SERVER: &str = "4d5e6f70";
/// A port of the engines' pool (the default range 23620 to 23699).
const POOL_PORT: u16 = 23630;

fn requester() -> Requester {
    Requester {
        caller: crate::manager::service::Caller(DESKTOP.into()),
        principal: None,
    }
}

/// The machine: `lo` with IPv4 and IPv6, `eno1` with a private IPv4 and a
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

fn mgr() -> Mgr {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_interfaces(machine)
}

/// A fresh data root: the returned guard keeps the temp dir alive for the phase.
fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}

fn write_engine(name: &str, text: &str) {
    let dir = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&dir).expect("the engine config folder");
    std::fs::write(dir.join(name), text).expect("seed a file");
}

fn write_system(name: &str, text: &str) {
    let dir = crate::paths::system_config_dir();
    std::fs::create_dir_all(&dir).expect("the system config folder");
    std::fs::write(dir.join(name), text).expect("seed a system file");
}

fn read_engine(name: &str) -> String {
    std::fs::read_to_string(crate::paths::engine_config_dir().join(name)).expect(name)
}

/// The pool profile and its server profile, then `record` as `instances.ini`.
fn seed(record: &str) {
    write_engine(
        &format!("server@{SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\nPort = 8595\n",
    );
    write_engine(
        "instance-profiles.ini",
        &format!("[{POOL}]\nServerProfile = {SERVER}\n"),
    );
    write_engine("instances.ini", record);
}

/// One section's value of `key` in `record`, `None` when the section or the key
/// is not there.
fn key_of(record: &str, id: &str, key: &str) -> Option<String> {
    pai_core::ini::parse_sections(record)
        .into_iter()
        .find(|section| section.id == id)?
        .keys
        .get(key)
        .cloned()
}

/// A record of `LAB` alone with `extra` lines under its profile.
fn lab(extra: &str) -> String {
    format!("[{LAB}]\nInstanceProfile = {POOL}\n{extra}")
}

/// BL3 a: an instance the record has no section for is `NoInstance`.
pub(crate) fn bl3_a_an_unknown_instance_is_no_instance_phase() {
    let _root = fresh_root();
    seed(&lab("Port = 23630\n"));
    let rev = read_engine("instances.ini");
    assert_eq!(
        mgr()
            .set_instance_bind(&requester(), "ghost", "localhost", "", true, &rev)
            .map(|_| ()),
        Err(ManagerError::NoInstance),
        "BL3 a: a bind write to an instance with no section is refused"
    );
}

/// BL3 a: a revision the record no longer holds is `Changed`, and nothing is
/// written.
pub(crate) fn bl3_a_a_stale_revision_is_changed_and_writes_nothing_phase() {
    let _root = fresh_root();
    seed(&lab("Port = 23630\n"));
    let before = read_engine("instances.ini");
    assert_eq!(
        mgr()
            .set_instance_bind(&requester(), LAB, "localhost", "", true, "STALE TEXT")
            .map(|_| ()),
        Err(ManagerError::Changed),
        "BL3 a: a stale revision is the compare-and-swap refusal"
    );
    assert_eq!(
        read_engine("instances.ini"),
        before,
        "BL3 a: a refused bind write leaves the record as it was"
    );
}

/// BL3 a: a value the grammar refuses (`all` with a name) is `bind-invalid`, and
/// nothing is written.
pub(crate) fn bl3_a_a_malformed_choice_is_refused_and_writes_nothing_phase() {
    let _root = fresh_root();
    seed(&lab("Port = 23630\n"));
    let before = read_engine("instances.ini");
    let rev = before.clone();
    match mgr()
        .set_instance_bind(&requester(), LAB, "all, eno1", "23630", false, &rev)
        .map(|_| ())
    {
        Err(ManagerError::Invalid(r)) if r.key == "bind-invalid" => {}
        other => panic!("BL3 a: `all, eno1` is refused as bind-invalid, got {other:?}"),
    }
    assert_eq!(
        read_engine("instances.ini"),
        before,
        "BL3 a: a refused bind write leaves the record as it was"
    );
}

/// BL3 a: a name the machine does not have is `bind-interface-unknown`.
pub(crate) fn bl3_a_an_unknown_interface_is_refused_phase() {
    let _root = fresh_root();
    seed(&lab("Port = 23630\n"));
    let rev = read_engine("instances.ini");
    match mgr()
        .set_instance_bind(&requester(), LAB, "wlan9", "23630", false, &rev)
        .map(|_| ())
    {
        Err(ManagerError::Invalid(r)) if r.key == "bind-interface-unknown" => {}
        other => panic!("BL3 a: `wlan9` is refused as bind-interface-unknown, got {other:?}"),
    }
}

/// BL3 a: a dynamic port with every port of the pool held is `no-free-port`,
/// and the record is unchanged.
pub(crate) fn bl3_a_a_dynamic_port_with_a_full_pool_is_no_free_port_phase() {
    let _root = fresh_root();
    write_system("manager.ini", "[Node]\nEnginePorts = 23620-23621\n");
    seed(&format!(
        "[{DESK}]\nInstanceProfile = {POOL}\nPort = 23620\n\
         [{ALT}]\nInstanceProfile = {POOL}\nPort = 23621\n\
         [{LAB}]\nInstanceProfile = {POOL}\nPort = 8580\n"
    ));
    let before = read_engine("instances.ini");
    let rev = before.clone();
    match mgr()
        .set_instance_bind(&requester(), LAB, "localhost", "", true, &rev)
        .map(|_| ())
    {
        Err(ManagerError::Invalid(r)) if r.key == "no-free-port" => {}
        other => panic!("BL3 a: a full pool is no-free-port, got {other:?}"),
    }
    assert_eq!(
        read_engine("instances.ini"),
        before,
        "BL3 a: a refused dynamic draw writes nothing"
    );
}

/// BL3 b: an explicit choice writes `Bind` and `Port`, removes the earlier
/// `Hostname`, leaves `DynamicPort` unset, and keeps the instance's profile.
pub(crate) fn bl3_b_an_explicit_bind_writes_bind_and_port_and_removes_hostname_phase() {
    let _root = fresh_root();
    seed(&lab("Hostname = 127.0.0.1\nPort = 8580\n"));
    let rev = read_engine("instances.ini");
    mgr()
        .set_instance_bind(&requester(), LAB, "localhost, eno1", "23630", false, &rev)
        .map(|_| ())
        .expect("BL3 b: an explicit choice on a free port lands");
    let record = read_engine("instances.ini");
    assert_eq!(
        key_of(&record, LAB, "Bind").as_deref(),
        Some("localhost, eno1"),
        "BL3 b: the choice is written canonically"
    );
    assert_eq!(
        key_of(&record, LAB, "Port").as_deref(),
        Some("23630"),
        "BL3 b: the typed port is written"
    );
    assert_eq!(
        key_of(&record, LAB, "Hostname"),
        None,
        "BL3 b: a bind write removes the section's Hostname"
    );
    assert!(
        matches!(
            key_of(&record, LAB, "DynamicPort").as_deref(),
            None | Some("false")
        ),
        "BL3 b: an explicit port is not dynamic"
    );
    assert_eq!(
        key_of(&record, LAB, "InstanceProfile").as_deref(),
        Some(POOL),
        "BL3 b: the keys the write does not name are kept"
    );
}

/// BL3 b: the launch file of the instance carries the `Bind` line the launch
/// resolves into `--host`.
pub(crate) fn bl3_b_the_launch_file_carries_the_bind_line_phase() {
    let _root = fresh_root();
    seed(&lab("Port = 23630\n"));
    let rev = read_engine("instances.ini");
    mgr()
        .set_instance_bind(&requester(), LAB, "localhost, eno1", "", false, &rev)
        .map(|_| ())
        .expect("BL3 b: the choice lands");
    let launch = std::fs::read_to_string(
        pai_core::launch::instance_launch_ini(LAB).expect("the launch file of LAB"),
    )
    .expect("BL3 b: the launch file is rendered");
    assert!(
        launch
            .lines()
            .any(|line| line.trim() == "Bind = localhost, eno1"),
        "BL3 b: the launch file names the choice, got:\n{launch}"
    );
}

/// BL3 b: a dynamic port keeps the instance's own port when it lies in the pool
/// and nothing else holds it, and ticks `DynamicPort`.
pub(crate) fn bl3_b_a_dynamic_port_keeps_a_pool_port_phase() {
    let _root = fresh_root();
    seed(&lab(&format!("Port = {POOL_PORT}\n")));
    let rev = read_engine("instances.ini");
    mgr()
        .set_instance_bind(&requester(), LAB, "localhost", "", true, &rev)
        .map(|_| ())
        .expect("BL3 b: a dynamic choice lands");
    let record = read_engine("instances.ini");
    assert_eq!(
        key_of(&record, LAB, "Port").as_deref(),
        Some("23630"),
        "BL3 b: a pool port the instance holds is kept"
    );
    assert_eq!(
        key_of(&record, LAB, "DynamicPort").as_deref(),
        Some("true"),
        "BL3 b: the dynamic flag is written"
    );
}

/// BL3 b: a dynamic port outside the pool is redrawn as the lowest free port of
/// the pool, one another instance holds being skipped.
pub(crate) fn bl3_b_a_dynamic_port_redraws_outside_the_pool_phase() {
    let _root = fresh_root();
    seed(&format!(
        "[{DESK}]\nInstanceProfile = {POOL}\nPort = 23620\n\
         [{LAB}]\nInstanceProfile = {POOL}\nPort = 8580\n"
    ));
    let rev = read_engine("instances.ini");
    mgr()
        .set_instance_bind(&requester(), LAB, "localhost", "", true, &rev)
        .map(|_| ())
        .expect("BL3 b: a dynamic choice lands");
    assert_eq!(
        key_of(&read_engine("instances.ini"), LAB, "Port").as_deref(),
        Some("23621"),
        "BL3 b: the redraw is the lowest pool port no other instance holds"
    );
}

/// BL3 b: a create naming no address writes `Bind = localhost`, a drawn port
/// and `DynamicPort = true`, and no `Hostname`.
pub(crate) fn bl3_b_a_create_with_no_address_is_localhost_and_dynamic_phase() {
    let _root = fresh_root();
    seed("");
    let port = mgr()
        .create_instance(&requester(), "llama.cpp", LAB, POOL)
        .expect("BL3 b: a create with no address lands");
    let record = read_engine("instances.ini");
    assert_eq!(
        key_of(&record, LAB, "Bind").as_deref(),
        Some("localhost"),
        "BL3 b: a new instance starts on localhost"
    );
    assert_eq!(
        key_of(&record, LAB, "DynamicPort").as_deref(),
        Some("true"),
        "BL3 b: a new instance starts with a dynamic port"
    );
    assert_eq!(
        key_of(&record, LAB, "Port"),
        Some(port.to_string()),
        "BL3 b: the drawn port is the one the record holds"
    );
    assert_eq!(
        key_of(&record, LAB, "Hostname"),
        None,
        "BL3 b: the create writes no Hostname"
    );
}

/// BL3 b: the launch digest moves for a port change and stays for a change of
/// the flag alone (`DynamicPort` is no launch byte).
pub(crate) fn bl3_b_the_pair_digest_moves_for_a_port_and_not_for_the_flag_phase() {
    let _root = fresh_root();
    seed(&lab(&format!("Port = {POOL_PORT}\n")));
    let m = mgr();
    let rev = read_engine("instances.ini");
    m.set_instance_bind(
        &requester(),
        LAB,
        "localhost",
        &POOL_PORT.to_string(),
        false,
        &rev,
    )
    .map(|_| ())
    .expect("BL3 b: the explicit choice lands");
    let first = crate::manager::service::pair_digest(LAB).expect("the pair of LAB is on disk");

    let rev = read_engine("instances.ini");
    m.set_instance_bind(&requester(), LAB, "localhost", "", true, &rev)
        .map(|_| ())
        .expect("BL3 b: the flag alone lands");
    assert_eq!(
        crate::manager::service::pair_digest(LAB).as_deref(),
        Some(first.as_str()),
        "BL3 b: ticking Dynamic at the same port moves no launch byte"
    );

    let rev = read_engine("instances.ini");
    m.set_instance_bind(
        &requester(),
        LAB,
        "localhost",
        &(POOL_PORT + 1).to_string(),
        false,
        &rev,
    )
    .map(|_| ())
    .expect("BL3 b: a port change lands");
    assert_ne!(
        crate::manager::service::pair_digest(LAB).as_deref(),
        Some(first.as_str()),
        "BL3 b: a port change moves the launch digest"
    );
}

/// BL3 b: an explicit `SetInstanceAddress` clears both `Bind` and
/// `DynamicPort` of the section and writes its host and port.
pub(crate) fn bl3_b_set_instance_address_clears_bind_and_dynamic_port_phase() {
    let _root = fresh_root();
    seed(&lab(&format!(
        "Bind = localhost\nDynamicPort = true\nPort = {POOL_PORT}\n"
    )));
    let rev = read_engine("instances.ini");
    mgr()
        .set_instance_address(&requester(), LAB, "127.0.0.1", "8595", &rev)
        .map(|_| ())
        .expect("BL3 b: an explicit address on a free port lands");
    let record = read_engine("instances.ini");
    assert_eq!(
        key_of(&record, LAB, "Bind"),
        None,
        "BL3 b: an explicit address clears Bind"
    );
    assert_eq!(
        key_of(&record, LAB, "DynamicPort"),
        None,
        "BL3 b: an explicit address clears DynamicPort"
    );
    assert_eq!(
        key_of(&record, LAB, "Hostname").as_deref(),
        Some("127.0.0.1"),
        "BL3 b: the explicit host is written"
    );
}

/// BL3 c: the first start converts an instance's loopback and wildcard
/// `Hostname` to `localhost` and `all`, the port kept, the `Hostname` removed.
pub(crate) fn bl3_c_the_first_start_converts_loopback_and_wildcard_hosts_phase() {
    let _root = fresh_root();
    seed(&format!(
        "[{LAB}]\nInstanceProfile = {POOL}\nHostname = 127.0.0.1\nPort = 8580\n\
         [{DESK}]\nInstanceProfile = {POOL}\nHostname = 0.0.0.0\nPort = 23630\n\
         [{ALT}]\nInstanceProfile = {POOL}\nHostname = [::]\nPort = 23631\n"
    ));
    mgr().convert_listen_at_start();
    let record = read_engine("instances.ini");
    assert_eq!(
        key_of(&record, LAB, "Bind").as_deref(),
        Some("localhost"),
        "BL3 c: 127.0.0.1 converts to localhost"
    );
    assert_eq!(
        key_of(&record, LAB, "Hostname"),
        None,
        "BL3 c: the converted Hostname is removed"
    );
    assert_eq!(
        key_of(&record, LAB, "Port").as_deref(),
        Some("8580"),
        "BL3 c: the port is kept"
    );
    assert_eq!(
        key_of(&record, DESK, "Bind").as_deref(),
        Some("all"),
        "BL3 c: 0.0.0.0 converts to all"
    );
    assert_eq!(
        key_of(&record, ALT, "Bind").as_deref(),
        Some("all"),
        "BL3 c: [::] converts to all"
    );
}

/// FW1: a rule opens the ports of what listens on more than the loopback: the
/// web service's, and those of the instances of both engines. A record that
/// cannot be read says nothing.
pub(crate) fn fw1_the_ports_follow_the_binds_phase() {
    use crate::manager::firewall::{INSTANCES_RULE, WEB_RULE};
    let ports = |rule: &str| -> Vec<u16> {
        let all = mgr().open_ports().expect("the files are read");
        all[rule].iter().copied().collect()
    };
    let _root = fresh_root();
    seed("");
    assert_eq!(ports(WEB_RULE), [0; 0], "the default is the loopback");
    seed(&format!(
        "[{DESK}]\nInstanceProfile = {POOL}\nBind = all\nPort = 23630\n\
         [{LAB}]\nInstanceProfile = {POOL}\nBind = localhost\nPort = 23631\n\
         [{ALT}]\nInstanceProfile = {POOL}\nHostname = 192.168.1.5\nPort = 23632\n"
    ));
    let strata = pai_core::paths::engine_config_dir_of(pai_core::engine::Engine::Strata);
    std::fs::create_dir_all(&strata).expect("strata's folder");
    let section = "[7a8b9c0d]\nBind = localhost, eno1\nPort = 23633\n";
    std::fs::write(strata.join("instances.ini"), section).expect("strata's record");
    write_system("bff.ini", "[Bff]\nBind = eno1\nPort = 23601\n");
    assert_eq!(ports(WEB_RULE), [23601]);
    assert_eq!(ports(INSTANCES_RULE), [23630, 23632, 23633]);
    // An interface with no address opens nothing.
    write_system("bff.ini", "[Bff]\nBind = enp20s0\nPort = 23601\n");
    assert_eq!(ports(WEB_RULE), [0; 0]);
    std::fs::write(strata.join("instances.ini"), [0xff, 0xfe]).expect("no text");
    assert!(mgr().open_ports().is_err());
}

/// BL3 c: a `Hostname` an interface holds converts to that interface by name;
/// one no interface holds is kept as it was written.
pub(crate) fn bl3_c_the_first_start_converts_a_held_host_and_keeps_an_unheld_one_phase() {
    let _root = fresh_root();
    seed(&format!(
        "[{DESK}]\nInstanceProfile = {POOL}\nHostname = 192.168.1.5\nPort = 23630\n\
         [{LAB}]\nInstanceProfile = {POOL}\nHostname = 10.9.9.9\nPort = 23631\n"
    ));
    mgr().convert_listen_at_start();
    let record = read_engine("instances.ini");
    assert_eq!(
        key_of(&record, DESK, "Bind").as_deref(),
        Some("eno1"),
        "BL3 c: a held address converts to the interface holding it"
    );
    assert_eq!(
        key_of(&record, LAB, "Bind"),
        None,
        "BL3 c: an address no interface holds converts to nothing"
    );
    assert_eq!(
        key_of(&record, LAB, "Hostname").as_deref(),
        Some("10.9.9.9"),
        "BL3 c: that address is kept as written"
    );
}
