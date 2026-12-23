//! S7a of the Strata engine (ARCHITECTURE.md, "Strata as the second engine", (5) "The
//! gateway" and the "Served names" row of the table): the manager's `GatewayConfig()`
//! carries each Strata instance as one row, named `strata-<id>`, listing its one model
//! under the render's `model_name` (the one enabled Shadow's display-name, else the
//! original model profile's display-name, else the original's id), with the address
//! and the port of Strata's record. Each phase redirects the data root, so each runs
//! through `isolated` (the `#[test]`s of `mod.rs`). Every fixture is written as the
//! files the manager reads.

use super::gw2d_gateway_config::Lines;
use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, Requester, UnitState};
use pai_core::client::{GatewayBackend, GatewayConfig, GatewayModel};
use pai_core::engine::Engine;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The gateway's account in these phases (a bus name here; its service SID on Windows).
const GATEWAY: &str = ":1.77";
/// A llama.cpp instance beside the Strata one, for the duplicate-name and guard phases.
const LLAMA: &str = "0a1b2c3d";
/// The Strata instance of the fixture: its record section, its port and its bind.
const STRATA: &str = "5a7a0001";
const STRATA_PORT: u16 = 23620;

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

fn requester() -> Requester {
    Requester {
        caller: gateway(),
        principal: None,
    }
}

/// A fresh data root: the returned guard keeps the temp dir alive for the phase.
fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}

/// A manager whose service runs the ids of `running` and stops the rest.
fn mgr(running: &[&str]) -> Mgr {
    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    service.running = running.iter().map(|id| id.to_string()).collect();
    Manager::new(
        service,
        FakeAuthority::new(true).gateway(&gateway()),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_key_random(|| Some([7u8; 32]))
}

fn strata_dir() -> std::path::PathBuf {
    crate::paths::engine_config_dir_of(Engine::Strata)
}

/// The Strata fixture: the record holds one instance on `STRATA_PORT`, bound to
/// localhost, of the instance profile `sp`, whose server profile `srv` names the
/// installed backend `hip`. `shadows` is the text of the `[sp/<model>]` sections,
/// `profile` is Strata's model pool (`models.ini`), `server` writes `srv` when true.
/// The package's backend folder exists under the redirect, as `strata_gather` reads it.
fn seed_strata(shadows: &str, profile: &str, server: bool) {
    let dir = strata_dir();
    std::fs::create_dir_all(&dir).expect("the Strata config folder");
    std::fs::write(
        dir.join("instance-profiles.ini"),
        format!("[sp]\nServerProfile = srv\n\n{shadows}"),
    )
    .expect("Strata's instance profiles");
    std::fs::write(dir.join("models.ini"), profile).expect("Strata's model pool");
    if server {
        std::fs::write(
            dir.join("server@srv.ini"),
            "[Server]\nName = Swift\nBackend = hip\n",
        )
        .expect("Strata's server profile");
    }
    let bin = crate::paths::strata_install_dir()
        .expect("S7a: Strata has an install folder under the redirect")
        .join("hip")
        .join("bin");
    std::fs::create_dir_all(&bin).expect("the backend folder");
    std::fs::write(bin.join("strata"), "").expect("bin/strata");
    std::fs::write(
        dir.join("instances.ini"),
        format!(
            "[{STRATA}]\nInstanceProfile = sp\nPort = {STRATA_PORT}\nBind = localhost\n\
Engine = strata\n"
        ),
    )
    .expect("Strata's record");
}

/// The one enabled Shadow of `sp`, of the model profile `swift`, with `keys` added.
fn shadow(keys: &str) -> String {
    format!("[sp/swift]\nsame-as = swift\n{keys}\n")
}

/// The Strata model pool with `swift` served as `qwen`.
const POOL: &str = "[swift]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n";

/// The llama.cpp fixture: one instance `LLAMA` on 8580 of the profile `1f2e3d4c`, serving
/// the model `20000001` (displayed `qwen`), its render as the manager writes it.
fn seed_llama() {
    let dir = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&dir).expect("the llama.cpp config folder");
    let pool = "[20000001]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n";
    let profiles =
        "[1f2e3d4c]\nServerProfile = 2e3d4c5b\n[1f2e3d4c/20000001]\nsame-as = 20000001\n";
    std::fs::write(dir.join("models.ini"), pool).expect("the llama.cpp pool");
    std::fs::write(dir.join("instance-profiles.ini"), profiles).expect("the llama.cpp profiles");
    std::fs::write(
        dir.join("server@2e3d4c5b.ini"),
        "[Server]\nHostname = 127.0.0.1\n",
    )
    .expect("the llama.cpp server profile");
    std::fs::write(
        dir.join("instances.ini"),
        format!("[{LLAMA}]\nInstanceProfile = 1f2e3d4c\nPort = 8580\n"),
    )
    .expect("the llama.cpp record");
    let render = pai_core::assign::render_profile(pool, profiles, "1f2e3d4c");
    std::fs::write(dir.join(format!("models@{LLAMA}.ini")), render).expect("the render");
}

