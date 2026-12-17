//! S7m5 of the Strata engine (ARCHITECTURE.md, "Strata as the second engine", (8) decision 6): the
//! instance profile verbs follow the engine of the profile they name. `CreateInstanceProfileNamed`
//! takes the engine of its server profile, a copy takes the engine of its source, and a Strata
//! profile is never switched to a llama.cpp server profile. A delete reads the holder in the
//! profile's own engine record. The delete of a llama.cpp server profile through the llama.cpp
//! route is pinned too: a Strata id sent that way is refused and its file stays. Every phase
//! redirects the data root, so each runs through `isolated` (the `#[test]`s of `mod.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, ManagerError, Principal, Requester, UnitState};
use pai_core::engine::Engine;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The bff's account: the caller that vouches for the member `alice`.
const BFF: &str = ":1.9";

/// Strata's instance profiles: `sp` serves the Strata server profile `srv`, with one Shadow
/// `swift-27b` that is a copy of the model profile `swift`.
const STRATA_PROFILES: &str = "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\n";
/// llama.cpp's instance profiles: `20000001`, a llama.cpp profile no Strata verb may run.
const LLAMA_PROFILES: &str = "[20000001]\nServerProfile = lab\n";
/// A Strata instance `aaaaaaaa` that runs `sp`, in Strata's own record.
const STRATA_RECORD: &str =
    "[aaaaaaaa]\nInstanceProfile = sp\nPort = 23620\nBind = localhost\nEngine = strata\n";
/// A llama.cpp instance `aaaaaaaa` with no profile of its own, in llama.cpp's record.
const LLAMA_RECORD: &str =
    "[aaaaaaaa]\nInstanceProfile = 20000001\nPort = 23600\nBind = localhost\n";
/// Strata's instance profiles with a second profile `sp2` on the same server, the control of a switch.
const STRATA_PROFILES_TWO: &str =
    "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\n\n[sp2]\nServerProfile = srv\n";
/// Strata's pool with a spare profile `spare` (one Shadow of its own), unused by any instance.
const STRATA_PROFILES_SPARE: &str = "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\n\n[spare]\nServerProfile = srv\n\n[spare/swift-27b]\nsame-as = swift\n";
/// The id the one draw of these phases hands out: free in both engines' pools.
const FREE: [u8; 4] = [0x11, 0xaa, 0x22, 0xbb];
const FREE_ID: &str = "11aa22bb";
const DRAWS: &[[u8; 4]] = &[FREE];

/// A fresh data root: the guard keeps the temp dir alive for the phase. Both engines' folders
/// exist under it, with llama.cpp's instance profiles and record as they are.
fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(llama_dir()).expect("llama.cpp's folder");
    std::fs::create_dir_all(strata_dir()).expect("Strata's folder");
    std::fs::write(llama_dir().join("instance-profiles.ini"), LLAMA_PROFILES)
        .expect("llama.cpp's instance profiles");
    dir
}

fn strata_dir() -> std::path::PathBuf {
    crate::paths::engine_config_dir_of(Engine::Strata)
}

fn llama_dir() -> std::path::PathBuf {
    crate::paths::engine_config_dir()
}

/// Strata installed: its version file, which `known_engine` reads.
fn install_strata() {
    let versions = pai_core::bff_cfg::versions_dir_of(Engine::Strata).expect("a version folder");
    std::fs::create_dir_all(&versions).expect("the version folder");
    std::fs::write(versions.join("strata"), "0.2.31\n").expect("the version file");
}

/// Strata's instance profiles, its server profile `srv` and its record `STRATA_RECORD`, as the
/// phase names them, with Strata installed.
fn seed_strata() {
    std::fs::write(strata_dir().join("instance-profiles.ini"), STRATA_PROFILES)
        .expect("Strata's instance profiles");
    std::fs::write(strata_dir().join("server@srv.ini"), "[Server]\n").expect("Strata's server");
    std::fs::write(strata_dir().join("instances.ini"), STRATA_RECORD).expect("Strata's record");
    install_strata();
}

