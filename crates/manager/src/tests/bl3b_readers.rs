//! BL3b of "Bind addresses as a choice, and a dynamic port" (ARCHITECTURE.md,
//! step 13f): the readers of an instance's address must read its `Bind` as
//! well as its `Hostname`. Pinned here: the clash check of the bind and the
//! address verbs against another instance's bind (`check_binding`), the gateway's
//! backend address of a `Bind` section (`gateway_config`), and the first start's
//! conversion being a no-op on a second start (no byte and no mtime moves).
//!
//! Each phase redirects the data root, so each runs as an isolated test
//! (registered in `tests/mod.rs`). Every fixture is written as the files the
//! manager reads. The machine's interfaces are the fixture's (`machine`), so
//! no phase depends on the host it runs on.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, ManagerError, Requester, UnitState};
use pai_core::bind::Raw;
use std::net::IpAddr;
use std::time::{Duration, SystemTime};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";
const GATEWAY: &str = ":1.77";
/// The instance that holds the port, and the one that asks for it.
const HOLDER: &str = "1a2b3c4d";
const ASKER: &str = "2b3c4d5e";
/// The instance profile of every section, and its server profile.
const POOL: &str = "3c4d5e6f";
const SERVER: &str = "4d5e6f70";
/// A port of the engines' pool (the default range 23620 to 23699).
const PORT: u16 = 23630;
/// The server profile's own host: no default and no bind choice of the fixture
/// produces it, so a reader that ignores `Bind` answers it.
const PROFILE_HOST: &str = "10.9.8.7";

/// The machine: `lo` with IPv4 and IPv6, `eno1` with a private IPv4 first and a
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

fn requester(caller: &str) -> Requester {
    Requester {
        caller: Caller(caller.into()),
        principal: None,
    }
}

