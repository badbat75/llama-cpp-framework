//! S7m4 of the Strata engine (ARCHITECTURE.md, "Strata as the second engine", (8) decisions 1, 5
//! and 9): the model profile verbs over Strata's pool. `CreateModelProfileInEngine[As]` creates
//! from nothing in the named engine; rename, tags and delete find a Strata profile by the lookup
//! (`model_profile_engine`) and write Strata's files; a delete is refused while a Strata Shadow
//! names the profile; a delete with files and the linked files answer nothing for a Strata id.
//! Every phase redirects the data root, so each runs through `isolated` (the `#[test]`s of
//! `mod.rs`). The wire of the create is pinned in `pipe_tests.rs`, `pipe_client.rs` and
//! `dbus_client.rs`.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, ManagerError, Principal, Requester};
use pai_core::engine::Engine;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The bff's account: the caller that vouches for the member `alice`.
const BFF: &str = ":1.9";

/// Strata's model pool: one profile `swift`.
const POOL: &str = "[swift]\ndisplay-name = Swift\ntemperature = 0.7\n";
/// Strata's instance profiles: `sp` serves `srv`, and its Shadow `swift-27b` is a copy of `swift`.
const SHADOWED: &str = "[sp]\nServerProfile = srv\n\n[sp/swift-27b]\nsame-as = swift\n";
/// Strata's tag record: `swift` and `gone` both carry a tag.
const TAGS: &str = "[swift]\nTags = coding\n[gone]\nTags = old\n";
/// llama.cpp's pool: one profile `20000001`, which no Strata verb may touch.
const LLAMA_POOL: &str = "[20000001]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n";
/// The id the one draw of these phases hands out: free in both engines' pools.
const FREE: [u8; 4] = [0x11, 0xaa, 0x22, 0xbb];
const FREE_ID: &str = "11aa22bb";
const DRAWS: &[[u8; 4]] = &[FREE];

/// A fresh data root: the guard keeps the temp dir alive for the phase. Both engines' folders
/// exist under it, and llama.cpp's pool holds `LLAMA_POOL`.
fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(llama_dir()).expect("llama.cpp's folder");
    std::fs::create_dir_all(strata_dir()).expect("Strata's folder");
    std::fs::write(llama_dir().join("models.ini"), LLAMA_POOL).expect("llama.cpp's pool");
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

/// Strata's pool, its instance profiles and its tags, as the phase names them.
fn seed_strata(pool: &str, instance_profiles: &str) {
    std::fs::write(strata_dir().join("models.ini"), pool).expect("Strata's pool");
    std::fs::write(
        strata_dir().join("instance-profiles.ini"),
        instance_profiles,
    )
    .expect("Strata's instance profiles");
    std::fs::write(strata_dir().join("model-tags.ini"), TAGS).expect("Strata's tags");
    install_strata();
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

fn refused_key<T: std::fmt::Debug>(answer: &Result<T, ManagerError>, key: &str) -> bool {
    matches!(answer, Err(ManagerError::Invalid(r)) if r.key == key)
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
    std::fs::read_to_string(path).expect("a file the phase wrote")
}

/// SH2a review 3: a Strata create naming `shape = hy4` and `spec` is refused `strata-shape-key`
/// and writes nothing.
pub(crate) fn sh2a_r3_a_hy4_create_with_spec_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    let before = read(strata_dir().join("models.ini"));
    let values = [("shape", "hy4"), ("spec", "3")].map(|(k, v)| (k.to_string(), v.to_string()));
    let answer = mgr(DRAWS).create_model_profile_in_engine(&alice(), "strata", "Fast", "", &values);
    assert!(
        refused_key(&answer, "strata-shape-key"),
        "SH2a r3: spec on hy4 is refused, got {answer:?}"
    );
    assert_eq!(read(strata_dir().join("models.ini")), before);
}

// ── decision 5: the create from nothing, in the named engine ────────────────

/// S7m4.1: a create with `strata` on a node with Strata installed writes `[<id>]` with the name
/// only, in Strata's pool, and llama.cpp's pool is untouched.
pub(crate) fn s7m4_1_a_strata_create_writes_its_section_in_strata_pool_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    let id = mgr(DRAWS)
        .create_model_profile_in_engine(&alice(), "strata", "Fast", "", &[])
        .expect("S7m4.1: the create lands");
    assert_eq!(id, FREE_ID, "S7m4.1: the drawn id answers");
    let body = section_body(&read(strata_dir().join("models.ini")), FREE_ID);
    assert_eq!(
        body,
        vec!["display-name = Fast".to_string()],
        "S7m4.1: the new section holds the display name only"
    );
    assert_eq!(
        read(llama_dir().join("models.ini")),
        LLAMA_POOL,
        "S7m4.1: llama.cpp's pool is untouched"
    );
}