/// The manager with the bff's account and a random source that hands out `draws`, and the Strata
/// units of `running` answer active (the service seam's status). llama.cpp's units answer
/// inactive, so a status asked of the wrong unit reads as stopped (S7m5.14, S7m5.15).
fn mgr_active(draws: &'static [[u8; 4]], running: &[&str]) -> Mgr {
    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    service.running_units = running.iter().map(|id| Engine::Strata.unit(id)).collect();
    Manager::new(
        service,
        FakeAuthority::new(true).bff(&Caller(BFF.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_id_random(crate::manager::service::fakes::Draws(draws).call())
}

/// Whether `text` holds a section header `[id]`, in any letter case.
fn has_section(text: &str, id: &str) -> bool {
    text.lines()
        .map(str::trim)
        .filter_map(|l| l.strip_prefix('[').and_then(|l| l.strip_suffix(']')))
        .any(|header| header.eq_ignore_ascii_case(id))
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

/// The caller of every call here: the bff, vouching for the member `alice`.
fn alice() -> Requester {
    Requester {
        caller: Caller(BFF.into()),
        principal: Some(Principal("alice".into())),
    }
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

/// A file's text, or nothing when the file is not there.
fn read_or_empty(path: std::path::PathBuf) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

// ── failure paths first ───────────────────────────────────────────────────────

/// S7m5.1 (failure): a Strata profile is not switched to a llama.cpp server profile. `lab` is a
/// llama.cpp server profile, so the switch of `sp` to it is `no-server-profile`, nothing written.
pub(crate) fn s7m5_1_a_strata_profile_switched_to_a_llama_server_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    std::fs::write(llama_dir().join("server@lab.ini"), "[Server]\n").expect("llama.cpp's server");
    let strata_before = read(strata_dir().join("instance-profiles.ini"));
    let llama_before = read_or_empty(llama_dir().join("instance-profiles.ini"));
    let answer = mgr(DRAWS).set_instance_profile_server(&alice(), "sp", "lab");
    assert!(
        matches!(&answer, Err(ManagerError::NoServerProfile(name)) if name == "lab"),
        "S7m5.1: the llama.cpp server profile is NoServerProfile, got {answer:?}"
    );
    assert_eq!(
        read(strata_dir().join("instance-profiles.ini")),
        strata_before,
        "S7m5.1: Strata's instance profiles are unchanged"
    );
    assert_eq!(
        read_or_empty(llama_dir().join("instance-profiles.ini")),
        llama_before,
        "S7m5.1: llama.cpp's instance profiles are unchanged"
    );
}

/// S7m5.2 (failure): a delete of a Strata profile that a Strata instance runs is
/// `InstanceProfileInUse`, read from Strata's own record, and nothing is removed.
pub(crate) fn s7m5_2_a_delete_of_a_strata_profile_in_use_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    let before = read(strata_dir().join("instance-profiles.ini"));
    let answer = mgr(DRAWS).delete_instance_profile(&alice(), "sp");
    assert!(
        matches!(&answer, Err(ManagerError::InstanceProfileInUse(_, _))),
        "S7m5.2: a profile a Strata instance runs is in use, got {answer:?}"
    );
    assert_eq!(
        read(strata_dir().join("instance-profiles.ini")),
        before,
        "S7m5.2: Strata's instance profiles are unchanged"
    );
}

// ── the verbs follow the engine of the profile ────────────────────────────────

/// S7m5.3: a fresh instance profile whose server profile `srv` is Strata's is written to Strata's
/// pool, and llama.cpp's pool is untouched.
pub(crate) fn s7m5_3_a_create_on_a_strata_server_writes_strata_pool_phase() {
    let _root = fresh_root();
    seed_strata();
    let id = mgr(DRAWS)
        .create_instance_profile_named(&alice(), "Fast", "srv", "", None)
        .expect("S7m5.3: the create lands");
    assert_eq!(id, FREE_ID, "S7m5.3: the drawn id answers");
    let body = section_body(&read(strata_dir().join("instance-profiles.ini")), FREE_ID);
    assert!(
        body.contains(&"ServerProfile = srv".to_string()),
        "S7m5.3: the new section runs the Strata server profile, got {body:?}"
    );
    assert_eq!(
        read_or_empty(llama_dir().join("instance-profiles.ini")),
        LLAMA_PROFILES,
        "S7m5.3: llama.cpp's pool is untouched"
    );
}

/// S7m5.4: a copy of a Strata profile lands in Strata's pool, with its Shadow under a fresh
/// node-wide id, and the source is untouched.
pub(crate) fn s7m5_4_a_copy_of_a_strata_profile_lands_in_strata_pool_phase() {
    let _root = fresh_root();
    seed_strata();
    mgr(DRAWS)
        .copy_instance_profile(&alice(), "sp", "sp2")
        .expect("S7m5.4: the copy lands");
    let pool = read(strata_dir().join("instance-profiles.ini"));
    let copy = section_body(&pool, "sp2");
    assert!(
        copy.contains(&"ServerProfile = srv".to_string()),
        "S7m5.4: the copy runs the same Strata server profile, got {copy:?}"
    );
    assert_eq!(
        section_body(&pool, &format!("sp2/{FREE_ID}")),
        vec!["same-as = swift".to_string()],
        "S7m5.4: the copied Shadow takes the fresh id and keeps its keys"
    );
    assert!(
        section_body(&pool, "sp").contains(&"ServerProfile = srv".to_string()),
        "S7m5.4: the source is untouched"
    );
    assert_eq!(
        read_or_empty(llama_dir().join("instance-profiles.ini")),
        LLAMA_PROFILES,
        "S7m5.4: llama.cpp's pool is untouched"
    );
}

// ── guards: green today, pinning what must stay ──────────────────────────────

/// S7m5.5 (guard, green today): a llama.cpp instance cannot be pointed at a Strata profile: the
/// profile is not in llama.cpp's pool, so it is `no-instance-profile`, nothing written.
pub(crate) fn s7m5_5_a_llama_instance_switched_to_a_strata_profile_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    std::fs::write(llama_dir().join("instances.ini"), LLAMA_RECORD).expect("llama.cpp's record");
    let record_before = read(llama_dir().join("instances.ini"));
    let answer = mgr(DRAWS).set_instance_profile(&alice(), "aaaaaaaa", "sp", "");
    assert!(
        matches!(&answer, Err(ManagerError::NoInstanceProfile(name)) if name == "sp"),
        "S7m5.5: the Strata profile is NoInstanceProfile for a llama.cpp instance, got {answer:?}"
    );
    assert_eq!(
        read(llama_dir().join("instances.ini")),
        record_before,
        "S7m5.5: the record is unchanged"
    );
}

/// S7m5.6 (guard, green today): the llama.cpp route of the server profile delete refuses a Strata
/// id, `NoServerProfile`, and Strata's file stays on disk.
pub(crate) fn s7m5_6_a_strata_id_through_the_llama_delete_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    let answer = mgr(DRAWS).delete_server_profile(&alice(), "llama.cpp", "srv");
    assert!(
        matches!(&answer, Err(ManagerError::NoServerProfile(name)) if name == "srv"),
        "S7m5.6: a Strata server profile is no llama.cpp profile, got {answer:?}"
    );
    assert!(
        strata_dir().join("server@srv.ini").exists(),
        "S7m5.6: Strata's server profile is not removed"
    );
}

/// S7m5.7 (failure): a Strata instance switched to a llama.cpp instance profile is
/// `NoInstanceProfile` (decision 6: a profile of another engine is refused), not `NoInstance`, and
/// nothing is written to either record.
pub(crate) fn s7m5_7_a_strata_instance_switched_to_a_llama_profile_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    let strata_before = read(strata_dir().join("instances.ini"));
    let answer = mgr(DRAWS).set_instance_profile(&alice(), "aaaaaaaa", "20000001", LLAMA_PROFILES);
    assert!(
        matches!(&answer, Err(ManagerError::NoInstanceProfile(name)) if name == "20000001"),
        "S7m5.7: the llama.cpp profile is NoInstanceProfile for a Strata instance, got {answer:?}"
    );
    assert_eq!(
        read(strata_dir().join("instances.ini")),
        strata_before,
        "S7m5.7: Strata's record is unchanged"
    );
    assert_eq!(
        read_or_empty(llama_dir().join("instances.ini")),
        "",
        "S7m5.7: llama.cpp's record is not written"
    );
}

