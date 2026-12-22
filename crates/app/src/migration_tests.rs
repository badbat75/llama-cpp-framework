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

fn refusal() -> pai_core::checks::Refusal {
    pai_core::checks::Refusal {
        key: "not-whole-number-in-range",
        values: ["Port", "99999", "1", "65535"].map(String::from).to_vec(),
    }
}

// ── When it is offered ──────────────────────────────────────────────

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
    let c = FakeClient::new(&log, InstanceState::Inactive).with_names(default_server());
    let files = c.files.clone();
    let profiles = c.profiles.clone();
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
    // Each entry is set under the Shadow id its add drew (STEP 31), read back
    // from the pool by `same-as` after the run.
    let s27 = fake::shadow_of(&profiles, "drawn-profile", "Qwen3.8-27B")
        .expect("IP7f: the 27B Shadow is drawn");
    let sfl = fake::shadow_of(&profiles, "drawn-profile", "Qwen3.8-Flash-Next")
        .expect("IP7f: the Flash-Next Shadow is drawn");
    assert_eq!(
        fake::actions(&log),
        vec![
            "write_file server@default.ini".to_string(),
            "write_file models.ini".to_string(),
            "create_instance_profile_named name=unassigned server=default from=".to_string(),
            "add_instance_profile_model drawn-profile Qwen3.8-27B".to_string(),
            format!("set_instance_profile_model drawn-profile {s27}"),
            "add_instance_profile_model drawn-profile Qwen3.8-Flash-Next".to_string(),
            format!("set_instance_profile_model drawn-profile {sfl}"),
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
    let c = FakeClient::new(&log, InstanceState::Inactive).with_names(default_server());
    let files = c.files.clone();
    let entries = c.entries_set.clone();
    let profiles = c.profiles.clone();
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
    let shadow = fake::shadow_of(&profiles, "drawn-profile", "Qwen3.8-Flash-Next")
        .expect("IP7f: the Flash-Next Shadow is drawn");
    let moved: Vec<(String, String)> = entries
        .lock()
        .unwrap()
        .iter()
        .find(|(profile, model, _)| profile == "drawn-profile" && model == &shadow)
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
        .with_names(default_server())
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
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_names(default_server())
        .with_file(MODELS_SYS, SHIPPED_POOL);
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
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_names(default_server())
        .with_file(MODELS_SYS, MANAGER_POOL);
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
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_names(default_server())
        .with_file(MODELS_SYS, MANAGER_POOL);
    let entries = c.entries_set.clone();
    let profiles = c.profiles.clone();
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    for verb in ["add_instance_profile_model", "set_instance_profile_model"] {
        assert!(
            !acts
                .iter()
                .any(|e| e == &format!("{verb} drawn-profile DeepSeek-V3")),
            "IP7f review 2 D2: the pool's section won the name, so the user's \
             copy gets no entry: {acts:?}"
        );
    }
    assert!(
        fake::shadow_of(&profiles, "drawn-profile", "DeepSeek-V3").is_none(),
        "IP7f review 2 D2: the unassigned profile holds a Shadow of the pool's winner"
    );
    let shadow = fake::shadow_of(&profiles, "drawn-profile", "Qwen3.8-Flash-Next")
        .expect("IP7f: the Flash-Next Shadow is drawn");
    let moved: Vec<(String, String)> = entries
        .lock()
        .unwrap()
        .iter()
        .find(|(profile, model, _)| profile == "drawn-profile" && model == &shadow)
        .map(|(_, _, keys)| keys.clone())
        .expect("the name the pool has not keeps its entry and its moved keys");
    assert_eq!(moved, vec![("n-gpu-layers".to_string(), "20".to_string())]);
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
    let c = FakeClient::new(&log, InstanceState::Inactive).with_names(default_server());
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
            .any(|e| e == "add_instance_profile_model drawn-profile Qwen3.8-Flash-Next"),
        "the section with moved keys keeps its entry: {acts:?}"
    );
    assert!(entries.lock().unwrap().iter().all(|(_, m, _)| m != "Plain"));
    let listed = profiles
        .lock()
        .unwrap()
        .iter()
        .find(|p| p.id == "drawn-profile")
        .map(|p| p.entries.clone())
        .unwrap_or_default();
    let s27 = fake::shadow_of(&profiles, "drawn-profile", "Qwen3.8-27B")
        .expect("IP7f: the 27B Shadow is drawn");
    let sfl = fake::shadow_of(&profiles, "drawn-profile", "Qwen3.8-Flash-Next")
        .expect("IP7f: the Flash-Next Shadow is drawn");
    assert_eq!(
        listed,
        vec![s27, sfl],
        "the two moved sections' Shadows, in the pool's order, and no Shadow of Plain"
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
    let c = FakeClient::new(&log, InstanceState::Inactive).with_names(default_server());
    let profiles = c.profiles.clone();
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    let shadow = fake::shadow_of(&profiles, "drawn-profile", "Qwen3.8-Flash-Next")
        .expect("IP7f: the Flash-Next Shadow is drawn");
    let created = acts
        .iter()
        .position(|e| e == "create_instance_profile_named name=unassigned server=default from=");
    let added = acts
        .iter()
        .position(|e| e == "add_instance_profile_model drawn-profile Qwen3.8-Flash-Next");
    let saved = acts
        .iter()
        .position(|e| *e == format!("set_instance_profile_model drawn-profile {shadow}"));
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
    let mut c = FakeClient::new(&log, InstanceState::Inactive).with_names(default_server());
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
    let mut c = FakeClient::new(&log, InstanceState::Inactive).with_names(default_server());
    c.fail_set_entry = Some(ClientError::NotAuthorized);
    let files = c.files.clone();
    let profiles = c.profiles.clone();
    let entries = c.entries_set.clone();
    let names = c.names.clone();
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
    c.names = names.clone();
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
    let shadow = fake::shadow_of(&profiles, "drawn-profile", "Qwen3.8-Flash-Next")
        .expect("IP7f: the Flash-Next Shadow is drawn");
    let moved: Vec<(String, String)> = entries
        .lock()
        .unwrap()
        .iter()
        .find(|(profile, model, _)| profile == "drawn-profile" && model == &shadow)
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
    let mut c = FakeClient::new(&log, InstanceState::Inactive).with_names(default_server());
    c.fail_set_entry = Some(ClientError::NotAuthorized);
    let files = c.files.clone();
    let profiles = c.profiles.clone();
    let entries = c.entries_set.clone();
    let names = c.names.clone();
    import_user_config(&fake::backend(c), dir.path());

    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.files = files;
    c.profiles = profiles.clone();
    c.entries_set = entries.clone();
    c.names = names.clone();
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    assert!(
        !acts
            .iter()
            .any(|e| e == "add_instance_profile_model drawn-profile Qwen3.8-27B"),
        "Qwen3.8-27B is listed: no second add: {acts:?}"
    );
    for id in ["Qwen3.8-27B", "Qwen3.8-Flash-Next"] {
        let shadow = fake::shadow_of(&profiles, "drawn-profile", id)
            .expect("IP7f: the Shadow of the model is drawn");
        assert!(
            acts.iter()
                .any(|e| e == &format!("set_instance_profile_model drawn-profile {shadow}")),
            "{id}: empty or new, its keys are set: {acts:?}"
        );
    }
    assert!(
        acts.iter()
            .any(|e| e == "add_instance_profile_model drawn-profile Qwen3.8-Flash-Next"),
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
    // The user's edited Shadow of Flash-Next as the manager holds it (STEP 31):
    // an entry keyed by its drawn id, `same-as` the model, holding the keys. A
    // plain entry is migrated to a Shadow at the manager's start, before any import.
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_file(SERVER_SYS, "[Server]\nPort = 8099\n")
        .with_file(MODELS_SYS, &merged)
        .with_shadow(
            "unassigned",
            "default",
            "1f2e3d4c",
            "Qwen3.8-Flash-Next",
            &[("n-gpu-layers", "99")],
        );
    let profiles = c.profiles.clone();
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    assert!(
        !acts
            .iter()
            .any(|e| e == "set_instance_profile_model unassigned 1f2e3d4c"),
        "the edited Shadow is neither set: {acts:?}"
    );
    assert!(
        !acts
            .iter()
            .any(|e| e.ends_with(" unassigned Qwen3.8-Flash-Next")),
        "the edited Shadow is not added again: {acts:?}"
    );
    let shadow =
        fake::shadow_of(&profiles, "unassigned", "Qwen3.8-27B").expect("the 27B Shadow is drawn");
    assert!(
        acts.iter()
            .any(|e| *e == format!("set_instance_profile_model unassigned {shadow}")),
        "the entry the run adds gets its keys: {acts:?}"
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
            let mut c = FakeClient::new(&log, InstanceState::Inactive).with_names(default_server());
            c.fail_write_of.insert(name.to_string(), e.clone());
            let files = c.files.clone();
            let names = c.names.clone();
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
            c.names = names.clone();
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

// ── V4d (2, 3): the hand-over and a profile the pool holds by name ───────

/// The manager's pool, a profile under a drawn id whose display-name is `Fast`.
const HELD_BY_NAME: &str =
    "[0a1b2c3d]\nmodel = /var/lib/llama.cpp/models/Fast.gguf\ndisplay-name = Fast\n";
/// The user's switched-off profile named `fast` (ignoring case) with one moved key.
const DISABLED_BY_NAME: &str =
    "[fast]\r\nmodel = /mnt/data/models/Fast.gguf\r\nn-gpu-layers = 20\r\n";

/// V4d 2 (red): the hand-over does not write a second profile of a name the
/// manager's pool already holds under a drawn id; the pool stays byte for byte.
#[test]
fn v4d_2_the_hand_over_does_not_append_a_profile_the_pool_holds_by_name() {
    let dir = user_dir(&[
        ("server.ini", SERVER),
        (PRESETS_USER, MODELS),
        (DISABLED_USER, DISABLED_BY_NAME),
    ]);
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_file(MODELS_SYS, HELD_BY_NAME);
    let files = c.files.clone();
    import_user_config(&fake::backend(c), dir.path());
    let models = files
        .lock()
        .unwrap()
        .get(MODELS_SYS)
        .cloned()
        .expect("models.ini");
    let ids: Vec<String> = pai_core::ini::parse_sections(&models)
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(ids, ["0a1b2c3d", "Qwen3.8-27B"], "{models:?}");
}

/// V4d 3 (red unless the coder fixed it): the entries of the `unassigned`
/// instance profile never name a user profile the pool holds by name: an
/// entry under `fast` points at no profile of the manager.
#[test]
fn v4d_3_no_unassigned_entry_for_a_profile_the_pool_holds_by_name() {
    let dir = user_dir(&[
        ("server.ini", SERVER),
        (PRESETS_USER, MODELS),
        (DISABLED_USER, DISABLED_BY_NAME),
    ]);
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_file(MODELS_SYS, HELD_BY_NAME);
    let entries = c.entries_set.clone();
    import_user_config(&fake::backend(c), dir.path());
    let named: Vec<String> = entries
        .lock()
        .unwrap()
        .iter()
        .filter(|(p, m, _)| p == "unassigned" && m.eq_ignore_ascii_case("fast"))
        .map(|(_, m, _)| m.clone())
        .collect();
    assert!(named.is_empty(), "an entry names the held name: {named:?}");
}

// ── M7: the profiles are found by name, the ids a manager drew ──────────

/// A row of `profile_names` (the manager's display names, M7).
fn named(kind: &str, id: &str, name: &str) -> pai_core::client::ProfileName {
    pai_core::client::ProfileName {
        kind: kind.into(),
        id: id.into(),
        name: name.into(),
    }
}

/// M7 (red): a manager that has run gives the `unassigned` profile a drawn id
/// and the display name `unassigned`. The import finds it by that name and
/// writes its entries under the id: no second profile is created.
#[test]
fn m7_the_unassigned_profile_is_found_by_its_display_name() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_names(vec![
            named("instance", "0a1b2c3d", "unassigned"),
            named("server", "9f8e7d6c", "default"),
        ])
        .with_profile_entries("0a1b2c3d", "9f8e7d6c", &[]);
    let profiles = c.profiles.clone();
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    assert!(
        !acts
            .iter()
            .any(|a| a.starts_with("create_instance_profile")),
        "M7: the profile exists under its drawn id, nothing is created: {acts:?}"
    );
    let shadow = fake::shadow_of(&profiles, "0a1b2c3d", "Qwen3.8-Flash-Next")
        .expect("M7: the Shadow of Flash-Next is drawn");
    for want in [
        "add_instance_profile_model 0a1b2c3d Qwen3.8-Flash-Next".to_string(),
        format!("set_instance_profile_model 0a1b2c3d {shadow}"),
    ] {
        assert!(
            acts.contains(&want),
            "M7: the entry goes under the id: {acts:?}"
        );
    }
}

/// M7 (guard, green today): a tree of 2.4 or an older manager keeps the profile
/// under the id `unassigned`, with no display-name row: found by id, not created.
#[test]
fn m7_an_old_tree_profile_with_id_unassigned_is_still_used() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_profile_entries(
        "unassigned",
        "default",
        &[],
    );
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    assert!(
        !acts
            .iter()
            .any(|a| a.starts_with("create_instance_profile")),
        "M7: an id `unassigned` is found, nothing is created: {acts:?}"
    );
    assert!(
        acts.contains(&"add_instance_profile_model unassigned Qwen3.8-Flash-Next".to_string()),
        "M7: the entry goes under the id: {acts:?}"
    );
}

/// M7 (red): with no `unassigned` profile, the import creates one BY NAME on the
/// server profile named `default`, and the entries use the id the create
/// answers (the fake answers `drawn-profile`), never the id `unassigned`.
#[test]
fn m7_a_missing_unassigned_profile_is_created_by_name_on_the_server_named_default() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_names(vec![
        named("server", "aaaa1111", "fast"),
        named("server", "9f8e7d6c", "default"),
    ]);
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    assert!(
        acts.contains(
            &"create_instance_profile_named name=unassigned server=9f8e7d6c from=".to_string()
        ),
        "M7: created by name on the server profile named default: {acts:?}"
    );
    assert!(
        !acts
            .iter()
            .any(|a| a.starts_with("create_instance_profile unassigned")),
        "M7: no create by the id `unassigned`: {acts:?}"
    );
    assert!(
        acts.contains(&"add_instance_profile_model drawn-profile Qwen3.8-Flash-Next".to_string()),
        "M7: the entries use the id the create answered: {acts:?}"
    );
}

/// M7 (red): the server profile is the one whose ID is `default` when no
/// server profile is named `default` (a name or an id, per the brief).
#[test]
fn m7_the_create_takes_the_server_profile_whose_id_is_default() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_names(vec![
        named("server", "aaaa1111", "fast"),
        named("server", "default", "tuned"),
    ]);
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    assert!(
        acts.contains(
            &"create_instance_profile_named name=unassigned server=default from=".to_string()
        ),
        "M7: the server profile with id default is the one: {acts:?}"
    );
}

