//! IA2 of the instance profile switch (ARCHITECTURE.md, "Amendment: the instance
//! profile switch judges the address it leaves"): `Manager::set_instance_profile_server`
//! judges, for each instance whose record section names the switched instance
//! profile, the address that instance would launch with under the NEW server
//! profile, with the checks of the address write in their order, and writes
//! nothing on a refusal (the pool's bytes unchanged). Each phase redirects the
//! data root, so each runs through `isolated` (the `#[test]`s of `mod.rs`). The
//! fixtures are IA1's: the files the manager reads, since the verbs cannot make a
//! section with no `Port`.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, ManagerError, Requester};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";

/// An instance on its own port (8580) under another instance profile, with a
/// record `Port`: the engine's port the switch must not take.
const RUNNING: &str = "0a1b2c3d";
/// The instance the switch judges. Its section names the switched profile.
const SWITCHED: &str = "5e6f7a8b";
/// A second instance of the switched profile, with no Port in its section.
const SECOND: &str = "8c9d0e1f";
/// The instance profile whose server profile the switch moves, and the server
/// profile it names before the switch.
const OLD_PROFILE: &str = "1f2e3d4c";
const OLD_SERVER: &str = "2e3d4c5b";
/// The instance profile RUNNING names (and SWITCHED, in the unused-profile phase).
const OTHER_PROFILE: &str = "6a7b8c9d";
const OTHER_SERVER: &str = "7b8c9d0e";
/// The server profile the switch moves `OLD_PROFILE` to.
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

