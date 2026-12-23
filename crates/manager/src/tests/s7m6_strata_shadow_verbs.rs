//! S7m6 of the Strata engine (ARCHITECTURE.md, "Strata as the second engine", (8) decision 7): the
//! Shadow verbs follow the engine of the instance profile they name. An add to a Strata profile is
//! written off when another Shadow of it is on, a second switch on is refused `strata-one-model`,
//! an entry save runs Strata's key and value checks, a remove lands in Strata's pool, and every
//! drawn id is free in both engines. llama.cpp's Shadow tests are the guards and stay unchanged.
//! Every phase redirects the data root, so each runs through `isolated` (the `#[test]`s of
//! `mod.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, ManagerError, Principal, Requester};
use pai_core::engine::Engine;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The bff's account: the caller that vouches for the member `alice`.
const BFF: &str = ":1.9";

/// Strata's model pool: one profile `swift`, which an add of a Shadow names as its original.
const STRATA_MODELS: &str = "[swift]\ndisplay-name = Swift\ntemperature = 0.7\n";
/// llama.cpp's model pool: one profile `20000001`, which no Strata Shadow may take as original.
const LLAMA_MODELS: &str = "[20000001]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n";
/// Strata's instance profile `sp` with no Shadow yet.
const SP_EMPTY: &str = "[sp]\nServerProfile = srv\n";
/// `sp` with one Shadow `swift-27b` on (no `enabled` line).
const SP_ON: &str = "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\n";
/// `sp` with one Shadow `swift-27b` switched off.
const SP_OFF: &str =
    "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\nenabled = false\n";
/// `sp` with `swift-27b` on and a second Shadow `c0ffee01` switched off.
const SP_ON_AND_OFF: &str = "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\n\n[sp/c0ffee01]\nsame-as = swift\nenabled = false\n";
/// Strata's instance record: the instance `aaaaaaaa` runs `sp`, in Strata's own record.
const STRATA_RECORD: &str =
    "[aaaaaaaa]\nInstanceProfile = sp\nPort = 23620\nBind = localhost\nEngine = strata\n";
/// llama.cpp's instance profiles: `20000001`, the only profile llama.cpp's pool holds.
const LLAMA_PROFILES: &str = "[20000001]\nServerProfile = lab\n";
/// The id the first draw of these phases hands out: free in both engines' pools.
const FREE: [u8; 4] = [0x11, 0xaa, 0x22, 0xbb];
const FREE_ID: &str = "11aa22bb";
/// A second id, for the phase whose first draw is a Strata profile's id.
const SECOND: [u8; 4] = [0x33, 0x44, 0x55, 0x66];
const SECOND_ID: &str = "33445566";
const DRAWS: &[[u8; 4]] = &[FREE];
/// The first draw is held by the Strata profile `11aa22bb`: the second draw must be taken.
const DRAWS_HELD: &[[u8; 4]] = &[FREE, SECOND];

/// A fresh data root: the guard keeps the temp dir alive for the phase. Both engines' folders
/// exist under it, with llama.cpp's instance profiles and models as they are.
fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(llama_dir()).expect("llama.cpp's folder");
    std::fs::create_dir_all(strata_dir()).expect("Strata's folder");
    std::fs::write(llama_dir().join("instance-profiles.ini"), LLAMA_PROFILES)
        .expect("llama.cpp's instance profiles");
    std::fs::write(llama_dir().join("models.ini"), LLAMA_MODELS).expect("llama.cpp's models");
    dir
}

fn strata_dir() -> std::path::PathBuf {
    crate::paths::engine_config_dir_of(Engine::Strata)
}

fn llama_dir() -> std::path::PathBuf {
    crate::paths::engine_config_dir()
}

fn strata_pool() -> std::path::PathBuf {
    strata_dir().join("instance-profiles.ini")
}

/// Strata installed (its version file, which `known_engine` reads), its model pool, its server
/// profile `srv`, and its instance profiles `profiles`, with the record `STRATA_RECORD`.
fn seed_strata(profiles: &str) {
    let versions = pai_core::bff_cfg::versions_dir_of(Engine::Strata).expect("a version folder");
    std::fs::create_dir_all(&versions).expect("the version folder");
    std::fs::write(versions.join("strata"), "0.2.31\n").expect("the version file");
    std::fs::write(strata_dir().join("models.ini"), STRATA_MODELS).expect("Strata's models");
    std::fs::write(strata_dir().join("server@srv.ini"), "[Server]\n").expect("Strata's server");
    std::fs::write(strata_dir().join("instances.ini"), STRATA_RECORD).expect("Strata's record");
    std::fs::write(strata_pool(), profiles).expect("Strata's instance profiles");
}

/// The manager with the bff's account and a random source that hands out `draws`.
fn mgr(draws: &'static [[u8; 4]]) -> Mgr {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&Caller(BFF.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_id_random(crate::manager::service::fakes::Draws(draws).call())
}