/// M7 (red): with no server profile named or id `default`, the create takes the
/// FIRST server profile listed.
#[test]
fn m7_without_a_default_server_profile_the_create_takes_the_first_listed() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_names(vec![
        named("server", "aaaa1111", "fast"),
        named("server", "bbbb2222", "big"),
    ]);
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    assert!(
        acts.contains(
            &"create_instance_profile_named name=unassigned server=aaaa1111 from=".to_string()
        ),
        "M7: the first listed server profile: {acts:?}"
    );
}

/// M7 (failure path, red): a manager with no server profile at all has nothing
/// to create the profile on. Nothing is created under a guessed name, and the
/// keys the entries would carry are reported as refused, not lost in silence.
/// ASSUMED: the refusal is reported as the other placement refusals are.
#[test]
fn m7_no_server_profile_at_all_creates_nothing_and_reports_the_refusal() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive);
    let got = import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    assert!(
        !acts
            .iter()
            .any(|a| a.starts_with("create_instance_profile")),
        "M7: no server profile, no create: {acts:?}"
    );
    assert!(
        got.refused.is_some(),
        "M7: the entries that did not land are reported: {got:?}"
    );
}

/// S7m2 (red): the server profile a new `unassigned` runs on is llama.cpp's: a Strata row
/// named `default` is never chosen, the llama.cpp row is. The manager's rows carry the engine.
#[test]
fn s7m2_the_unassigned_profile_never_runs_on_a_strata_default() {
    let dir = all_three();
    let log = fake::log();
    let row = |id: &str, engine: &str| pai_core::client::ServerProfileInfo {
        id: id.into(),
        engine: engine.into(),
        port: 8580,
        tags: vec![],
        instance: None,
    };
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_names(vec![
            named("server", "5a7a0001", "default"),
            named("server", "1f2e3d4c", "fast"),
        ])
        .with_servers(vec![
            row("5a7a0001", "strata"),
            row("1f2e3d4c", "llama.cpp"),
        ]);
    import_user_config(&fake::backend(c), dir.path());
    let acts = fake::actions(&log);
    assert!(
        acts.contains(
            &"create_instance_profile_named name=unassigned server=1f2e3d4c from=".to_string()
        ),
        "S7m2: the unassigned profile runs on llama.cpp's server profile, not Strata's default: {acts:?}"
    );
}