/// S7m5.8: a Strata instance switched to another Strata profile lands in Strata's record
/// (`strata/instances.ini`), the control of S7m5.7.
pub(crate) fn s7m5_8_a_strata_instance_switched_to_a_strata_profile_lands_in_strata_record_phase() {
    let _root = fresh_root();
    seed_strata();
    std::fs::write(
        strata_dir().join("instance-profiles.ini"),
        STRATA_PROFILES_TWO,
    )
    .expect("Strata's instance profiles with sp2");
    mgr(DRAWS)
        .set_instance_profile(&alice(), "aaaaaaaa", "sp2", STRATA_PROFILES_TWO)
        .expect("S7m5.8: the switch to a Strata profile lands");
    let record = read(strata_dir().join("instances.ini"));
    assert!(
        section_body(&record, "aaaaaaaa").contains(&"InstanceProfile = sp2".to_string()),
        "S7m5.8: Strata's record names sp2, got {record:?}"
    );
    assert_eq!(
        read_or_empty(llama_dir().join("instances.ini")),
        "",
        "S7m5.8: llama.cpp's record stays absent"
    );
}

/// S7m5.9 (guard, green today): `InstanceProfiles` lists llama.cpp's profiles first, then Strata's.
pub(crate) fn s7m5_9_instance_profiles_list_llama_first_then_strata_phase() {
    let _root = fresh_root();
    seed_strata();
    let rows = mgr(DRAWS)
        .instance_profiles(&alice())
        .expect("S7m5.9: the list is answered");
    let at = |id: &str| rows.iter().position(|r| r.id == id);
    match (at("20000001"), at("sp")) {
        (Some(llama), Some(strata)) => assert!(
            llama < strata,
            "S7m5.9: llama.cpp's profile comes first, rows: {rows:?}"
        ),
        other => panic!("S7m5.9: both profiles are listed, got {other:?}"),
    }
}