/// The manager as `mgr`, with the units `running` answer active (the service seam's status).
fn mgr_active(draws: &'static [[u8; 4]], running: &[&str]) -> Mgr {
    let mut service = FakeService::new();
    service.running = running.iter().map(|id| id.to_string()).collect();
    Manager::new(
        service,
        FakeAuthority::new(true).bff(&Caller(BFF.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_id_random(crate::manager::service::fakes::Draws(draws).call())
}

/// The caller of every call here: the bff, vouching for the member `alice`.
fn alice() -> Requester {
    Requester {
        caller: Caller(BFF.into()),
        principal: Some(Principal("alice".into())),
    }
}

/// Whether `text` holds a section header `[id]`, in any letter case.
fn has_section(text: &str, id: &str) -> bool {
    text.lines()
        .map(str::trim)
        .filter_map(|l| l.strip_prefix('[').and_then(|l| l.strip_suffix(']')))
        .any(|header| header.eq_ignore_ascii_case(id))
}

/// The lines of the section `id` in `text`, without its header and without blank lines.
fn section_body(text: &str, id: &str) -> Vec<String> {
    let mut body = Vec::new();
    let mut inside = false;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = header.eq_ignore_ascii_case(id);
            continue;
        }
        if inside {
            body.push(line.to_string());
        }
    }
    body
}

fn read(path: std::path::PathBuf) -> String {
    std::fs::read_to_string(path).expect("a file the phase reads")
}

// ── failure paths first ───────────────────────────────────────────────────────

/// S7m6.1 (failure): switching a second Shadow on while `swift-27b` is on is `strata-one-model`,
/// and nothing is written to Strata's pool.
pub(crate) fn s7m6_1_a_second_shadow_switched_on_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON_AND_OFF);
    let before = read(strata_pool());
    let answer = mgr(DRAWS).set_instance_profile_shadow_enabled(&alice(), "sp", "c0ffee01", true);
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r)) if r.key == "strata-one-model"),
        "S7m6.1: a second Shadow on is strata-one-model, got {answer:?}"
    );
    assert_eq!(
        read(strata_pool()),
        before,
        "S7m6.1: Strata's instance profiles are unchanged"
    );
}

/// S7m6.2 (failure): a llama.cpp model profile is no original for a Shadow of a Strata profile:
/// `no-model-profile-named`, and Strata's pool is unchanged.
pub(crate) fn s7m6_2_a_llama_original_added_to_a_strata_profile_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(SP_EMPTY);
    let before = read(strata_pool());
    let answer = mgr(DRAWS).add_instance_profile_shadow(&alice(), "sp", "20000001", "qwen", "", "");
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r)) if r.key == "no-model-profile-named"),
        "S7m6.2: a llama.cpp original is no-model-profile-named, got {answer:?}"
    );
    assert_eq!(
        read(strata_pool()),
        before,
        "S7m6.2: Strata's instance profiles are unchanged"
    );
}

/// S7m6.3 (failure): an entry save of a Strata Shadow with `ctx-size`, a model profile key, is
/// `model-profile-unknown-key`, and the pool is unchanged.
pub(crate) fn s7m6_3_an_entry_save_with_ctx_size_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let before = read(strata_pool());
    let values = vec![("ctx-size".to_string(), "4096".to_string())];
    let answer =
        mgr(DRAWS).set_instance_profile_model(&alice(), "sp", "swift-27b", &values, &before);
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r)) if r.key == "model-profile-unknown-key"),
        "S7m6.3: ctx-size on an entry is model-profile-unknown-key, got {answer:?}"
    );
    assert_eq!(
        read(strata_pool()),
        before,
        "S7m6.3: Strata's instance profiles are unchanged"
    );
}

/// S7m6.4 (failure): an entry save that names `enabled` is `model-profile-stay-key`, as for
/// llama.cpp: the save never moves the switch, and the pool is unchanged.
pub(crate) fn s7m6_4_an_entry_save_with_enabled_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let before = read(strata_pool());
    let values = vec![("enabled".to_string(), "false".to_string())];
    let answer =
        mgr(DRAWS).set_instance_profile_model(&alice(), "sp", "swift-27b", &values, &before);
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r)) if r.key == "model-profile-stay-key"),
        "S7m6.4: enabled in an entry save is model-profile-stay-key, got {answer:?}"
    );
    assert_eq!(
        read(strata_pool()),
        before,
        "S7m6.4: Strata's instance profiles are unchanged"
    );
}

// ── the verbs follow the engine of the profile ────────────────────────────────

/// S7m6.5: an add to a Strata profile with no Shadow on writes its entry with no `enabled` line
/// (the entry is on), and the drawn id names the section.
pub(crate) fn s7m6_5_an_add_to_a_profile_with_none_on_writes_no_enabled_line_phase() {
    let _root = fresh_root();
    seed_strata(SP_EMPTY);
    let (id, _running) = mgr(DRAWS)
        .add_instance_profile_shadow(&alice(), "sp", "swift", "Swift", "", "")
        .expect("S7m6.5: the add lands");
    assert_eq!(id, FREE_ID, "S7m6.5: the drawn id answers");
    let body = section_body(&read(strata_pool()), &format!("sp/{FREE_ID}"));
    assert!(
        body.contains(&"same-as = swift".to_string()),
        "S7m6.5: the entry names its original, got {body:?}"
    );
    assert!(
        !body.iter().any(|line| line.starts_with("enabled")),
        "S7m6.5: no enabled line when none is on, got {body:?}"
    );
}