/// S7m4.2 (failure): a create whose `from` is a llama.cpp profile is refused
/// `no-model-profile-named` (the clone must be a Strata profile), and nothing is written.
pub(crate) fn s7m4_2_a_strata_create_cloning_a_llama_profile_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    let before = read(strata_dir().join("models.ini"));
    let answer =
        mgr(DRAWS).create_model_profile_in_engine(&alice(), "strata", "Fast", "20000001", &[]);
    assert!(
        refused_key(&answer, "no-model-profile-named"),
        "S7m4.2: a llama.cpp clone source is refused, got {answer:?}"
    );
    assert_eq!(
        read(strata_dir().join("models.ini")),
        before,
        "S7m4.2: Strata's pool is unchanged"
    );
    assert_eq!(
        read(llama_dir().join("models.ini")),
        LLAMA_POOL,
        "S7m4.2: llama.cpp's pool is unchanged"
    );
}

/// S7m4.3 (failure): a create for an engine this node does not serve is refused `unknown-engine`:
/// `vllm` always, and `strata` while its version file is absent. Nothing is written.
pub(crate) fn s7m4_3_a_create_for_an_engine_not_served_is_unknown_engine_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    let before = read(strata_dir().join("models.ini"));
    let vllm = mgr(DRAWS).create_model_profile_in_engine(&alice(), "vllm", "Fast", "", &[]);
    assert!(
        refused_key(&vllm, "unknown-engine"),
        "S7m4.3: an engine the manager does not know is refused, got {vllm:?}"
    );
    std::fs::remove_dir_all(
        pai_core::bff_cfg::versions_dir_of(Engine::Strata).expect("a version folder"),
    )
    .expect("Strata's version folder removed");
    let absent = mgr(DRAWS).create_model_profile_in_engine(&alice(), "strata", "Fast", "", &[]);
    assert!(
        refused_key(&absent, "unknown-engine"),
        "S7m4.3: strata with no version file is refused, got {absent:?}"
    );
    assert_eq!(
        read(strata_dir().join("models.ini")),
        before,
        "S7m4.3: nothing is written"
    );
}

/// S7m4.4 (failure): the values of a Strata create are judged by S5's checks: a key Strata's
/// model profile does not know (`ctx-size`) is `model-profile-unknown-key`, and a value out of
/// range (`top-k = 99`) is `not-whole-number-in-range`. Nothing is written.
pub(crate) fn s7m4_4_a_strata_create_judges_its_values_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    let before = read(strata_dir().join("models.ini"));
    let m = mgr(DRAWS);
    let unknown = m.create_model_profile_in_engine(
        &alice(),
        "strata",
        "Fast",
        "",
        &[("ctx-size".to_string(), "4096".to_string())],
    );
    assert!(
        refused_key(&unknown, "model-profile-unknown-key"),
        "S7m4.4: a llama.cpp key is refused, got {unknown:?}"
    );
    let range = m.create_model_profile_in_engine(
        &alice(),
        "strata",
        "Fast",
        "",
        &[("top-k".to_string(), "99".to_string())],
    );
    assert!(
        refused_key(&range, "not-whole-number-in-range"),
        "S7m4.4: a value out of range is refused, got {range:?}"
    );
    assert_eq!(
        read(strata_dir().join("models.ini")),
        before,
        "S7m4.4: nothing is written"
    );
}

// ── decision 5: rename, tags and delete by the lookup ───────────────────────

/// S7m4.5: a rename of a Strata profile lands in Strata's pool, and llama.cpp's pool is untouched.
pub(crate) fn s7m4_5_a_rename_of_a_strata_profile_lands_in_strata_pool_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    mgr(DRAWS)
        .set_model_profile_name(&alice(), "swift", "swift-fast")
        .expect("S7m4.5: the rename lands");
    let body = section_body(&read(strata_dir().join("models.ini")), "swift");
    assert!(
        body.contains(&"display-name = swift-fast".to_string()),
        "S7m4.5: the display name is renamed in Strata's pool, body: {body:?}"
    );
    assert_eq!(
        read(llama_dir().join("models.ini")),
        LLAMA_POOL,
        "S7m4.5: llama.cpp's pool is untouched"
    );
}

