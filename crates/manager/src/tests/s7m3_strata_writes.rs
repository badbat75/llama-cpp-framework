//! S7m3 of the Strata engine (ARCHITECTURE.md, "Strata as the second engine", (8) decisions 3, 4
//! and 9): the manager's file writes of Strata's folder. `WriteFile` and `WriteFileIf` take
//! `strata/server@<id>.ini` and `strata/models.ini`, judged by S5's checks; `strata/instances.ini`
//! and `strata/model-tags.ini` stay read-only; a pool save prunes Strata's tags; the answer of a
//! compare-and-swap names the active Strata instances the write touched. Every phase redirects the
//! data root, so each runs through `isolated` (the `#[test]`s of `mod.rs`). The pipe and the D-Bus
//! phases of the same rules are in `pipe_client.rs` and `dbus_client.rs`.
//!
//! Not pinned here (ARCHITECTURE.md (8) decision 9): the `not-on-this-os` refusal of a `strata/`
//! write. `paths::strata_install_dir()` is `Some` under the data-root redirect and on Linux without
//! it (`/opt/strata`), so the `None` branch cannot be reached by a Linux test.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Affected, Caller, Manager, ManagerError, Requester, UnitState};
use pai_core::engine::Engine;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The bff's account: the caller that vouches for the member `alice`.
const BFF: &str = ":1.9";
/// Strata's instance of the fixtures: it runs the instance profile `sp`, whose Shadow runs `swift`.
const STRATA_RUNNING: &str = "5a7a0001";

/// Strata's model pool as the fixtures seed it, and the same pool with one temperature changed.
const POOL: &str = "[swift]\ndisplay-name = Swift\ntemperature = 0.7\n";
const POOL_WARMER: &str = "[swift]\ndisplay-name = Swift\ntemperature = 0.9\n";
/// Strata's instance profile pool: `sp` serves `srv`, and its Shadow `swift-27b` is on.
const INSTANCE_PROFILES: &str = "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\n";
/// Strata's record: one instance running `sp`.
const RECORD: &str =
    "[5a7a0001]\nInstanceProfile = sp\nPort = 23620\nBind = localhost\nEngine = strata\n";
/// Strata's server profile `srv`, held with the name `Swift`.
const SERVER: &str = "[Server]\nName = Swift\nBackend = hip\nParallel = 2\n";

/// A fresh data root: the guard keeps the temp dir alive for the phase. Both engines' folders exist
/// under it, as the install leaves them.
fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::engine_config_dir()).expect("llama.cpp's folder");
    std::fs::create_dir_all(strata_dir()).expect("Strata's folder");
    dir
}

fn strata_dir() -> std::path::PathBuf {
    crate::paths::engine_config_dir_of(Engine::Strata)
}

fn llama_dir() -> std::path::PathBuf {
    crate::paths::engine_config_dir()
}

/// An installed Strata backend: its `bin/strata` under the install root (S6's fixture shape).
fn install_backend(backend: &str) {
    let install = crate::paths::strata_install_dir().expect("the redirect gives an install root");
    let bin = install.join(backend).join("bin");
    std::fs::create_dir_all(&bin).expect("bin folder");
    std::fs::write(bin.join("strata"), "").expect("bin/strata");
}

/// Strata's fixture: the pool, the instance profiles, the record, the server profile `srv`, and
/// the hip backend installed.
fn seed_strata() {
    std::fs::write(strata_dir().join("models.ini"), POOL).expect("Strata's pool");
    std::fs::write(
        strata_dir().join("instance-profiles.ini"),
        INSTANCE_PROFILES,
    )
    .expect("Strata's instance profiles");
    std::fs::write(strata_dir().join("instances.ini"), RECORD).expect("Strata's record");
    std::fs::write(strata_dir().join("server@srv.ini"), SERVER).expect("Strata's server profile");
    install_backend("hip");
    // SD3: the instance launched once, with inputs that are not today's, so a save judged by the
    // drift read finds `applied` and a digest that differs.
    let applied = crate::manager::service::applied_file(STRATA_RUNNING).expect("a valid id");
    std::fs::create_dir_all(applied.parent().expect("a parent")).expect("state folder");
    std::fs::write(
        applied,
        crate::manager::service::applied_text(&"0".repeat(64), "127.0.0.1", "23620"),
    )
    .expect("applied");
}