fn answer(m: &Mgr) -> GatewayConfig {
    m.gateway_config(&requester())
        .expect("the gateway asks, and is answered")
}

fn strata_row(cfg: &GatewayConfig) -> Option<&GatewayBackend> {
    cfg.backends
        .iter()
        .find(|b| b.name == format!("strata-{STRATA}"))
}

fn model(name: &str, profile: &str) -> GatewayModel {
    // Each fixture's Shadow entry id is its model profile's id.
    GatewayModel {
        settings: None,
        config: Some(profile.into()),
        name: name.into(),
        profile: profile.into(),
        tags: Vec::new(),
        usage: Some("text".into()),
    }
}

// ── S7a: a Strata instance whose files cannot be gathered keeps its row ──
// (the llama.cpp rule for a render that cannot be read: a row with no models)

/// The Strata instance launched from the files as they stand: `applied` holds the
/// digest of those inputs and the model it serves, `served`, of the
/// configuration `d4e5f6a7` (read only when the files no longer gather).
fn launched_strata(served: &str) {
    let Ok(g) = crate::manager::strata_gather(STRATA) else {
        panic!("the Strata fixture gathers");
    };
    let state = crate::paths::instance_state_of(pai_core::engine::Engine::Strata, STRATA)
        .expect("the state folder");
    let digest = pai_core::strata_cfg::inputs_digest(&pai_core::strata_cfg::RunInputs {
        id: STRATA,
        server: &g.server,
        host: "127.0.0.1",
        port: g.port,
        original_id: &g.original,
        profile: &g.profile,
        shadow: &g.shadow_keys,
        models: &g.models,
        install: &g.install,
        state: &state,
    });
    seed_applied_strata(&format!(
        "{digest}\n127.0.0.1\n{STRATA_PORT}\nmodel d4e5f6a7 0123abcd {served}\n"
    ));
}

/// S7a.1 (failure): a Strata instance whose server profile is missing is still one row,
/// at its address, with no models: the gather fails, the row does not.
pub(crate) fn s7a_1_a_strata_instance_without_its_server_profile_keeps_its_row_with_no_models_phase(
) {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, false);
    let cfg = answer(&mgr(&[STRATA]));
    let row = strata_row(&cfg).expect("S7a.1: the instance keeps its row");
    assert_eq!(
        unset(&row.models),
        Vec::<GatewayModel>::new(),
        "S7a.1: a Strata instance whose files do not gather serves no model"
    );
}

/// S7a.2 (failure): a Strata instance with no Shadow switched on keeps its row with no
/// models (the one-model rule and the missing model profile both fail the gather).
pub(crate) fn s7a_2_a_strata_instance_with_no_enabled_shadow_keeps_its_row_with_no_models_phase() {
    let _root = fresh_root();
    seed_strata(&shadow("enabled = false"), POOL, true);
    let cfg = answer(&mgr(&[STRATA]));
    let row = strata_row(&cfg).expect("S7a.2: the instance keeps its row");
    assert_eq!(
        unset(&row.models),
        Vec::<GatewayModel>::new(),
        "S7a.2: no switched-on Shadow serves no model"
    );
}