/// The manager's rows of a fresh node that has its `default` server profile.
fn default_server() -> Vec<pai_core::client::ProfileName> {
    vec![named("server", "default", "default")]
}

/// IP7f, real-shaped: the manager draws the Shadow's id and keys the entry by
/// it, `same-as` naming the model. The placement keys go to that drawn entry,
/// never to an entry keyed by the model's own id (which the manager refuses).
#[test]
fn ip7f_import_sets_the_keys_on_the_shadow_the_manager_drew() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_names(default_server());
    let entries = c.entries_set.clone();
    let profiles = c.profiles.clone();
    import_user_config(&fake::backend(c), dir.path());
    let model = "Qwen3.8-Flash-Next";
    let (profile, revision) = profiles
        .lock()
        .unwrap()
        .iter()
        .find(|p| !p.entries.is_empty())
        .map(|p| (p.id.clone(), p.revision.clone()))
        .expect("IP7f: the import drew a profile holding the entry");
    let shadow = pai_core::instance_profiles::shadows_of(&revision, model)
        .into_iter()
        .map(|(_, id)| id)
        .next()
        .expect("IP7f: the import added a Shadow of the model");
    let moved = entries
        .lock()
        .unwrap()
        .iter()
        .find(|(p, m, _)| *p == profile && *m == shadow)
        .map(|(_, _, keys)| keys.clone());
    assert_eq!(
        moved,
        Some(vec![
            ("n-gpu-layers".to_string(), "20".to_string()),
            ("ctx-size".to_string(), "8192".to_string()),
        ]),
        "IP7f: the moved keys land on the Shadow the manager drew ({shadow}): {:?}",
        entries.lock().unwrap()
    );
}

