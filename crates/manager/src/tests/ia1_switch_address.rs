//! IA1 of the instance profile switch (ARCHITECTURE.md, "Amendment: the instance
//! profile switch judges the address it leaves"): `Manager::set_instance_profile`
//! judges the address the instance would have under the NEW instance profile,
//! with the checks of the address write in their order, and writes nothing on a
//! refusal. Each phase redirects the data root, so each runs through `isolated`
//! (the `#[test]`s of `mod.rs`). The fixtures are the files the manager reads:
//! the verbs cannot make a section with no `Port`.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, ManagerError, Requester};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";

/// An instance running the old profile on its own port (8580), with a record
/// `Port`.
const RUNNING: &str = "0a1b2c3d";
/// The instance the switch moves. Its section names the old profile.
const SWITCHED: &str = "5e6f7a8b";
/// The instance profile the switch names, and its server profile.
const OLD_PROFILE: &str = "1f2e3d4c";
const OLD_SERVER: &str = "2e3d4c5b";
const NEW_PROFILE: &str = "3c4d5e6f";
const NEW_SERVER: &str = "4d5e6f70";

/// The record's display name of `RUNNING` (`instance_display`: its engine and its
/// record `Port`).
const RUNNING_NAME: &str = "llama.cpp :8580";

fn requester() -> Requester {
    Requester {
        caller: Caller(DESKTOP.into()),
        principal: None,
    }
}

fn mgr() -> Mgr {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
}

/// A fresh data root: the returned guard keeps the temp dir alive for the phase.
fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}

