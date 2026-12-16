//! S7m2 of the Strata engine (ARCHITECTURE.md, "Strata as the second engine", (8) decisions 2, 3, 8
//! and 9): the manager's reads and draws over both engines' folders. The four id draws (model
//! profile, instance profile, server profile) skip the sections and files Strata's folder holds;
//! `ReadFile` takes the literal `strata/` names; `ServerProfiles`, `InstanceProfiles`,
//! `GetInstanceProfile` and `ProfileNames` cover both folders. Each phase redirects the data
//! root, so each runs through `isolated` (the `#[test]`s of `mod.rs`).
//!
//! Not pinned here (ARCHITECTURE.md (8) decision 9): the `not-on-this-os` refusal of a `strata/`
//! name. Under the data-root redirect `paths::strata_install_dir()` is always `Some`, and on Linux
//! without the redirect it is `/opt/strata`, so the `None` branch cannot be reached by a Linux test.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, ManagerError, Principal, Requester};
use pai_core::engine::Engine;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The bff's account: the caller that vouches for the member `alice`.
const BFF: &str = ":1.9";
/// The Strata model profile, instance profile and server profile of the fixtures.
const STRATA_MODEL: &str = "0a1b2c3d";
const STRATA_INSTANCE: &str = "0a1b2c3d";
const STRATA_SERVER: &str = "0a1b2c3d";
/// What the fixtures' random source draws first and second: the first is taken by a Strata
/// section or file in the draw tests, the second is free.
const TAKEN: [u8; 4] = [0x0a, 0x1b, 0x2c, 0x3d];
const FREE: [u8; 4] = [0x11, 0xaa, 0x22, 0xbb];
const FREE_ID: &str = "11aa22bb";
/// The random source of the draw phases: a taken draw, then a free one.
const DRAWS: &[[u8; 4]] = &[TAKEN, FREE];

/// A fresh data root: the returned guard keeps the temp dir alive for the phase. Both engines'
/// folders exist under it, as the install leaves them.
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

/// The bff's account with its random source: each draw hands out the next of `draws`.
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

/// A llama.cpp server profile `lab`, so an instance profile can name one.
fn seed_llama_server() {
    std::fs::write(
        llama_dir().join("server@lab.ini"),
        "[Server]\nHostname = 127.0.0.1\nPort = 8699\n",
    )
    .expect("server@lab.ini");
}

/// The Strata model pool with one section `STRATA_MODEL` and the llama.cpp pool with one section
/// `20000001`: each read answers its own folder's text.
fn seed_pools() -> (String, String) {
    let strata = format!("[{STRATA_MODEL}]\nmodel = /models/strata.gguf\ndisplay-name = strata\n");
    let llama = "[20000001]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n".to_string();
    std::fs::write(strata_dir().join("models.ini"), &strata).expect("Strata's pool");
    std::fs::write(llama_dir().join("models.ini"), &llama).expect("llama.cpp's pool");
    (strata, llama)
}

fn refused_bad_file_name<T: std::fmt::Debug>(answer: &Result<T, ManagerError>) -> bool {
    matches!(answer, Err(ManagerError::BadFileName))
}

// ── decision 3: the names the reads take ────────────────────────────────────

/// S7m2.1 (failure): a `strata/` name that is not one of the four literal names is refused
/// `BadFileName` and reads nothing: a path, another file of Strata's folder, a switched-off pool,
/// an invalid server profile id.
pub(crate) fn s7m2_1_a_strata_name_that_is_not_a_literal_file_is_refused_phase() {
    let _root = fresh_root();
    seed_pools();
    let m = mgr(&[]);
    for name in [
        "strata/../models.ini",
        "strata/../../etc/passwd",
        "strata/assignments.ini",
        "strata/models.ini.disabled",
        "strata/server@../x.ini",
        "strata/server@.ini",
        "strata/models.ini/",
    ] {
        let answer = m.read_file(Some(&alice()), name);
        assert!(
            refused_bad_file_name(&answer),
            "S7m2.1: `{name}` names no file of the manager, so it is refused BadFileName, got {answer:?}"
        );
    }
    // The positive control (red until S7m2 reads the literal name): the same
    // refusal test would also pass if no `strata/` name were ever read.
    let (strata, _) = seed_pools();
    let control = m
        .read_file(Some(&alice()), "strata/models.ini")
        .expect("S7m2.1: the control read is answered")
        .expect("S7m2.1: Strata's pool exists");
    assert_eq!(
        control.text, strata,
        "S7m2.1 control: `strata/models.ini` is a name the manager reads"
    );
}