// ── one id, two engines: a clash of ids is refused, in either direction ─────

/// S7m5.10 (failure, red): a copy of a llama.cpp profile to an id only Strata's pool holds is
/// `InstanceProfileExists`, nothing written (an id is taken in both engines).
pub(crate) fn s7m5_10_a_copy_of_a_llama_profile_onto_a_strata_id_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    let strata_before = read(strata_dir().join("instance-profiles.ini"));
    let llama_before = read(llama_dir().join("instance-profiles.ini"));
    let answer = mgr(DRAWS).copy_instance_profile(&alice(), "20000001", "sp");
    assert!(
        matches!(&answer, Err(ManagerError::InstanceProfileExists(_))),
        "S7m5.10: the id `sp` is taken in Strata's pool, got {answer:?}"
    );
    assert_eq!(
        read(strata_dir().join("instance-profiles.ini")),
        strata_before,
        "S7m5.10: Strata's pool is unchanged"
    );
    assert_eq!(
        read(llama_dir().join("instance-profiles.ini")),
        llama_before,
        "S7m5.10: llama.cpp's pool is unchanged"
    );
}

/// S7m5.11 (failure, red): a create with the named id `sp` of a llama.cpp server profile is
/// `InstanceProfileExists` while Strata's pool holds `sp`, nothing written.
pub(crate) fn s7m5_11_a_create_with_a_strata_id_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    std::fs::write(llama_dir().join("server@lab.ini"), "[Server]\n").expect("llama.cpp's server");
    let strata_before = read(strata_dir().join("instance-profiles.ini"));
    let llama_before = read(llama_dir().join("instance-profiles.ini"));
    let answer = mgr(DRAWS).create_instance_profile(&alice(), "sp", "lab");
    assert!(
        matches!(&answer, Err(ManagerError::InstanceProfileExists(_))),
        "S7m5.11: the id `sp` is taken in Strata's pool, got {answer:?}"
    );
    assert_eq!(
        read(strata_dir().join("instance-profiles.ini")),
        strata_before,
        "S7m5.11: Strata's pool is unchanged"
    );
    assert_eq!(
        read(llama_dir().join("instance-profiles.ini")),
        llama_before,
        "S7m5.11: llama.cpp's pool is unchanged"
    );
}

