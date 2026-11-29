use super::*;
use crate::server_control::fake::{self, FakeClient};
use pai_core::client::{ClientError, InstanceState};

// The user's files as the 2.4 configurator wrote them: comments, CRLF,
// a trailing blank line, so a rewrite of any byte shows. The model profile files
// carry the names that install wrote them under, and those names are what
// stays in the per-user directory: `pai_core::migrate` moves the tree and
// never renames a file, so the hand-over reads them there.
const SERVER: &str = "; written by the configurator\r\n[Server]\r\nPort = 8080\r\n\
                          ModelsMax = 6\r\nModelsDir = /mnt/data/models\r\n\r\n";
const MODELS: &str = "[Qwen3.8-27B]\r\nmodel = /mnt/data/models/Qwen3.8-27B-Q8_0.gguf\r\n\
                           load-on-startup = true\r\n";
// The switched-off profile carries two placement keys (`checks::PLACEMENT_KEYS`):
// IP7f moves them out of the appended section, into the `unassigned` entry, as
// the migration does.
const DISABLED: &str = "[Qwen3.8-Flash-Next]\r\n\
                            model = /mnt/data/models/Qwen3.8-Flash-Next-IQ3_S.gguf\r\n\
                            n-gpu-layers = 20\r\nctx-size = 8192\r\n";

// The manager's pool. The package installs `models.ini` with the engine
// (`crates/core/defaults/models.ini`), and the file it ships is empty: an
// existing pool is the normal case, never an absent one (IP7f review D1).
const SHIPPED_POOL: &str = "";
// A pool of a manager that has run: one profile of its own, no placement key
// (its migration moved those out).
const MANAGER_POOL: &str =
    "[DeepSeek-V3]\nmodel = /var/lib/llama.cpp/models/DeepSeek-V3-Q5_K_M.gguf\n";
// The user's switched-off file with a name the manager's pool already holds,
// beside one it does not (the collision case, IP7f review D1).
const DISABLED_COLLISION: &str = "[DeepSeek-V3]\r\n\
    model = /mnt/data/models/DeepSeek-V3-user-copy.gguf\r\nn-gpu-layers = 8\r\n\
    [Qwen3.8-Flash-Next]\r\nmodel = /mnt/data/models/Qwen3.8-Flash-Next-IQ3_S.gguf\r\n\
    n-gpu-layers = 20\r\n";

// The names the per-user directory holds them under, and the names the
// manager knows the same content under.
const PRESETS_USER: &str = "presets.ini";
const DISABLED_USER: &str = "presets.ini.disabled";

const SERVER_SYS: &str = "server@default.ini";
const MODELS_SYS: &str = "models.ini";
const DISABLED_SYS: &str = "models.ini.disabled";

/// A per-user config directory holding the files named.
fn user_dir(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).expect("user file");
    }
    dir
}

fn all_three() -> tempfile::TempDir {
    user_dir(&[
        ("server.ini", SERVER),
        (PRESETS_USER, MODELS),
        (DISABLED_USER, DISABLED),
    ])
}

/// Every file of `dir` with its bytes, sorted by name.
fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .expect("read dir")
        .map(|e| {
            let e = e.expect("entry");
            let bytes = std::fs::read(e.path()).unwrap_or_default();
            (e.file_name().to_string_lossy().into_owned(), bytes)
        })
        .collect();
    v.sort();
    v
}

/// The marker (IP7f review 4, `ARCHITECTURE.md`): `settings.ini` of the per-user
/// directory, section `[Settings]`, key `ImportedDisabled` = the SHA-256 (hex) of
/// the user pool the import took (`pool_hash`), written only after the pool
/// and every `unassigned` entry landed. ASSUMED: the per-user directory the
/// import is given is the one holding `settings.ini` (`paths::config_dir`).
fn marker(dir: &Path) -> Option<String> {
    pai_core::ini::read_section(&dir.join("settings.ini"), "Settings")
        .get("ImportedDisabled")
        .cloned()
}

/// IP7f review 5: the marker hashes the WHOLE user pool the import merged, not
/// the disabled file alone. ASSUMED fixed order: the bytes of `presets.ini`
/// followed by the bytes of `presets.ini.disabled` (absent file = empty).
fn pool_hash(presets: &str, disabled: &str) -> String {
    crate::sha256::hex(format!("{presets}{disabled}").as_bytes())
}

fn mark_imported(dir: &Path) {
    std::fs::write(
        dir.join("settings.ini"),
        format!(
            "[Settings]\nImportedDisabled = {}\n",
            pool_hash(MODELS, DISABLED)
        ),
    )
    .expect("settings.ini");
}

fn refusal() -> pai_core::checks::Refusal {
    pai_core::checks::Refusal {
        key: "not-whole-number-in-range",
        values: ["Port", "99999", "1", "65535"].map(String::from).to_vec(),
    }
}

// ── When it is offered ──────────────────────────────────────────────

#[test]
fn import_is_offered_when_the_user_has_server_ini_and_the_manager_none() {
    let dir = all_three();
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    assert!(import_offered(&b, dir.path()));
    assert!(
        fake::actions(&log).is_empty(),
        "deciding writes nothing: {:?}",
        fake::actions(&log)
    );
}

#[test]
fn import_is_offered_with_server_ini_alone() {
    let dir = user_dir(&[("server.ini", SERVER)]);
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    assert!(import_offered(&b, dir.path()));
}

/// Direct (macOS, Windows until its manager) reads the per-user files
/// themselves: there is nothing to hand over, and nothing is written.
#[test]
fn import_is_never_offered_nor_done_on_direct() {
    let dir = all_three();
    let before = snapshot(dir.path());
    let b = Backend::Direct;
    assert!(!import_offered(&b, dir.path()));
    assert_eq!(import_user_config(&b, dir.path()), Import::default());
    assert_eq!(snapshot(dir.path()), before, "the user's files untouched");
}

/// No manager: no offer (the usual unavailable status says why).
#[test]
fn import_is_not_offered_when_the_manager_is_unavailable() {
    let dir = all_three();
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_read = Some(ClientError::Unavailable);
    c.fail_status = Some(ClientError::Unavailable);
    assert!(!import_offered(&fake::backend(c), dir.path()));
    assert!(fake::actions(&log).is_empty(), "{:?}", fake::actions(&log));

    let no_connection =
        Backend::Manager(crate::server_control::ManagerBackend::new(Box::new(|| {
            Err(ClientError::Unavailable)
        })));
    assert!(!import_offered(&no_connection, dir.path()));
}