/// The manager whose service answers `service` for every unit, the bff's account, with the
/// member `alice` as the principal of every call.
fn mgr_with(service: FakeService) -> Mgr {
    Manager::new(
        service,
        FakeAuthority::new(true).bff(&Caller(BFF.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
}

/// A service whose units are all stopped except `STRATA_RUNNING`, which is active.
fn serving() -> FakeService {
    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    service.running = vec![STRATA_RUNNING.to_string()];
    service
}

fn mgr() -> Mgr {
    mgr_with(FakeService::new())
}

/// The caller of every call here: the bff, vouching for the member `alice`.
fn alice() -> Requester {
    Requester {
        caller: Caller(BFF.into()),
        principal: Some(crate::manager::service::Principal("alice".into())),
    }
}

fn refused_key<T: std::fmt::Debug>(answer: &Result<T, ManagerError>, key: &str) -> bool {
    matches!(answer, Err(ManagerError::Invalid(r)) if r.key == key)
}

// ── decision 3: the names the writes take ───────────────────────────────────

/// S7m3.1: a save of `strata/models.ini` that changes one temperature lands in Strata's pool, and
/// llama.cpp's `models.ini` is not touched.
pub(crate) fn s7m3_1_a_strata_pool_save_lands_in_strata_folder_phase() {
    let _root = fresh_root();
    seed_strata();
    let llama = "[20000001]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n";
    std::fs::write(llama_dir().join("models.ini"), llama).expect("llama.cpp's pool");
    let answer = mgr().write_file(&alice(), "strata/models.ini", POOL_WARMER, false);
    assert_eq!(
        answer,
        Ok(()),
        "S7m3.1: a pool save changing one temperature lands"
    );
    assert_eq!(
        std::fs::read_to_string(strata_dir().join("models.ini")).expect("Strata's pool"),
        POOL_WARMER,
        "S7m3.1: the save is in Strata's pool"
    );
    assert_eq!(
        std::fs::read_to_string(llama_dir().join("models.ini")).expect("llama.cpp's pool"),
        llama,
        "S7m3.1: llama.cpp's pool is untouched"
    );
}

/// S7m3.2 (failure): `strata/instances.ini` and `strata/model-tags.ini` are read-only: a write of
/// either is refused `BadFileName` and nothing is written. The save of the pool (S7m3.1) runs
/// first as the positive control, so the refusal is not the answer of a manager that refuses
/// every `strata/` name.
pub(crate) fn s7m3_2_strata_record_and_tags_stay_read_only_phase() {
    let _root = fresh_root();
    seed_strata();
    let m = mgr();
    assert_eq!(
        m.write_file(&alice(), "strata/models.ini", POOL_WARMER, false),
        Ok(()),
        "S7m3.2 control: the pool save lands, so the refusals below are the names' own"
    );
    for name in ["strata/instances.ini", "strata/model-tags.ini"] {
        assert_eq!(
            m.write_file(&alice(), name, "[x]\n", false),
            Err(ManagerError::BadFileName),
            "S7m3.2: `{name}` is read-only, so a write is refused BadFileName"
        );
        assert_eq!(
            m.write_file_if(&alice(), name, "[x]\n", ""),
            Err(ManagerError::BadFileName),
            "S7m3.2: `{name}` is read-only under the compare-and-swap too"
        );
    }
    assert_eq!(
        std::fs::read_to_string(strata_dir().join("instances.ini")).expect("Strata's record"),
        RECORD,
        "S7m3.2: the record is unchanged"
    );
}

// ── decision 4: the checks of a Strata server file ──────────────────────────

/// S7m3.3: a save of `strata/server@srv.ini` lands and keeps the name the file holds: the save
/// never renames (`keep_held_names`).
pub(crate) fn s7m3_3_a_strata_server_save_lands_and_keeps_its_name_phase() {
    let _root = fresh_root();
    seed_strata();
    let renamed = "[Server]\nName = Other\nBackend = hip\nParallel = 4\n";
    let answer = mgr().write_file(&alice(), "strata/server@srv.ini", renamed, false);
    assert_eq!(answer, Ok(()), "S7m3.3: a valid server save lands");
    let held = std::fs::read_to_string(strata_dir().join("server@srv.ini"))
        .expect("Strata's server profile");
    assert!(
        held.contains("Parallel = 4") && held.contains("Name = Swift") && !held.contains("Other"),
        "S7m3.3: the save changes Parallel and keeps the held name, file: {held:?}"
    );
}

/// S7m3.4 (failure): a Strata server save naming a backend the node lacks (`cuda`, with only hip
/// installed) is refused `strata-backend-not-installed` and nothing is written.
pub(crate) fn s7m3_4_a_strata_server_save_of_an_absent_backend_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    let cuda = "[Server]\nName = Swift\nBackend = cuda\n";
    let answer = mgr().write_file(&alice(), "strata/server@srv.ini", cuda, false);
    assert!(
        refused_key(&answer, "strata-backend-not-installed"),
        "S7m3.4: a backend not installed is refused, got {answer:?}"
    );
    assert_eq!(
        std::fs::read_to_string(strata_dir().join("server@srv.ini"))
            .expect("Strata's server profile"),
        SERVER,
        "S7m3.4: nothing is written"
    );
}

// ── decision 4: the checks of a Strata pool save ────────────────────────────

/// S7m3.5 (failure): a pool save that drops a section is refused `strata-pool-sections`, and the
/// pool is unchanged.
pub(crate) fn s7m3_5_a_pool_save_that_drops_a_section_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    std::fs::write(
        strata_dir().join("models.ini"),
        format!("{POOL}\n[gone]\ndisplay-name = Gone\n"),
    )
    .expect("Strata's pool with two sections");
    let before = std::fs::read_to_string(strata_dir().join("models.ini")).expect("pool");
    let answer = mgr().write_file(&alice(), "strata/models.ini", POOL_WARMER, false);
    assert!(
        refused_key(&answer, "strata-pool-sections"),
        "S7m3.5: a section dropped by a save is refused, got {answer:?}"
    );
    assert_eq!(
        std::fs::read_to_string(strata_dir().join("models.ini")).expect("pool"),
        before,
        "S7m3.5: nothing is written"
    );
}

/// S7m3.6 (failure): a pool save whose temperature is out of range is refused
/// `strata-sampling-out-of-range`, so the pool's per-key checks run on the write.
pub(crate) fn s7m3_6_a_pool_save_with_a_value_out_of_range_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    let hot = "[swift]\ndisplay-name = Swift\ntemperature = -1\n";
    let answer = mgr().write_file(&alice(), "strata/models.ini", hot, false);
    assert!(
        refused_key(&answer, "strata-sampling-out-of-range"),
        "S7m3.6: a temperature below zero is refused, got {answer:?}"
    );
    assert_eq!(
        std::fs::read_to_string(strata_dir().join("models.ini")).expect("pool"),
        POOL,
        "S7m3.6: nothing is written"
    );
}