/// S7m4.13 (failure): a Strata profile's name follows the id rule (letters, digits, `.`, `-`,
/// `_`): a rename or a create to "Swift Fast" is refused `invalid-model-profile-id`, the key
/// llama.cpp's own create gives for the same name, and Strata's pool is unchanged. The control:
/// llama.cpp's create refuses the same name with the same key.
pub(crate) fn s7m4_13_a_strata_name_outside_the_id_rule_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    let before = read(strata_dir().join("models.ini"));
    let m = mgr(DRAWS);
    let llama = m.create_model_profile_named(
        &alice(),
        "Swift Fast",
        "",
        &[("model".to_string(), "/models/new.gguf".to_string())],
    );
    assert!(
        refused_key(&llama, "invalid-model-profile-id"),
        "S7m4.13 control: llama.cpp refuses the name with invalid-model-profile-id, got {llama:?}"
    );
    let rename = m.set_model_profile_name(&alice(), "swift", "Swift Fast");
    assert!(
        refused_key(&rename, "invalid-model-profile-id"),
        "S7m4.13: a Strata rename to a name outside the rule is refused, got {rename:?}"
    );
    let create = m.create_model_profile_in_engine(&alice(), "strata", "Swift Fast", "", &[]);
    assert!(
        refused_key(&create, "invalid-model-profile-id"),
        "S7m4.13: a Strata create with such a name is refused, got {create:?}"
    );
    assert_eq!(
        read(strata_dir().join("models.ini")),
        before,
        "S7m4.13: Strata's pool is unchanged"
    );
}

/// S7m4.6: a tag set on a Strata profile lands in Strata's `model-tags.ini`, and llama.cpp's
/// tag record is not created.
pub(crate) fn s7m4_6_a_tag_set_on_a_strata_profile_lands_in_strata_record_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    mgr(DRAWS)
        .set_model_profile_tags(&alice(), "swift", &["fast".to_string()])
        .expect("S7m4.6: the tags land");
    let body = section_body(&read(strata_dir().join("model-tags.ini")), "swift");
    assert_eq!(
        body,
        vec!["Tags = fast".to_string()],
        "S7m4.6: swift's tags are replaced in Strata's record"
    );
    assert!(
        !llama_dir().join("model-tags.ini").exists(),
        "S7m4.6: llama.cpp's tag record is not written"
    );
}

/// S7m4.7 (failure): a delete of a Strata profile that a Strata Shadow names is refused
/// `model-profile-assigned`, and Strata's pool keeps the section.
pub(crate) fn s7m4_7_a_delete_of_an_assigned_strata_profile_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    let answer = mgr(DRAWS).delete_model_profile(&alice(), "swift");
    assert!(
        refused_key(&answer, "model-profile-assigned"),
        "S7m4.7: a profile a Strata Shadow names is refused, got {answer:?}"
    );
    assert_eq!(
        read(strata_dir().join("models.ini")),
        POOL,
        "S7m4.7: Strata's pool keeps the profile"
    );
}

/// S7m4.8: a delete of a Strata profile no Shadow names removes its section and prunes its tags
/// from Strata's record; the other profile's tags stay, and llama.cpp's pool is untouched.
pub(crate) fn s7m4_8_a_delete_of_an_unassigned_strata_profile_prunes_its_tags_phase() {
    let _root = fresh_root();
    let pool = format!("{POOL}[gone]\ndisplay-name = Gone\n");
    seed_strata(&pool, SHADOWED);
    mgr(DRAWS)
        .delete_model_profile(&alice(), "gone")
        .expect("S7m4.8: the delete lands");
    let left = read(strata_dir().join("models.ini"));
    assert!(
        section_body(&left, "gone").is_empty() && section_body(&left, "swift").len() == 2,
        "S7m4.8: gone's section is removed, swift's stays, file: {left:?}"
    );
    let tags = read(strata_dir().join("model-tags.ini"));
    assert!(
        section_body(&tags, "gone").is_empty() && section_body(&tags, "swift") == ["Tags = coding"],
        "S7m4.8: gone's tags are pruned, swift's stay, record: {tags:?}"
    );
    assert_eq!(
        read(llama_dir().join("models.ini")),
        LLAMA_POOL,
        "S7m4.8: llama.cpp's pool is untouched"
    );
}

/// S7m4.9 (failure): a delete with files of a Strata profile is refused `strata-delete-files`
/// (its files are the prepare job's, shared by every Strata profile), and nothing is removed.
#[cfg(not(windows))]
pub(crate) fn s7m4_9_a_delete_with_files_of_a_strata_profile_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(POOL, "");
    let answer = mgr(DRAWS).delete_model_profile_with_files(
        &alice(),
        "swift",
        &[pai_core::linked_files::Role::Model],
        false,
    );
    assert!(
        refused_key(&answer, "strata-delete-files"),
        "S7m4.9: a delete with files of a Strata profile is refused, got {:?}",
        answer.as_ref().err()
    );
    assert_eq!(
        read(strata_dir().join("models.ini")),
        POOL,
        "S7m4.9: nothing is removed from Strata's pool"
    );
}