/// A refused read (or any other read error) is not "the manager has
/// none": no offer.
#[test]
fn import_is_not_offered_when_the_managers_files_cannot_be_read() {
    let dir = all_three();
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_read = Some(ClientError::NotAuthorized);
    assert!(!import_offered(&fake::backend(c), dir.path()));
}

#[test]
fn import_is_not_offered_without_a_per_user_server_ini() {
    let dir = user_dir(&[(PRESETS_USER, MODELS), (DISABLED_USER, DISABLED)]);
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    assert!(!import_offered(&b, dir.path()));

    let empty = user_dir(&[]);
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    assert!(!import_offered(&b, empty.path()));
}

/// Once the manager holds every file the user has, the offer never
/// comes back, with no state file of its own. IP7f: the manager holds
/// the user's switched-off profiles once they are appended to its
/// `models.ini`: that file carrying every user section is the offer gone.
/// IP7f review 3 adds the other half of the finished state: the `unassigned`
/// profile lists the user's models, the entries the hand-over owes (an entry
/// missing keeps the offer standing, pinned in the offer test below).
#[test]
fn import_is_not_offered_once_the_manager_holds_every_file_the_user_has() {
    let dir = user_dir(&[("server.ini", SERVER)]);
    let log = fake::log();
    let b = fake::backend(
        FakeClient::new(&log, InstanceState::Inactive)
            .with_file(SERVER_SYS, "[Server]\nPort = 8099\n"),
    );
    assert!(!import_offered(&b, dir.path()));

    let dir = all_three();
    let merged = format!("{MODELS}\r\n{DISABLED}");
    let b = fake::backend(
        FakeClient::new(&log, InstanceState::Inactive)
            .with_file(SERVER_SYS, "[Server]\nPort = 8099\n")
            .with_file(MODELS_SYS, &merged)
            .with_profile_entries("unassigned", "default", &["Qwen3.8-Flash-Next"]),
    );
    assert!(
        import_offered(&b, dir.path()),
        "IP7f review 4: no marker, so the import is not known to be finished"
    );
    mark_imported(dir.path());
    assert!(!import_offered(&b, dir.path()));
}

/// A hand-over that stopped after the server file (models.ini refused)
/// is offered again for what is left, so a refusal never strands the
/// user's model profiles.
#[test]
fn import_is_offered_again_while_a_model_profile_file_is_left() {
    let dir = all_three();
    let log = fake::log();
    let b = fake::backend(
        FakeClient::new(&log, InstanceState::Inactive)
            .with_file(SERVER_SYS, "[Server]\nPort = 8099\n"),
    );
    assert!(import_offered(&b, dir.path()));
}

// ── What the hand-over writes ───────────────────────────────────────

/// The server file first: the manager checks models.ini's
/// `load-on-startup` count against the instances' `ModelsMax` on disk,
/// so models.ini written before any instance would be held to
/// llama.cpp's default and a valid config with a larger `ModelsMax`
/// refused; the server file, checked against no models.ini yet, passes
/// on its own rules. The user's bytes go over unchanged, and the user's
/// files stay where they are, unchanged. IP7f: the switched-off profiles
/// have no file of their own under the manager: they are APPENDED to
/// `models.ini` after the profiles it already holds, and
/// `models.ini.disabled` is never written.
#[test]
fn ip7f_import_writes_server_then_appends_the_disabled_profiles_to_models_ini() {
    let dir = all_three();
    let before = snapshot(dir.path());
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive);
    let files = c.files.clone();
    let b = fake::backend(c);
    let got = import_user_config(&b, dir.path());
    assert_eq!(
        fake::writes(&log),
        ["write_file server@default.ini", "write_file models.ini"],
        "IP7f: no write of models.ini.disabled"
    );
    assert!(
        !got.written.contains(&ConfigFile::ModelsDisabled),
        "IP7f: the hand-over reports no disabled file: {:?}",
        got.written
    );
    assert_eq!(got.refused, None);
    let files = files.lock().unwrap().clone();
    assert_eq!(files.get(SERVER_SYS).map(String::as_str), Some(SERVER));
    let models = files
        .get(MODELS_SYS)
        .map(String::as_str)
        .expect("models.ini written");
    assert!(models.contains("[Qwen3.8-27B]"), "{models:?}");
    assert!(
        models.contains("[Qwen3.8-Flash-Next]"),
        "IP7f: the appended section is missing: {models:?}"
    );
    assert!(
        !files.contains_key(DISABLED_SYS),
        "IP7f: models.ini.disabled written: {files:?}"
    );
    // The marker is the one file the import adds (`settings.ini`); the user's own
    // files stay as they were.
    let after: Vec<_> = snapshot(dir.path())
        .into_iter()
        .filter(|(name, _)| name != "settings.ini")
        .collect();
    assert_eq!(after, before, "the user's files untouched");
    assert_eq!(marker(dir.path()), Some(pool_hash(MODELS, DISABLED)));
    // The hand-over's verbs, in full: the two writes, then the pool section the
    // import makes for the models no instance runs, then the entry move of
    // every section that carries a moved key (add the entry, then save its
    // keys: IP7f). A pin of "every action is a write" contradicts the design,
    // which mandates the entry move, and the fake logs every verb: the move
    // is always in this list. No start, stop, restart, no boot switch,
    // nothing else asked.
    // IP7f review 3 retargets the order pin: the manager's
    // `add_instance_profile_model` reads `models.ini` and refuses a model its
    // pool has no section for (`no-model-profile-named`), so the pool goes over
    // FIRST and the entries follow it: the server write, the pool write, the
    // profile, then its entries. A refused entry is retried because the offer
    // stands while its entry is missing (pinned in the rerun tests below).
    assert_eq!(
        fake::actions(&log),
        [
            "write_file server@default.ini",
            "write_file models.ini",
            "create_instance_profile unassigned",
            "add_instance_profile_model unassigned Qwen3.8-27B",
            "set_instance_profile_model unassigned Qwen3.8-27B",
            "add_instance_profile_model unassigned Qwen3.8-Flash-Next",
            "set_instance_profile_model unassigned Qwen3.8-Flash-Next",
        ],
        "no start, stop or restart: the server write, the pool, the profile, the entry move, nothing else"
    );
}