/// S7a.3 (failure): a Strata instance with two Shadows switched on is refused by the
/// one-model rule (`strata-one-model`), so its row keeps no models.
pub(crate) fn s7a_3_two_enabled_shadows_keep_the_row_with_no_models_phase() {
    let _root = fresh_root();
    let shadows = format!("{}[sp/other]\nsame-as = swift\n", shadow(""));
    seed_strata(&shadows, POOL, true);
    let cfg = answer(&mgr(&[STRATA]));
    let row = strata_row(&cfg).expect("S7a.3: the instance keeps its row");
    assert_eq!(
        unset(&row.models),
        Vec::<GatewayModel>::new(),
        "S7a.3: two switched-on Shadows are refused, so no model is listed"
    );
}

// ── S7a: the row and its served name ─────────────────────────────────────

/// S7a.4: a Strata instance is one row named `strata-<id>`, at the address of its record
/// (the bind resolved, the record's port), running, with the unset group and startable mark.
pub(crate) fn s7a_4_a_strata_instance_is_one_running_row_at_its_record_address_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    let cfg = answer(&mgr(&[STRATA]));
    let row = strata_row(&cfg).expect("S7a.4: the instance has a row");
    assert_eq!(
        row.address,
        format!("127.0.0.1:{STRATA_PORT}"),
        "S7a.4: the address is the record's bind and port"
    );
    assert_eq!(
        row.state, "running",
        "S7a.4: a running unit answers running"
    );
    assert_eq!(row.group, None, "S7a.4: the group is unset until GW6");
    assert!(!row.startable, "S7a.4: startable is unset until GW6");
}

/// S7a.5: a stopped Strata instance is a row too, in state stopped, as a llama.cpp
/// instance is (every instance, running or not).
pub(crate) fn s7a_5_a_stopped_strata_instance_is_a_row_in_state_stopped_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    let cfg = answer(&mgr(&[]));
    let row = strata_row(&cfg).expect("S7a.5: a stopped instance keeps its row");
    assert_eq!(
        row.state, "stopped",
        "S7a.5: a stopped unit answers stopped"
    );
}

/// S7a.6: the served name is the enabled Shadow's display-name, when it has one.
pub(crate) fn s7a_6_the_shadow_display_name_is_the_served_name_phase() {
    let _root = fresh_root();
    seed_strata(&shadow("display-name = shadow-name"), POOL, true);
    launched_strata("shadow-name");
    let cfg = answer(&mgr(&[STRATA]));
    let row = strata_row(&cfg).expect("S7a.6: the instance has a row");
    assert_eq!(
        unset(&row.models),
        vec![model("shadow-name", "swift")],
        "S7a.6: the Shadow's display-name is the model name, its original the profile"
    );
}

/// S7a.7: with no Shadow display-name, the served name is the original model profile's
/// display-name.
pub(crate) fn s7a_7_the_model_profile_display_name_is_the_served_name_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    launched_strata("qwen");
    let cfg = answer(&mgr(&[STRATA]));
    let row = strata_row(&cfg).expect("S7a.7: the instance has a row");
    assert_eq!(
        unset(&row.models),
        vec![model("qwen", "swift")],
        "S7a.7: the model profile's display-name is the model name"
    );
}

/// S7a.8: with no display-name on either, the served name is the original's id.
pub(crate) fn s7a_8_the_original_id_is_the_served_name_when_no_name_is_set_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), "[swift]\nmodel = /models/qwen.gguf\n", true);
    launched_strata("swift");
    let cfg = answer(&mgr(&[STRATA]));
    let row = strata_row(&cfg).expect("S7a.8: the instance has a row");
    assert_eq!(
        unset(&row.models),
        vec![model("swift", "swift")],
        "S7a.8: with no display-name the original's id is the model name"
    );
}