// ── the compare and swap and the answer ─────────────────────────────────────

/// S7m3.7 (failure): a `WriteFileIf` of `strata/models.ini` whose expected text is stale is
/// `Changed`, and nothing is written.
pub(crate) fn s7m3_7_a_stale_compare_and_swap_of_a_strata_pool_is_changed_phase() {
    let _root = fresh_root();
    seed_strata();
    let answer = mgr().write_file_if(&alice(), "strata/models.ini", POOL_WARMER, "[swift]\n");
    assert_eq!(
        answer,
        Err(ManagerError::Changed),
        "S7m3.7: the expected text is not the file's, so the write is Changed"
    );
    assert_eq!(
        std::fs::read_to_string(strata_dir().join("models.ini")).expect("pool"),
        POOL,
        "S7m3.7: nothing is written"
    );
}

/// S7m3.8: a fresh `WriteFileIf` of Strata's pool lands and answers `running`: the active Strata
/// instance whose Shadow runs the changed section; no `notConverged` (Strata has no fit check).
pub(crate) fn s7m3_8_a_strata_pool_save_answers_the_active_instance_it_touched_phase() {
    let _root = fresh_root();
    seed_strata();
    let answer: Result<Affected, ManagerError> =
        mgr_with(serving()).write_file_if(&alice(), "strata/models.ini", POOL_WARMER, POOL);
    let affected = answer.expect("S7m3.8: the save of the pool lands");
    assert_eq!(
        affected.running,
        vec![STRATA_RUNNING.to_string()],
        "S7m3.8: the active Strata instance serving an on Shadow of the changed section is listed"
    );
    assert!(
        affected.not_converged.is_empty(),
        "S7m3.8: Strata has no fit check, so nothing is not converged: {:?}",
        affected.not_converged
    );
}