/// S7m6.6: an add to a Strata profile that already has a Shadow on is written switched off
/// (`enabled = false`), the rule of decision 7.
pub(crate) fn s7m6_6_an_add_to_a_profile_with_one_on_is_written_off_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let (id, _running) = mgr(DRAWS)
        .add_instance_profile_shadow(&alice(), "sp", "swift", "Swift-2", "", "")
        .expect("S7m6.6: the add lands");
    assert_eq!(id, FREE_ID, "S7m6.6: the drawn id answers");
    let body = section_body(&read(strata_pool()), &format!("sp/{FREE_ID}"));
    assert!(
        body.contains(&"enabled = false".to_string()),
        "S7m6.6: the new entry is written off while another is on, got {body:?}"
    );
}

/// S7m6.7: an entry save of a Strata Shadow with `kv = int8`, a Strata key, lands in Strata's
/// pool.
pub(crate) fn s7m6_7_an_entry_save_with_kv_int8_lands_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let before = read(strata_pool());
    let values = vec![("kv".to_string(), "int8".to_string())];
    mgr(DRAWS)
        .set_instance_profile_model(&alice(), "sp", "swift-27b", &values, &before)
        .expect("S7m6.7: the save lands");
    let body = section_body(&read(strata_pool()), "sp/swift-27b");
    assert!(
        body.contains(&"kv = int8".to_string()),
        "S7m6.7: the Strata key is written to the entry, got {body:?}"
    );
}

/// S7m6.8: a remove of a Strata Shadow takes its section out of Strata's pool, and the profile
/// keeps its own section.
pub(crate) fn s7m6_8_a_remove_of_a_strata_shadow_lands_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    mgr(DRAWS)
        .remove_instance_profile_model(&alice(), "sp", "swift-27b")
        .expect("S7m6.8: the remove lands");
    let pool = read(strata_pool());
    assert!(
        !has_section(&pool, "sp/swift-27b"),
        "S7m6.8: the Shadow's section is gone, got {pool:?}"
    );
    assert!(
        has_section(&pool, "sp"),
        "S7m6.8: the profile's own section stays, got {pool:?}"
    );
}

/// S7m6.9: switching a Strata Shadow on, when none is on, answers the write's `Affected`: the
/// Strata instance that runs the profile is named as running.
pub(crate) fn s7m6_9_switching_a_shadow_on_names_the_running_instance_phase() {
    let _root = fresh_root();
    seed_strata(SP_OFF);
    let affected = mgr_active(DRAWS, &["aaaaaaaa"])
        .set_instance_profile_shadow_enabled(&alice(), "sp", "swift-27b", true)
        .expect("S7m6.9: the switch lands");
    assert!(
        affected.running.contains(&"aaaaaaaa".to_string()),
        "S7m6.9: the active Strata instance is named as running, got {:?}",
        affected.running
    );
    let body = section_body(&read(strata_pool()), "sp/swift-27b");
    assert!(
        !body.contains(&"enabled = false".to_string()),
        "S7m6.9: the switch lands: the enabled line is gone, got {body:?}"
    );
}

/// S7m6.10: an add draws its id node-wide: the first draw is the id of a Strata profile, so the
/// second draw is the one the new Shadow takes.
pub(crate) fn s7m6_10_an_add_draws_an_id_a_strata_profile_holds_again_phase() {
    let _root = fresh_root();
    seed_strata(&format!("{SP_EMPTY}\n[{FREE_ID}]\nServerProfile = srv\n"));
    let (id, _running) = mgr(DRAWS_HELD)
        .add_instance_profile_shadow(&alice(), "sp", "swift", "Swift", "", "")
        .expect("S7m6.10: the add lands");
    assert_eq!(
        id, SECOND_ID,
        "S7m6.10: the id a Strata profile holds is drawn again"
    );
}

/// The first draw is llama.cpp's id `20000001`, held in its instance profiles and models: the
/// second draw must be taken.
const LLAMA_HELD: [u8; 4] = [0x20, 0x00, 0x00, 0x01];
const DRAWS_LLAMA_HELD: &[[u8; 4]] = &[LLAMA_HELD, SECOND];

/// S7m6.11: an add draws its id node-wide: llama.cpp's held id is drawn again.
pub(crate) fn s7m6_11_a_strata_add_redraws_a_llama_id_phase() {
    let _root = fresh_root();
    seed_strata(SP_EMPTY);
    let (id, _running) = mgr(DRAWS_LLAMA_HELD)
        .add_instance_profile_shadow(&alice(), "sp", "swift", "Swift", "", "")
        .expect("S7m6.11: the add lands");
    assert_eq!(
        id, SECOND_ID,
        "S7m6.11: the id llama.cpp holds is drawn again"
    );
}

/// S7m6.12: switching the one Shadow off writes `enabled = false` on its entry.
pub(crate) fn s7m6_12_a_switch_off_lands_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    mgr(DRAWS)
        .set_instance_profile_shadow_enabled(&alice(), "sp", "swift-27b", false)
        .expect("S7m6.12: the switch off lands");
    let body = section_body(&read(strata_pool()), "sp/swift-27b");
    assert!(
        body.contains(&"enabled = false".to_string()),
        "S7m6.12: the entry is written off, got {body:?}"
    );
}