/// IP7f: the placement keys the user's switched-off section carries MOVE,
/// as the migration does (`crates/core/src/migrate_model.rs`): the appended
/// section in `models.ini` keeps them out, and the entry
/// `[unassigned/<id>]` carries them (`set_instance_profile_model` on the
/// profile the migration names `unassigned`).
#[test]
fn ip7f_import_moves_the_disabled_placement_keys_into_the_unassigned_entry() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive);
    let files = c.files.clone();
    let entries = c.entries_set.clone();
    import_user_config(&fake::backend(c), dir.path());
    let models = files
        .lock()
        .unwrap()
        .get(MODELS_SYS)
        .cloned()
        .expect("models.ini written");
    assert!(
        models.contains("[Qwen3.8-Flash-Next]"),
        "the appended section is missing: {models:?}"
    );
    for key in ["n-gpu-layers", "ctx-size"] {
        assert!(
            !models.contains(key),
            "IP7f: the moved key {key} stayed in models.ini: {models:?}"
        );
    }
    let moved: Vec<(String, String)> = entries
        .lock()
        .unwrap()
        .iter()
        .find(|(profile, model, _)| profile == "unassigned" && model == "Qwen3.8-Flash-Next")
        .map(|(_, _, keys)| keys.clone())
        .expect("IP7f: the moved keys land in the unassigned entry");
    assert_eq!(
        moved,
        vec![
            ("n-gpu-layers".to_string(), "20".to_string()),
            ("ctx-size".to_string(), "8192".to_string()),
        ]
    );
}

/// The per-user files of an earlier install keep the names that install
/// wrote them under (`presets.ini`, `presets.ini.disabled`: the tree move
/// leaves them there). The hand-over reads THOSE names and hands over the
/// manager's, so the offer comes with them and the manager ends up
/// holding `models.ini` with the user's bytes, the switched-off profiles
/// appended after the switched-on ones (IP7f: no `models.ini.disabled`).
#[test]
fn import_reads_the_per_user_names_of_an_earlier_install() {
    let dir = user_dir(&[
        ("server.ini", SERVER),
        (PRESETS_USER, MODELS),
        (DISABLED_USER, DISABLED),
    ]);
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive);
    let files = c.files.clone();
    let b = fake::backend(c);
    assert!(import_offered(&b, dir.path()), "offered");
    assert_eq!(
        import_user_config(&b, dir.path()),
        Import {
            written: vec![ConfigFile::Server, ConfigFile::Models],
            refused: None,
        }
    );
    assert_eq!(
        fake::writes(&log),
        ["write_file server@default.ini", "write_file models.ini"]
    );
    let files = files.lock().unwrap().clone();
    let models = files
        .get(MODELS_SYS)
        .map(String::as_str)
        .expect("models.ini");
    assert!(models.contains("[Qwen3.8-27B]"), "{models:?}");
    assert!(
        models.contains("[Qwen3.8-Flash-Next]"),
        "IP7f: the appended section is missing: {models:?}"
    );
    assert!(
        !files.contains_key(DISABLED_SYS),
        "IP7f: models.ini.disabled written: {files:?}"
    );
}

/// The manager's own names are not per-user files: nothing is read under
/// them, so a directory holding `models.ini` (the live name, where the
/// configurator writes today) offers nothing once the manager has the
/// server file, and hands over nothing.
#[test]
fn import_reads_nothing_under_the_managers_own_names() {
    let dir = user_dir(&[("server.ini", SERVER), (MODELS_SYS, MODELS)]);
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_file(SERVER_SYS, "[Server]\nPort = 8099\n");
    let files = c.files.clone();
    let b = fake::backend(c);
    assert!(
        !import_offered(&b, dir.path()),
        "models.ini is the manager's name, not the user's"
    );
    assert_eq!(
        import_user_config(&b, dir.path()),
        Import::default(),
        "nothing handed over"
    );
    assert_eq!(fake::writes(&log), Vec::<String>::new());
    let files = files.lock().unwrap().clone();
    assert_eq!(
        files.get(SERVER_SYS).map(String::as_str),
        Some("[Server]\nPort = 8099\n"),
        "the manager's server file untouched"
    );
    assert_eq!(files.get(MODELS_SYS), None, "models.ini not created");

    // The same file with no per-user server.ini: no offer, no write.
    let dir = user_dir(&[(MODELS_SYS, MODELS)]);
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    assert!(!import_offered(&b, dir.path()));
    assert_eq!(import_user_config(&b, dir.path()), Import::default());
    assert_eq!(fake::writes(&log), Vec::<String>::new());
}

#[test]
fn import_skips_the_files_the_user_does_not_have() {
    let dir = user_dir(&[("server.ini", SERVER)]);
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    let got = import_user_config(&b, dir.path());
    assert_eq!(got.written, [ConfigFile::Server]);
    assert_eq!(got.refused, None);
    assert_eq!(fake::writes(&log), ["write_file server@default.ini"]);
}

/// A system file that exists is never replaced: the manager's server file
/// keeps its bytes, whatever the user's server.ini holds, and nothing is
/// written for it. The model profile pool is the file the merge writes (IP7f
/// review D1): the user's profiles, switched-off ones included, join the pool
/// the manager has.
#[test]
fn import_never_overwrites_the_managers_server_file() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_file(SERVER_SYS, "[Server]\nPort = 8099\n")
        .with_file(MODELS_SYS, MANAGER_POOL);
    let files = c.files.clone();
    let got = import_user_config(&fake::backend(c), dir.path());
    assert_eq!(got.written, [ConfigFile::Models]);
    assert_eq!(got.refused, None);
    assert_eq!(
        fake::writes(&log),
        ["write_file models.ini"],
        "the server file the manager has is not written"
    );
    assert_eq!(
        files.lock().unwrap().get(SERVER_SYS).map(String::as_str),
        Some("[Server]\nPort = 8099\n")
    );
}

// ── IP7f review D1: the pool the manager already has ────────────────