fn write(name: &str, text: &str) {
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

/// The instance profile pool and the record. The old profile's server profile
/// keeps its own port (8595, neither an instance's nor a component's); the new
/// profile names `new_server`, whose file is written only when `new_text` is
/// given, so a missing file is a real case.
fn seed(record: &str, new_text: Option<String>) {
    write(
        &format!("server@{OLD_SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\nPort = 8595\n",
    );
    if let Some(text) = new_text {
        write(&format!("server@{NEW_SERVER}.ini"), &text);
    }
    write(
        "instance-profiles.ini",
        &format!(
            "[{OLD_PROFILE}]\nServerProfile = {OLD_SERVER}\n\
             [{NEW_PROFILE}]\nServerProfile = {NEW_SERVER}\n"
        ),
    );
    write("instances.ini", record);
}

/// `RUNNING` on 8580 and `SWITCHED` with no `Port`: the shape the IP migration
/// leaves when the old profile named neither key.
fn portless_record() -> String {
    format!(
        "[{RUNNING}]\nInstanceProfile = {OLD_PROFILE}\nPort = 8580\n\
         [{SWITCHED}]\nInstanceProfile = {OLD_PROFILE}\n"
    )
}

/// The server profile text of the new profile, on `port` at `host`.
fn new_server(host: &str, port: u16) -> String {
    format!("[Server]\nHostname = {host}\nPort = {port}\n")
}

/// Asserts the switch of `SWITCHED` to the new profile is refused with `want`,
/// and the record is the bytes it was.
fn assert_refused(m: &Mgr, want: ManagerError) {
    let before = read_engine("instances.ini");
    let revision = read_engine("instance-profiles.ini");
    assert_eq!(
        m.set_instance_profile(&requester(), SWITCHED, NEW_PROFILE, &revision)
            .map(|_| ()),
        Err(want),
    );
    assert_eq!(
        read_engine("instances.ini"),
        before,
        "IA1: a refused switch writes nothing"
    );
}

/// The instance profile section `id` of the record names.
fn profile_of(record: &str, id: &str) -> Option<String> {
    pai_core::ini::parse_sections(record)
        .into_iter()
        .find(|section| section.id == id)?
        .keys
        .get("InstanceProfile")
        .cloned()
}

/// The new profile's server profile on RUNNING's port (8580) is refused as
/// `AddressInUse` naming RUNNING: the engine's port, judged for the instance the
/// switch leaves its section Port-less.
pub(crate) fn ia1_a_portless_switch_onto_another_instances_port_is_refused_phase() {
    let _root = fresh_root();
    seed(&portless_record(), Some(new_server("127.0.0.1", 8580)));
    assert_refused(&mgr(), ManagerError::AddressInUse(RUNNING_NAME.into()));
}

/// The same switch onto the web service's port (`bff.ini`'s `Listen`) is refused
/// as `AddressInUse` naming the web service.
pub(crate) fn ia1_a_portless_switch_onto_the_web_services_port_is_refused_phase() {
    let _root = fresh_root();
    write_system("bff.ini", "[Bff]\nListen = 127.0.0.1:8592\n");
    seed(
        &format!("[{SWITCHED}]\nInstanceProfile = {OLD_PROFILE}\n"),
        Some(new_server("127.0.0.1", 8592)),
    );
    assert_refused(&mgr(), ManagerError::AddressInUse("private-ai-bff".into()));
}

/// The same switch onto the gateway's port (`gateway.ini`'s `Listen`) is refused
/// as `AddressInUse` naming the gateway.
pub(crate) fn ia1_a_portless_switch_onto_the_gateways_port_is_refused_phase() {
    let _root = fresh_root();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:8591\n");
    seed(
        &format!("[{SWITCHED}]\nInstanceProfile = {OLD_PROFILE}\n"),
        Some(new_server("127.0.0.1", 8591)),
    );
    assert_refused(
        &mgr(),
        ManagerError::AddressInUse("private-ai-gateway".into()),
    );
}

/// A new profile whose `Hostname` the resolver refuses is `UnresolvableHost`,
/// naming the host.
pub(crate) fn ia1_an_unresolvable_new_host_is_refused_phase() {
    let _root = fresh_root();
    seed(
        &format!("[{SWITCHED}]\nInstanceProfile = {OLD_PROFILE}\n"),
        Some(new_server("no-such-host.invalid", 8593)),
    );
    assert_refused(
        &mgr(),
        ManagerError::UnresolvableHost("no-such-host.invalid".into()),
    );
}

/// A section carrying its own `Port` keeps it: the switch onto a profile that
/// binds another host on RUNNING's port (8580) is accepted, the record's port
/// (8581) winning. The record names the new profile afterwards.
pub(crate) fn ia1_a_section_with_a_port_keeps_it_on_a_switch_phase() {
    let _root = fresh_root();
    seed(
        &format!(
            "[{RUNNING}]\nInstanceProfile = {OLD_PROFILE}\nPort = 8580\n\
             [{SWITCHED}]\nInstanceProfile = {OLD_PROFILE}\nPort = 8581\n"
        ),
        Some(new_server("gpu-box", 8580)),
    );
    let revision = read_engine("instance-profiles.ini");
    assert_eq!(
        mgr()
            .set_instance_profile(&requester(), SWITCHED, NEW_PROFILE, &revision)
            .map(|_| ()),
        Ok(()),
        "IA1: the record's Port (8581) is the address judged, not the new profile's (8580)"
    );
    let record = pai_core::ini::parse_sections(&read_engine("instances.ini"));
    let switched = record
        .iter()
        .find(|section| section.id == SWITCHED)
        .expect("the switched section is still there");
    assert_eq!(
        switched.keys.get("InstanceProfile").map(String::as_str),
        Some(NEW_PROFILE),
        "IA1: the switch wrote the new instance profile"
    );
}

/// A new profile whose server profile file is missing is judged on nothing: the
/// switch of the Port-less section is written, RUNNING's port notwithstanding.
pub(crate) fn ia1_a_missing_new_server_profile_is_judged_on_nothing_phase() {
    let _root = fresh_root();
    seed(&portless_record(), None);
    let revision = read_engine("instance-profiles.ini");
    assert_eq!(
        mgr()
            .set_instance_profile(&requester(), SWITCHED, NEW_PROFILE, &revision)
            .map(|_| ()),
        Ok(()),
        "IA1: a server profile with no file is no address to judge"
    );
    assert_eq!(
        profile_of(&read_engine("instances.ini"), SWITCHED).as_deref(),
        Some(NEW_PROFILE),
        "IA1: the switch with no file to judge is written"
    );
}

/// The engine's one-port rule, host-blind: the new profile binds another host
/// (gpu-box, 192.168.1.5) on RUNNING's port (8580). No `check_binding` collision
/// (the hosts differ), so the refusal is `port_taken_by_engine`'s, naming RUNNING.
pub(crate) fn ia1_a_portless_switch_onto_another_host_on_the_engines_port_is_refused_phase() {
    let _root = fresh_root();
    seed(&portless_record(), Some(new_server("gpu-box", 8580)));
    assert_refused(&mgr(), ManagerError::AddressInUse(RUNNING_NAME.into()));
}

/// The instance does not judge the address it leaves against itself: SWITCHED
/// has no Port and its old server profile binds 127.0.0.1:8595; the new one
/// binds the same address. The switch is accepted and written.
pub(crate) fn ia1_the_switched_instance_does_not_judge_its_own_old_address_phase() {
    let _root = fresh_root();
    seed(&portless_record(), Some(new_server("127.0.0.1", 8595)));
    let revision = read_engine("instance-profiles.ini");
    assert_eq!(
        mgr()
            .set_instance_profile(&requester(), SWITCHED, NEW_PROFILE, &revision)
            .map(|_| ()),
        Ok(()),
        "IA1: the old address of the instance itself is no clash"
    );
    assert_eq!(
        profile_of(&read_engine("instances.ini"), SWITCHED).as_deref(),
        Some(NEW_PROFILE),
        "IA1: the switch with the same address is written"
    );
}
