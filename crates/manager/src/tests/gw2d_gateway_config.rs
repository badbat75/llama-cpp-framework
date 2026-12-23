//! GW2b2 of the gateway (ARCHITECTURE.md, "The gateway (R11", "Where its
//! configuration comes from"): the manager's `GatewayConfig()`, answered to the
//! gateway's own account alone; `Authority::is_gateway`; the gateway's account
//! refused every other manager call it could make (the key verbs, the configure
//! verbs) before the authority is asked; and `gateway.ini`'s `Listen` held out of
//! the addresses the manager proposes and accepts. Each phase redirects the data
//! root, so each runs through `isolated` (the `#[test]`s of `mod.rs`). Every
//! fixture is written as the files the manager reads.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, ManagerError, Requester, UnitState};
use pai_core::api_keys::{self as keys, KeyRecord};
use pai_core::checks::Refusal;
use pai_core::client::{GatewayBackend, GatewayKey, GatewayModel};
use std::net::SocketAddr;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The gateway's account in these phases (a bus name here; its service SID on Windows).
const GATEWAY: &str = ":1.77";
/// The bff's account, and a desktop caller: neither is the gateway.
const BFF: &str = ":1.9";
const DESKTOP: &str = ":1.42";

/// The instance profile and its server profile of the fixture (8 hex digits, as
/// the manager draws them), and the model profile both instances serve.
const PROFILE: &str = "1f2e3d4c";
const SERVER: &str = "2e3d4c5b";
const MODEL: &str = "20000001";
/// The two instances of the fixture: one running, one stopped.
const RUNNING: &str = "0a1b2c3d";
const STOPPED: &str = "5e6f7a8b";
/// The port `gateway.ini` names by default (the package's `DEFAULT_LISTEN`).
const GATEWAY_DEFAULT_PORT: u16 = 23600;

/// The models without their settings' hash, which `sh7_gateway_marks.rs` pins.
fn unset(models: &[GatewayModel]) -> Vec<GatewayModel> {
    let cleared = |model: &GatewayModel| GatewayModel {
        settings: None,
        ..model.clone()
    };
    models.iter().map(cleared).collect()
}

fn gateway() -> Caller {
    Caller(GATEWAY.into())
}

fn requester(caller: &str) -> Requester {
    Requester {
        caller: Caller(caller.into()),
        principal: None,
    }
}

/// A manager whose service runs `RUNNING` and stops the rest, whose authority is
/// `authority`, with a seeded key source.
fn mgr(authority: FakeAuthority) -> Mgr {
    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    service.running = vec![RUNNING.into()];
    with_service(service, authority)
}

fn with_service(service: FakeService, authority: FakeAuthority) -> Mgr {
    Manager::new(service, authority, FakeResolver::lan())
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new())
        .with_key_random(|| Some([7u8; 32]))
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

/// The fixture every config phase shares: two instances of one instance profile
/// (`RUNNING` on 8580, `STOPPED` on 8581), the profile's server profile, the pool
/// with the model profile, and each instance's render as the manager writes it
/// (`assign::render_profile`: served names, `[*]` first).
fn seed_instances() {
    seed_pool(&format!(
        "[{MODEL}]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n"
    ));
    write(
        &format!("server@{SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\n",
    );
    seed_record(&format!(
        "[{RUNNING}]\nInstanceProfile = {PROFILE}\nPort = 8580\n\
         [{STOPPED}]\nInstanceProfile = {PROFILE}\nPort = 8581\n"
    ));
    seed_renders();
}

/// `RUNNING` launched from the files as they stand: the render pass writes each
/// pair and its `serves@`, the launch its `applied`. A running instance is named
/// by what was launched, so a fixture that skips this has no `config`.
fn launch(m: &Mgr) {
    let failures = m.render_failures();
    assert!(failures.is_empty(), "the render pass: {failures:?}");
    crate::manager::service::write_applied(RUNNING).expect("the launch's record");
}

/// The pool and the instance profile over it, `pool` as `models.ini` holds it.
fn seed_pool(pool: &str) {
    write("models.ini", pool);
    write(
        "instance-profiles.ini",
        &format!("[{PROFILE}]\nServerProfile = {SERVER}\n[{PROFILE}/{MODEL}]\nsame-as = {MODEL}\n"),
    );
}

/// Each instance's render, written as the manager writes it from the pool.
fn seed_renders() {
    let pool = read_engine("models.ini");
    let profiles = read_engine("instance-profiles.ini");
    let render = pai_core::assign::render_profile(&pool, &profiles, PROFILE);
    write(&format!("models@{RUNNING}.ini"), &render);
    write(&format!("models@{STOPPED}.ini"), &render);
}

fn seed_record(text: &str) {
    write("instances.ini", text);
}

/// One key record of the seeded key source, its hash the one `keys::hash` gives.
fn key_record(id: &str) -> KeyRecord {
    KeyRecord {
        id: id.into(),
        name: "laptop".into(),
        sha256: keys::hash(&format!("pai_{id}_{}", "07".repeat(32))),
        created: 1_700_000_000,
        created_by: "alice".into(),
    }
}

fn seed_keys(records: &[KeyRecord]) {
    write_system(
        "gateway-keys.ini",
        &keys::render_records(records).expect("the records render"),
    );
}

fn record_path() -> std::path::PathBuf {
    crate::paths::system_config_dir().join("gateway-keys.ini")
}

fn record_text() -> String {
    std::fs::read_to_string(record_path()).expect("the record file")
}

/// Replaces the key record with a folder: a file that cannot be read whole.
fn unreadable_record() {
    let _ = std::fs::remove_file(record_path());
    std::fs::create_dir_all(record_path()).expect("a folder in the record's place");
}

fn backend_names(cfg: &pai_core::client::GatewayConfig) -> Vec<String> {
    let mut names: Vec<String> = cfg.backends.iter().map(|b| b.name.clone()).collect();
    names.sort();
    names
}

fn backend<'a>(cfg: &'a pai_core::client::GatewayConfig, id: &str) -> Option<&'a GatewayBackend> {
    cfg.backends
        .iter()
        .find(|b| b.name == format!("llama.cpp-{id}"))
}

fn qwen() -> GatewayModel {
    GatewayModel {
        settings: None,
        config: Some(MODEL.into()),
        name: "qwen".into(),
        profile: MODEL.into(),
        tags: Vec::new(),
        usage: Some("text".into()),
    }
}

// ── GatewayConfig: the answer ───────────────────────────────────────

/// Each instance is a row, running or not, with its address, state, the unset
/// group and the unset startable mark, and the names of its render.
pub(crate) fn gw2d_the_config_answers_each_instance_with_its_row_phase() {
    let _root = fresh_root();
    seed_instances();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway asks, and is answered");
    assert_eq!(
        backend_names(&cfg),
        vec![
            format!("llama.cpp-{RUNNING}"),
            format!("llama.cpp-{STOPPED}")
        ],
        "GW2b2: every instance, running or stopped, is one row"
    );
    for row in &cfg.backends {
        assert_eq!(row.group, None, "GW2b2: group is null until GW6: {row:?}");
        assert!(
            !row.startable,
            "GW2b2: startable is false until GW6: {row:?}"
        );
    }
    let running = backend(&cfg, RUNNING).expect("the running row");
    assert_eq!(
        running.state, "running",
        "GW2b2: the state of a running unit"
    );
    assert_eq!(
        running.address.parse::<SocketAddr>(),
        Ok("127.0.0.1:8580".parse().unwrap()),
        "GW2b2: the address is the IP socket address the instance listens on"
    );
    let stopped = backend(&cfg, STOPPED).expect("the stopped row");
    assert_eq!(
        stopped.state, "stopped",
        "GW2b2: a stopped unit is a row, not a hole"
    );
    assert_eq!(
        unset(&stopped.models),
        vec![qwen()],
        "GW2b2: a stopped instance is a row with the names of its render"
    );
}

/// Two instances of one profile answer one model token: the model profile's id.
pub(crate) fn gw2d_two_instances_of_one_profile_answer_one_model_token_phase() {
    let _root = fresh_root();
    seed_instances();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    let tokens: Vec<String> = cfg
        .backends
        .iter()
        .flat_map(|b| b.models.iter().map(|model| model.profile.clone()))
        .collect();
    assert_eq!(
        tokens,
        vec![MODEL.to_string(), MODEL.to_string()],
        "GW2b2: both instances carry the one model profile id"
    );
}

/// The keys are their id and the SHA-256 of their text, and nothing else: no name,
/// no creator, no secret in the answer's Debug.
pub(crate) fn gw2d_the_keys_are_their_id_and_hash_only_phase() {
    let _root = fresh_root();
    let record = key_record("0a1b2c3d");
    seed_keys(std::slice::from_ref(&record));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    assert_eq!(
        cfg.keys,
        vec![GatewayKey {
            id: "0a1b2c3d".into(),
            sha256: record.sha256.clone(),
        }],
        "GW2b2: a key is its id and its hash"
    );
    let shown = format!("{cfg:?}");
    assert!(
        !shown.contains("laptop") && !shown.contains("alice") && !shown.contains("pai_"),
        "GW2b2: the answer holds no name, creator or key text: {shown}"
    );
}