/// IP7f, a rerun: the profile already holds the Shadow of the model (found by
/// its `same-as`, under the id the manager drew), so the import adds no second
/// Shadow and sets the keys on the one it holds.
#[test]
fn ip7f_a_rerun_adds_no_second_shadow_of_a_model_the_profile_holds() {
    let dir = all_three();
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_names(default_server())
        .with_shadow(
            "unassigned",
            "default",
            "5a5a0000",
            "Qwen3.8-27B",
            &[("n-gpu-layers", "1")],
        )
        .with_shadow(
            "unassigned",
            "default",
            "5a5a0001",
            "Qwen3.8-Flash-Next",
            &[],
        );
    let entries = c.entries_set.clone();
    import_user_config(&fake::backend(c), dir.path());
    let adds = log
        .lock()
        .unwrap()
        .iter()
        .filter(|line| line.contains("add_instance_profile_model"))
        .count();
    assert_eq!(
        adds,
        0,
        "IP7f: a rerun adds no Shadow of a model the profile already holds: {:?}",
        log.lock().unwrap()
    );
    assert!(
        entries
            .lock()
            .unwrap()
            .iter()
            .any(|(p, m, keys)| p == "unassigned" && m == "5a5a0001" && !keys.is_empty()),
        "IP7f: the rerun sets the keys on the Shadow it found: {:?}",
        entries.lock().unwrap()
    );
}