/// S7m6.13: switching on the Shadow that is already on is no refusal and writes nothing.
pub(crate) fn s7m6_13_a_switch_on_of_the_one_on_is_a_no_op_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let before = read(strata_pool());
    mgr(DRAWS)
        .set_instance_profile_shadow_enabled(&alice(), "sp", "swift-27b", true)
        .expect("S7m6.13: the switch on of the one on is no refusal");
    assert_eq!(read(strata_pool()), before, "S7m6.13: nothing is written");
}

/// S7m6.14: an add copied from an off source, while another Shadow is on, is written off.
pub(crate) fn s7m6_14_an_add_from_an_off_source_while_one_is_on_is_written_off_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON_AND_OFF);
    let (id, _running) = mgr(DRAWS)
        .add_instance_profile_shadow(&alice(), "sp", "swift", "Swift-3", "sp", "c0ffee01")
        .expect("S7m6.14: the add lands");
    assert_eq!(id, FREE_ID, "S7m6.14: the drawn id answers");
    let body = section_body(&read(strata_pool()), &format!("sp/{FREE_ID}"));
    assert!(
        body.contains(&"enabled = false".to_string()),
        "S7m6.14: the copied entry is written off while another is on, got {body:?}"
    );
}

/// S7m6.15: an add to a profile an active Strata instance runs names that instance as running.
pub(crate) fn s7m6_15_an_add_names_the_running_instance_phase() {
    let _root = fresh_root();
    seed_strata(SP_EMPTY);
    let (_id, running) = mgr_active(DRAWS, &["aaaaaaaa"])
        .add_instance_profile_shadow(&alice(), "sp", "swift", "Swift", "", "")
        .expect("S7m6.15: the add lands");
    assert!(
        running.contains(&"aaaaaaaa".to_string()),
        "S7m6.15: the active Strata instance is named as running, got {running:?}"
    );
}

/// S7m6.16: a remove from a profile an active Strata instance runs names that instance as running.
pub(crate) fn s7m6_16_a_remove_names_the_running_instance_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let running = mgr_active(DRAWS, &["aaaaaaaa"])
        .remove_instance_profile_model(&alice(), "sp", "swift-27b")
        .expect("S7m6.16: the remove lands");
    assert!(
        running.contains(&"aaaaaaaa".to_string()),
        "S7m6.16: the active Strata instance is named as running, got {running:?}"
    );
}

/// S7m6.17b: a rename (`display-name`) of a Shadow an active Strata instance runs names that
/// instance as running, with the entry's other keys sent beside it (the node's defect 2026-12-17).
pub(crate) fn s7m6_17b_an_entry_rename_names_the_running_instance_phase() {
    let _root = fresh_root();
    seed_strata(
        "[sp]\nServerProfile = srv\nName = Swift\n\n[sp/swift-27b]\nsame-as = swift\ndisplay-name = Old\nkv = int8\n",
    );
    let before = read(strata_pool());
    let values = vec![
        ("display-name".to_string(), "Renamed".to_string()),
        ("kv".to_string(), "int8".to_string()),
    ];
    let affected = mgr_active(DRAWS, &["aaaaaaaa"])
        .set_instance_profile_model(&alice(), "sp", "swift-27b", &values, &before)
        .expect("S7m6.17b: the rename lands");
    assert!(
        read(strata_pool()).contains("display-name = Renamed"),
        "S7m6.17b: the rename was written"
    );
    assert!(
        affected.running.contains(&"aaaaaaaa".to_string()),
        "S7m6.17b: the active Strata instance is named as running, got {:?}",
        affected.running
    );
}

/// S7m6.17: an entry save on a Shadow an active Strata instance runs names that instance.
pub(crate) fn s7m6_17_an_entry_save_names_the_running_instance_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let before = read(strata_pool());
    let values = vec![("kv".to_string(), "int8".to_string())];
    let affected = mgr_active(DRAWS, &["aaaaaaaa"])
        .set_instance_profile_model(&alice(), "sp", "swift-27b", &values, &before)
        .expect("S7m6.17: the save lands");
    assert!(
        affected.running.contains(&"aaaaaaaa".to_string()),
        "S7m6.17: the active Strata instance is named as running, got {:?}",
        affected.running
    );
}

/// Strata's model pool for the model changes: `swift`, a second plain profile and one for each
/// thing a shape or a file of the model can ask of the configuration's keys.
const CHANGE_MODELS: &str = "[swift]\ndisplay-name = Swift\n[other]\ndisplay-name = Other\n[nemo]\ndisplay-name = Nemo\nshape = nemochonk\n[hy]\ndisplay-name = Hy\nshape = hy4\n[saver]\ndisplay-name = Saver\nexpert-profile-save = /m/table.bin\n";

fn seed_change(profiles: &str) {
    seed_strata(profiles);
    std::fs::write(strata_dir().join("models.ini"), CHANGE_MODELS).expect("Strata's models");
}