/// No record and no instances is an empty configuration, not an error.
pub(crate) fn gw2d_no_record_and_no_instances_answer_an_empty_config_phase() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("a fresh node answers its empty configuration");
    assert!(cfg.keys.is_empty(), "GW2b2: no record is no keys: {cfg:?}");
    assert!(cfg.backends.is_empty(), "GW2b2: no instances: {cfg:?}");
}

/// A key record that does not parse answers no keys, and the rows still answered.
/// The control first: the valid record is answered with its key.
pub(crate) fn gw2d_a_corrupt_key_record_is_no_keys_and_the_rows_are_answered_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_keys(std::slice::from_ref(&key_record("0a1b2c3d")));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let valid = m
        .gateway_config(&requester(GATEWAY))
        .expect("GW2b2 control: the valid record is answered");
    assert_eq!(valid.keys.len(), 1, "GW2b2 control: one key");
    write_system("gateway-keys.ini", "this is not a record\n[[[\n");
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("GW2b2: a record that does not parse is answered, not refused");
    assert!(
        cfg.keys.is_empty(),
        "GW2b2: a corrupt record answers no keys: {cfg:?}"
    );
    assert_eq!(
        backend_names(&cfg),
        vec![
            format!("llama.cpp-{RUNNING}"),
            format!("llama.cpp-{STOPPED}")
        ],
        "GW2b2: the rows are answered beside a corrupt record"
    );
}

/// A record that cannot be read whole (a folder in its place) fails the call; no
/// empty key list is answered for it. The control: the valid record is answered.
pub(crate) fn gw2d_an_unreadable_key_record_is_an_error_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_keys(std::slice::from_ref(&key_record("0a1b2c3d")));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    assert!(
        m.gateway_config(&requester(GATEWAY)).is_ok(),
        "GW2b2 control: the valid record is answered"
    );
    unreadable_record();
    let answer = m.gateway_config(&requester(GATEWAY));
    assert!(
        answer.is_err(),
        "GW2b2: an unreadable key record is an error, not an empty key list: {answer:?}"
    );
}

/// A missing render is a row with no models; the other instance is answered whole.
pub(crate) fn gw2d_a_missing_render_is_a_row_with_no_models_phase() {
    let _root = fresh_root();
    seed_instances();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    std::fs::remove_file(crate::paths::engine_config_dir().join(format!("models@{STOPPED}.ini")))
        .expect("drop the stopped instance's render");
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("GW2b2: one missing render does not fail the call");
    assert_eq!(
        backend(&cfg, STOPPED).map(|row| unset(&row.models)),
        Some(Vec::new()),
        "GW2b2: the stopped row stays, with no models"
    );
    assert_eq!(
        backend(&cfg, RUNNING).map(|row| unset(&row.models)),
        Some(vec![qwen()]),
        "GW2b2: the other row is answered whole"
    );
}

/// An address that does not resolve is no row; the other instance is answered.
pub(crate) fn gw2d_an_unresolvable_address_is_no_row_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_record(&format!(
        "[{RUNNING}]\nInstanceProfile = {PROFILE}\nPort = 8580\n\
         [{STOPPED}]\nInstanceProfile = {PROFILE}\nPort = 8581\nHostname = nowhere.invalid\n"
    ));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("GW2b2: one unresolvable address does not fail the call");
    assert_eq!(
        backend_names(&cfg),
        vec![format!("llama.cpp-{RUNNING}")],
        "GW2b2: the instance whose address does not resolve is no row, the other is"
    );
}

/// A state the service manager cannot give is no row; the other instance is answered.
pub(crate) fn gw2d_an_unknown_state_is_no_row_phase() {
    let _root = fresh_root();
    seed_instances();
    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    service.running = vec![RUNNING.into()];
    service.failing = vec![STOPPED.into()];
    let m = with_service(service, FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("GW2b2: one state the service manager cannot give does not fail the call");
    assert_eq!(
        backend_names(&cfg),
        vec![format!("llama.cpp-{RUNNING}")],
        "GW2b2: the instance whose state cannot be given is no row, the other is"
    );
}

// ── Authority::is_gateway: the gate, before any read ────────────────

/// Only the gateway's account gets the configuration: the bff and a desktop caller
/// are refused NotAuthorized, and nothing is read for them, so a record that is
/// a folder (unreadable) answers NotAuthorized, not its own error. The control:
/// the gateway is answered the valid record first.
pub(crate) fn gw2d_a_caller_other_than_the_gateway_is_refused_before_any_file_is_read_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_keys(std::slice::from_ref(&key_record("0a1b2c3d")));
    let authority = || {
        FakeAuthority::new(true)
            .gateway(&gateway())
            .bff(&Caller(BFF.into()))
    };
    let m = mgr(authority());
    assert!(
        m.gateway_config(&requester(GATEWAY)).is_ok(),
        "GW2b2 control: the gateway is answered"
    );
    unreadable_record();
    for caller in [BFF, DESKTOP] {
        assert_eq!(
            m.gateway_config(&requester(caller)),
            Err(ManagerError::NotAuthorized),
            "GW2b2: {caller} is not the gateway, and reads nothing"
        );
    }
}

/// The gateway's account gets nothing else: its key verbs are refused even where
/// the authority would allow the caller, and nothing is written. The control is a
/// desktop caller the same authority allows, whose create lands.
pub(crate) fn gw2d_the_gateway_account_is_refused_the_key_verbs_phase() {
    let _root = fresh_root();
    let record = key_record("0a1b2c3d");
    seed_keys(std::slice::from_ref(&record));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    assert!(
        m.create_api_key(&requester(DESKTOP), "control").is_ok(),
        "GW2b2 control: a desktop caller the authority allows creates a key"
    );
    let before = record_text();
    assert_eq!(
        m.create_api_key(&requester(GATEWAY), "mine").map(|_| ()),
        Err(ManagerError::NotAuthorized),
        "GW2b2: the gateway's account cannot create a key"
    );
    assert_eq!(
        m.list_api_keys(&requester(GATEWAY)).map(|_| ()),
        Err(ManagerError::NotAuthorized),
        "GW2b2: the gateway's account cannot list keys"
    );
    assert_eq!(
        m.delete_api_key(&requester(GATEWAY), "0a1b2c3d"),
        Err(ManagerError::NotAuthorized),
        "GW2b2: the gateway's account cannot delete a key"
    );
    assert_eq!(
        record_text(),
        before,
        "GW2b2: the refused verbs wrote nothing"
    );
}

/// The gateway's account is refused the configure verbs too: a file write the
/// authority would allow for a desktop caller is NotAuthorized for it. The content
/// is the pool's own text, valid, so only the caller decides.
pub(crate) fn gw2d_the_gateway_account_is_refused_the_configure_verbs_phase() {
    let _root = fresh_root();
    seed_instances();
    let pool = format!("[{MODEL}]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n");
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    assert_eq!(
        m.write_file(&requester(DESKTOP), "models.ini", &pool, false),
        Ok(()),
        "GW2b2 control: a desktop caller the authority allows writes the pool"
    );
    assert_eq!(
        m.write_file(&requester(GATEWAY), "models.ini", &pool, false),
        Err(ManagerError::NotAuthorized),
        "GW2b2: the gateway's account cannot write a configuration file"
    );
}

/// The gateway's account is refused before the authority is asked at all: neither
/// `is_authorized` nor `is_authorized_quietly` sees a question from it, so a pai
/// member's rights or a polkit prompt cannot open the gate. The control: the same
/// verb asks the authority for a desktop caller.
pub(crate) fn gw2d_the_gateway_account_is_refused_before_the_authority_is_asked_phase() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    assert!(
        m.create_api_key(&requester(DESKTOP), "control").is_ok(),
        "GW2b2 control: a desktop caller is asked and allowed"
    );
    assert!(
        !m.authority().asked.lock().unwrap().is_empty(),
        "GW2b2 control: the authority was asked about the desktop caller"
    );
    let asked_before = (
        m.authority().asked.lock().unwrap().len(),
        m.authority().asked_quietly.lock().unwrap().len(),
    );
    let _ = m.create_api_key(&requester(GATEWAY), "mine");
    let _ = m.list_api_keys(&requester(GATEWAY));
    let _ = m.write_file(&requester(GATEWAY), "models.ini", "", false);
    assert_eq!(
        (
            m.authority().asked.lock().unwrap().len(),
            m.authority().asked_quietly.lock().unwrap().len(),
        ),
        asked_before,
        "GW2b2: the gateway's account is refused before the authority is asked"
    );
}