/// The engine's package installs an empty `models.ini` beside the manager, so
/// an existing pool is the normal case, never an absent one: the user's
/// profiles, the switched-off ones included, are appended to it, as the
/// migration appends them to the user's own switched-on file.
#[test]
fn ip7f_the_users_profiles_join_the_pool_the_manager_already_has() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_file(MODELS_SYS, SHIPPED_POOL);
    let files = c.files.clone();
    let got = import_user_config(&fake::backend(c), dir.path());
    assert_eq!(
        got.written,
        [ConfigFile::Server, ConfigFile::Models],
        "an empty pool is no place for the user's profiles: {got:?}"
    );
    let models = files
        .lock()
        .unwrap()
        .get(MODELS_SYS)
        .cloned()
        .expect("models.ini written");
    for id in ["Qwen3.8-27B", "Qwen3.8-Flash-Next"] {
        assert!(models.contains(&format!("[{id}]")), "{id} lost: {models:?}");
    }
}

/// A pool of a manager that has run keeps every profile it holds and takes
/// every profile of the user: the merge loses neither side.
#[test]
fn ip7f_the_merge_keeps_the_managers_profiles_and_adds_the_users() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_file(MODELS_SYS, MANAGER_POOL);
    let files = c.files.clone();
    let got = import_user_config(&fake::backend(c), dir.path());
    assert_eq!(got.written, [ConfigFile::Server, ConfigFile::Models]);
    let models = files
        .lock()
        .unwrap()
        .get(MODELS_SYS)
        .cloned()
        .expect("models.ini written");
    assert!(
        models.contains("/var/lib/llama.cpp/models/DeepSeek-V3-Q5_K_M.gguf"),
        "the manager's own profile is gone: {models:?}"
    );
    for id in ["Qwen3.8-27B", "Qwen3.8-Flash-Next"] {
        assert!(models.contains(&format!("[{id}]")), "{id} lost: {models:?}");
    }
}

/// A name the pool already has is not copied twice: the pool's section stands
/// (the first copy is the one the render reads, `merge_pool`), and only the
/// names the pool has not are appended.
#[test]
fn ip7f_a_name_the_pool_has_keeps_the_pools_section() {
    let dir = user_dir(&[
        ("server.ini", SERVER),
        (PRESETS_USER, MODELS),
        (DISABLED_USER, DISABLED_COLLISION),
    ]);
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_file(MODELS_SYS, MANAGER_POOL);
    let files = c.files.clone();
    import_user_config(&fake::backend(c), dir.path());
    let models = files
        .lock()
        .unwrap()
        .get(MODELS_SYS)
        .cloned()
        .expect("models.ini written");
    assert_eq!(
        models.matches("[DeepSeek-V3]").count(),
        1,
        "the colliding name copied twice: {models:?}"
    );
    assert!(
        models.contains("/var/lib/llama.cpp/models/DeepSeek-V3-Q5_K_M.gguf"),
        "the pool's section replaced: {models:?}"
    );
    assert!(
        !models.contains("DeepSeek-V3-user-copy.gguf"),
        "the user's copy took the pool's section: {models:?}"
    );
    assert!(
        models.contains("[Qwen3.8-Flash-Next]"),
        "the name the pool has not is lost: {models:?}"
    );
}

/// IP7f review 2 D2: a user section whose name the manager's pool already
/// holds is not imported, the pool's section wins (IP7f review D1), so it
/// gets NO entry in the `unassigned` profile: an entry naming that id points
/// at the manager's section, not at the user's copy the merge dropped, and
/// its keys are the lost copy's. The names that joined the pool keep their
/// entries.
#[test]
fn ip7f_a_colliding_name_gets_no_unassigned_entry() {
    let dir = user_dir(&[
        ("server.ini", SERVER),
        (PRESETS_USER, MODELS),
        (DISABLED_USER, DISABLED_COLLISION),
    ]);
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_file(MODELS_SYS, MANAGER_POOL);
    let entries = c.entries_set.clone();
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    for verb in ["add_instance_profile_model", "set_instance_profile_model"] {
        assert!(
            !acts
                .iter()
                .any(|e| e == &format!("{verb} unassigned DeepSeek-V3")),
            "IP7f review 2 D2: the pool's section won the name, so the user's \
             copy gets no entry: {acts:?}"
        );
    }
    let unassigned: Vec<String> = entries
        .lock()
        .unwrap()
        .iter()
        .filter(|(profile, _, _)| profile == "unassigned")
        .map(|(_, model, _)| model.clone())
        .collect();
    assert!(
        !unassigned.iter().any(|m| m == "DeepSeek-V3"),
        "IP7f review 2 D2: an unassigned entry names the pool's winner: {unassigned:?}"
    );
    let moved: Vec<(String, String)> = entries
        .lock()
        .unwrap()
        .iter()
        .find(|(profile, model, _)| profile == "unassigned" && model == "Qwen3.8-Flash-Next")
        .map(|(_, _, keys)| keys.clone())
        .expect("the name the pool has not keeps its entry and its moved keys");
    assert_eq!(moved, vec![("n-gpu-layers".to_string(), "20".to_string())]);
}

/// The merge is the migration's, so it is its own mirror: run over a pool that
/// already holds every user profile it answers that pool unchanged, writing
/// nothing, and the offer is gone.
#[test]
fn ip7f_a_pool_that_holds_every_user_profile_is_left_as_it_is() {
    let dir = all_three();
    mark_imported(dir.path());
    let (merged, _) = pai_core::migrate_model::merged_pool(MODELS, DISABLED);
    let log = fake::log();
    // The finished state (IP7f review 3): the pool holds the user's profiles AND
    // the `unassigned` profile lists them, which is what the offer reads.
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_file(SERVER_SYS, "[Server]\nPort = 8099\n")
        .with_file(MODELS_SYS, &merged)
        .with_profile_entry_keys(
            "unassigned",
            "default",
            "Qwen3.8-Flash-Next",
            &[("n-gpu-layers", "99")],
        );
    let files = c.files.clone();
    let b = fake::backend(c);
    assert_eq!(import_user_config(&b, dir.path()), Import::default());
    assert_eq!(
        fake::writes(&log),
        Vec::<String>::new(),
        "a pool that is already merged is not written again"
    );
    // IP7f review 4: a finished import leaves a listed entry as it is: the
    // user's later edits of its keys survive a rerun.
    let acts = fake::actions(&log);
    assert!(
        !acts
            .iter()
            .any(|e| e.starts_with("set_instance_profile_model")
                || e.starts_with("add_instance_profile_model")
                || e.starts_with("create_instance_profile")),
        "a listed entry is neither added nor set again: {acts:?}"
    );
    assert_eq!(
        files.lock().unwrap().get(MODELS_SYS).map(String::as_str),
        Some(merged.as_str()),
        "the pool's bytes changed"
    );
    assert!(
        !import_offered(&b, dir.path()),
        "the manager holds every profile the user has: the offer ends"
    );
}