// ── NB9c: the hand-over to a node whose manager holds the record.

/// A user's pool as an earlier install wrote it, with llama.cpp's spellings.
const SAMPLED: &str = "[Mistral-7B]\r\nmodel = /mnt/data/models/Mistral-7B.gguf\r\n\
    temp = 0.7\r\nrepeat-penalty = 1.2\r\ntop-k = 30\r\n";

fn file_of(files: &fake::Files, name: &str) -> String {
    files.lock().unwrap().get(name).cloned().unwrap_or_default()
}

#[test]
fn nb9c_import_puts_the_sampling_in_the_record_and_a_second_run_adds_nothing() {
    let dir = user_dir(&[(PRESETS_USER, SAMPLED)]);
    let log = fake::log();
    // A record written empty is a record (NB9b): a fresh migrated node.
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_file(MODELS_SYS, SHIPPED_POOL)
        .with_file(fake::RECORD_FILE, "");
    let files = c.files.clone();
    let got = import_user_config(&fake::backend(c), dir.path());
    assert_eq!(got.refused, None);
    let record = file_of(&files, fake::RECORD_FILE);
    let keys = pai_core::ini::section_keys(&record, "Mistral-7B");
    for (key, value) in [
        ("temperature", "0.7"),
        ("repetition-penalty", "1.2"),
        ("top-k", "30"),
    ] {
        assert!(
            keys.iter().any(|(k, v)| k == key && v == value),
            "{key} = {value}: {record:?}"
        );
    }
    let form = file_of(&files, MODELS_SYS);
    assert!(form.contains("Mistral-7B.gguf"), "{form:?}");
    assert_eq!(
        pai_core::model_pool::check_form(pai_core::engine::Engine::LlamaCpp, &form),
        Ok(())
    );

    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.files = files.clone();
    let again = import_user_config(&fake::backend(c), dir.path());
    assert_eq!(again.refused, None);
    assert_eq!(fake::writes(&log), Vec::<String>::new(), "the second run");
}