// ── gateway.ini's Listen: the ports the manager proposes and accepts ─

/// The port the manager proposes for a new instance skips the port `gateway.ini`
/// listens on: the first free port from 23620 is 23621 when the gateway holds 23620.
pub(crate) fn gw2d_the_gateway_listen_port_is_not_proposed_to_an_instance_phase() {
    let _root = fresh_root();
    write(
        "models.ini",
        &format!("[{MODEL}]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n"),
    );
    write(
        "instance-profiles.ini",
        &format!("[{PROFILE}]\nServerProfile = {SERVER}\n"),
    );
    write(
        &format!("server@{SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\n",
    );
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23620\n");
    let m = mgr(FakeAuthority::new(true));
    assert_eq!(
        m.create_instance(&requester(DESKTOP), "llama.cpp", "9c8d7e6f", PROFILE),
        Ok(23621),
        "GW2b2: the port 23620 is the gateway's, so it is not proposed"
    );
}

/// The fixture of the port phases: a pool and a profile, no instance yet.
fn seed_profile_only() {
    write(
        "models.ini",
        &format!("[{MODEL}]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n"),
    );
    write(
        "instance-profiles.ini",
        &format!("[{PROFILE}]\nServerProfile = {SERVER}\n"),
    );
    write(
        &format!("server@{SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\n",
    );
}

/// No `gateway.ini` holds nothing: 23600 is proposed to a new instance (P2: the engines' range is named in `manager.ini`).
/// (A green guard: the code today holds nothing for it, and it must stay so.)
pub(crate) fn gw2d_no_gateway_ini_leaves_23600_free_phase() {
    let _root = fresh_root();
    seed_profile_only();
    write_system("manager.ini", "[Node]\nEnginePorts = 23600-23600\n");
    let m = mgr(FakeAuthority::new(true));
    assert_eq!(
        m.create_instance(&requester(DESKTOP), "llama.cpp", "9c8d7e6f", PROFILE),
        Ok(GATEWAY_DEFAULT_PORT),
        "GW2b2: with no gateway.ini, 23600 is free"
    );
}

/// A `gateway.ini` with no `Listen` holds the default 23600: nothing is proposed there.
pub(crate) fn gw2d_a_gateway_ini_without_listen_holds_23600_phase() {
    let _root = fresh_root();
    seed_profile_only();
    write_system("gateway.ini", "[Gateway]\nSource = manager\n");
    write_system("manager.ini", "[Node]\nEnginePorts = 23600-23600\n");
    let m = mgr(FakeAuthority::new(true));
    assert_eq!(
        m.create_instance(&requester(DESKTOP), "llama.cpp", "9c8d7e6f", PROFILE),
        Err(ManagerError::Invalid(Refusal {
            key: "no-free-port",
            values: vec![
                GATEWAY_DEFAULT_PORT.to_string(),
                GATEWAY_DEFAULT_PORT.to_string()
            ],
        })),
        "GW2b2: a gateway.ini with no Listen holds 23600"
    );
}

/// A `gateway.ini` that does not parse holds nothing: 23600 is proposed.
/// (A green guard, as the no-file case.)
pub(crate) fn gw2d_an_unparsable_gateway_ini_holds_nothing_phase() {
    let _root = fresh_root();
    seed_profile_only();
    write_system("gateway.ini", "[Gateway]\nListen = not-an-address\n");
    write_system("manager.ini", "[Node]\nEnginePorts = 23600-23600\n");
    let m = mgr(FakeAuthority::new(true));
    assert_eq!(
        m.create_instance(&requester(DESKTOP), "llama.cpp", "9c8d7e6f", PROFILE),
        Ok(GATEWAY_DEFAULT_PORT),
        "GW2b2: a gateway.ini that does not parse holds nothing"
    );
}

/// A saved instance address on the gateway's port is refused as `AddressInUse`
/// naming `private-ai-gateway`. The control: another port of the same instance is
/// accepted with the same `gateway.ini`.
pub(crate) fn gw2d_an_address_on_the_gateways_port_is_refused_by_set_instance_address_phase() {
    let _root = fresh_root();
    seed_instances();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:8591\n");
    let m = mgr(FakeAuthority::new(true));
    let revision = read_engine("instances.ini");
    assert!(
        m.set_instance_address(&requester(DESKTOP), RUNNING, "127.0.0.1", "8592", &revision)
            .is_ok(),
        "GW2b2 control: a port the gateway does not hold is accepted"
    );
    let revision = read_engine("instances.ini");
    assert_eq!(
        m.set_instance_address(&requester(DESKTOP), RUNNING, "127.0.0.1", "8591", &revision)
            .map(|_| ()),
        Err(ManagerError::AddressInUse("private-ai-gateway".into())),
        "GW2b2: the gateway's port is refused, named private-ai-gateway"
    );
}

/// A save of a server profile an instance runs, onto the gateway's port, is
/// refused as `AddressInUse` naming `private-ai-gateway`. The control: the same
/// save onto a port the gateway does not hold is written.
pub(crate) fn gw2d_a_server_file_save_onto_the_gateways_port_is_refused_phase() {
    let _root = fresh_root();
    seed_instances();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:8591\n");
    let m = mgr(FakeAuthority::new(true));
    assert_eq!(
        m.write_file(
            &requester(DESKTOP),
            &format!("server@{SERVER}.ini"),
            "[Server]\nHostname = localhost\nPort = 8592\n",
            false,
        ),
        Ok(()),
        "GW2b2 control: a save onto a port the gateway does not hold is written"
    );
    assert_eq!(
        m.write_file(
            &requester(DESKTOP),
            &format!("server@{SERVER}.ini"),
            "[Server]\nHostname = localhost\nPort = 8591\n",
            false,
        ),
        Err(ManagerError::AddressInUse("private-ai-gateway".into())),
        "GW2b2: a server file save onto the gateway's port is refused, named private-ai-gateway"
    );
}

/// BRIEF47: a server profile save through the manager is refused for a bad
/// `NcclSocketIfname` (`^lo`) as `Invalid` with `nccl-ifname-bad`. The control:
/// the same save with `lo` is written.
pub(crate) fn brief47_a_server_file_with_a_bad_nccl_ifname_is_refused_phase() {
    let _root = fresh_root();
    seed_instances();
    let m = mgr(FakeAuthority::new(true));
    assert_eq!(
        m.write_file(
            &requester(DESKTOP),
            &format!("server@{SERVER}.ini"),
            "[Server]\nHostname = localhost\nNcclSocketIfname = lo\n",
            false,
        ),
        Ok(()),
        "BRIEF47 control: a valid NcclSocketIfname is written"
    );
    assert_eq!(
        m.write_file(
            &requester(DESKTOP),
            &format!("server@{SERVER}.ini"),
            "[Server]\nHostname = localhost\nNcclSocketIfname = ^lo\n",
            false,
        ),
        Err(ManagerError::Invalid(Refusal {
            key: "nccl-ifname-bad",
            values: vec!["^lo".into()],
        })),
        "BRIEF47: a server file save with NcclSocketIfname = ^lo is refused, nccl-ifname-bad"
    );
}

/// A render names its models by the served name, and the pool id is the profile's:
/// the row's name is the section's, its profile the pool's id.
pub(crate) fn gw2d_a_named_profile_is_answered_by_its_served_name_and_pool_id_phase() {
    let _root = fresh_root();
    seed_instances();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    let running = backend(&cfg, RUNNING).expect("the running row");
    assert_eq!(
        unset(&running.models),
        vec![qwen()],
        "GW2b2: the served name `qwen`, the pool id `20000001`"
    );
}

/// A render section the pool no longer holds is no model.
pub(crate) fn gw2d_a_section_the_pool_no_longer_holds_is_no_model_phase() {
    let _root = fresh_root();
    seed_instances();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    let render = read_engine(&format!("models@{RUNNING}.ini"));
    write(
        &format!("models@{RUNNING}.ini"),
        &format!("{render}[ffffffff]\nmodel = /models/gone.gguf\n"),
    );
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    assert_eq!(
        backend(&cfg, RUNNING).map(|row| unset(&row.models)),
        Some(vec![qwen()]),
        "GW2b2: a section the pool does not hold is no model"
    );
}

/// `[*]` is the pool's global section, never a model.
pub(crate) fn gw2d_the_star_section_is_never_a_model_phase() {
    let _root = fresh_root();
    seed_pool(&format!(
        "[*]\ntemp = 0.5\n[{MODEL}]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n"
    ));
    write(
        &format!("server@{SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\n",
    );
    seed_record(&format!(
        "[{RUNNING}]\nInstanceProfile = {PROFILE}\nPort = 8580\n"
    ));
    seed_renders();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    assert_eq!(
        backend(&cfg, RUNNING).map(|row| unset(&row.models)),
        Some(vec![qwen()]),
        "GW2b2: `[*]` is no model; only the profile is"
    );
}

/// An unnamed profile is answered by its id, as its name and as its profile.
pub(crate) fn gw2d_an_unnamed_profile_is_answered_by_its_id_phase() {
    let _root = fresh_root();
    seed_pool(&format!("[{MODEL}]\nmodel = /models/qwen.gguf\n"));
    write(
        &format!("server@{SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\n",
    );
    seed_record(&format!(
        "[{RUNNING}]\nInstanceProfile = {PROFILE}\nPort = 8580\n"
    ));
    seed_renders();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    assert_eq!(
        backend(&cfg, RUNNING).map(|row| unset(&row.models)),
        Some(vec![GatewayModel {
            settings: None,
            config: Some(MODEL.into()),
            name: MODEL.into(),
            profile: MODEL.into(),
            tags: Vec::new(),
            usage: Some("text".into()),
        }]),
        "GW2b2: an unnamed profile is named by its id"
    );
}

/// A key record that is not UTF-8 answers no keys, and the rows are answered.
/// The control: the valid record is answered with its key first.
pub(crate) fn gw2d_a_non_utf8_key_record_is_no_keys_and_the_rows_are_answered_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_keys(std::slice::from_ref(&key_record("0a1b2c3d")));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    assert_eq!(
        m.gateway_config(&requester(GATEWAY)).map(|c| c.keys.len()),
        Ok(1),
        "GW2b2 control: the valid record is answered"
    );
    std::fs::write(record_path(), [0xff, 0xfe, 0x00, b'k', 0x80]).expect("a non-UTF-8 record");
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("GW2b2: a record that is not UTF-8 is answered, not refused");
    assert!(
        cfg.keys.is_empty(),
        "GW2b2: a non-UTF-8 record answers no keys"
    );
    assert_eq!(
        backend_names(&cfg),
        vec![
            format!("llama.cpp-{RUNNING}"),
            format!("llama.cpp-{STOPPED}")
        ],
        "GW2b2: the rows are answered beside a non-UTF-8 record"
    );
}

/// An I/O error on `file` (a folder in its place) fails the call. The control is
/// the same call before the folder.
fn io_error_on(file: &str, seed: fn()) {
    let _root = fresh_root();
    seed();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    assert!(
        m.gateway_config(&requester(GATEWAY)).is_ok(),
        "GW2b2 control: the call is answered before the folder"
    );
    let path = crate::paths::engine_config_dir().join(file);
    let _ = std::fs::remove_file(&path);
    std::fs::create_dir_all(&path).expect("a folder in the file's place");
    let answer = m.gateway_config(&requester(GATEWAY));
    assert!(
        answer.is_err(),
        "GW2b2: an I/O error on {file} fails the call, it is not an empty answer: {answer:?}"
    );
}

pub(crate) fn gw2d_an_io_error_on_instances_ini_fails_the_call_phase() {
    io_error_on("instances.ini", seed_instances);
}

pub(crate) fn gw2d_an_io_error_on_models_ini_fails_the_call_phase() {
    io_error_on("models.ini", seed_instances);
}

pub(crate) fn gw2d_an_io_error_on_instance_profiles_ini_fails_the_call_phase() {
    io_error_on("instance-profiles.ini", seed_instances);
}

/// The first host of a list decides nothing: an unresolvable later host keeps
/// the row, answered at the first host's address.
pub(crate) fn gw2d_an_unresolvable_later_host_keeps_the_row_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_record(&format!(
        "[{RUNNING}]\nInstanceProfile = {PROFILE}\nPort = 8580\n\
         [{STOPPED}]\nInstanceProfile = {PROFILE}\nPort = 8581\nHostname = 127.0.0.1, nowhere.invalid\n"
    ));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    assert_eq!(
        backend(&cfg, STOPPED).map(|row| row.address.clone()),
        Some("127.0.0.1:8581".to_string()),
        "GW2b2: the first host decides; the unresolvable later host keeps the row"
    );
}

/// A wildcard listens on the loopback of its family, as the row names it.
pub(crate) fn gw2d_a_wildcard_address_is_answered_as_its_loopback_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_record(&format!(
        "[{RUNNING}]\nInstanceProfile = {PROFILE}\nPort = 8580\nHostname = ::\n\
         [{STOPPED}]\nInstanceProfile = {PROFILE}\nPort = 8581\nHostname = 0.0.0.0\n"
    ));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    assert_eq!(
        backend(&cfg, RUNNING).map(|row| row.address.clone()),
        Some("[::1]:8580".to_string()),
        "GW2b2: `::` answers the IPv6 loopback"
    );
    assert_eq!(
        backend(&cfg, STOPPED).map(|row| row.address.clone()),
        Some("127.0.0.1:8581".to_string()),
        "GW2b2: `0.0.0.0` answers the IPv4 loopback"
    );
}

/// The rows are in id order whatever order the record holds them in.
pub(crate) fn gw2d_the_rows_are_in_raw_id_order_phase() {
    let _root = fresh_root();
    seed_pool(&format!(
        "[{MODEL}]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n"
    ));
    write(
        &format!("server@{SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\n",
    );
    seed_record(&format!(
        "[{STOPPED}]\nInstanceProfile = {PROFILE}\nPort = 8581\n\
         [{RUNNING}]\nInstanceProfile = {PROFILE}\nPort = 8580\n"
    ));
    seed_renders();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    let names: Vec<String> = cfg.backends.iter().map(|b| b.name.clone()).collect();
    assert_eq!(
        names,
        vec![
            format!("llama.cpp-{RUNNING}"),
            format!("llama.cpp-{STOPPED}")
        ],
        "GW2b2: the rows are in raw id order, not in the record's"
    );
}

/// The same answer carries the same revision; a changed key changes it.
pub(crate) fn gw2d_the_revision_names_the_answer_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_keys(std::slice::from_ref(&key_record("0a1b2c3d")));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let first = m.gateway_config(&requester(GATEWAY)).expect("answered");
    let again = m.gateway_config(&requester(GATEWAY)).expect("answered");
    assert_eq!(
        first.revision, again.revision,
        "GW2b2: the same answer, the same revision"
    );
    seed_keys(&[key_record("0a1b2c3d"), key_record("5e6f7a8b")]);
    let changed = m.gateway_config(&requester(GATEWAY)).expect("answered");
    assert_ne!(
        first.revision, changed.revision,
        "GW2b2: a changed key changes the revision"
    );
}

/// A root caller and a pai member are refused the configuration: the authority
/// allows both for everything else, and only the gateway's account is answered.
pub(crate) fn gw2d_a_root_caller_and_a_pai_member_are_refused_the_configuration_phase() {
    let _root = fresh_root();
    seed_instances();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    for caller in ["0", DESKTOP] {
        assert_eq!(
            m.gateway_config(&requester(caller)),
            Err(ManagerError::NotAuthorized),
            "GW2b2: {caller} is not the gateway, a pai member or root alike"
        );
    }
}

/// The gateway's account is refused a quiet verb before the quiet question is
/// asked: the quiet list stays empty. The control: a desktop caller is asked.
pub(crate) fn gw2d_the_gateway_account_is_refused_a_quiet_verb_before_the_question_phase() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    assert!(
        m.profile_names(&requester(DESKTOP)).is_ok(),
        "GW2b2 control: a desktop caller the authority allows reads the profile names"
    );
    assert_eq!(
        m.authority().asked_quietly.lock().unwrap().len(),
        1,
        "GW2b2 control: the quiet question was asked of the desktop caller"
    );
    assert_eq!(
        m.profile_names(&requester(GATEWAY)).map(|_| ()),
        Err(ManagerError::NotAuthorized),
        "GW2b2: the gateway's account is refused a quiet verb"
    );
    assert_eq!(
        m.authority().asked_quietly.lock().unwrap().len(),
        1,
        "GW2b2: the gateway's refusal asks the quiet list nothing"
    );
}