/// S7m2.2: `ReadFile("strata/models.ini")` answers Strata's pool, and `ReadFile("models.ini")`
/// still answers llama.cpp's, byte for byte: the prefix picks the folder, the bare name does not
/// move.
pub(crate) fn s7m2_2_read_file_strata_models_answers_strata_pool_phase() {
    let _root = fresh_root();
    let (strata, llama) = seed_pools();
    let m = mgr(&[]);
    let got = m
        .read_file(Some(&alice()), "strata/models.ini")
        .expect("S7m2.2: the read is answered")
        .expect("S7m2.2: Strata's pool exists");
    assert_eq!(
        got.text, strata,
        "S7m2.2: `strata/models.ini` answers Strata's pool"
    );
    let bare = m
        .read_file(Some(&alice()), "models.ini")
        .expect("S7m2.2: the read is answered")
        .expect("S7m2.2: llama.cpp's pool exists");
    assert_eq!(
        bare.text, llama,
        "S7m2.2: the bare `models.ini` still answers llama.cpp's pool"
    );
}

/// S7m2.3: the three other `strata/` names read their own file: the server profile
/// `strata/server@<id>.ini`, Strata's `instances.ini` and `model-tags.ini`.
pub(crate) fn s7m2_3_read_file_strata_server_record_and_tags_answer_their_files_phase() {
    let _root = fresh_root();
    let server = "[Server]\nName = Swift\nBackend = hip\n";
    let record = "[5a7a0001]\nInstanceProfile = sp\nPort = 23620\nEngine = strata\n";
    let tags = "[0a1b2c3d]\nTags = coding\n";
    std::fs::write(strata_dir().join("server@srv.ini"), server).expect("Strata's server profile");
    std::fs::write(strata_dir().join("instances.ini"), record).expect("Strata's record");
    std::fs::write(strata_dir().join("model-tags.ini"), tags).expect("Strata's tags");
    let m = mgr(&[]);
    for (name, want) in [
        ("strata/server@srv.ini", server),
        ("strata/instances.ini", record),
        ("strata/model-tags.ini", tags),
    ] {
        let got = m
            .read_file(Some(&alice()), name)
            .expect("S7m2.3: the read is answered")
            .unwrap_or_else(|| panic!("S7m2.3: `{name}` exists"));
        assert_eq!(got.text, want, "S7m2.3: `{name}` answers its own file");
    }
}

// ── decision 2: the draws skip both folders ─────────────────────────────────

/// S7m2.4: a drawn model profile id skips a section held only in Strata's `models.ini`: the first
/// draw is taken there, so the create answers the second.
pub(crate) fn s7m2_4_model_profile_draw_skips_a_strata_section_phase() {
    let _root = fresh_root();
    seed_pools();
    let m = mgr(DRAWS);
    let id = m
        .create_model_profile_named(
            &alice(),
            "Swift",
            "",
            &[("model".to_string(), "/models/new.gguf".to_string())],
        )
        .expect("S7m2.4: the create lands");
    assert_eq!(
        id, FREE_ID,
        "S7m2.4: the id drawn first is a section of Strata's pool, so the draw takes the next"
    );
}