/// The instance profile pool and the record. `OLD_PROFILE` names `OLD_SERVER`
/// (port 8595, neither an instance's nor a component's); `OTHER_PROFILE` names
/// `OTHER_SERVER` (port 8580, RUNNING's). The server profile `NEW_SERVER` is
/// written only when `new_text` is given, so a missing file is a real case.
fn seed(record: &str, new_text: Option<String>) {
    write(
        &format!("server@{OLD_SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\nPort = 8595\n",
    );
    write(
        &format!("server@{OTHER_SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\nPort = 8580\n",
    );
    if let Some(text) = new_text {
        write(&format!("server@{NEW_SERVER}.ini"), &text);
    }
    write(
        "instance-profiles.ini",
        &format!(
            "[{OLD_PROFILE}]\nServerProfile = {OLD_SERVER}\n\
             [{OTHER_PROFILE}]\nServerProfile = {OTHER_SERVER}\n"
        ),
    );
    write("instances.ini", record);
}

/// `RUNNING` on 8580 under `OTHER_PROFILE`, and `SWITCHED` with no `Port` under
/// `OLD_PROFILE`: the shape the IP migration leaves when the old profile named
/// neither key.
fn portless_record() -> String {
    format!(
        "[{RUNNING}]\nInstanceProfile = {OTHER_PROFILE}\nPort = 8580\n\
         [{SWITCHED}]\nInstanceProfile = {OLD_PROFILE}\n"
    )
}

/// The server profile text of `NEW_SERVER`, on `port` at `host`.
fn new_server(host: &str, port: u16) -> String {
    format!("[Server]\nHostname = {host}\nPort = {port}\n")
}

/// Asserts the server switch of `OLD_PROFILE` to `NEW_SERVER` is refused with
/// `want`, and the pool is the bytes it was.
fn assert_refused(m: &Mgr, want: ManagerError) {
    let before = read_engine("instance-profiles.ini");
    assert_eq!(
        m.set_instance_profile_server(&requester(), OLD_PROFILE, NEW_SERVER)
            .map(|_| ()),
        Err(want),
    );
    assert_eq!(
        read_engine("instance-profiles.ini"),
        before,
        "IA2: a refused server switch writes nothing"
    );
}

/// The server profile `OLD_PROFILE` names in the pool, read back.
fn server_of_old_profile() -> Option<String> {
    pai_core::ini::parse_sections(&read_engine("instance-profiles.ini"))
        .into_iter()
        .find(|section| section.id == OLD_PROFILE)?
        .keys
        .get("ServerProfile")
        .cloned()
}

/// A Port-less instance of `OLD_PROFILE` switched to a server profile on
/// RUNNING's port (8580) is refused as `AddressInUse` naming RUNNING: the
/// instance's address under the new server profile, judged as the address write
/// judges one.
pub(crate) fn ia2_a_portless_instance_on_another_instances_port_is_refused_phase() {
    let _root = fresh_root();
    seed(&portless_record(), Some(new_server("127.0.0.1", 8580)));
    assert_refused(&mgr(), ManagerError::AddressInUse(RUNNING_NAME.into()));
}

/// The same switch onto the web service's port (`bff.ini`'s `Listen`) is refused
/// as `AddressInUse` naming the web service.
pub(crate) fn ia2_a_portless_instance_onto_the_web_services_port_is_refused_phase() {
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
pub(crate) fn ia2_a_portless_instance_onto_the_gateways_port_is_refused_phase() {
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

/// A new server profile whose `Hostname` the resolver refuses is
/// `UnresolvableHost`, naming the host, for the instance that names the switched
/// profile.
pub(crate) fn ia2_an_unresolvable_new_host_is_refused_phase() {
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

/// A section carrying its own `Port` keeps it: the server switch onto a profile
/// that binds another host on RUNNING's port (8580) is accepted, the record's
/// port (8581) being the one judged, and the pool names the new server profile
/// afterwards.
pub(crate) fn ia2_a_section_with_a_port_keeps_it_on_a_server_switch_phase() {
    let _root = fresh_root();
    seed(
        &format!(
            "[{RUNNING}]\nInstanceProfile = {OTHER_PROFILE}\nPort = 8580\n\
             [{SWITCHED}]\nInstanceProfile = {OLD_PROFILE}\nPort = 8581\n"
        ),
        Some(new_server("gpu-box", 8580)),
    );
    assert_eq!(
        mgr()
            .set_instance_profile_server(&requester(), OLD_PROFILE, NEW_SERVER)
            .map(|_| ()),
        Ok(()),
        "IA2: the record's Port (8581) is the address judged, not the new server profile's (8580)"
    );
    assert_eq!(
        server_of_old_profile().as_deref(),
        Some(NEW_SERVER),
        "IA2: the switch wrote the new server profile"
    );
}

/// An instance profile no instance names is accepted with no judgment: the
/// switch onto a server profile on RUNNING's port (8580) is written, because
/// both instances name `OTHER_PROFILE`, not the switched profile.
pub(crate) fn ia2_an_instance_profile_no_instance_uses_is_accepted_phase() {
    let _root = fresh_root();
    seed(
        &format!(
            "[{RUNNING}]\nInstanceProfile = {OTHER_PROFILE}\nPort = 8580\n\
             [{SWITCHED}]\nInstanceProfile = {OTHER_PROFILE}\n"
        ),
        Some(new_server("127.0.0.1", 8580)),
    );
    assert_eq!(
        mgr()
            .set_instance_profile_server(&requester(), OLD_PROFILE, NEW_SERVER)
            .map(|_| ()),
        Ok(()),
        "IA2: no instance names the switched profile, so nothing is judged"
    );
    assert_eq!(
        server_of_old_profile().as_deref(),
        Some(NEW_SERVER),
        "IA2: the switch of an unused profile is written"
    );
}

/// Two instances name the switched profile: the first (SWITCHED) keeps its own
/// record Port (8581) and is accepted; the second (`SECOND`, no Port) lands on
/// RUNNING's port (8580) under the new server profile and is refused
/// `AddressInUse` naming RUNNING, with the pool unchanged. The second is
/// refused only if the judgment reaches every instance that names the profile,
/// not only the first.
pub(crate) fn ia2_a_second_portless_instance_on_another_instances_port_is_refused_phase() {
    let _root = fresh_root();
    seed(
        &format!(
            "[{RUNNING}]\nInstanceProfile = {OTHER_PROFILE}\nPort = 8580\n\
             [{SWITCHED}]\nInstanceProfile = {OLD_PROFILE}\nPort = 8581\n\
             [{SECOND}]\nInstanceProfile = {OLD_PROFILE}\n"
        ),
        Some(new_server("127.0.0.1", 8580)),
    );
    assert_refused(&mgr(), ManagerError::AddressInUse(RUNNING_NAME.into()));
}