/// One save of the Shadow `shadow` of `sp`, on the pool as it reads now.
fn change(shadow: &str, values: &[(&str, &str)]) -> Result<Vec<String>, ManagerError> {
    let values: Vec<(String, String)> = values
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    mgr_active(DRAWS, &["aaaaaaaa"])
        .set_instance_profile_model(&alice(), "sp", shadow, &values, &read(strata_pool()))
        .map(|affected| affected.running)
}

/// CM2 (was S7m6.18, which refused `same-as`): an entry save with `same-as` moves that line
/// alone, with a `display-name` both lines, a switched-off configuration stays off, and the
/// running instance is named with nothing restarted.
pub(crate) fn s7m6_18_an_entry_save_with_same_as_moves_the_model_phase() {
    let _root = fresh_root();
    seed_change(
        "[sp]\nServerProfile = srv\n[sp/swift-27b]\nsame-as = swift\ndisplay-name = Chat\nkv = int8\n[sp/c0ffee01]\nsame-as = swift\ndisplay-name = Side\nenabled = false\n",
    );
    let before = read(strata_pool());
    assert_eq!(
        change("swift-27b", &[("same-as", "other"), ("kv", "int8")]),
        Ok(vec!["aaaaaaaa".to_string()]),
        "CM2: the model change lands and names the running instance"
    );
    let moved = before.replacen(
        "same-as = swift\ndisplay-name = Chat",
        "same-as = other\ndisplay-name = Chat",
        1,
    );
    assert_eq!(read(strata_pool()), moved, "CM2: the same-as line alone");

    change(
        "swift-27b",
        &[
            ("display-name", "Talk"),
            ("same-as", "swift"),
            ("kv", "int8"),
        ],
    )
    .expect("CM2: a model and a name in one save");
    let renamed = before.replacen("display-name = Chat", "display-name = Talk", 1);
    assert_eq!(read(strata_pool()), renamed, "CM2: both lines in one write");

    change("c0ffee01", &[("same-as", "other")]).expect("CM2: an off configuration");
    assert_eq!(
        read(strata_pool()),
        renamed.replacen(
            "same-as = swift\ndisplay-name = Side",
            "same-as = other\ndisplay-name = Side",
            1
        ),
        "CM2: the configuration stays off"
    );
}

/// CM2 (failure): a model with no Strata form (llama.cpp's own id, an unknown id) is
/// `no-model-profile-named`; a second `same-as` is `model-profile-stay-key`. Nothing is written.
pub(crate) fn cm2_strata_a_model_with_no_form_is_refused_phase() {
    let _root = fresh_root();
    seed_change(SP_ON);
    let before = read(strata_pool());
    for id in ["20000001", "nope"] {
        let answer = change("swift-27b", &[("same-as", id)]);
        assert!(
            matches!(&answer, Err(ManagerError::Invalid(r))
                if r.key == "no-model-profile-named" && r.values == [id]),
            "CM2: {id} is no-model-profile-named, got {answer:?}"
        );
        assert_eq!(read(strata_pool()), before, "CM2: {id} writes nothing");
    }
    let answer = change("swift-27b", &[("same-as", "other"), ("same-as", "nemo")]);
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r))
            if r.key == "model-profile-stay-key" && r.values == ["same-as"]),
        "CM2: a second same-as is model-profile-stay-key, got {answer:?}"
    );
    assert_eq!(read(strata_pool()), before, "CM2: nothing is written");
}

/// The new model, the one key sent with it, and the refusal's key and values.
type Case<'a> = (&'a str, (&'a str, &'a str), &'a str, &'a [&'a str]);

/// CM2 (failure): the new model profile and the sent keys are judged together with the start's
/// refusals, a switched-off configuration included, and the refused key is named.
pub(crate) fn cm2_strata_a_key_the_new_model_does_not_take_is_refused_phase() {
    let _root = fresh_root();
    seed_change(SP_OFF);
    let before = read(strata_pool());
    let cases: [Case; 4] = [
        (
            "nemo",
            ("kv", "int8"),
            "strata-shape-key",
            &["kv", "nemochonk"],
        ),
        ("hy", ("kv", "int8"), "strata-kv-value", &["int8", "hy4"]),
        (
            "other",
            ("vision", "gpu"),
            "strata-model-key-missing",
            &["mmproj"],
        ),
        (
            "saver",
            ("expert-profile-learn", "on"),
            "strata-expert-profile-save-twice",
            &[],
        ),
    ];
    for (model, pair, key, values) in cases {
        let answer = change("swift-27b", &[("same-as", model), pair]);
        assert!(
            matches!(&answer, Err(ManagerError::Invalid(r))
                if r.key == key && r.values == values),
            "CM2: {model} with {pair:?} is {key} {values:?}, got {answer:?}"
        );
        assert_eq!(read(strata_pool()), before, "CM2: {key} writes nothing");
    }
}

/// CM2: a `same-as` equal to the file's is no change and judges nothing about the model.
pub(crate) fn cm2_strata_the_same_model_again_judges_nothing_phase() {
    let _root = fresh_root();
    seed_change("[sp]\nServerProfile = srv\n[sp/swift-27b]\nsame-as = swift\nvision = gpu\n");
    let before = read(strata_pool());
    change("swift-27b", &[("same-as", "swift"), ("vision", "gpu")])
        .expect("CM2: the held model is not judged again");
    assert_eq!(read(strata_pool()), before, "CM2: byte for byte");
}

/// S7m6.19 (failure): a remove of an entry the profile does not list is refused, and nothing is
/// written.
pub(crate) fn s7m6_19_a_refused_remove_writes_nothing_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let before = read(strata_pool());
    let answer = mgr(DRAWS).remove_instance_profile_model(&alice(), "sp", "deadbeef");
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r)) if r.key == "no-instance-profile-model"),
        "S7m6.19: an unlisted entry is no-instance-profile-model, got {answer:?}"
    );
    assert_eq!(
        read(strata_pool()),
        before,
        "S7m6.19: Strata's instance profiles are unchanged"
    );
}