/// S7m3.9: the same pool save with the Strata unit stopped answers no `running` row: the rule
/// lists the ACTIVE instances only.
pub(crate) fn s7m3_9_a_stopped_strata_instance_is_not_listed_as_running_phase() {
    let _root = fresh_root();
    seed_strata();
    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    let m = mgr_with(service);
    // The positive control: the same save with the unit running lists it (S7m3.8).
    let active = mgr_with(serving())
        .write_file_if(&alice(), "strata/models.ini", POOL_WARMER, POOL)
        .expect("S7m3.9 control: the save lands with the unit running");
    assert_eq!(
        active.running,
        vec![STRATA_RUNNING.to_string()],
        "S7m3.9 control"
    );
    let stopped = m
        .write_file_if(&alice(), "strata/models.ini", POOL, POOL_WARMER)
        .expect("S7m3.9: the save lands with the unit stopped");
    assert!(
        stopped.running.is_empty(),
        "S7m3.9: a stopped instance is not running, got {:?}",
        stopped.running
    );
}

// ── decision 4: the tags prune ──────────────────────────────────────────────

/// S7m3.10: a Strata pool save prunes the tags of Strata's ids that its pool no longer names: a
/// stale `ghost` is dropped from `strata/model-tags.ini`, `swift`'s tag stays, and llama.cpp's
/// record is not touched.
pub(crate) fn s7m3_10_a_strata_pool_save_prunes_strata_tags_only_phase() {
    let _root = fresh_root();
    seed_strata();
    std::fs::write(
        strata_dir().join("model-tags.ini"),
        "[ghost]\nTags = stale\n\n[swift]\nTags = coding\n",
    )
    .expect("Strata's tags");
    let llama_tags = "[ghost]\nTags = llama\n";
    std::fs::write(llama_dir().join("model-tags.ini"), llama_tags).expect("llama.cpp's tags");
    mgr()
        .write_file(&alice(), "strata/models.ini", POOL_WARMER, false)
        .expect("S7m3.10: the pool save lands");
    let tags = std::fs::read_to_string(strata_dir().join("model-tags.ini")).expect("Strata's tags");
    assert!(
        !tags.contains("ghost") && tags.contains("[swift]"),
        "S7m3.10: the ghost's tag is pruned and swift's kept, tags: {tags:?}"
    );
    assert_eq!(
        std::fs::read_to_string(llama_dir().join("model-tags.ini")).expect("llama.cpp's tags"),
        llama_tags,
        "S7m3.10: llama.cpp's tags are not pruned by Strata's save"
    );
}

// ── decision 9 follow-up: an unreadable Strata record does not fail the list ─