/// S7m5.12 (failure, red): the reverse of S7m5.11: a create of a Strata server profile with the
/// id `20000001`, which llama.cpp's pool holds, is `InstanceProfileExists`, nothing written.
pub(crate) fn s7m5_12_a_strata_create_onto_a_llama_id_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    let strata_before = read(strata_dir().join("instance-profiles.ini"));
    let llama_before = read(llama_dir().join("instance-profiles.ini"));
    let answer = mgr(DRAWS).create_instance_profile(&alice(), "20000001", "srv");
    assert!(
        matches!(&answer, Err(ManagerError::InstanceProfileExists(_))),
        "S7m5.12: the id `20000001` is taken in llama.cpp's pool, got {answer:?}"
    );
    assert_eq!(
        read(strata_dir().join("instance-profiles.ini")),
        strata_before,
        "S7m5.12: Strata's pool is unchanged"
    );
    assert_eq!(
        read(llama_dir().join("instance-profiles.ini")),
        llama_before,
        "S7m5.12: llama.cpp's pool is unchanged"
    );
}

/// S7m5.13 (failure, red): the reverse of S7m5.10: a copy of the Strata profile `sp` to the id
/// `20000001`, which llama.cpp's pool holds, is `InstanceProfileExists`, nothing written.
pub(crate) fn s7m5_13_a_copy_of_a_strata_profile_onto_a_llama_id_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    let strata_before = read(strata_dir().join("instance-profiles.ini"));
    let llama_before = read(llama_dir().join("instance-profiles.ini"));
    let answer = mgr(DRAWS).copy_instance_profile(&alice(), "sp", "20000001");
    assert!(
        matches!(&answer, Err(ManagerError::InstanceProfileExists(_))),
        "S7m5.13: the id `20000001` is taken in llama.cpp's pool, got {answer:?}"
    );
    assert_eq!(
        read(strata_dir().join("instance-profiles.ini")),
        strata_before,
        "S7m5.13: Strata's pool is unchanged"
    );
    assert_eq!(
        read(llama_dir().join("instance-profiles.ini")),
        llama_before,
        "S7m5.13: llama.cpp's pool is unchanged"
    );
}

// ── decision 4: the answer names the Strata instance that runs the profile ───

/// S7m5.14 (red): a server switch of a Strata profile that its active Strata instance runs
/// answers `Affected.running` naming that instance (`aaaaaaaa`).
pub(crate) fn s7m5_14_a_strata_server_switch_names_the_active_instance_phase() {
    let _root = fresh_root();
    seed_strata();
    std::fs::write(strata_dir().join("server@srv2.ini"), "[Server]\n")
        .expect("Strata's second server");
    let affected = mgr_active(DRAWS, &["aaaaaaaa"])
        .set_instance_profile_server(&alice(), "sp", "srv2")
        .expect("S7m5.14: the switch lands");
    assert!(
        affected.running.contains(&"aaaaaaaa".to_string()),
        "S7m5.14: the active Strata instance is named, got {:?}",
        affected.running
    );
}