// ── S7a: duplicate names and the llama.cpp guard ─────────────────────────

/// S7a.9: a Strata instance and a llama.cpp instance serving one name are both rows, each
/// listing that name: the manager does not merge them (the gateway lists a name once).
pub(crate) fn s7a_9_a_strata_and_a_llama_instance_with_one_name_are_both_rows_phase() {
    let _root = fresh_root();
    seed_llama();
    seed_strata(&shadow(""), POOL, true);
    launched_strata("qwen");
    let m = mgr(&[LLAMA, STRATA]);
    assert!(m.render_failures().is_empty());
    crate::manager::service::write_applied(LLAMA).expect("the launch's record");
    let cfg = answer(&m);
    assert!(
        strata_row(&cfg).is_some(),
        "S7a.9: the Strata row is kept beside the llama.cpp row"
    );
    let llama = cfg
        .backends
        .iter()
        .find(|b| b.name == format!("llama.cpp-{LLAMA}"))
        .expect("S7a.9: the llama.cpp row is kept");
    assert_eq!(
        unset(&llama.models),
        vec![model("qwen", "20000001")],
        "S7a.9: the llama.cpp row lists its model"
    );
    assert_eq!(
        strata_row(&cfg).map(|b| unset(&b.models)),
        Some(vec![model("qwen", "swift")]),
        "S7a.9: the Strata row lists the same name"
    );
}

/// S7a.10 (day-one guard): with a Strata instance beside it, the llama.cpp row answers as
/// it did alone: the same fields, nothing moved into or out of it.
pub(crate) fn s7a_10_guard_the_llama_row_is_unchanged_with_a_strata_instance_phase() {
    let _root = fresh_root();
    seed_llama();
    let alone = answer(&mgr(&[LLAMA]));
    seed_strata(&shadow(""), POOL, true);
    let beside = answer(&mgr(&[LLAMA, STRATA]));
    let row = |cfg: &GatewayConfig| {
        cfg.backends
            .iter()
            .find(|b| b.name == format!("llama.cpp-{LLAMA}"))
            .cloned()
    };
    assert_eq!(
        row(&beside),
        row(&alone),
        "S7a.10: the llama.cpp row is the same with a Strata instance present"
    );
}

/// S7a.11 (day-one guard): with no Strata record there are no Strata rows and the call is
/// answered as before, not refused.
pub(crate) fn s7a_11_guard_no_strata_record_adds_no_rows_phase() {
    let _root = fresh_root();
    seed_llama();
    let cfg = answer(&mgr(&[LLAMA]));
    assert!(
        cfg.backends
            .iter()
            .all(|b| b.name.starts_with("llama.cpp-")),
        "S7a.11: every row is a llama.cpp row when Strata has no instance: {:?}",
        cfg.backends.iter().map(|b| &b.name).collect::<Vec<_>>()
    );
}

/// The id of a second Strata instance of the fixture, its section the one a phase edits.
const STRATA_TWO: &str = "5a7a0002";

/// Writes Strata's record: the good instance `STRATA` (port and bind), and `STRATA_TWO`
/// as `second` (the section a phase breaks), so each phase keeps a positive control.
fn seed_record_with(second: &str) {
    std::fs::write(
        strata_dir().join("instances.ini"),
        format!(
            "[{STRATA}]\nInstanceProfile = sp\nPort = {STRATA_PORT}\nBind = localhost\n\
Engine = strata\n[{STRATA_TWO}]\n{second}"
        ),
    )
    .expect("Strata's record");
}