/// S7m6.11a: the id `20000001` is held only by llama.cpp's model pool (its instance profiles name
/// another id): a Strata add still draws again, so the draw reads llama.cpp's models.
pub(crate) fn s7m6_11a_a_strata_add_redraws_an_id_llama_models_hold_phase() {
    let _root = fresh_root();
    seed_strata(SP_EMPTY);
    std::fs::write(
        llama_dir().join("instance-profiles.ini"),
        "[30000001]\nServerProfile = lab\n",
    )
    .expect("llama.cpp's instance profiles");
    let (id, _running) = mgr(DRAWS_LLAMA_HELD)
        .add_instance_profile_shadow(&alice(), "sp", "swift", "Swift", "", "")
        .expect("S7m6.11a: the add lands");
    assert_eq!(
        id, SECOND_ID,
        "S7m6.11a: an id llama.cpp's models hold is drawn again"
    );
}

/// S7m6.11b: the id `20000001` is held only by llama.cpp's instance profiles (its model pool names
/// another id): a Strata add still draws again, so the draw reads llama.cpp's instance profiles.
pub(crate) fn s7m6_11b_a_strata_add_redraws_an_id_llama_profiles_hold_phase() {
    let _root = fresh_root();
    seed_strata(SP_EMPTY);
    std::fs::write(
        llama_dir().join("models.ini"),
        "[30000002]\nmodel = /models/other.gguf\n",
    )
    .expect("llama.cpp's models");
    let (id, _running) = mgr(DRAWS_LLAMA_HELD)
        .add_instance_profile_shadow(&alice(), "sp", "swift", "Swift", "", "")
        .expect("S7m6.11b: the add lands");
    assert_eq!(
        id, SECOND_ID,
        "S7m6.11b: an id llama.cpp's instance profiles hold is drawn again"
    );
}

/// SP1 (red): an entry save of a Strata Shadow whose original model profile sets `spec` and whose
/// saved values name no `prefill` is refused `strata-spec-needs-prefill`, nothing written (the
/// engine would exit at start).
pub(crate) fn sp1_an_entry_save_with_spec_and_no_prefill_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    std::fs::write(
        strata_dir().join("models.ini"),
        "[swift]\ndisplay-name = Swift\nspec = 3\n",
    )
    .expect("a model profile with spec");
    let before = read(strata_pool());
    let values = vec![("kv".to_string(), "int8".to_string())];
    let answer =
        mgr(DRAWS).set_instance_profile_model(&alice(), "sp", "swift-27b", &values, &before);
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r)) if r.key == "strata-spec-needs-prefill" && r.values.is_empty()),
        "SP1: spec without prefill is strata-spec-needs-prefill, got {answer:?}"
    );
    assert_eq!(read(strata_pool()), before, "SP1: nothing is written");
}

/// SP1b (positive control, green today): the same save with a `prefill` lands.
pub(crate) fn sp1b_an_entry_save_with_spec_and_prefill_lands_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    std::fs::write(
        strata_dir().join("models.ini"),
        "[swift]\ndisplay-name = Swift\nspec = 3\n",
    )
    .expect("a model profile with spec");
    let before = read(strata_pool());
    let values = vec![("prefill".to_string(), "2048".to_string())];
    mgr(DRAWS)
        .set_instance_profile_model(&alice(), "sp", "swift-27b", &values, &before)
        .expect("SP1b: the save lands");
}

/// SE1 (red): an entry save of a Strata Shadow carrying TWO `display-name` values is refused
/// `model-profile-stay-key` naming `display-name`, as llama.cpp refuses the second, and the pool
/// is byte-identical.
pub(crate) fn se1_a_second_display_name_in_a_strata_entry_save_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let before = read(strata_pool());
    let values = vec![
        ("display-name".to_string(), "First".to_string()),
        ("display-name".to_string(), "Second".to_string()),
    ];
    let answer =
        mgr(DRAWS).set_instance_profile_model(&alice(), "sp", "swift-27b", &values, &before);
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r))
            if r.key == "model-profile-stay-key" && r.values == vec!["display-name".to_string()]),
        "SE1: a second display-name is model-profile-stay-key naming it, got {answer:?}"
    );
    assert_eq!(read(strata_pool()), before, "SE1: nothing is written");
}