// ── NK1: `keyless` in the answer ────────────────────────────────────

/// No record file is keyless: a node with no key needs none from the gateway.
pub(crate) fn nk1_a_missing_record_is_keyless_phase() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("a node with no record is answered");
    assert!(cfg.keyless, "NK1: no record is keyless: {cfg:?}");
}

/// A record that parses with no section is keyless too.
pub(crate) fn nk1_an_empty_record_is_keyless_phase() {
    let _root = fresh_root();
    write_system("gateway-keys.ini", "");
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("an empty record is answered");
    assert!(cfg.keyless, "NK1: an empty record is keyless: {cfg:?}");
}

/// The control of the rest: a record holding a key is not keyless.
pub(crate) fn nk1_a_record_with_a_key_is_not_keyless_phase() {
    let _root = fresh_root();
    seed_keys(std::slice::from_ref(&key_record("0a1b2c3d")));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the record with a key is answered");
    assert!(
        !cfg.keyless,
        "NK1: a node with a key is not keyless: {cfg:?}"
    );
}

/// A record that does not parse is closed: no keys, and not keyless either.
pub(crate) fn nk1_a_corrupt_record_is_not_keyless_phase() {
    let _root = fresh_root();
    write_system("gateway-keys.ini", "this is not a record\n[[[\n");
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("a corrupt record is answered, not refused");
    assert!(
        !cfg.keyless,
        "NK1: a record that does not parse is not keyless: {cfg:?}"
    );
}