/// S7a.12 (failure): a Strata section with no Port has no row, and the call is not refused
/// (Strata has no default port). The good instance beside it keeps its row: the control.
pub(crate) fn s7a_12_a_strata_section_with_no_port_has_no_row_and_the_call_is_not_refused_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_record_with("InstanceProfile = sp\nBind = localhost\nEngine = strata\n");
    let cfg = answer(&mgr(&[STRATA, STRATA_TWO]));
    assert!(
        strata_row(&cfg).is_some(),
        "S7a.12: the control, the instance with a port, keeps its row"
    );
    assert!(
        cfg.backends
            .iter()
            .all(|b| b.name != format!("strata-{STRATA_TWO}")),
        "S7a.12: a Strata section with no Port has no row: {:?}",
        cfg.backends.iter().map(|b| &b.name).collect::<Vec<_>>()
    );
}

/// S7a.13 (failure): a Strata section with no Bind has no row, and the call is not refused.
/// The good instance beside it keeps its row: the control.
pub(crate) fn s7a_13_a_strata_section_with_no_bind_has_no_row_and_the_call_is_not_refused_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_record_with("InstanceProfile = sp\nPort = 23621\nEngine = strata\n");
    let cfg = answer(&mgr(&[STRATA, STRATA_TWO]));
    assert!(
        strata_row(&cfg).is_some(),
        "S7a.13: the control, the instance with a bind, keeps its row"
    );
    assert!(
        cfg.backends
            .iter()
            .all(|b| b.name != format!("strata-{STRATA_TWO}")),
        "S7a.13: a Strata section with no Bind has no row: {:?}",
        cfg.backends.iter().map(|b| &b.name).collect::<Vec<_>>()
    );
}

/// Writes Strata's record as `text` (the whole file), for the phases that need a section
/// the other helper cannot name.
fn seed_record_text(text: &str) {
    std::fs::write(strata_dir().join("instances.ini"), text).expect("Strata's record");
}

/// S7a.14 (failure): a Strata section whose Port is not a number has no row; the call is not
/// refused. The control, the good instance beside it, keeps its row.
pub(crate) fn s7a_14_a_strata_section_with_a_non_numeric_port_has_no_row_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_record_with("InstanceProfile = sp\nPort = eighty\nBind = localhost\nEngine = strata\n");
    let cfg = answer(&mgr(&[STRATA, STRATA_TWO]));
    assert!(
        strata_row(&cfg).is_some(),
        "S7a.14: the control, the instance with a port, keeps its row"
    );
    assert!(
        cfg.backends
            .iter()
            .all(|b| b.name != format!("strata-{STRATA_TWO}")),
        "S7a.14: a Strata section with a non-numeric Port has no row"
    );
}

/// S7a.15 (failure): a Strata section whose Bind resolves to no address has no row; the call
/// is not refused. The control keeps its row.
pub(crate) fn s7a_15_a_strata_bind_resolving_to_no_address_has_no_row_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_record_with("InstanceProfile = sp\nPort = 23621\nBind = nosuchif0\nEngine = strata\n");
    let cfg = answer(&mgr(&[STRATA, STRATA_TWO]));
    assert!(
        strata_row(&cfg).is_some(),
        "S7a.15: the control, the instance with a bind, keeps its row"
    );
    assert!(
        cfg.backends
            .iter()
            .all(|b| b.name != format!("strata-{STRATA_TWO}")),
        "S7a.15: a Strata bind that resolves to no address has no row"
    );
}

/// S7a.16: `Bind = all` gives the row the loopback address of its port (the wildcard is
/// not a backend address, as the llama.cpp rows answer it).
pub(crate) fn s7a_16_bind_all_gives_the_loopback_row_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_record_with("InstanceProfile = sp\nPort = 23621\nBind = all\nEngine = strata\n");
    let cfg = answer(&mgr(&[STRATA_TWO]));
    let row = cfg
        .backends
        .iter()
        .find(|b| b.name == format!("strata-{STRATA_TWO}"))
        .expect("S7a.16: an instance bound to all has a row");
    assert_eq!(
        row.address, "127.0.0.1:23621",
        "S7a.16: the wildcard answers the loopback of its family, on the record's port"
    );
}