/// SE2 (red): a Strata entry value holding a newline (`prefill = "2048\n[evil]"`) is refused
/// `model-profile-bad-text` naming the key (the rule of `checks::model_value_text`), and the
/// pool is byte-identical.
pub(crate) fn se2_a_control_character_in_a_strata_entry_value_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let before = read(strata_pool());
    let values = vec![("prefill".to_string(), "2048\n[evil]".to_string())];
    let answer =
        mgr(DRAWS).set_instance_profile_model(&alice(), "sp", "swift-27b", &values, &before);
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r))
            if r.key == "model-profile-bad-text" && r.values == vec!["prefill".to_string()]),
        "SE2: a newline in a value is model-profile-bad-text naming the key, got {answer:?}"
    );
    assert_eq!(read(strata_pool()), before, "SE2: nothing is written");
}

/// SE3 (pin, green today if the name check already refuses): a `display-name` holding a newline
/// is refused and nothing is written. The key is not pinned: today the name rule answers
/// `invalid-model-profile-id`.
pub(crate) fn se3_a_newline_in_a_strata_display_name_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let before = read(strata_pool());
    let values = vec![(
        "display-name".to_string(),
        "Good\n[evil]\nx = 1".to_string(),
    )];
    let answer =
        mgr(DRAWS).set_instance_profile_model(&alice(), "sp", "swift-27b", &values, &before);
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(_))),
        "SE3: a newline in a display-name is refused, got {answer:?}"
    );
    assert_eq!(read(strata_pool()), before, "SE3: nothing is written");
}

/// SE4 (red): a llama.cpp entry save with a newline in a placement value that passes today's
/// validators (`op-offload = "on\n[evil]"`) is refused `model-profile-bad-text` naming the key,
/// and llama.cpp's instance-profiles.ini is byte-identical.
pub(crate) fn se4_a_control_character_in_a_llama_entry_value_is_refused_phase() {
    let _root = fresh_root();
    let pool = llama_dir().join("instance-profiles.ini");
    std::fs::write(
        &pool,
        "[20000001]\nServerProfile = lab\n\n[20000001/c0ffee01]\n",
    )
    .expect("a llama.cpp profile with an entry");
    let before = read(pool.clone());
    let values = vec![("op-offload".to_string(), "on\n[evil]".to_string())];
    let answer =
        mgr(DRAWS).set_instance_profile_model(&alice(), "20000001", "c0ffee01", &values, &before);
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r))
            if r.key == "model-profile-bad-text" && r.values == vec!["op-offload".to_string()]),
        "SE4: a newline in a llama.cpp entry value is model-profile-bad-text naming the key, got {answer:?}"
    );
    assert_eq!(read(pool), before, "SE4: nothing is written");
}

/// Strata's model profile `swift` saved with `spec` added, while its configuration `Chat`
/// holds `shadow_keys`. Answers the save and Strata's model pool after it.
fn save_swift_adding_spec(shadow_keys: &str) -> (Result<(), ManagerError>, String) {
    save_swift_adding_spec_over(&format!(
        "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\ndisplay-name = Chat\n{shadow_keys}"
    ))
}

/// [`save_swift_adding_spec`] over the instance profiles `profiles`.
fn save_swift_adding_spec_over(profiles: &str) -> (Result<(), ManagerError>, String) {
    let _root = fresh_root();
    seed_strata(profiles);
    let pool = read(strata_dir().join("models.ini"));
    let view = pai_core::model_pool::view(Engine::Strata, "", &pool);
    let revision = pai_core::ini::text::section_text(&view, "swift").expect("the section");
    let form = vec![
        ("temperature".to_string(), "0.7".to_string()),
        ("spec".to_string(), "3".to_string()),
    ];
    let answer = mgr(DRAWS)
        .update_model_profile(&alice(), "swift", "strata", &[], &form, &revision)
        .map(|_| ());
    (answer, read(strata_dir().join("models.ini")))
}

/// SP2 (red): a model profile save that adds `spec` while a configuration of the profile has no
/// `prefill` is refused, naming that configuration, nothing written (the instance would fail at
/// its start).
pub(crate) fn sp2_a_profile_save_adding_spec_over_no_prefill_is_refused_phase() {
    let (answer, pool) = save_swift_adding_spec("");
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r))
            if r.key.starts_with("strata-spec-needs-prefill")
                && r.values.iter().any(|value| value.contains("Chat"))),
        "SP2: the refusal names the configuration with no prefill, got {answer:?}"
    );
    assert_eq!(pool, STRATA_MODELS, "SP2: nothing is written");
}

/// SP7: a configuration with no name of its own is named as the pages name it, by its model
/// profile's display name, never by the entry's id.
pub(crate) fn sp7_a_nameless_configuration_is_named_by_its_model_profile_phase() {
    let (answer, _) = save_swift_adding_spec_over(
        "[sp]\nServerProfile = srv\n\n[sp/c0ffee01]\nsame-as = swift\n",
    );
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r))
            if r.key == "strata-spec-needs-prefill-in" && r.values == ["Swift"]),
        "SP7: the refusal names Swift, got {answer:?}"
    );
}

/// SP2b (positive control, green today): the same save lands when the configuration has a
/// `prefill`.
pub(crate) fn sp2b_a_profile_save_adding_spec_over_a_prefill_lands_phase() {
    let (answer, pool) = save_swift_adding_spec("prefill = 2048\n");
    answer.expect("SP2b: the save lands");
    assert!(pool.contains("spec = 3"), "SP2b: spec is written: {pool}");
}