/// The offer asks for the profiles, not for the file: the manager's pool not
/// holding the user's profiles keeps the offer standing (IP7f review D1).
#[test]
fn ip7f_import_is_offered_while_a_user_profile_is_out_of_the_pool() {
    let dir = all_three();
    let log = fake::log();
    let b = fake::backend(
        FakeClient::new(&log, InstanceState::Inactive)
            .with_file(SERVER_SYS, "[Server]\nPort = 8099\n")
            .with_file(MODELS_SYS, MANAGER_POOL),
    );
    assert!(
        import_offered(&b, dir.path()),
        "the pool holds none of the user's profiles"
    );
}

// ── IP7f review D2: the entries need the profile they go into ───────

/// IP7f review 4 (point 1): only a user section that carries moved keys gets an
/// `unassigned` entry, as `migrate_model` keeps only such orphans. MODELS'
/// `load-on-startup` is a placement key, so a section of only `model` and a
/// sampling key (`temp`, a stay key) is added: it gets no add and no set.
#[test]
fn ip7f_a_section_with_no_moved_keys_gets_no_unassigned_entry() {
    let plain = format!("{MODELS}[Plain]\r\nmodel = /mnt/data/models/Plain.gguf\r\ntemp = 0.7\r\n");
    let dir = user_dir(&[
        ("server.ini", SERVER),
        (PRESETS_USER, &plain),
        (DISABLED_USER, DISABLED),
    ]);
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive);
    let entries = c.entries_set.clone();
    let profiles = c.profiles.clone();
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    assert!(
        !acts.iter().any(|e| e.ends_with(" Plain")),
        "no moved key, no entry: {acts:?}"
    );
    assert!(
        acts.iter()
            .any(|e| e == "add_instance_profile_model unassigned Qwen3.8-Flash-Next"),
        "the section with moved keys keeps its entry: {acts:?}"
    );
    assert!(entries.lock().unwrap().iter().all(|(_, m, _)| m != "Plain"));
    let listed = profiles
        .lock()
        .unwrap()
        .iter()
        .find(|p| p.id == "unassigned")
        .map(|p| p.entries.clone())
        .unwrap_or_default();
    assert_eq!(
        listed,
        vec!["Qwen3.8-27B".to_string(), "Qwen3.8-Flash-Next".to_string()]
    );
}

/// IP7f review 4 (point 2): the import is done once the marker holds the hash
/// of the disabled file. An `unassigned` entry the user deleted afterwards is not an unfinished import: no offer, no add, no
/// set, no write.
#[test]
fn ip7f_an_entry_the_user_deleted_after_the_import_is_not_offered_again() {
    let dir = all_three();
    mark_imported(dir.path());
    let (merged, _) = pai_core::migrate_model::merged_pool(MODELS, DISABLED);
    let log = fake::log();
    let b = fake::backend(
        FakeClient::new(&log, InstanceState::Inactive)
            .with_file(SERVER_SYS, "[Server]\nPort = 8099\n")
            .with_file(MODELS_SYS, &merged)
            .with_profile_entries("unassigned", "default", &[]),
    );
    assert!(
        !import_offered(&b, dir.path()),
        "the marker matches: the missing entry is the user's doing"
    );
    assert_eq!(import_user_config(&b, dir.path()), Import::default());
    let acts = fake::actions(&log);
    assert!(
        !acts.iter().any(|e| e.contains("instance_profile_model")),
        "the deleted entry is not added back: {acts:?}"
    );
}

/// IP7f review 4: the marker is written only after the pool and every entry
/// landed, and holds the hash of the disabled file it imported.
#[test]
fn ip7f_the_marker_is_written_after_the_entries_landed_with_the_files_hash() {
    let dir = all_three();
    assert_eq!(marker(dir.path()), None);
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    let got = import_user_config(&b, dir.path());
    assert_eq!(got.refused, None, "{got:?}");
    assert_eq!(marker(dir.path()), Some(pool_hash(MODELS, DISABLED)));
    assert!(!import_offered(&b, dir.path()), "marked: the offer ends");
}

/// IP7f review 4: a refused entry leaves no marker, so the offer stands.
#[test]
fn ip7f_a_failed_entry_leaves_no_marker() {
    let dir = all_three();
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_set_entry = Some(ClientError::NotAuthorized);
    let b = fake::backend(c);
    import_user_config(&b, dir.path());
    assert_eq!(
        marker(dir.path()),
        None,
        "no marker before the entries landed"
    );
    assert!(import_offered(&b, dir.path()));
}

/// IP7f review 4: editing `presets.ini.disabled` after the import changes its
/// hash, so the import is offered again.
#[test]
fn ip7f_editing_the_disabled_file_after_the_import_offers_it_again() {
    let dir = all_three();
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    import_user_config(&b, dir.path());
    assert!(!import_offered(&b, dir.path()));
    std::fs::write(
        dir.path().join(DISABLED_USER),
        format!("{DISABLED}[Another]\r\nmodel = /m/a.gguf\r\nctx-size = 4096\r\n"),
    )
    .expect("edit");
    assert!(
        import_offered(&b, dir.path()),
        "the hash no longer matches the marker"
    );
}

/// A node's pool has no `unassigned` section before the migration writes it,
/// and the node the import runs on has not run one: the import creates the
/// profile before the entries that go into it, as `migrate_model` does. A
/// profile nobody created refuses every entry, and the moved keys of the
/// user's sections are lost.
#[test]
fn ip7f_the_unassigned_profile_is_created_before_the_entries() {
    let dir = all_three();
    let log = fake::log();
    import_user_config(
        &fake::backend(FakeClient::new(&log, InstanceState::Inactive)),
        dir.path(),
    );
    let acts = fake::actions(&log);
    let created = acts
        .iter()
        .position(|e| e == "create_instance_profile unassigned");
    let added = acts
        .iter()
        .position(|e| e == "add_instance_profile_model unassigned Qwen3.8-Flash-Next");
    let saved = acts
        .iter()
        .position(|e| e == "set_instance_profile_model unassigned Qwen3.8-Flash-Next");
    assert!(
        created.is_some(),
        "the pool has no unassigned profile: the import must create it: {acts:?}"
    );
    let (created, added, saved) = (created.unwrap(), added.unwrap(), saved.unwrap());
    assert!(
        created < added && added < saved,
        "the profile, then its entry, then its keys: {acts:?}"
    );
}