/// S7a.17 (failure): a Strata section whose id is not a valid instance id is skipped; the
/// call is not refused. The control, the valid instance, keeps its row, and no other
/// Strata row appears.
pub(crate) fn s7a_17_a_strata_section_with_an_invalid_id_is_skipped_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_record_text(&format!(
        "[{STRATA}]\nInstanceProfile = sp\nPort = {STRATA_PORT}\nBind = localhost\nEngine = strata\n\
[NOT-AN-ID]\nInstanceProfile = sp\nPort = 23622\nBind = localhost\nEngine = strata\n"
    ));
    let cfg = answer(&mgr(&[STRATA, "NOT-AN-ID"]));
    assert!(
        strata_row(&cfg).is_some(),
        "S7a.17: the control, the valid instance, keeps its row"
    );
    let strata: Vec<&str> = cfg
        .backends
        .iter()
        .map(|b| b.name.as_str())
        .filter(|name| name.starts_with("strata-"))
        .collect();
    assert_eq!(
        strata,
        vec![format!("strata-{STRATA}").as_str()],
        "S7a.17: an invalid id gives no row"
    );
}

/// S7a.18 (failure): an unreadable Strata record (a folder in its place) leaves Strata's rows
/// out and keeps llama.cpp's; the call is not refused.
pub(crate) fn s7a_18_an_unreadable_strata_record_keeps_the_llama_rows_phase() {
    let _root = fresh_root();
    seed_llama();
    seed_strata(&shadow(""), POOL, true);
    let record = strata_dir().join("instances.ini");
    std::fs::remove_file(&record).expect("the Strata record");
    std::fs::create_dir_all(&record).expect("a folder in the record's place");
    let cfg = answer(&mgr(&[LLAMA, STRATA]));
    assert!(
        cfg.backends
            .iter()
            .any(|b| b.name == format!("llama.cpp-{LLAMA}")),
        "S7a.18: the llama.cpp row is kept when Strata's record cannot be read"
    );
    assert!(
        strata_row(&cfg).is_none(),
        "S7a.18: an unreadable Strata record gives no Strata row"
    );
}

/// S7a.19 (failure): with no Strata backend installed, a Strata instance still lists its model
/// under the same served name (the name does not depend on the install folder).
pub(crate) fn s7a_19_the_served_name_does_not_depend_on_the_install_folder_phase() {
    let _root = fresh_root();
    seed_strata("[sp/d4e5f6a7]\nsame-as = swift\n", POOL, true);
    launched_strata("qwen");
    std::fs::remove_dir_all(
        crate::paths::strata_install_dir().expect("S7a.19: the install folder under the redirect"),
    )
    .expect("the install folder");
    let cfg = answer(&mgr(&[STRATA]));
    let row = strata_row(&cfg).expect("S7a.19: the instance keeps its row");
    assert_eq!(
        unset(&row.models),
        vec![GatewayModel {
            config: Some("d4e5f6a7".into()),
            ..model("qwen", "swift")
        }],
        "S7a.19: the model keeps its served name with no backend installed"
    );
}

/// Writes Strata instance `STRATA`'s `applied` record with `text`, the state folder made.
/// Hand-written here, so the phases pin the gateway's reader, not the launch's writer.
fn seed_applied_strata(text: &str) {
    let file = crate::manager::service::applied_file(STRATA).expect("the applied file");
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("the state folder");
    std::fs::write(file, text).expect("the applied record");
}

/// The address of the Strata row of the answer, or a message that the row is missing.
fn strata_address(cfg: &GatewayConfig) -> String {
    strata_row(cfg)
        .unwrap_or_else(|| panic!("the instance has a row: {cfg:?}"))
        .address
        .clone()
}

// ── SA2 (ARCHITECTURE.md, "Strata as the second engine", (10)): the gateway reads `applied` ──