/// S7m4.10: the linked files of a Strata profile answer no rows (its files are not linked by a
/// llama.cpp profile's section), so the web UI offers no delete with files for it.
#[cfg(not(windows))]
pub(crate) fn s7m4_10_linked_files_of_a_strata_profile_answer_no_rows_phase() {
    let _root = fresh_root();
    seed_strata(POOL, "");
    let rows = mgr(DRAWS).linked_files(&alice(), "swift");
    assert_eq!(
        rows.map(|r| r.len()).ok(),
        Some(0),
        "S7m4.10: a Strata profile links no file the web UI may remove"
    );
}

/// A second draw, after `FREE`, for the phases that create twice.
const OTHER: [u8; 4] = [0x33, 0x44, 0x55, 0x66];
const DRAWS_TWO: &[[u8; 4]] = &[FREE, OTHER];

/// S7m4.14 (red): a Strata clone of `swift` that overrides a key the source holds
/// (`temperature`) writes that key ONCE, with the override value, and the resulting pool passes
/// `strata_cfg::models_file` (a key given twice is refused by the strict reader).
pub(crate) fn s7m4_14_a_strata_clone_with_an_override_writes_the_key_once_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    mgr(DRAWS)
        .create_model_profile_in_engine(
            &alice(),
            "strata",
            "Fast",
            "swift",
            &[("temperature".to_string(), "0.5".to_string())],
        )
        .expect("S7m4.14: the clone with an override lands");
    let after = read(strata_dir().join("models.ini"));
    let body = section_body(&after, FREE_ID);
    let temperatures: Vec<&String> = body
        .iter()
        .filter(|l| l.starts_with("temperature"))
        .collect();
    assert_eq!(
        temperatures,
        vec![&"temperature = 0.5".to_string()],
        "S7m4.14: the override is the one temperature line, body: {body:?}"
    );
    assert!(
        pai_core::strata_cfg::models_file(&after, &after).is_ok(),
        "S7m4.14: the resulting pool passes the pool's checks"
    );
}

/// S7m4.15: a successful Strata clone copies the source's keys (`temperature = 0.7`) with its
/// own name (`display-name = Fast`, not the source's `Swift`), and copies the source's tags.
pub(crate) fn s7m4_15_a_strata_clone_copies_keys_and_tags_not_the_name_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    mgr(DRAWS)
        .create_model_profile_in_engine(&alice(), "strata", "Fast", "swift", &[])
        .expect("S7m4.15: the clone lands");
    let body = section_body(&read(strata_dir().join("models.ini")), FREE_ID);
    assert!(
        body.contains(&"temperature = 0.7".to_string()),
        "S7m4.15: the source's keys are copied, body: {body:?}"
    );
    assert_eq!(
        body.iter()
            .filter(|l| l.starts_with("display-name"))
            .collect::<Vec<_>>(),
        vec![&"display-name = Fast".to_string()],
        "S7m4.15: the clone carries its own name, not the source's, body: {body:?}"
    );
    assert_eq!(
        section_body(&read(strata_dir().join("model-tags.ini")), FREE_ID),
        vec!["Tags = coding".to_string()],
        "S7m4.15: the clone copies the source's tags"
    );
}

/// S7m4.16 (failure): a Strata create whose display name is taken by another Strata profile is
/// refused `profile-name-taken`, and nothing is written. The control: a fresh name lands first.
pub(crate) fn s7m4_16_a_strata_create_with_a_taken_display_name_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    let m = mgr(DRAWS_TWO);
    m.create_model_profile_in_engine(&alice(), "strata", "Fast", "", &[])
        .expect("S7m4.16 control: a fresh name lands");
    let before = read(strata_dir().join("models.ini"));
    let taken = m.create_model_profile_in_engine(&alice(), "strata", "Swift", "", &[]);
    assert!(
        refused_key(&taken, "profile-name-taken"),
        "S7m4.16: a display name already in Strata's pool is refused, got {taken:?}"
    );
    assert_eq!(
        read(strata_dir().join("models.ini")),
        before,
        "S7m4.16: nothing is written by the refused create"
    );
}

/// S7m4.17 (failure): a Strata create that names the profile through `display-name` among its
/// values is refused `model-profile-name-key`: the name arrives once, as `name`.
pub(crate) fn s7m4_17_a_strata_create_with_a_display_name_value_is_refused_phase() {
    let _root = fresh_root();
    seed_strata(POOL, SHADOWED);
    let before = read(strata_dir().join("models.ini"));
    let answer = mgr(DRAWS).create_model_profile_in_engine(
        &alice(),
        "strata",
        "Fast",
        "",
        &[("display-name".to_string(), "Other".to_string())],
    );
    assert!(
        refused_key(&answer, "model-profile-name-key"),
        "S7m4.17: a display-name among the values is refused, got {answer:?}"
    );
    assert_eq!(
        read(strata_dir().join("models.ini")),
        before,
        "S7m4.17: nothing is written"
    );
}