/// A refused entry is told to the user as a refused file is: the placement
/// keys that did not move are the user's to set again, and losing them in
/// silence is the data loss (IP7f review D2). IP7f review 3 retargets the
/// `written` expectation: the pool goes over before the entries (the manager's
/// add reads `models.ini`), so the row is refused after its write, and the
/// refused file is the one that is not counted as written.
#[test]
fn ip7f_a_refused_entry_is_reported() {
    let dir = all_three();
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_set_entry = Some(ClientError::NotAuthorized);
    let got = import_user_config(&fake::backend(c), dir.path());
    assert_eq!(
        got.written,
        [ConfigFile::Server],
        "IP7f review 3: the entry refused inside the models row leaves that row \
         unwritten: {got:?}"
    );
    assert_eq!(
        got.refused,
        Some((ConfigFile::Models, ClientError::NotAuthorized.text())),
        "the entry the manager refused is reported: {got:?}"
    );
}

/// IP7f review 3 (order a): the pool goes over BEFORE the entries, so a
/// partial hand-over is models.ini written, one entry landed, the next refused.
/// The rerun finds the pool merged, so it writes no file, lands the entry the
/// first run lost and sets its moved keys, and the offer stands the whole way,
/// so that rerun is asked.
#[test]
fn ip7f_after_a_failed_entry_the_second_import_lands_the_entries() {
    let dir = all_three();
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_set_entry = Some(ClientError::NotAuthorized);
    let files = c.files.clone();
    let profiles = c.profiles.clone();
    let entries = c.entries_set.clone();
    let b = fake::backend(c);
    let got = import_user_config(&b, dir.path());
    assert_eq!(
        got.refused,
        Some((ConfigFile::Models, ClientError::NotAuthorized.text())),
        "the refused entry is reported against the file it belongs to: {got:?}"
    );
    let models = files.lock().unwrap().get(MODELS_SYS).cloned().expect(
        "IP7f review 3: models.ini goes over before its entries, so the \
                 manager's add accepts the user's models",
    );
    for id in ["Qwen3.8-27B", "Qwen3.8-Flash-Next"] {
        assert!(models.contains(&format!("[{id}]")), "{id} lost: {models:?}");
    }

    // The refusal gone (the user fixed the cause and imports again): the pool is
    // already merged, so the rerun has no file left to write and lands entries.
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.files = files.clone();
    c.profiles = profiles.clone();
    c.entries_set = entries.clone();
    let again = import_user_config(&fake::backend(c), dir.path());
    assert_eq!(again.refused, None, "the second run: {again:?}");
    assert_eq!(
        again.written,
        Vec::<ConfigFile>::new(),
        "IP7f review 3: the pool went over in the first run, the rerun has only \
         the entries left: {again:?}"
    );
    let models = files
        .lock()
        .unwrap()
        .get(MODELS_SYS)
        .cloned()
        .expect("models.ini");
    for id in ["Qwen3.8-27B", "Qwen3.8-Flash-Next"] {
        assert!(models.contains(&format!("[{id}]")), "{id} lost: {models:?}");
    }
    for key in ["n-gpu-layers", "ctx-size"] {
        assert!(
            !models.contains(key),
            "the finished pool keeps {key}: {models:?}"
        );
    }
    let moved: Vec<(String, String)> = entries
        .lock()
        .unwrap()
        .iter()
        .find(|(profile, model, _)| profile == "unassigned" && model == "Qwen3.8-Flash-Next")
        .map(|(_, _, keys)| keys.clone())
        .expect(
            "IP7f review 3: the second run lands the refused entry with its \
                 moved keys",
        );
    assert_eq!(
        moved,
        vec![
            ("n-gpu-layers".to_string(), "20".to_string()),
            ("ctx-size".to_string(), "8192".to_string()),
        ]
    );
}

/// IP7f review 5 (point 2, refined): a listed entry that holds keys is left as it
/// is (no add, no set); a listed entry with NO keys (its add landed, its set was
/// refused) gets its keys set, without a second add. The first run here stops at
/// the refused set of Qwen3.8-27B: its entry is listed and empty, and
/// Qwen3.8-Flash-Next is not added yet. The client reads an entry's keys out of
/// the pool text `GetInstanceProfile` answers.
#[test]
fn ip7f_the_rerun_sets_an_empty_listed_entry_and_adds_the_missing_one() {
    let dir = all_three();
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_set_entry = Some(ClientError::NotAuthorized);
    let files = c.files.clone();
    let profiles = c.profiles.clone();
    let entries = c.entries_set.clone();
    import_user_config(&fake::backend(c), dir.path());

    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.files = files;
    c.profiles = profiles;
    c.entries_set = entries.clone();
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    assert!(
        !acts
            .iter()
            .any(|e| e == "add_instance_profile_model unassigned Qwen3.8-27B"),
        "Qwen3.8-27B is listed: no second add: {acts:?}"
    );
    for id in ["Qwen3.8-27B", "Qwen3.8-Flash-Next"] {
        assert!(
            acts.iter()
                .any(|e| e == &format!("set_instance_profile_model unassigned {id}")),
            "{id}: empty or new, its keys are set: {acts:?}"
        );
    }
    assert!(
        acts.iter()
            .any(|e| e == "add_instance_profile_model unassigned Qwen3.8-Flash-Next"),
        "the entry the first run never reached is added: {acts:?}"
    );
}