/// SA2.1: an Active Strata row answers the address its `applied` record names (line 2 and
/// line 3), not the record's, which names another port: the launch passed that one.
pub(crate) fn sa2_1_an_active_row_answers_the_port_its_applied_record_names_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_applied_strata("0123abcd\n127.0.0.1\n23700\n");
    let cfg = answer(&mgr(&[STRATA]));
    assert_eq!(
        strata_address(&cfg),
        "127.0.0.1:23700",
        "SA2.1: an active row answers the launched address"
    );
}

/// SA2.2: an unspecified host in `applied` answers the loopback of its family on the recorded port.
pub(crate) fn sa2_2_a_wildcard_applied_host_answers_the_loopback_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_applied_strata("0123abcd\n0.0.0.0\n23701\n");
    let cfg = answer(&mgr(&[STRATA]));
    assert_eq!(
        strata_address(&cfg),
        "127.0.0.1:23701",
        "SA2.2: a wildcard host answers the loopback on the recorded port"
    );
}

/// SA2.3: the same row stopped answers the record's address: it listens nowhere, so the
/// address its last launch passed is not an answer. The control of SA2.1 (the active row).
pub(crate) fn sa2_3_a_stopped_row_answers_the_record_address_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_applied_strata("0123abcd\n127.0.0.1\n23702\n");
    let cfg = answer(&mgr(&[]));
    assert_eq!(
        strata_address(&cfg),
        format!("127.0.0.1:{STRATA_PORT}"),
        "SA2.3: a stopped row answers the record's address"
    );
}

/// SA2.4 (failure): an active row with no `applied` file answers the record's address.
pub(crate) fn sa2_4_an_active_row_with_no_applied_answers_the_record_address_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    let cfg = answer(&mgr(&[STRATA]));
    assert_eq!(
        strata_address(&cfg),
        format!("127.0.0.1:{STRATA_PORT}"),
        "SA2.4: no applied record answers the record's address"
    );
}

/// SA2.5 (failure): an active row whose `applied` has one line (no address lines) answers the
/// record's address.
pub(crate) fn sa2_5_an_active_row_with_a_one_line_applied_answers_the_record_address_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_applied_strata("0123abcd\n");
    let cfg = answer(&mgr(&[STRATA]));
    assert_eq!(
        strata_address(&cfg),
        format!("127.0.0.1:{STRATA_PORT}"),
        "SA2.5: a one-line applied record answers the record's address"
    );
}

/// SA2.6 (failure): an active row whose `applied` port line is not a port answers the record's
/// address.
pub(crate) fn sa2_6_an_active_row_with_a_bad_applied_port_answers_the_record_address_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_applied_strata("0123abcd\n127.0.0.1\nnot-a-port\n");
    let cfg = answer(&mgr(&[STRATA]));
    assert_eq!(
        strata_address(&cfg),
        format!("127.0.0.1:{STRATA_PORT}"),
        "SA2.6: a non-numeric applied port answers the record's address"
    );
}

/// SA2.7 (failure): an `applied` that is a symbolic link is not followed: the active row answers
/// the record's address, whatever the link's target names (the `O_NOFOLLOW` read).
#[cfg(unix)]
pub(crate) fn sa2_7_a_symlinked_applied_answers_the_record_address_phase() {
    let root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    let target = root.path().join("elsewhere");
    std::fs::write(&target, "0123abcd\n127.0.0.1\n23703\n").expect("the link's target");
    let file = crate::manager::service::applied_file(STRATA).expect("the applied file");
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("the state folder");
    std::os::unix::fs::symlink(&target, &file).expect("applied as a symbolic link");
    let cfg = answer(&mgr(&[STRATA]));
    assert_eq!(
        strata_address(&cfg),
        format!("127.0.0.1:{STRATA_PORT}"),
        "SA2.7: a symbolic link named applied is not read: the record's address"
    );
}

// -- GW9a: the Strata row carries the tags of its model profile --