/// S7m2.5: a drawn instance profile id skips a section held only in Strata's
/// `instance-profiles.ini`.
pub(crate) fn s7m2_5_instance_profile_draw_skips_a_strata_profile_phase() {
    let _root = fresh_root();
    seed_llama_server();
    std::fs::write(
        strata_dir().join("instance-profiles.ini"),
        format!("[{STRATA_INSTANCE}]\nServerProfile = srv\n"),
    )
    .expect("Strata's instance profiles");
    let m = mgr(DRAWS);
    let id = m
        .create_instance_profile_named(&alice(), "Box", "lab", "", None)
        .expect("S7m2.5: the create lands");
    assert_eq!(
        id, FREE_ID,
        "S7m2.5: the id drawn first is a profile of Strata's instance-profiles.ini, so the draw takes the next"
    );
}

/// S7m2.6: a drawn server profile id skips a `strata/server@<id>.ini` file, which llama.cpp's
/// folder does not hold.
pub(crate) fn s7m2_6_server_profile_draw_skips_a_strata_server_file_phase() {
    let _root = fresh_root();
    seed_llama_server();
    std::fs::write(
        strata_dir().join(format!("server@{STRATA_SERVER}.ini")),
        "[Server]\nName = Swift\nBackend = hip\n",
    )
    .expect("Strata's server profile");
    let m = mgr(DRAWS);
    let id = m
        .create_server_profile_named(&alice(), "llama.cpp", "Copy", "lab")
        .expect("S7m2.6: the create lands");
    assert_eq!(
        id, FREE_ID,
        "S7m2.6: the id drawn first is Strata's server profile, so the draw takes the next"
    );
}

// ── the list reads cover both folders ───────────────────────────────────────

/// S7m2.7: `ServerProfiles` lists a Strata server profile as a row whose `engine` is `strata`,
/// beside llama.cpp's rows, which keep `llama.cpp`.
pub(crate) fn s7m2_7_server_profiles_lists_a_strata_row_phase() {
    let _root = fresh_root();
    seed_llama_server();
    std::fs::write(
        strata_dir().join("server@srv.ini"),
        "[Server]\nName = Swift\nBackend = hip\n",
    )
    .expect("Strata's server profile");
    let rows = mgr(&[]).server_profiles();
    let engine_of = |id: &str| {
        rows.iter()
            .find(|r| r.id == id)
            .map(|r| r.engine.clone())
            .unwrap_or_else(|| panic!("S7m2.7: `{id}` is listed, rows: {rows:?}"))
    };
    assert_eq!(
        engine_of("srv"),
        "strata",
        "S7m2.7: the Strata row names its engine"
    );
    assert_eq!(
        engine_of("lab"),
        "llama.cpp",
        "S7m2.7: llama.cpp's row is unchanged"
    );
}

/// S7m2.8: `InstanceProfiles` lists a Strata instance profile, and `GetInstanceProfile` of it
/// answers with Strata's `instance-profiles.ini` text as the revision.
pub(crate) fn s7m2_8_instance_profile_reads_answer_the_strata_pool_phase() {
    let _root = fresh_root();
    seed_llama_server();
    let pool = "[sp]\nServerProfile = lab\n";
    std::fs::write(strata_dir().join("instance-profiles.ini"), pool)
        .expect("Strata's instance profiles");
    let m = mgr(&[]);
    let rows = m
        .instance_profiles(&alice())
        .expect("S7m2.8: the list is answered");
    assert!(
        rows.iter()
            .any(|r| r.id == "sp" && r.server_profile == "lab"),
        "S7m2.8: InstanceProfiles lists Strata's profile `sp`, rows: {rows:?}"
    );
    let one = m
        .instance_profile(&alice(), "sp")
        .expect("S7m2.8: GetInstanceProfile of a Strata profile is answered");
    assert_eq!(
        one.revision, pool,
        "S7m2.8: the revision is the text of Strata's pool"
    );
}