/// IP7f review 5 (point 2, refined): an unfinished import (no marker) whose
/// listed entry holds keys the user edited keeps them: no add, no set.
#[test]
fn ip7f_an_unfinished_run_keeps_the_keys_of_a_non_empty_listed_entry() {
    let dir = all_three();
    let (merged, _) = pai_core::migrate_model::merged_pool(MODELS, DISABLED);
    let log = fake::log();
    let b = fake::backend(
        FakeClient::new(&log, InstanceState::Inactive)
            .with_file(SERVER_SYS, "[Server]\nPort = 8099\n")
            .with_file(MODELS_SYS, &merged)
            .with_profile_entry_keys(
                "unassigned",
                "default",
                "Qwen3.8-Flash-Next",
                &[("n-gpu-layers", "99")],
            ),
    );
    import_user_config(&b, dir.path());
    let acts = fake::actions(&log);
    assert!(
        !acts
            .iter()
            .any(|e| e.ends_with(" unassigned Qwen3.8-Flash-Next")),
        "the edited entry is neither added nor set: {acts:?}"
    );
    assert!(
        acts.iter()
            .any(|e| e == "set_instance_profile_model unassigned Qwen3.8-27B"),
        "the entry the run adds gets its keys: {acts:?}"
    );
}

/// IP7f review 5 (point 2): an edit of the disabled file after a finished import
/// re-offers it, and the run leaves every listed entry alone: only the entry of
/// the section the edit added is added and set.
#[test]
fn ip7f_a_reoffered_run_leaves_the_listed_entries_alone() {
    let dir = all_three();
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    import_user_config(&b, dir.path());
    std::fs::write(
        dir.path().join(DISABLED_USER),
        format!("{DISABLED}[Another]\r\nmodel = /m/a.gguf\r\nn-gpu-layers = 4\r\n"),
    )
    .expect("edit");
    assert!(import_offered(&b, dir.path()));
    let before = fake::actions(&log).len();
    import_user_config(&b, dir.path());
    let acts = fake::actions(&log)[before..].to_vec();
    for id in ["Qwen3.8-27B", "Qwen3.8-Flash-Next"] {
        assert!(
            !acts
                .iter()
                .any(|e| e.ends_with(&format!(" unassigned {id}"))),
            "{id} is listed: its keys stay as the user left them: {acts:?}"
        );
    }
    assert!(
        acts.iter()
            .any(|e| e == "set_instance_profile_model unassigned Another"),
        "the new section's entry is added and set: {acts:?}"
    );
}

/// IP7f review 5 (point 1): the marker hashes the whole pool, so a user with
/// presets.ini alone (no disabled file) is not "marked" before the import ran:
/// with the pool already over and the entry missing, the offer stands and the
/// run adds the entry with its moved keys.
#[test]
fn ip7f_a_user_with_presets_ini_alone_is_not_marked_before_the_entries_landed() {
    let dir = user_dir(&[("server.ini", SERVER), (PRESETS_USER, MODELS)]);
    let (merged, _) = pai_core::migrate_model::merged_pool(MODELS, "");
    let log = fake::log();
    let b = fake::backend(
        FakeClient::new(&log, InstanceState::Inactive)
            .with_file(SERVER_SYS, "[Server]\nPort = 8099\n")
            .with_file(MODELS_SYS, &merged)
            .with_profile_entries("unassigned", "default", &[]),
    );
    assert!(
        import_offered(&b, dir.path()),
        "no marker and the entry of load-on-startup is missing"
    );
    import_user_config(&b, dir.path());
    let acts = fake::actions(&log);
    assert!(
        acts.iter()
            .any(|e| e == "set_instance_profile_model unassigned Qwen3.8-27B"),
        "the moved keys of presets.ini land: {acts:?}"
    );
    assert_eq!(marker(dir.path()), Some(pool_hash(MODELS, "")));
    assert!(!import_offered(&b, dir.path()));
}

/// IP7f review 5 (point 1): an edit of presets.ini re-offers a finished import.
#[test]
fn ip7f_editing_presets_ini_after_the_import_offers_it_again() {
    let dir = all_three();
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    import_user_config(&b, dir.path());
    assert!(!import_offered(&b, dir.path()));
    std::fs::write(
        dir.path().join(PRESETS_USER),
        MODELS.replace("Q8_0", "Q4_K_M"),
    )
    .expect("edit");
    assert!(
        import_offered(&b, dir.path()),
        "no section was added: only the pool hash changed"
    );
}

/// IP7f review 3: the offer tracks the entries, not the pool alone. The pool
/// goes over first, so a refused entry leaves a pool holding every user
/// profile: `pool_holds` alone would end the offer there and strand the moved
/// keys. While the `unassigned` entry of the user's moved keys is missing the
/// offer stands; once it lands, the offer ends.
#[test]
fn ip7f_the_offer_stands_while_the_unassigned_entry_of_a_moved_key_is_missing() {
    let dir = all_three();
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_set_entry = Some(ClientError::NotAuthorized);
    let files = c.files.clone();
    let profiles = c.profiles.clone();
    let b = fake::backend(c);
    let got = import_user_config(&b, dir.path());
    assert_eq!(
        got.refused,
        Some((ConfigFile::Models, ClientError::NotAuthorized.text())),
        "the run stops at the refused entry: {got:?}"
    );
    assert!(
        import_offered(&b, dir.path()),
        "IP7f review 3: the pool holds every user profile and the entry of the \
         moved keys is missing: the offer must stand"
    );

    // The refusal gone: the rerun lands the entry, and the offer ends.
    let mut c = FakeClient::new(&fake::log(), InstanceState::Inactive);
    c.files = files;
    c.profiles = profiles;
    let b = fake::backend(c);
    let again = import_user_config(&b, dir.path());
    assert_eq!(again.refused, None, "the rerun lands the entry: {again:?}");
    assert!(
        !import_offered(&b, dir.path()),
        "IP7f review 3: the entry of the moved keys landed: the offer ends"
    );
}