/// Once the manager drew the profile's id, its name is in the record alone.
#[test]
fn nb9c_import_does_not_append_a_profile_the_record_names() {
    let dir = user_dir(&[(
        PRESETS_USER,
        "[Qwen3.8-27B]\r\nmodel = /mnt/data/models/q.gguf\r\ntemp = 0.9\r\n",
    )]);
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).migrated();
    let files = c.files.clone();
    let got = import_user_config(&fake::backend(c), dir.path());
    assert_eq!(got.refused, None);
    assert_eq!(fake::writes(&log), Vec::<String>::new());
    assert_eq!(file_of(&files, fake::RECORD_FILE), fake::MIGRATED_RECORD);
    assert_eq!(file_of(&files, MODELS_SYS), fake::MIGRATED_FORM);
}

#[test]
fn nb9c_import_with_models_ini_refused_puts_the_records_old_text_back() {
    let dir = user_dir(&[(PRESETS_USER, SAMPLED)]);
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive).migrated();
    c.fail_write_of
        .insert(MODELS_SYS.into(), ClientError::Invalid(refusal()));
    let files = c.files.clone();
    let got = import_user_config(&fake::backend(c), dir.path());
    assert_eq!(
        got.refused,
        Some((ConfigFile::Models, ClientError::Invalid(refusal()).text()))
    );
    assert_eq!(
        fake::writes(&log),
        [
            "write_file model-profiles.ini",
            "write_file models.ini",
            "write_file model-profiles.ini"
        ],
        "the record, the refused form, the record put back"
    );
    assert_eq!(file_of(&files, fake::RECORD_FILE), fake::MIGRATED_RECORD);
    assert_eq!(file_of(&files, MODELS_SYS), fake::MIGRATED_FORM);
}