/// S7m3.11: `ServerProfiles` still lists Strata's `srv` when Strata's record cannot be read, as
/// llama.cpp's `server_profiles` reads its record (`unwrap_or_default`, ARCHITECTURE.md (8) table
/// of `ServerProfiles`: an unreadable file lists, never fails the list). The row then names no
/// instance, and the delete guard, which reads the record with `read_record`, still answers `Io`.
/// The control: with the record readable, the row names `5a7a0001`. Day-one guard, green today.
pub(crate) fn s7m3_11_an_unreadable_strata_record_still_lists_the_profile_phase() {
    let _root = fresh_root();
    seed_strata();
    let m = mgr();
    let row_of = |rows: &[pai_core::client::ServerProfileInfo]| {
        rows.iter()
            .find(|r| r.id == "srv")
            .cloned()
            .unwrap_or_else(|| panic!("S7m3.11: `srv` is listed, rows: {rows:?}"))
    };
    assert_eq!(
        row_of(&m.server_profiles()).instance.as_deref(),
        Some(STRATA_RUNNING),
        "S7m3.11 control: a readable record names the instance"
    );
    std::fs::remove_file(strata_dir().join("instances.ini")).expect("remove the record");
    std::fs::create_dir_all(strata_dir().join("instances.ini")).expect("a folder in its place");
    let row = row_of(&m.server_profiles());
    assert_eq!(
        (row.engine.as_str(), row.instance),
        ("strata", None),
        "S7m3.11: the unreadable record lists the profile with no instance"
    );
}

/// The bff's own call with no principal: the right is asked of the caller alone (polkit's
/// `tune` or `configure`), the form a refused caller of the right sends.
fn bff_alone() -> Requester {
    Requester {
        caller: Caller(BFF.into()),
        principal: None,
    }
}