/// S7m2.9: `ProfileNames` names a profile of Strata's folder (a server profile, a model profile,
/// an instance profile), beside llama.cpp's.
pub(crate) fn s7m2_9_profile_names_cover_both_folders_phase() {
    let _root = fresh_root();
    seed_llama_server();
    std::fs::write(
        strata_dir().join("server@srv.ini"),
        "[Server]\nName = Swift\nBackend = hip\n",
    )
    .expect("Strata's server profile");
    std::fs::write(
        strata_dir().join("models.ini"),
        format!("[{STRATA_MODEL}]\ndisplay-name = strata\n"),
    )
    .expect("Strata's pool");
    std::fs::write(
        strata_dir().join("instance-profiles.ini"),
        "[sp]\nServerProfile = srv\n",
    )
    .expect("Strata's instance profiles");
    let names = mgr(&[])
        .profile_names(&alice())
        .expect("S7m2.9: the names are answered");
    let has = |kind: &str, id: &str| names.iter().any(|n| n.kind == kind && n.id == id);
    assert!(
        has("server", "srv") && has("instance", "sp") && has("model", STRATA_MODEL),
        "S7m2.9: the names of Strata's folder are listed beside llama.cpp's, names: {names:?}"
    );
    assert!(
        has("server", "lab"),
        "S7m2.9: llama.cpp's server profile is still listed, names: {names:?}"
    );
}

/// S7m2.10: `ServerProfiles` answers a Strata profile run by a Strata instance with that
/// instance's port and its id: the record of Strata's folder (`instances.ini`) names the port and
/// the profile, and the row carries both.
pub(crate) fn s7m2_10_a_strata_row_reports_its_instance_port_and_id_phase() {
    let _root = fresh_root();
    std::fs::write(
        strata_dir().join("server@srv.ini"),
        "[Server]\nName = Swift\nBackend = hip\n",
    )
    .expect("Strata's server profile");
    std::fs::write(
        strata_dir().join("instance-profiles.ini"),
        "[sp]\nServerProfile = srv\n",
    )
    .expect("Strata's instance profiles");
    std::fs::write(
        strata_dir().join("instances.ini"),
        "[5a7a0001]\nInstanceProfile = sp\nPort = 23620\nEngine = strata\n",
    )
    .expect("Strata's record");
    let rows = mgr(&[]).server_profiles();
    let row = rows
        .iter()
        .find(|r| r.id == "srv")
        .unwrap_or_else(|| panic!("S7m2.10: `srv` is listed, rows: {rows:?}"));
    assert_eq!(
        (row.port, row.instance.as_deref()),
        (23620, Some("5a7a0001")),
        "S7m2.10: the row takes its port and its instance from Strata's record"
    );
}

/// S7m2.11: a clash of one id in both folders is answered once, as llama.cpp's: `ServerProfiles`
/// and `ProfileNames` list one `lab` row (llama.cpp's port and name), `InstanceProfiles` one `sp`
/// row (llama.cpp's server profile).
pub(crate) fn s7m2_11_llama_cpp_wins_an_id_clash_in_the_lists_phase() {
    let _root = fresh_root();
    seed_llama_server();
    std::fs::write(
        llama_dir().join("instance-profiles.ini"),
        "[sp]\nServerProfile = lab\n",
    )
    .expect("llama.cpp's instance profiles");
    std::fs::write(
        strata_dir().join("server@lab.ini"),
        "[Server]\nName = Swift\nBackend = hip\n",
    )
    .expect("Strata's server profile");
    std::fs::write(
        strata_dir().join("instance-profiles.ini"),
        "[sp]\nServerProfile = lab\n",
    )
    .expect("Strata's instance profiles");
    let m = mgr(&[]);
    let rows = m.server_profiles();
    let labs: Vec<_> = rows.iter().filter(|r| r.id == "lab").collect();
    assert!(
        labs.len() == 1 && labs[0].engine == "llama.cpp" && labs[0].port == 8699,
        "S7m2.11: one `lab` row, llama.cpp's: {labs:?}"
    );
    let names = m
        .profile_names(&alice())
        .expect("S7m2.11: the names are answered");
    let named: Vec<_> = names
        .iter()
        .filter(|n| n.kind == "server" && n.id == "lab")
        .collect();
    assert!(
        named.len() == 1 && named[0].name == "lab",
        "S7m2.11: one `lab` server name, llama.cpp's: {named:?}"
    );
    let profiles = m
        .instance_profiles(&alice())
        .expect("S7m2.11: the list is answered");
    let sp: Vec<_> = profiles.iter().filter(|p| p.id == "sp").collect();
    assert!(
        sp.len() == 1 && sp[0].server_profile == "lab",
        "S7m2.11: one `sp` instance profile, llama.cpp's: {sp:?}"
    );
}