/// A record that is not UTF-8 is closed the same way: not keyless.
pub(crate) fn nk1_a_non_utf8_record_is_not_keyless_phase() {
    let _root = fresh_root();
    std::fs::create_dir_all(record_path().parent().expect("a parent")).expect("the folder");
    std::fs::write(record_path(), [0xff, 0xfe, 0x00, b'k', 0x80]).expect("a non-UTF-8 record");
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("a non-UTF-8 record is answered, not refused");
    assert!(
        !cfg.keyless,
        "NK1: a record that is not UTF-8 is not keyless: {cfg:?}"
    );
}

/// A record that cannot be read whole fails the call, never a keyless answer. The
/// control: the same node answers while its record is readable.
pub(crate) fn nk1_an_unreadable_record_fails_the_call_phase() {
    let _root = fresh_root();
    seed_keys(std::slice::from_ref(&key_record("0a1b2c3d")));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    assert!(
        m.gateway_config(&requester(GATEWAY)).is_ok(),
        "NK1 control: the readable record is answered"
    );
    unreadable_record();
    let answer = m.gateway_config(&requester(GATEWAY));
    assert!(
        answer.is_err(),
        "NK1: an unreadable record is an error, not a keyless answer: {answer:?}"
    );
}

/// `keyless` is in the revision: a corrupt record (not keyless) and no record
/// (keyless) with the same keys and rows answer different revisions.
pub(crate) fn nk1_the_keyless_field_changes_the_revision_phase() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let keyless = m.gateway_config(&requester(GATEWAY)).expect("answered");
    assert!(keyless.keyless, "NK1 control: no record is keyless");
    write_system("gateway-keys.ini", "this is not a record\n[[[\n");
    let closed = m.gateway_config(&requester(GATEWAY)).expect("answered");
    assert!(
        !closed.keyless,
        "NK1 control: a corrupt record is not keyless"
    );
    assert_eq!(keyless.keys, closed.keys, "NK1 control: the same keys");
    assert_ne!(
        keyless.revision, closed.revision,
        "NK1: keyless changes the revision"
    );
}

/// A record over the size bound is closed, never keyless: padded with comment
/// lines it parses as no section at all, so only the bound keeps it from keyless.
pub(crate) fn nk1_a_record_over_the_size_bound_is_not_keyless_phase() {
    let _root = fresh_root();
    let padding = "# pad\n".repeat(256 * 1024 / 6 + 1);
    write_system("gateway-keys.ini", &padding);
    assert!(
        std::fs::metadata(record_path()).expect("the record").len() > 256 * 1024,
        "NK1: the fixture is over the bound"
    );
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("an oversized record is answered, not refused");
    assert!(
        !cfg.keyless,
        "NK1: a record over the size bound is not keyless: {cfg:?}"
    );
    assert!(cfg.keys.is_empty(), "NK1: and it answers no keys: {cfg:?}");
}

// ── The gateway bug of 2026-12-10 (PLAN.md 13f): the address of an instance
// pending restart comes from its `applied` record, not the record ────────
//
// A save rewrites `launch@<id>.ini` from the record's CURRENT address, so the
// launched address is on no file after a save: the fix captures it at launch
// into `applied` (the instance's state dir), line 1 the pair digest as today,
// line 2 the launched host, line 3 the launched port, and `applied_digest` reads
// line 1 only. The fixture above seeds no `applied` record, so its instances
// answer the record's address: those phases are the fallback pin. The phases
// below seed `applied` DIRECTLY (the mechanism is the applied file's address,
// NOT the launch render, which a save rewrites and the gateway never reads for
// an address), and seed the render at the NEW address, as a save leaves it, to
// pin that the render is not read.

/// The record text of the fixture with `RUNNING`'s address moved to a new one
/// (127.0.0.2:8599) the old llama-server does not serve yet; `STOPPED` stands.
/// The explicit-address shape of a save (`Hostname` and `Port`): a `Bind` choice
/// would resolve over the machine's interfaces and couple the pin to the
/// resolver, and `DynamicPort` absent reads as false and is no launch byte.
fn seed_record_moved() {
    seed_record(&format!(
        "[{RUNNING}]\nInstanceProfile = {PROFILE}\nHostname = 127.0.0.2\nPort = 8599\n\
         [{STOPPED}]\nInstanceProfile = {PROFILE}\nPort = 8581\n"
    ));
}

/// The launch render of the fixture's `RUNNING` as a save leaves it: the record's
/// NEW address (127.0.0.2:8599), never the launched one. The render is rewritten
/// from the record on every served write, so it holds no launched address;
/// seeding it here at the new address pins that the gateway does not read it for
/// the row's address.
fn seed_launch_render_moved() {
    write(
        &format!("launch@{RUNNING}.ini"),
        "[Server]\nHostname = 127.0.0.2\nPort = 8599\n",
    );
}

/// The pair digest of instance `id` one character off the pair on disk, so the
/// instance reads pending restart under both drift readings (`pending_restart`
/// and `pair_moved`): the difference is by construction, not by a render move.
fn moved_pair_digest(id: &str) -> String {
    let pair = crate::manager::service::pair_digest(id).expect("the pair on disk");
    let last = if pair.ends_with('0') { '1' } else { '0' };
    format!("{}{last}", &pair[..pair.len() - 1])
}

/// Writes instance `id`'s `applied` record with `text`, the state folder made:
/// what a launch or a phase seeds the file with, read back as the file holds it.
fn seed_applied_for(id: &str, text: &str) {
    let file = crate::manager::service::applied_file(id).expect("the applied file");
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("the state folder");
    std::fs::write(file, text).expect("the applied record");
}

/// Writes `RUNNING`'s `applied` record as the launch of 13f leaves it: the
/// digest line, then the launched host and port the engine was launched with.
/// Seeded directly (not via `write_applied`) so the read phases pin the file's
/// address, not the writer.
fn seed_applied(digest: &str, host: &str, port: &str) {
    seed_applied_for(RUNNING, &format!("{digest}\n{host}\n{port}\n"));
}

/// 13f core: an instance RUNNING and pending restart (its `applied` record's
/// digest off the pair on disk) answers the LAUNCHED address its `applied`
/// record holds (127.0.0.1:8580), the one the old llama-server still serves, not
/// the record's new one (127.0.0.2:8599). The launch render, seeded at the new
/// address as a save leaves it, is not read. The row's state still comes from
/// the service manager.
pub(crate) fn gw2d_pending_restart_answers_the_launched_address_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_launch_render_moved();
    seed_applied(&moved_pair_digest(RUNNING), "127.0.0.1", "8580");
    seed_record_moved();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    let running = backend(&cfg, RUNNING).expect("the running row");
    assert_eq!(
        running.address.parse::<SocketAddr>(),
        Ok("127.0.0.1:8580".parse().unwrap()),
        "13f: a pending restart instance answers the launched address its `applied` \
         record holds, the one the old llama-server still serves, not the record's \
         new one: {running:?}"
    );
    assert_eq!(
        running.state, "running",
        "13f: the row's state still comes from the service manager"
    );
}

/// 13f hardening (user go-ahead, `ARCHITECTURE.md`, "Strata as the second engine", (10), for both
/// engines): an instance pending restart whose `applied` is a symbolic link is not followed, so it
/// answers the record's NEW address, not the address the link's target names.
#[cfg(unix)]
pub(crate) fn gw2d_pending_restart_a_symlinked_applied_answers_the_record_address_phase() {
    let root = fresh_root();
    seed_instances();
    seed_launch_render_moved();
    let target = root.path().join("elsewhere");
    std::fs::write(
        &target,
        format!("{}\n127.0.0.1\n8580\n", moved_pair_digest(RUNNING)),
    )
    .expect("the link's target");
    let file = crate::manager::service::applied_file(RUNNING).expect("the applied file");
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("the state folder");
    std::os::unix::fs::symlink(&target, &file).expect("applied as a symbolic link");
    seed_record_moved();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    let running = backend(&cfg, RUNNING).expect("the running row");
    assert_eq!(
        running.address.parse::<SocketAddr>(),
        Ok("127.0.0.2:8599".parse().unwrap()),
        "13f hardening: a symlinked applied is not read, the row answers the record's address: {running:?}"
    );
}