/// SP3: switching on a configuration with no `prefill` whose model profile sets `spec` is
/// refused, nothing written: the configuration stays off.
pub(crate) fn sp3_switching_on_with_spec_and_no_prefill_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(SP_OFF);
    std::fs::write(
        strata_dir().join("models.ini"),
        "[swift]\ndisplay-name = Swift\nspec = 3\n",
    )
    .expect("a model profile with spec");
    let answer = mgr(DRAWS).set_instance_profile_shadow_enabled(&alice(), "sp", "swift-27b", true);
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r)) if r.key == "strata-spec-needs-prefill"),
        "SP3: the switch on is strata-spec-needs-prefill, got {answer:?}"
    );
    assert_eq!(read(strata_pool()), SP_OFF, "SP3: the entry stays off");
}

/// SP4 (guard): a switched-off configuration with no `prefill` does not block the profile save
/// that adds `spec`.
pub(crate) fn sp4_a_switched_off_configuration_does_not_block_the_save_phase() {
    let (answer, pool) = save_swift_adding_spec("enabled = false\n");
    answer.expect("SP4: the save lands");
    assert!(pool.contains("spec = 3"), "SP4: spec is written: {pool}");
}

/// SP5 (guard): with `spec` already in the model profile, a save of another key passes.
pub(crate) fn sp5_a_save_of_another_key_with_spec_already_there_passes_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    let held = "[swift]\ndisplay-name = Swift\ntemperature = 0.7\nspec = 3\n";
    std::fs::write(strata_dir().join("models.ini"), held).expect("a model profile with spec");
    let view = pai_core::model_pool::view(Engine::Strata, "", held);
    let revision = pai_core::ini::text::section_text(&view, "swift").expect("the section");
    let form = vec![
        ("temperature".to_string(), "0.5".to_string()),
        ("spec".to_string(), "3".to_string()),
    ];
    mgr(DRAWS)
        .update_model_profile(&alice(), "swift", "strata", &[], &form, &revision)
        .expect("SP5: the save lands");
    let pool = read(strata_dir().join("models.ini"));
    assert!(pool.contains("temperature = 0.5"), "SP5: written: {pool}");
}

/// SP6 (guard): switching off a configuration that could not start is never refused.
pub(crate) fn sp6_switching_off_with_spec_and_no_prefill_lands_phase() {
    let _root = fresh_root();
    seed_strata(SP_ON);
    std::fs::write(
        strata_dir().join("models.ini"),
        "[swift]\ndisplay-name = Swift\nspec = 3\n",
    )
    .expect("a model profile with spec");
    mgr(DRAWS)
        .set_instance_profile_shadow_enabled(&alice(), "sp", "swift-27b", false)
        .expect("SP6: the switch off lands");
    assert!(
        read(strata_pool()).contains("enabled = false"),
        "SP6: the entry is off"
    );
}

/// NM4a: the whole-number keys are judged only where the value changes. A held `131072 tokens`
/// stays through a save of another key, a copy and a switch on; a new bad value is refused with
/// nothing written.
pub(crate) fn nm4a_entry_save_judges_a_changed_whole_number_phase() {
    let _root = fresh_root();
    seed_strata(
        "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\nmax-context = 131072 tokens\n",
    );
    let manager = mgr(DRAWS);
    let save = |values: &[(&str, &str)]| {
        let values: Vec<(String, String)> = values
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let revision = read(strata_pool());
        manager.set_instance_profile_model(&alice(), "sp", "swift-27b", &values, &revision)
    };
    let held = ("max-context", "131072 tokens");
    for bad in [
        ("max-context", "16 GiB"),
        ("max-context", "0"),
        ("conversation-cache-mib", "auto"),
        ("conversation-cache-slots", "-1"),
    ] {
        let values = if bad.0 == "max-context" {
            vec![bad]
        } else {
            vec![held, bad]
        };
        let before = read(strata_pool());
        let answer = save(&values);
        assert!(
            matches!(&answer, Err(ManagerError::Invalid(r))
                if r.key == "not-whole-number-in-range" && r.values[..2] == [bad.0, bad.1]),
            "NM4a: {bad:?} is refused, got {answer:?}"
        );
        assert_eq!(read(strata_pool()), before, "NM4a: {bad:?} writes nothing");
    }
    save(&[held, ("conversation-cache-mib", "0")]).expect("NM4a: the held value is not judged");
    manager
        .add_instance_profile_shadow(&alice(), "sp", "swift", "copy", "sp", "swift-27b")
        .expect("NM4a: the entry is copied");
    manager
        .set_instance_profile_shadow_enabled(&alice(), "sp", "swift-27b", false)
        .expect("NM4a: switched off");
    manager
        .set_instance_profile_shadow_enabled(&alice(), "sp", "swift-27b", true)
        .expect("NM4a: switched on");
    assert_eq!(
        read(strata_pool())
            .matches("max-context = 131072 tokens")
            .count(),
        2,
        "NM4a: the entry and its copy hold the value as it was"
    );
}