/// A manager whose authority refuses every caller, the bff's account included.
fn mgr_denying() -> Mgr {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(false).bff(&Caller(BFF.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
}

/// S7m3.12 (failure, review of S7m3): a pool save while Strata's record cannot be read is refused
/// `Io` and writes nothing. The control: the same save with the record readable lands first.
pub(crate) fn s7m3_12_a_pool_save_is_refused_while_strata_record_is_unreadable_phase() {
    let _root = fresh_root();
    seed_strata();
    let m = mgr();
    assert_eq!(
        m.write_file_if(&alice(), "strata/models.ini", POOL_WARMER, POOL)
            .map(|_| ()),
        Ok(()),
        "S7m3.12 control: with the record readable the save lands"
    );
    std::fs::remove_file(strata_dir().join("instances.ini")).expect("remove the record");
    std::fs::create_dir_all(strata_dir().join("instances.ini")).expect("a folder in its place");
    let answer = m.write_file_if(&alice(), "strata/models.ini", POOL, POOL_WARMER);
    assert!(
        matches!(answer, Err(ManagerError::Io(_))),
        "S7m3.12: a record that cannot be read refuses the save, got {answer:?}"
    );
    assert_eq!(
        std::fs::read_to_string(strata_dir().join("models.ini")).expect("pool"),
        POOL_WARMER,
        "S7m3.12: nothing is written past the failed read"
    );
}

/// S7m3.13 (failure, review of S7m3): a Strata server save carrying `OpencodeApiKey` is refused
/// `server-unknown-key` and writes nothing, so no held secret is lost. The control: a valid save
/// lands first.
pub(crate) fn s7m3_13_a_strata_server_save_with_an_api_key_is_refused_phase() {
    let _root = fresh_root();
    seed_strata();
    let m = mgr();
    let valid = "[Server]\nName = Swift\nBackend = hip\nParallel = 4\n";
    assert_eq!(
        m.write_file(&alice(), "strata/server@srv.ini", valid, false),
        Ok(()),
        "S7m3.13 control: a valid server save lands"
    );
    let before = std::fs::read_to_string(strata_dir().join("server@srv.ini")).expect("profile");
    let with_key = "[Server]\nName = Swift\nBackend = hip\nOpencodeApiKey = x\n";
    let answer = m.write_file(&alice(), "strata/server@srv.ini", with_key, false);
    assert!(
        refused_key(&answer, "server-unknown-key"),
        "S7m3.13: a key Strata's server profile does not name is refused, got {answer:?}"
    );
    assert_eq!(
        std::fs::read_to_string(strata_dir().join("server@srv.ini")).expect("profile"),
        before,
        "S7m3.13: nothing is written"
    );
}

/// S7m3.14 (failure, review of S7m3): a Strata pool save is judged by the `tune` right: refused
/// `NotAuthorized` with nothing written when the authority refuses, and asked as `Tune` when it
/// allows.
pub(crate) fn s7m3_14_a_strata_pool_save_is_judged_by_tune_phase() {
    let _root = fresh_root();
    seed_strata();
    let refused = mgr_denying().write_file(&bff_alone(), "strata/models.ini", POOL_WARMER, false);
    assert_eq!(
        refused,
        Err(ManagerError::NotAuthorized),
        "S7m3.14: a caller without the right is refused"
    );
    assert_eq!(
        std::fs::read_to_string(strata_dir().join("models.ini")).expect("pool"),
        POOL,
        "S7m3.14: nothing is written"
    );
    let m = mgr();
    m.write_file(&bff_alone(), "strata/models.ini", POOL_WARMER, false)
        .expect("S7m3.14 control: the allowed save lands");
    let asked = m.authority().asked.lock().unwrap().clone();
    assert!(
        asked
            .iter()
            .any(|(_, action)| *action == crate::manager::service::Action::Tune),
        "S7m3.14: the pool save asks the tune right, asked: {asked:?}"
    );
}

/// S7m3.15 (failure, review of S7m3): a Strata server save is judged by the `configure` right:
/// refused `NotAuthorized` with nothing written when the authority refuses, and asked as
/// `Configure` when it allows.
pub(crate) fn s7m3_15_a_strata_server_save_is_judged_by_configure_phase() {
    let _root = fresh_root();
    seed_strata();
    let changed = "[Server]\nName = Swift\nBackend = hip\nParallel = 4\n";
    let refused = mgr_denying().write_file(&bff_alone(), "strata/server@srv.ini", changed, false);
    assert_eq!(
        refused,
        Err(ManagerError::NotAuthorized),
        "S7m3.15: a caller without the right is refused"
    );
    assert_eq!(
        std::fs::read_to_string(strata_dir().join("server@srv.ini")).expect("profile"),
        SERVER,
        "S7m3.15: nothing is written"
    );
    let m = mgr();
    m.write_file(&bff_alone(), "strata/server@srv.ini", changed, false)
        .expect("S7m3.15 control: the allowed save lands");
    let asked = m.authority().asked.lock().unwrap().clone();
    assert!(
        asked
            .iter()
            .any(|(_, action)| *action == crate::manager::service::Action::Configure),
        "S7m3.15: the server save asks the configure right, asked: {asked:?}"
    );
}

/// S7m3.16 (failure, review of S7m3): a `strata/server@<name>.ini` whose id is not a valid instance
/// id (a path, an upper-case letter) is `BadFileName`, and no file is written beside Strata's
/// folder or in it. The control: the valid name lands.
pub(crate) fn s7m3_16_a_strata_server_name_outside_the_literal_form_is_bad_file_name_phase() {
    let _root = fresh_root();
    seed_strata();
    let m = mgr();
    assert_eq!(
        m.write_file(&alice(), "strata/server@srv.ini", SERVER, false),
        Ok(()),
        "S7m3.16 control: the valid name lands"
    );
    for name in ["strata/server@../x.ini", "strata/server@Bad.ini"] {
        assert_eq!(
            m.write_file(&alice(), name, SERVER, false),
            Err(ManagerError::BadFileName),
            "S7m3.16: `{name}` names no server profile, so it is refused BadFileName"
        );
    }
    assert!(
        !strata_dir().join("..").join("x.ini").exists(),
        "S7m3.16: nothing is written beside Strata's folder"
    );
    assert!(
        !strata_dir().join("server@Bad.ini").exists(),
        "S7m3.16: no file is written for the upper-case name"
    );
}

/// S7m3.17 (review of S7m3): a Strata server profile save answers `running` with the active
/// Strata instance that runs it: the instance's profile `sp` serves `srv`.
pub(crate) fn s7m3_17_a_server_profile_save_answers_the_instance_that_runs_it_phase() {
    let _root = fresh_root();
    seed_strata();
    let changed = "[Server]\nName = Swift\nBackend = hip\nParallel = 4\n";
    let affected = mgr_with(serving())
        .write_file_if(&alice(), "strata/server@srv.ini", changed, SERVER)
        .expect("S7m3.17: the save lands");
    assert_eq!(
        affected.running,
        vec![STRATA_RUNNING.to_string()],
        "S7m3.17: the active instance running `srv` is listed"
    );
}