/// SD2 hardening (both engines read `applied` without following a link): llama.cpp's
/// `pending_restart` of an instance whose `applied` is a symbolic link to a file holding the pair's
/// digest reads true, as no record.
#[cfg(unix)]
pub(crate) fn sd2_a_symlinked_applied_reads_pending_restart_for_llama_cpp_phase() {
    let root = fresh_root();
    seed_instances();
    let digest = crate::manager::service::pair_digest(RUNNING).expect("the pair on disk");
    seed_applied(&digest, "127.0.0.1", "8580");
    let m = mgr(FakeAuthority::new(true));
    assert!(
        !m.pending_restart(RUNNING),
        "SD2 control: a regular applied holding the pair digest reads no drift"
    );
    let file = crate::manager::service::applied_file(RUNNING).expect("the applied file");
    let target = root.path().join("elsewhere");
    std::fs::copy(&file, &target).expect("the digest, elsewhere");
    std::fs::remove_file(&file).expect("remove applied");
    std::os::unix::fs::symlink(&target, &file).expect("applied as a link");
    assert!(
        m.pending_restart(RUNNING),
        "SD2: a symlinked applied is not read, so the instance reads pending restart"
    );
}

/// PR1 (decision PR): the rows of `instances()` read pending restart only while the unit is
/// Active. `RUNNING` (Active) and `STOPPED` both hold a moved pair; only the running row reads it.
pub(crate) fn pr1_a_stopped_llama_cpp_instance_reads_no_pending_restart_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_applied_for(
        RUNNING,
        &format!("{}\n127.0.0.1\n8580\n", moved_pair_digest(RUNNING)),
    );
    seed_applied_for(
        STOPPED,
        &format!("{}\n127.0.0.1\n8581\n", moved_pair_digest(STOPPED)),
    );
    let m = mgr(FakeAuthority::new(true));
    assert!(
        m.pending_restart(STOPPED),
        "PR1 control: the file compare itself still reads the stopped pair as moved"
    );
    let rows = m.instances();
    let pending = |id: &str| {
        rows.iter()
            .find(|r| r.id == id)
            .map(|r| r.pending_restart)
            .expect("the row is listed")
    };
    assert!(
        pending(RUNNING),
        "PR1 control: the Active instance reads pending restart"
    );
    assert!(
        !pending(STOPPED),
        "PR1: a stopped instance whose pair moved reads no pending restart in the list"
    );
}

/// PR1 (decision PR): a unit state that does not read counts as not Active: the row of an
/// instance whose `status` fails reads no pending restart even though its pair moved.
pub(crate) fn pr1_an_unreadable_unit_state_reads_no_pending_restart_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_applied_for(
        RUNNING,
        &format!("{}\n127.0.0.1\n8580\n", moved_pair_digest(RUNNING)),
    );
    let pending = |service: FakeService| {
        with_service(service, FakeAuthority::new(true))
            .instances()
            .into_iter()
            .find(|r| r.id == RUNNING)
            .map(|r| r.pending_restart)
            .expect("the row is listed")
    };
    let mut active = FakeService::new();
    active.running = vec![RUNNING.into()];
    assert!(
        pending(active),
        "PR1 control: the same row, Active, reads pending restart"
    );
    let mut unreadable = FakeService::new();
    unreadable.failing = vec![RUNNING.into()];
    assert!(
        !pending(unreadable),
        "PR1: a unit state that does not read is no Active, so no pending restart"
    );
}

/// 13f no drift: an instance NOT pending restart (its `applied` record holds the
/// pair on disk's own digest) answers the record's NEW address however the
/// `applied` record's address lines read (they name the launched address, which
/// the record's answer ignores). A day-one green guard: the code answers the
/// record today, and the fix must keep the converged case on it.
pub(crate) fn gw2d_not_pending_restart_answers_the_record_address_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_launch_render_moved();
    // The applied record holds the pair on disk's own digest: the pair has not
    // moved, so the instance is not pending restart, however the address lines
    // read (they name the launched address, which is no answer here).
    seed_applied(
        &crate::manager::service::pair_digest(RUNNING).expect("the pair on disk"),
        "127.0.0.1",
        "8580",
    );
    seed_record_moved();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    let running = backend(&cfg, RUNNING).expect("the running row");
    assert_eq!(
        running.address.parse::<SocketAddr>(),
        Ok("127.0.0.2:8599".parse().unwrap()),
        "13f: an instance not pending restart answers the record's address, not the \
         `applied` record's address lines: {running:?}"
    );
}

/// 13f the state gate: an instance STOPPED (its unit not `Active`) and pending
/// restart (its `applied` record's digest off the pair on disk) answers the
/// RECORD's address (127.0.0.1:8581), not the launched one its `applied`
/// record holds (127.0.0.9:8598): a stopped row listens nowhere, so the
/// `running` state gate keeps it on the record (ARCHITECTURE.md "The gate":
/// the `running` state gate keeps a stopped row on the record's address). The
/// seeded launched address differs from the record's on host AND port, so the
/// answer comes from one path or the other: a state-independent substitution
/// would answer 127.0.0.9:8598 here, which the no-file fallback phases (no
/// `applied` at all) cannot tell from the record's address.
pub(crate) fn gw2d_a_stopped_pending_row_answers_the_record_address_phase() {
    let _root = fresh_root();
    seed_instances();
    // STOPPED pending restart: the pair on disk's own digest off one character,
    // and a launched address the record does not hold (the record answers
    // 127.0.0.1:8581). The applied file is seeded directly, as the reader
    // phases above seed it.
    seed_applied_for(
        STOPPED,
        &format!("{}\n127.0.0.9\n8598\n", moved_pair_digest(STOPPED)),
    );
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    let stopped = backend(&cfg, STOPPED).expect("the stopped row");
    assert_eq!(
        stopped.address.parse::<SocketAddr>(),
        Ok("127.0.0.1:8581".parse().unwrap()),
        "13f: a stopped pending row answers the record's address, not the \
         launched one its `applied` record holds (127.0.0.9:8598 differs from \
         the record on host and port): {stopped:?}"
    );
    assert_eq!(
        stopped.state, "stopped",
        "13f: the row is stopped, the state the gate keys on"
    );
}

// ── 13f the writer: `applied` carries the launched address ─────────────
//
// The writer slice (ARCHITECTURE.md "The address of an instance pending
// restart", the writer's "Done when"): `write_applied` derives the launched
// host and port from the launch render it reads for the digest, and
// `applied_digest` reads the first line only, so the extra address lines leave
// `pending_restart` alone. Red against today, whose `write_applied` writes the
// digest alone and whose `applied_digest` reads the whole file.

/// The lines of instance `id`'s `applied` record, trimmed and empty lines
/// dropped: what `write_applied` wrote, read back as the file holds it. The
/// file's lines are the observable; no reader function of the fix is called.
fn applied_lines(id: &str) -> Vec<String> {
    let file = crate::manager::service::applied_file(id).expect("the applied file");
    let text = std::fs::read_to_string(file).unwrap_or_default();
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(String::from)
        .collect()
}

/// Seeds instance `id`'s pair: a models render (any bytes `pair_digest` reads)
/// and the launch render `launch`, the two the pair digest and the launched
/// address are derived from.
fn seed_pair(id: &str, launch: &str) {
    write(
        &format!("models@{id}.ini"),
        "[qwen]\nmodel = /models/q.gguf\n",
    );
    write(&format!("launch@{id}.ini"), launch);
}