/// S7m5.15 (red): an instance switched to another Strata profile, while it is active, answers
/// `Affected.running` naming itself.
pub(crate) fn s7m5_15_a_strata_instance_switch_names_the_active_instance_phase() {
    let _root = fresh_root();
    seed_strata();
    std::fs::write(
        strata_dir().join("instance-profiles.ini"),
        STRATA_PROFILES_TWO,
    )
    .expect("Strata's instance profiles with sp2");
    let affected = mgr_active(DRAWS, &["aaaaaaaa"])
        .set_instance_profile(&alice(), "aaaaaaaa", "sp2", STRATA_PROFILES_TWO)
        .expect("S7m5.15: the switch lands");
    assert!(
        affected.running.contains(&"aaaaaaaa".to_string()),
        "S7m5.15: the active Strata instance is named, got {:?}",
        affected.running
    );
}

// ── positives: the writes land in the right pool ─────────────────────────────

/// S7m5.16 (red): a server switch of a Strata profile to another Strata server profile lands in
/// Strata's pool, and llama.cpp's pool is untouched.
pub(crate) fn s7m5_16_a_strata_server_switch_lands_in_strata_pool_phase() {
    let _root = fresh_root();
    seed_strata();
    std::fs::write(strata_dir().join("server@srv2.ini"), "[Server]\n")
        .expect("Strata's second server");
    mgr(DRAWS)
        .set_instance_profile_server(&alice(), "sp", "srv2")
        .expect("S7m5.16: the switch lands");
    let body = section_body(&read(strata_dir().join("instance-profiles.ini")), "sp");
    assert!(
        body.contains(&"ServerProfile = srv2".to_string()),
        "S7m5.16: Strata's `sp` runs srv2, got {body:?}"
    );
    assert_eq!(
        read_or_empty(llama_dir().join("instance-profiles.ini")),
        LLAMA_PROFILES,
        "S7m5.16: llama.cpp's pool is untouched"
    );
}

/// S7m5.17 (red): deleting an unused Strata profile removes its section and its entry sections
/// from Strata's pool, and llama.cpp's pool is byte-unchanged.
pub(crate) fn s7m5_17_a_delete_of_an_unused_strata_profile_removes_its_sections_phase() {
    let _root = fresh_root();
    seed_strata();
    std::fs::write(
        strata_dir().join("instance-profiles.ini"),
        STRATA_PROFILES_SPARE,
    )
    .expect("Strata's instance profiles with spare");
    mgr(DRAWS)
        .delete_instance_profile(&alice(), "spare")
        .expect("S7m5.17: the delete lands");
    let pool = read(strata_dir().join("instance-profiles.ini"));
    assert!(
        !has_section(&pool, "spare"),
        "S7m5.17: `spare` is removed, got {pool:?}"
    );
    assert!(
        !has_section(&pool, "spare/swift-27b"),
        "S7m5.17: its entry section is removed, got {pool:?}"
    );
    assert!(has_section(&pool, "sp"), "S7m5.17: the other profile stays");
    assert_eq!(
        read_or_empty(llama_dir().join("instance-profiles.ini")),
        LLAMA_PROFILES,
        "S7m5.17: llama.cpp's pool is byte-unchanged"
    );
}

// ── the name verb follows the engine of the profile (node defect 2026-12-17) ──

/// Strata's pool for the name phases: two profiles, ids as the manager draws them.
const STRATA_NAMED: &str =
    "[0da7b698]\nServerProfile = srv\n\n[0da7b699]\nServerProfile = srv\nName = Taken\n";
const NAME: &str = "swift-qwen4-35b-a3b-Q8_K_XL";

fn seed_named() {
    std::fs::write(strata_dir().join("instance-profiles.ini"), STRATA_NAMED)
        .expect("Strata's instance profiles");
    install_strata();
}