/// S7m2.12: a Strata server profile read by a caller who may not configure is withheld as
/// llama.cpp's is: the API key's value is blanked and `withheld` says so.
pub(crate) fn s7m2_12_a_strata_server_file_is_withheld_from_a_reader_who_may_not_configure_phase() {
    let _root = fresh_root();
    std::fs::write(
        strata_dir().join("server@srv.ini"),
        "[Server]\nName = Swift\nBackend = hip\nOpencodeApiKey = secret\n",
    )
    .expect("Strata's server profile");
    let bff = Caller(BFF.into());
    let m = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&bff).quietly(false),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new());
    let reader = Requester {
        caller: bff,
        principal: None,
    };
    let got = m
        .read_file(Some(&reader), "strata/server@srv.ini")
        .expect("S7m2.12: the read is answered")
        .expect("S7m2.12: the file exists");
    assert!(
        got.withheld && !got.text.contains("secret"),
        "S7m2.12: the key's value is blanked for a reader who may not configure: withheld {}, text {:?}",
        got.withheld,
        got.text
    );
}

/// S7m2.13: a drawn Shadow id skips a section held only in Strata's `models.ini`: the first draw
/// is taken there, so the add answers the second.
pub(crate) fn s7m2_13_a_shadow_draw_skips_a_strata_section_phase() {
    let _root = fresh_root();
    seed_llama_server();
    std::fs::write(
        llama_dir().join("models.ini"),
        "[20000001]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n",
    )
    .expect("llama.cpp's pool");
    std::fs::write(
        llama_dir().join("instance-profiles.ini"),
        "[sp]\nServerProfile = lab\n",
    )
    .expect("llama.cpp's instance profiles");
    seed_pools();
    let m = mgr(DRAWS);
    let (id, _) = m
        .add_instance_profile_shadow(&alice(), "sp", "20000001", "Second", "", "")
        .expect("S7m2.13: the add lands");
    assert_eq!(
        id, FREE_ID,
        "S7m2.13: the id drawn first is a section of Strata's pool, so the draw takes the next"
    );
}

/// S7m2.14: the start's re-key draw skips the ids Strata's files hold: a llama.cpp model profile
/// `swift` draws the second id when the first is a section of Strata's pool.
pub(crate) fn s7m2_14_the_rekey_draw_skips_a_strata_section_phase() {
    let _root = fresh_root();
    std::fs::write(
        llama_dir().join("models.ini"),
        "[swift]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n",
    )
    .expect("llama.cpp's pool");
    std::fs::write(
        strata_dir().join("models.ini"),
        format!("[{STRATA_MODEL}]\nmodel = /models/strata.gguf\n"),
    )
    .expect("Strata's pool");
    let map =
        crate::manager::rekey::draw_map(&llama_dir(), &strata_dir(), &mut DRAWS.iter().copied())
            .expect("S7m2.14: the draw is answered");
    assert_eq!(
        map.model,
        vec![("swift".to_string(), FREE_ID.to_string())],
        "S7m2.14: the id drawn first is a section of Strata's pool, so the re-key takes the next"
    );
}