/// 13f the writer: `write_applied` records the launched address beside the
/// digest, and `applied_digest` and `pending_restart` read the digest line
/// alone. A `Bind = localhost` render writes the digest, the first address the
/// choice resolves to over the machine's interfaces and the render's port; a
/// `Hostname = 127.0.0.2` render writes the literal as written; an unreadable
/// render writes the digest ALONE, fail-soft. A one-line and a three-line
/// `applied` file both give their digest, so the extra address lines leave
/// `pending_restart` unchanged.
pub(crate) fn gw2d_the_applied_file_carries_the_launched_address_phase() {
    let _root = fresh_root();

    // The writer, a `Bind` choice: `localhost` resolves to `127.0.0.1` first
    // whatever the machine's interfaces (the first of `bind::llama_host`, the
    // launch's own resolution), so the pin needs no fake interface list.
    let bind_id = "bind1";
    seed_pair(bind_id, "[Server]\nBind = localhost\nPort = 8580\n");
    crate::manager::service::write_applied(bind_id).expect("write_applied of the Bind render");
    let lines = applied_lines(bind_id);
    assert_eq!(
        lines.len(),
        3,
        "13f: write_applied writes the digest and the two address lines: {lines:?}"
    );
    assert_eq!(
        lines[0],
        crate::manager::service::pair_digest(bind_id).expect("the pair"),
        "13f: the first line stays the pair digest"
    );
    assert_eq!(
        lines[1], "127.0.0.1",
        "13f: a Bind choice's line is the first address it resolves to"
    );
    assert_eq!(lines[2], "8580", "13f: the third line is the render's port");

    // The writer, a `Hostname`: the first Hostname entry as written, a literal.
    let host_id = "host1";
    seed_pair(host_id, "[Server]\nHostname = 127.0.0.2\nPort = 8581\n");
    crate::manager::service::write_applied(host_id).expect("write_applied of the Hostname render");
    let lines = applied_lines(host_id);
    assert_eq!(
        lines.len(),
        3,
        "13f: write_applied writes the digest and the two address lines: {lines:?}"
    );
    assert_eq!(
        lines[0],
        crate::manager::service::pair_digest(host_id).expect("the pair"),
        "13f: the first line stays the pair digest"
    );
    assert_eq!(
        lines[1], "127.0.0.2",
        "13f: a Hostname render's line is the literal as written"
    );
    assert_eq!(lines[2], "8581", "13f: the third line is the render's port");

    // The writer, an unreadable render: the digest alone, fail-soft. The models
    // render stays readable (the pair digest still computes), the launch render
    // is a folder, so the address cannot be read from it.
    let unread_id = "unread1";
    write(
        &format!("models@{unread_id}.ini"),
        "[qwen]\nmodel = /models/q.gguf\n",
    );
    let unreadable_launch =
        crate::paths::engine_config_dir().join(format!("launch@{unread_id}.ini"));
    std::fs::create_dir_all(&unreadable_launch).expect("a folder in the launch render's place");
    crate::manager::service::write_applied(unread_id)
        .expect("write_applied of the unreadable render");
    let lines = applied_lines(unread_id);
    assert_eq!(
        lines.len(),
        1,
        "13f: an unreadable render writes the digest alone, fail-soft: {lines:?}"
    );
    assert_eq!(
        lines[0],
        crate::manager::service::pair_digest(unread_id).expect("the pair"),
        "13f: the digest alone is the pair digest"
    );

    // The reader: `applied_digest` gives the digest of a one-line file ...
    let one_id = "one1";
    seed_applied_for(one_id, "ab12cd34\n");
    assert_eq!(
        crate::manager::service::applied_digest(one_id).as_deref(),
        Some("ab12cd34"),
        "13f: a one-line applied file gives its digest"
    );

    // ... and of a three-line file, the first line only ...
    let three_id = "three1";
    seed_applied_for(three_id, "cd34ab12\n127.0.0.1\n8580\n");
    assert_eq!(
        crate::manager::service::applied_digest(three_id).as_deref(),
        Some("cd34ab12"),
        "13f: applied_digest reads the first line only, the extra lines are no digest"
    );

    // ... so `pending_restart` is unchanged by the extra address lines: the
    // pair on disk's own digest in line 1 is no drift however the lines read.
    let pend_id = "pend1";
    seed_pair(pend_id, "[Server]\nHostname = 127.0.0.1\nPort = 8580\n");
    let own = crate::manager::service::pair_digest(pend_id).expect("the pair");
    seed_applied_for(pend_id, &format!("{own}\n127.0.0.1\n8580\n"));
    let m = mgr(FakeAuthority::new(true));
    assert!(
        !m.pending_restart(pend_id),
        "13f: pending_restart reads the digest line alone, unchanged by the address lines"
    );
}

/// STEP 31 (g): the gateway names a model by the served name of the Shadow the
/// instance profile holds, not the pool's name of the original: the render
/// section `qwen-v2` is the model `qwen-v2`, its profile the original's id.
pub(crate) fn sh2g_a_shadow_is_answered_by_its_served_name_phase() {
    let _root = fresh_root();
    seed_instances();
    write(
        "instance-profiles.ini",
        &format!("[{PROFILE}]\nServerProfile = {SERVER}\n[{PROFILE}/d4e5f6a7]\nsame-as = {MODEL}\ndisplay-name = qwen-v2\n"),
    );
    seed_renders();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    let running = backend(&cfg, RUNNING).expect("the running row");
    assert_eq!(
        unset(&running.models),
        vec![GatewayModel {
            settings: None,
            config: Some("d4e5f6a7".into()),
            name: "qwen-v2".into(),
            profile: MODEL.into(),
            tags: Vec::new(),
            usage: Some("text".into()),
        }],
        "STEP 31 (g): the Shadow's served name answers the model, its profile the original's id"
    );
}

/// 35f 2: a Shadow switched off (`enabled = false` on its entry) is not a model
/// of the gateway's list: the render leaves it out, so the row names only the
/// Shadow that is on. The on Shadow beside it is the positive control.
pub(crate) fn s35f_a_switched_off_shadow_is_not_a_gateway_model_phase() {
    let _root = fresh_root();
    seed_instances();
    write(
        "instance-profiles.ini",
        &format!(
            "[{PROFILE}]\nServerProfile = {SERVER}\n\
             [{PROFILE}/d4e5f6a7]\nsame-as = {MODEL}\ndisplay-name = qwen-off\nenabled = false\n\
             [{PROFILE}/c3d4e5f6]\nsame-as = {MODEL}\ndisplay-name = qwen-on\n"
        ),
    );
    seed_renders();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    let running = backend(&cfg, RUNNING).expect("the running row");
    assert_eq!(
        unset(&running.models),
        vec![GatewayModel {
            settings: None,
            config: Some("c3d4e5f6".into()),
            name: "qwen-on".into(),
            profile: MODEL.into(),
            tags: Vec::new(),
            usage: Some("text".into()),
        }],
        "35f 2: the switched-off Shadow is no model of the gateway; the one on is"
    );
}