/// S7m5.18: a Strata instance profile is renamed in Strata's pool, llama.cpp's pool untouched.
pub(crate) fn s7m5_18_a_rename_of_a_strata_profile_lands_in_strata_pool_phase() {
    let _root = fresh_root();
    seed_named();
    let llama_before = read(llama_dir().join("instance-profiles.ini"));
    let answer = mgr(DRAWS).set_instance_profile_name(&alice(), "0da7b698", NAME);
    assert!(answer.is_ok(), "S7m5.18: the rename lands, got {answer:?}");
    let strata = read(strata_dir().join("instance-profiles.ini"));
    assert!(
        section_body(&strata, "0da7b698").contains(&format!("Name = {NAME}")),
        "S7m5.18: the Name line is in Strata's section, got {strata:?}"
    );
    assert_eq!(
        section_body(&strata, "0da7b699"),
        section_body(STRATA_NAMED, "0da7b699"),
        "S7m5.18: the other Strata profile is unchanged"
    );
    assert_eq!(
        read(llama_dir().join("instance-profiles.ini")),
        llama_before,
        "S7m5.18: llama.cpp's pool is unchanged"
    );
}

/// S7m5.19 (failure): a name another Strata profile holds is refused (`profile-name-taken`,
/// compared without letter case), nothing written. The rule is per pool, as the model profile
/// name verb's is per `models.ini`.
pub(crate) fn s7m5_19_a_strata_rename_to_a_taken_name_is_refused_phase() {
    let _root = fresh_root();
    seed_named();
    let before = read(strata_dir().join("instance-profiles.ini"));
    let answer = mgr(DRAWS).set_instance_profile_name(&alice(), "0da7b698", "taken");
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r)) if r.key == "profile-name-taken"),
        "S7m5.19: a taken name is profile-name-taken, got {answer:?}"
    );
    assert_eq!(
        read(strata_dir().join("instance-profiles.ini")),
        before,
        "S7m5.19: nothing written"
    );
}

/// S7m5.20: the name rule is judged per pool: a name a llama.cpp instance profile holds is free
/// in Strata's pool (assumed from the model profile name verb, which judges its own engine's file).
pub(crate) fn s7m5_20_a_strata_rename_may_repeat_a_llama_name_phase() {
    let _root = fresh_root();
    seed_named();
    std::fs::write(
        llama_dir().join("instance-profiles.ini"),
        "[20000001]\nServerProfile = lab\nName = Shared\n",
    )
    .expect("llama.cpp's instance profiles");
    let answer = mgr(DRAWS).set_instance_profile_name(&alice(), "0da7b698", "Shared");
    assert!(
        answer.is_ok(),
        "S7m5.20: the name is free here, got {answer:?}"
    );
}

/// S7m5.21 (guard): a llama.cpp profile's rename is unchanged and leaves Strata's pool alone.
pub(crate) fn s7m5_21_a_rename_of_a_llama_profile_stays_in_llama_pool_phase() {
    let _root = fresh_root();
    seed_named();
    let strata_before = read(strata_dir().join("instance-profiles.ini"));
    let answer = mgr(DRAWS).set_instance_profile_name(&alice(), "20000001", NAME);
    assert!(answer.is_ok(), "S7m5.21: the rename lands, got {answer:?}");
    let llama = read(llama_dir().join("instance-profiles.ini"));
    assert!(
        section_body(&llama, "20000001").contains(&format!("Name = {NAME}")),
        "S7m5.21: the Name line is in llama.cpp's section, got {llama:?}"
    );
    assert_eq!(
        read(strata_dir().join("instance-profiles.ini")),
        strata_before,
        "S7m5.21: Strata's pool is unchanged"
    );
}

/// S7m5.22 (guard): an id neither pool holds is `NoInstanceProfile` naming it.
pub(crate) fn s7m5_22_a_rename_of_an_unknown_profile_is_refused_phase() {
    let _root = fresh_root();
    seed_named();
    let answer = mgr(DRAWS).set_instance_profile_name(&alice(), "deadbeef", NAME);
    assert!(
        matches!(&answer, Err(ManagerError::NoInstanceProfile(id)) if id == "deadbeef"),
        "S7m5.22: an unknown id is NoInstanceProfile, got {answer:?}"
    );
}