/// A refusal (a content check, the user cancelling polkit) stops the
/// hand-over at that file: what was written stays, nothing after it is
/// tried, the refusal's text is reported. Run again once the cause is
/// gone, it writes only what is left. IP7f: the hand-over writes two
/// files, the server profile and the merged models pool.
#[test]
fn a_refusal_stops_at_that_file_and_a_second_run_writes_what_is_left() {
    let order = [
        (ConfigFile::Server, SERVER_SYS),
        (ConfigFile::Models, MODELS_SYS),
    ];
    for at in 0..order.len() {
        for e in [ClientError::Invalid(refusal()), ClientError::NotAuthorized] {
            let (file, name) = order[at];
            let label = format!("{name} {e:?}");
            let dir = all_three();
            let before = snapshot(dir.path());
            let log = fake::log();
            let mut c = FakeClient::new(&log, InstanceState::Inactive);
            c.fail_write_of.insert(name.to_string(), e.clone());
            let files = c.files.clone();
            let got = import_user_config(&fake::backend(c), dir.path());
            let earlier: Vec<ConfigFile> = order[..at].iter().map(|(f, _)| *f).collect();
            assert_eq!(got.written, earlier, "{label}");
            assert_eq!(got.refused, Some((file, e.text())), "{label}");
            let tried: Vec<String> = order[..=at]
                .iter()
                .map(|(_, n)| format!("write_file {n}"))
                .collect();
            assert_eq!(fake::writes(&log), tried, "{label}: nothing after");
            let held: Vec<String> = files.lock().unwrap().keys().cloned().collect();
            let expected: Vec<String> = {
                let mut v: Vec<String> = order[..at].iter().map(|(_, n)| n.to_string()).collect();
                v.sort();
                v
            };
            assert_eq!(held, expected, "{label}: what was written stays");
            assert_eq!(snapshot(dir.path()), before, "{label}: user untouched");

            // Again, the refusal gone: only what is left.
            let log = fake::log();
            let mut c = FakeClient::new(&log, InstanceState::Inactive);
            c.files = files.clone();
            let again = import_user_config(&fake::backend(c), dir.path());
            let rest: Vec<ConfigFile> = order[at..].iter().map(|(f, _)| *f).collect();
            assert_eq!(again.written, rest, "{label}: the second run");
            assert_eq!(again.refused, None, "{label}: the second run");
            let files = files.lock().unwrap().clone();
            assert_eq!(files.get(SERVER_SYS).map(String::as_str), Some(SERVER));
            let models = files
                .get(MODELS_SYS)
                .map(String::as_str)
                .expect("models.ini");
            assert!(models.contains("[Qwen3.8-27B]"), "{label}: {models:?}");
            assert!(
                models.contains("[Qwen3.8-Flash-Next]"),
                "{label}: the appended section is missing: {models:?}"
            );
            assert!(
                !files.contains_key(DISABLED_SYS),
                "{label}: IP7f: models.ini.disabled written"
            );
        }
    }
}

/// No manager: stopped at the first file with the client's text,
/// nothing written.
#[test]
fn import_with_no_manager_stops_at_the_first_file() {
    let dir = all_three();
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_read = Some(ClientError::Unavailable);
    c.fail_write = Some(ClientError::Unavailable);
    let got = import_user_config(&fake::backend(c), dir.path());
    assert_eq!(got.written, []);
    assert_eq!(
        got.refused,
        Some((ConfigFile::Server, ClientError::Unavailable.text()))
    );
    assert_eq!(fake::writes(&log), Vec::<String>::new(), "no write tried");
}

/// A per-user file that cannot be read (a directory in its place) stops
/// the hand-over there with an error; it is not skipped as missing.
#[test]
fn an_unreadable_user_file_stops_the_hand_over_there() {
    let dir = user_dir(&[("server.ini", SERVER), (DISABLED_USER, DISABLED)]);
    std::fs::create_dir(dir.path().join(PRESETS_USER)).expect("dir in its place");
    let log = fake::log();
    let got = import_user_config(
        &fake::backend(FakeClient::new(&log, InstanceState::Inactive)),
        dir.path(),
    );
    assert_eq!(got.written, [ConfigFile::Server]);
    match &got.refused {
        Some((ConfigFile::Models, text)) => assert!(!text.is_empty()),
        other => panic!("stopped at models.ini with a text: {other:?}"),
    }
    assert_eq!(fake::writes(&log), ["write_file server@default.ini"]);
}

/// Done once, done: a second run writes nothing, asks no add of a model the
/// profile lists, and the offer is gone. IP7f review 3 (order b): the entries
/// land after the pool, so the state a finished hand-over leaves is the merged
/// pool AND the `unassigned` entries; its rerun finds both and does nothing.
#[test]
fn import_twice_writes_nothing_the_second_time() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive);
    let files = c.files.clone();
    let profiles = c.profiles.clone();
    assert_eq!(
        import_user_config(&fake::backend(c), dir.path())
            .written
            .len(),
        2
    );
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.files = files;
    c.profiles = profiles;
    let b = fake::backend(c);
    assert_eq!(import_user_config(&b, dir.path()), Import::default());
    assert!(!import_offered(&b, dir.path()));
    assert_eq!(fake::writes(&log), Vec::<String>::new());
    let acts = fake::actions(&log);
    assert!(
        !acts
            .iter()
            .any(|e| e.starts_with("add_instance_profile_model")),
        "IP7f review 3: every entry is listed, so the rerun asks no add (the \
         manager refuses a listed model as `instance-profile-model-listed`): {acts:?}"
    );
}

/// The instance `default` runs the server profile `big`: the user's
/// `server.ini` goes to `server@big.ini`, the file the instance uses, and
/// never to the file of the id.
#[test]
fn the_server_file_goes_to_the_profile_the_manager_names() {
    let dir = user_dir(&[("server.ini", SERVER)]);
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_instance("default", "big", 8080);
    let files = c.files.clone();
    assert_eq!(
        import_user_config(&fake::backend(c), dir.path()),
        Import {
            written: vec![ConfigFile::Server],
            refused: None
        }
    );
    assert_eq!(
        fake::writes(&log),
        ["write_file server@big.ini"],
        "no write names server@default.ini"
    );
    let files = files.lock().unwrap();
    assert_eq!(
        files.get("server@big.ini").map(String::as_str),
        Some(SERVER),
        "the user's bytes, in the profile's file"
    );
    assert!(
        !files.contains_key(SERVER_SYS),
        "the file of the id is not the target: {files:?}"
    );
}

/// The manager has the profile's file: the hand over is done, with no
/// `server@default.ini` anywhere.
#[test]
fn having_the_profile_file_is_having_the_server_file() {
    let dir = user_dir(&[("server.ini", SERVER)]);
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_instance("default", "big", 8080)
        .with_file("server@big.ini", "[Server]\r\nPort = 8080\r\n");
    let b = fake::backend(c);
    assert!(
        !import_offered(&b, dir.path()),
        "the manager has the file the instance reads"
    );
    assert_eq!(import_user_config(&b, dir.path()), Import::default());
    assert_eq!(fake::writes(&log), Vec::<String>::new());
}