/// Two instance profiles, each with a Shadow served as `Qwen4`, of two different
/// originals: each instance's row names the original its own profile's Shadow
/// is of, not the one another profile's Shadow of the same served name holds.
pub(crate) fn gw2d_same_served_name_of_two_profiles_answers_each_own_original_phase() {
    const SECOND: &str = "3c4d5e6f";
    const ORIGINAL_B: &str = "20000002";
    let _root = fresh_root();
    write(
        "models.ini",
        &format!("[{MODEL}]\nmodel = /models/a.gguf\n[{ORIGINAL_B}]\nmodel = /models/b.gguf\n"),
    );
    write(
        "instance-profiles.ini",
        &format!(
            "[{PROFILE}]\nServerProfile = {SERVER}\n[{PROFILE}/30000001]\nsame-as = {MODEL}\n\
             display-name = Qwen4\n\
             [{SECOND}]\nServerProfile = {SERVER}\n[{SECOND}/30000002]\nsame-as = {ORIGINAL_B}\n\
             display-name = Qwen4\n"
        ),
    );
    write(
        &format!("server@{SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\n",
    );
    seed_record(&format!(
        "[{RUNNING}]\nInstanceProfile = {PROFILE}\nPort = 8580\n\
         [{STOPPED}]\nInstanceProfile = {SECOND}\nPort = 8581\n"
    ));
    let pool = read_engine("models.ini");
    let profiles = read_engine("instance-profiles.ini");
    write(
        &format!("models@{RUNNING}.ini"),
        &pai_core::assign::render_profile(&pool, &profiles, PROFILE),
    );
    write(
        &format!("models@{STOPPED}.ini"),
        &pai_core::assign::render_profile(&pool, &profiles, SECOND),
    );
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    assert_eq!(
        backend(&cfg, RUNNING).map(|row| unset(&row.models)),
        Some(vec![GatewayModel {
            settings: None,
            config: Some("30000001".into()),
            name: "Qwen4".into(),
            profile: MODEL.into(),
            tags: Vec::new(),
            usage: Some("text".into()),
        }]),
        "GW2b2: the instance of the first profile serves `Qwen4` as the first profile's Shadow"
    );
    assert_eq!(
        backend(&cfg, STOPPED).map(|row| unset(&row.models)),
        Some(vec![GatewayModel {
            settings: None,
            config: Some("30000002".into()),
            name: "Qwen4".into(),
            profile: ORIGINAL_B.into(),
            tags: Vec::new(),
            usage: Some("text".into()),
        }]),
        "GW2b2: the instance of the second profile serves `Qwen4` as the second profile's Shadow, \
         of its own original, not the first profile's"
    );
}

// -- GW9a: the rows carry the tags of their model profiles --

/// A second model profile of the pool, one with no tags.
const UNTAGGED: &str = "20000002";

/// The fixture with `MODEL` served under two names, `UNTAGGED` beside it, and
/// `MODEL` tagged.
fn seed_tagged() {
    seed_instances();
    seed_pool(&format!(
        "[{MODEL}]\nmodel = /models/qwen.gguf\n[{UNTAGGED}]\nmodel = /models/b.gguf\n"
    ));
    write(
        "instance-profiles.ini",
        &format!(
            "[{PROFILE}]\nServerProfile = {SERVER}\n\
             [{PROFILE}/30000001]\nsame-as = {MODEL}\ndisplay-name = qwen\n\
             [{PROFILE}/30000002]\nsame-as = {MODEL}\ndisplay-name = qwen-too\n\
             [{PROFILE}/30000003]\nsame-as = {UNTAGGED}\ndisplay-name = plain\n"
        ),
    );
    seed_renders();
    write(
        "model-tags.ini",
        &format!("[{MODEL}]\nTags = coding,chat\n"),
    );
}

/// Each row of instance `id` as `(name, tags)`, by name.
fn row_tags(cfg: &pai_core::client::GatewayConfig, id: &str) -> Vec<(String, Vec<String>)> {
    let mut rows: Vec<_> = backend(cfg, id)
        .expect("the instance's row")
        .models
        .iter()
        .map(|m| (m.name.clone(), m.tags.clone()))
        .collect();
    rows.sort();
    rows
}

fn tagged_rows() -> Vec<(String, Vec<String>)> {
    let tags = vec!["coding".to_string(), "chat".to_string()];
    vec![
        ("plain".into(), Vec::new()),
        ("qwen".into(), tags.clone()),
        ("qwen-too".into(), tags),
    ]
}

/// GW9a: both names of a tagged profile, on both instances, carry its tags; an
/// untagged profile carries none.
pub(crate) fn gw9a_each_model_carries_its_profiles_tags_phase() {
    let _root = fresh_root();
    seed_tagged();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    for id in [RUNNING, STOPPED] {
        assert_eq!(row_tags(&cfg, id), tagged_rows(), "GW9a: instance {id}");
    }
}

/// GW9a: a saved tag list is in the next answer, which names a new revision, with
/// no restart.
pub(crate) fn gw9a_a_saved_tag_list_changes_the_next_answer_phase() {
    let _root = fresh_root();
    seed_tagged();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    let ask = || {
        m.gateway_config(&requester(GATEWAY))
            .expect("the gateway is answered")
    };
    let before = ask();
    m.set_model_profile_tags(&Caller(DESKTOP.into()), UNTAGGED, &["vision".to_string()])
        .expect("the tags are saved");
    let after = ask();
    assert_eq!(
        row_tags(&after, RUNNING).first(),
        Some(&("plain".to_string(), vec!["vision".to_string()])),
        "GW9a: the next answer carries the saved list"
    );
    assert_ne!(
        before.revision, after.revision,
        "GW9a: a change of tags is a change of revision"
    );
}

/// The lines the configuration reads logged.
#[derive(Clone, Default)]
pub(super) struct Lines(pub(super) std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl crate::manager::service::ActionLog for Lines {
    fn record(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_string());
    }
}

/// GW9a: a tag record that cannot be read (a folder in its place) or is refused
/// (not UTF-8) is no tags, the keys and rows still answered, and one log line each
/// time it begins.
pub(crate) fn gw9a_an_unreadable_tag_record_is_no_tags_and_one_line_phase() {
    let _root = fresh_root();
    seed_tagged();
    seed_keys(std::slice::from_ref(&key_record("0a1b2c3d")));
    let lines = Lines::default();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway())).with_notes(lines.clone());
    let ask = || {
        m.gateway_config(&requester(GATEWAY))
            .expect("GW9a: a label never fails the answer")
    };
    let record = crate::paths::engine_config_dir().join("model-tags.ini");
    let logged = || lines.0.lock().unwrap().len();
    assert_eq!(row_tags(&ask(), RUNNING), tagged_rows(), "GW9a control");
    let quiet = logged();

    std::fs::remove_file(&record).expect("remove the record");
    std::fs::create_dir(&record).expect("a folder in the record's place");
    for _ in 0..2 {
        let cfg = ask();
        assert_eq!(cfg.keys.len(), 1, "GW9a: the keys are still there");
        for id in [RUNNING, STOPPED] {
            let rows = row_tags(&cfg, id);
            assert_eq!(rows.len(), 3, "GW9a: the rows are still there: {rows:?}");
            assert!(rows.iter().all(|(_, tags)| tags.is_empty()), "{rows:?}");
        }
    }
    assert_eq!(logged(), quiet + 1, "GW9a: one line when it begins");

    std::fs::remove_dir(&record).expect("remove the folder");
    write(
        "model-tags.ini",
        &format!("[{MODEL}]\nTags = coding,chat\n"),
    );
    assert_eq!(
        row_tags(&ask(), RUNNING),
        tagged_rows(),
        "GW9a: it reads again"
    );
    std::fs::write(&record, [0xff, 0xfe, 0x00, 0x80]).expect("a non-UTF-8 record");
    let rows = row_tags(&ask(), RUNNING);
    assert!(rows.iter().all(|(_, tags)| tags.is_empty()), "{rows:?}");
    assert_eq!(logged(), quiet + 2, "GW9a: one line when it begins again");
}

// -- SH1: each model carries its configuration's id (the Shadow's) --

/// The fixture's profile with the Shadows `entries`, the renders written again.
fn seed_shadows(entries: &str) {
    write(
        "instance-profiles.ini",
        &format!("[{PROFILE}]\nServerProfile = {SERVER}\n{entries}"),
    );
    seed_renders();
}

fn shadow_entry(id: &str, keys: &str) -> String {
    format!("[{PROFILE}/{id}]\nsame-as = {MODEL}\n{keys}\n")
}

/// `(served name, config)` of each model of the instance `id`.
fn configs(m: &Mgr, id: &str) -> Vec<(String, Option<String>)> {
    let cfg = m
        .gateway_config(&requester(GATEWAY))
        .expect("the gateway is answered");
    backend(&cfg, id)
        .expect("the row")
        .models
        .iter()
        .map(|model| (model.name.clone(), model.config.clone()))
        .collect()
}

fn one(name: &str, config: &str) -> Vec<(String, Option<String>)> {
    vec![(name.to_string(), Some(config.to_string()))]
}

/// Two instances of one instance profile answer the one configuration id: the
/// Shadow's, not the model profile's.
pub(crate) fn sh1_two_instances_of_one_profile_answer_one_config_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_shadows(&shadow_entry("d4e5f6a7", ""));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    assert_eq!(configs(&m, RUNNING), one("qwen", "d4e5f6a7"));
    assert_eq!(configs(&m, STOPPED), one("qwen", "d4e5f6a7"));
}

/// One model in two instance profiles is two configurations.
pub(crate) fn sh1_one_model_in_two_profiles_answers_two_configs_phase() {
    const SECOND: &str = "3c4d5e6f";
    let _root = fresh_root();
    seed_instances();
    write(
        "instance-profiles.ini",
        &format!(
            "[{PROFILE}]\nServerProfile = {SERVER}\n[{PROFILE}/30000001]\nsame-as = {MODEL}\n\
             [{SECOND}]\nServerProfile = {SERVER}\n[{SECOND}/30000002]\nsame-as = {MODEL}\n"
        ),
    );
    seed_record(&format!(
        "[{RUNNING}]\nInstanceProfile = {PROFILE}\nPort = 8580\n\
         [{STOPPED}]\nInstanceProfile = {SECOND}\nPort = 8581\n"
    ));
    let pool = read_engine("models.ini");
    let profiles = read_engine("instance-profiles.ini");
    for (id, profile) in [(RUNNING, PROFILE), (STOPPED, SECOND)] {
        write(
            &format!("models@{id}.ini"),
            &pai_core::assign::render_profile(&pool, &profiles, profile),
        );
    }
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    assert_eq!(configs(&m, RUNNING), one("qwen", "30000001"));
    assert_eq!(configs(&m, STOPPED), one("qwen", "30000002"));
}

/// A renamed Shadow, restarted, keeps its configuration id.
pub(crate) fn sh1_a_renamed_shadow_keeps_its_config_phase() {
    let _root = fresh_root();
    seed_instances();
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    seed_shadows(&shadow_entry("d4e5f6a7", "display-name = before"));
    launch(&m);
    assert_eq!(configs(&m, RUNNING), one("before", "d4e5f6a7"));
    seed_shadows(&shadow_entry("d4e5f6a7", "display-name = after"));
    launch(&m);
    assert_eq!(configs(&m, RUNNING), one("after", "d4e5f6a7"));
}

/// A switched-off Shadow of the same served name, earlier in the pool, lends the
/// model served by the one that is on neither its id.
pub(crate) fn sh1_a_switched_off_shadow_of_the_same_name_lends_no_config_phase() {
    let _root = fresh_root();
    seed_instances();
    seed_shadows(&format!(
        "{}{}",
        shadow_entry("aaaaaaaa", "display-name = twin\nenabled = false"),
        shadow_entry("bbbbbbbb", "display-name = twin")
    ));
    let m = mgr(FakeAuthority::new(true).gateway(&gateway()));
    launch(&m);
    assert_eq!(configs(&m, RUNNING), one("twin", "bbbbbbbb"));
}