/// GW9a: each engine's rows carry the tags of its own record.
pub(crate) fn gw9a_each_engines_rows_carry_their_own_tags_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_llama();
    std::fs::write(
        strata_dir().join("model-tags.ini"),
        "[swift]\nTags = fast\n",
    )
    .expect("Strata's tags");
    std::fs::write(
        crate::paths::engine_config_dir().join("model-tags.ini"),
        "[20000001]\nTags = chat\n",
    )
    .expect("llama.cpp's tags");
    let cfg = answer(&mgr(&[STRATA, LLAMA]));
    let tags = |name: String| {
        cfg.backends
            .iter()
            .find(|b| b.name == name)
            .expect("the row")
            .models[0]
            .tags
            .clone()
    };
    assert_eq!(tags(format!("strata-{STRATA}")), ["fast"], "GW9a: Strata");
    assert_eq!(
        tags(format!("llama.cpp-{LLAMA}")),
        ["chat"],
        "GW9a: llama.cpp"
    );
}

/// GW9a review: the note's onset is kept per engine's record, so one that fails
/// as the other recovers is still noted.
pub(crate) fn gw9a_each_engines_tag_record_is_noted_on_its_own_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_llama();
    let llama = crate::paths::engine_config_dir().join("model-tags.ini");
    let strata = strata_dir().join("model-tags.ini");
    let lines = Lines::default();
    let m = mgr(&[STRATA, LLAMA]).with_notes(lines.clone());
    let noted = |file: &std::path::Path| {
        let file = file.display().to_string();
        let lines = lines.0.lock().unwrap();
        lines.iter().filter(|line| line.contains(&file)).count()
    };

    // A folder in a record's place cannot be read.
    std::fs::create_dir(&llama).expect("llama.cpp's record unreadable");
    answer(&m);
    answer(&m);
    assert_eq!((noted(&llama), noted(&strata)), (1, 0), "GW9a control");

    // In one step llama.cpp's reads again and Strata's stops reading.
    std::fs::remove_dir(&llama).expect("llama.cpp's record back");
    std::fs::create_dir(&strata).expect("Strata's record unreadable");
    answer(&m);
    answer(&m);
    assert_eq!((noted(&llama), noted(&strata)), (1, 1));
}

/// LT2: the manager tells each model's use from the render, a stopped engine's too.
pub(crate) fn lt2_each_model_carries_its_use_phase() {
    let _root = fresh_root();
    seed_strata(&shadow(""), POOL, true);
    seed_llama();
    std::fs::write(
        crate::paths::engine_config_dir().join(format!("models@{LLAMA}.ini")),
        "[*]\nembeddings = 1\n[qwen]\nmodel = /models/qwen.gguf\n",
    )
    .expect("the render");
    let json = pai_core::client::gateway_config_json(&answer(&mgr(&[])));
    let uses: Vec<(String, serde_json::Value)> = json["backends"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|row| {
            (
                row["name"].as_str().unwrap_or_default().to_string(),
                row["models"][0]["use"].clone(),
            )
        })
        .collect();
    assert_eq!(
        uses,
        vec![
            (format!("llama.cpp-{LLAMA}"), "embedding".into()),
            (format!("strata-{STRATA}"), "text".into()),
        ],
        "LT2: {json}"
    );
}

/// SH1: Strata's row carries the id of the switched-on Shadow, not the model
/// profile's and not a switched-off Shadow's.
pub(crate) fn sh1_the_strata_row_carries_the_shadows_config_phase() {
    let _root = fresh_root();
    let shadows = "[sp/aaaaaaaa]\nsame-as = swift\nenabled = false\n\
                   [sp/d4e5f6a7]\nsame-as = swift\n";
    seed_strata(shadows, POOL, true);
    launched_strata("qwen");
    let cfg = answer(&mgr(&[STRATA]));
    let row = strata_row(&cfg).expect("the row");
    let got: Vec<(&str, Option<&str>)> = row
        .models
        .iter()
        .map(|m| (m.profile.as_str(), m.config.as_deref()))
        .collect();
    assert_eq!(got, vec![("swift", Some("d4e5f6a7"))]);
}