fn mgr(service: FakeService, authority: FakeAuthority) -> Mgr {
    Manager::new(service, authority, FakeResolver::lan())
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

fn read_engine(name: &str) -> String {
    std::fs::read_to_string(crate::paths::engine_config_dir().join(name)).expect(name)
}

/// The pool profile over the server profile, whose own host is `PROFILE_HOST`,
/// then `record` as `instances.ini`.
fn seed(record: &str) {
    write_engine(
        &format!("server@{SERVER}.ini"),
        &format!("[Server]\nHostname = {PROFILE_HOST}\nPort = 8595\n"),
    );
    write_engine(
        "instance-profiles.ini",
        &format!("[{POOL}]\nServerProfile = {SERVER}\n"),
    );
    write_engine("instances.ini", record);
}

/// The holder is another engine's instance (`Engine = ik-llama`) that binds
/// every address (`Bind = all`) on `PORT`; the asker is a llama.cpp instance on
/// another port, with no `Bind`. Another engine is the only shape whose clash
/// reaches the bind check: a same-engine holder on the same port is refused by
/// the port check of UL1b first, whatever its bind.
fn seed_holder_and_asker() {
    seed(&format!(
        "[{HOLDER}]\nInstanceProfile = {POOL}\nEngine = ik-llama\nBind = all\nPort = {PORT}\n\
         [{ASKER}]\nInstanceProfile = {POOL}\nPort = 23631\n"
    ));
}

fn record_text() -> String {
    read_engine("instances.ini")
}

// ── BL3b D1: another instance's bind is judged by the clash checks ─────────

/// D1: an instance that binds `all` on `PORT` holds every address of that port,
/// so the bind verb refuses another instance's `localhost` on it.
pub(crate) fn bl3_b_a_clash_with_another_instances_bind_is_address_in_use_phase() {
    let _root = fresh_root();
    seed_holder_and_asker();
    let rev = record_text();
    let m = mgr(FakeService::new(), FakeAuthority::new(true));
    let result = m
        .set_instance_bind(
            &requester(DESKTOP),
            ASKER,
            "localhost",
            &PORT.to_string(),
            false,
            &rev,
        )
        .map(|_| ());
    assert_eq!(
        result,
        Err(ManagerError::AddressInUse("ik-llama :23630".into())),
        "D1: `{HOLDER}` binds all on {PORT}, so localhost on {PORT} is in use by it, \
         judged on its Bind and not on the profile's host {PROFILE_HOST}"
    );
    assert_eq!(
        record_text(),
        rev,
        "D1: a refused bind writes nothing to the record"
    );
}

/// D1, the address verb: `127.0.0.1` on `PORT` is inside the holder's `all`.
pub(crate) fn bl3_b_a_clash_with_another_instances_bind_is_address_in_use_by_address_phase() {
    let _root = fresh_root();
    seed_holder_and_asker();
    let rev = record_text();
    let m = mgr(FakeService::new(), FakeAuthority::new(true));
    let result = m
        .set_instance_address(
            &requester(DESKTOP),
            ASKER,
            "127.0.0.1",
            &PORT.to_string(),
            &rev,
        )
        .map(|_| ());
    assert_eq!(
        result,
        Err(ManagerError::AddressInUse("ik-llama :23630".into())),
        "D1: the address verb judges the holder's bind `all` on {PORT}, not its \
         profile's host {PROFILE_HOST}"
    );
}

// ── BL3b D2: the gateway's backend address of a Bind section ───────────────

const GATEWAY_SECTION_PORT: u16 = PORT;

/// The gateway's backend rows of one instance whose record section is `section`
/// (its `Bind`, no `Hostname`), running; `interfaces` is the machine's list.
fn gateway_address_of(section: &str) -> String {
    let _root = fresh_root();
    seed(&format!(
        "[{HOLDER}]\nInstanceProfile = {POOL}\nPort = {GATEWAY_SECTION_PORT}\n{section}"
    ));
    write_engine("models.ini", "");
    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    service.running = vec![HOLDER.into()];
    let m = mgr(
        service,
        FakeAuthority::new(true).gateway(&Caller(GATEWAY.into())),
    );
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway asks, and is answered");
    cfg.backends
        .iter()
        .find(|row| row.name == format!("llama.cpp-{HOLDER}"))
        .unwrap_or_else(|| panic!("D2: the row of {HOLDER}: {:?}", cfg.backends))
        .address
        .clone()
}

/// D2: `localhost` is both loopbacks; the gateway reaches it on 127.0.0.1.
pub(crate) fn bl3_d2_localhost_backend_is_127_0_0_1_phase() {
    assert_eq!(
        gateway_address_of("Bind = localhost\n"),
        format!("127.0.0.1:{GATEWAY_SECTION_PORT}"),
        "D2: a Bind = localhost section is reached at 127.0.0.1, not at the profile's \
         host {PROFILE_HOST}"
    );
}

/// D2: `all` is the wildcard; the gateway reaches it on 127.0.0.1.
pub(crate) fn bl3_d2_all_backend_is_127_0_0_1_phase() {
    assert_eq!(
        gateway_address_of("Bind = all\n"),
        format!("127.0.0.1:{GATEWAY_SECTION_PORT}"),
        "D2: a Bind = all section is reached at 127.0.0.1 (the wildcard's loopback), not \
         at the profile's host {PROFILE_HOST}"
    );
}

/// D2: an interface gives its first resolved address, from the machine's list.
pub(crate) fn bl3_d2_interface_backend_is_its_first_address_phase() {
    assert_eq!(
        gateway_address_of("Bind = eno1\n"),
        format!("192.168.1.5:{GATEWAY_SECTION_PORT}"),
        "D2: a Bind = eno1 section is reached at eno1's first address"
    );
}

// ── BL3b: a second start moves no byte and no mtime ────────────────────────

/// The first start converts the loopback `Hostname` to `Bind = localhost`; a
/// second start of the converted record moves neither its bytes nor its mtime.
pub(crate) fn bl3_second_start_moves_no_byte_or_mtime_phase() {
    let _root = fresh_root();
    seed(&format!(
        "[{HOLDER}]\nInstanceProfile = {POOL}\nHostname = 127.0.0.1\nPort = {PORT}\n"
    ));
    let m = mgr(FakeService::new(), FakeAuthority::new(true));
    m.start_up();
    assert!(
        record_text().contains("Bind = localhost"),
        "the first start converts the record: {}",
        record_text()
    );
    // Stamp the record with an mtime no write would produce, so a rewrite shows.
    let stamp = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let path = crate::paths::engine_config_dir().join("instances.ini");
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .and_then(|file| file.set_modified(stamp))
        .expect("stamp the record's mtime");
    let before = (
        record_text(),
        std::fs::metadata(&path).and_then(|m| m.modified()),
    );
    m.start_up();
    let after = (
        record_text(),
        std::fs::metadata(&path).and_then(|m| m.modified()),
    );
    assert_eq!(
        after.0, before.0,
        "a second start moves no byte of the converted record"
    );
    assert_eq!(
        after.1.ok(),
        Some(stamp),
        "a second start moves no mtime of the converted record"
    );
}
