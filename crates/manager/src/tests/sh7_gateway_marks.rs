//! SH7, the manager's part (ARCHITECTURE.md, "The history of the engines'
//! speeds, and the live charts", (5) "What names the running engine";
//! DATA-MODEL.md, `serves@<id>.txt` and `applied`): a running instance's
//! `config`, `settings` and `engineVersion` are what was launched, never what
//! the files say now, and absent when that is not known. Each phase runs
//! through `isolated`; the pairs are written by the manager's own render pass.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGpus, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{
    applied_file_of, pair_digest, write_applied, write_gguf_kv, Caller, Manager, Requester,
    UnitState,
};
use pai_core::client::{GatewayBackend, GatewayConfig};
use pai_core::engine::Engine;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const GATEWAY: &str = ":1.77";
const RUNNING: &str = "0a1b2c3d";
const STOPPED: &str = "5e6f7a8b";
const STRATA: &str = "5a7a0001";
const MODEL: &str = "20000001";
const OLD: &str = "d4e5f6a7";
const NEW: &str = "e5f6a7b8";
/// A served name with a space: the last field of a `model` line.
const NAME: &str = "twin model";
/// A context the fixture's card holds, and one it does not.
const BIG_CTX: u64 = 262_144;

fn gateway() -> Caller {
    Caller(GATEWAY.into())
}

fn need_mib(model: &std::path::Path, ctx: u64) -> u64 {
    use pai_core::gguf_shape::{full_gpu_bytes, local_shape, GPU_RESERVE, MIB};
    let shape = local_shape(model).expect("the fixture's shape");
    (full_gpu_bytes(&shape, ctx, "f16", "f16") + GPU_RESERVE) / MIB
}

fn model_path() -> std::path::PathBuf {
    crate::paths::engine_config_dir().join("alpha.gguf")
}

fn mgr(running: &[&str]) -> Mgr {
    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    service.running = running.iter().map(|id| id.to_string()).collect();
    let card = need_mib(&model_path(), 8192) + 512;
    assert!(need_mib(&model_path(), BIG_CTX) > card, "the big one");
    Manager::new(
        service,
        FakeAuthority::new(true).gateway(&gateway()),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_gpus(FakeGpus::new(&[("CUDA0", card)]))
    .with_key_random(|| Some([7u8; 32]))
}

fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::engine_config_dir()).expect("the config folder");
    write_gguf_kv(
        &model_path(),
        "llama",
        &[
            ("llama.context_length", BIG_CTX as u32),
            ("llama.block_count", 2),
            ("llama.embedding_length", 2048),
            ("llama.attention.head_count", 32),
            ("llama.attention.head_count_kv", 4),
            ("llama.attention.key_length", 128),
            ("llama.attention.value_length", 128),
        ],
        &[
            ("token_embd.weight", 200 << 20),
            ("blk.0.attn_q.weight", 300 << 20),
            ("blk.1.attn_q.weight", 300 << 20),
            ("output.weight", 200 << 20),
        ],
    );
    dir
}

fn put(dir: &std::path::Path, name: &str, text: &str) {
    std::fs::create_dir_all(dir).expect("a folder");
    std::fs::write(dir.join(name), text).expect("seed a file");
}

fn versions(engine: Engine, version: &str) {
    let dir = pai_core::bff_cfg::versions_dir_of(engine).expect("a versions folder");
    put(&dir, engine.package(), &format!("{version}\n"));
    // Strata is listed as installed only with a runtime beside it.
    if engine == Engine::Strata {
        put(&dir, "strata-hip", "");
    }
}

/// llama.cpp's sources: `[*]`, the Shadow's entry and keys, the model profile's
/// and the server profile's keys, and the running instance's record keys.
#[derive(Clone, Copy)]
struct Files {
    star: &'static str,
    entry: &'static str,
    shadow: &'static str,
    model: &'static str,
    server: &'static str,
    record: &'static str,
}

const FILES: Files = Files {
    star: "top-p = 0.9\n",
    entry: OLD,
    shadow: "display-name = twin model\nctx-size = 4096\n",
    model: "display-name = qwen\ntemp = 0.5\napi-key = secret-one\n",
    server: "Hostname = 127.0.0.1\nName = Fast\nModelsMax = 2\nOpencodeApiKey = secret-one\n",
    record: "Port = 8580\n",
};

/// Writes llama.cpp's sources; the pairs are the render pass's.
fn seed(files: Files) {
    let dir = crate::paths::engine_config_dir();
    let pool = format!(
        "[*]\n{}\n[{MODEL}]\nmodel = {}\n{}",
        files.star,
        model_path().display(),
        files.model
    );
    let profiles = format!(
        "[1f2e3d4c]\nServerProfile = 2e3d4c5b\n[1f2e3d4c/{}]\nsame-as = {MODEL}\n{}",
        files.entry, files.shadow
    );
    put(&dir, "models.ini", &pool);
    put(&dir, "instance-profiles.ini", &profiles);
    let server = format!("[Server]\nDevices = CUDA0\n{}", files.server);
    put(&dir, "server@2e3d4c5b.ini", &server);
    put(
        &dir,
        "instances.ini",
        &format!(
            "[{RUNNING}]\nInstanceProfile = 1f2e3d4c\n{}\
             [{STOPPED}]\nInstanceProfile = 1f2e3d4c\nPort = 8581\n",
            files.record
        ),
    );
}

/// Writes `files` and runs the render pass, which must land.
fn save(m: &Mgr, files: Files) {
    seed(files);
    let failures = m.render_failures();
    assert!(failures.is_empty(), "{failures:?}");
}

fn restart() {
    write_applied(RUNNING).expect("the launch's record");
}

fn answer(m: &Mgr) -> GatewayConfig {
    let requester = Requester {
        caller: gateway(),
        principal: None,
    };
    m.gateway_config(&requester)
        .expect("the gateway is answered")
}

/// What the row `name` says: the engine's version, and its one model's
/// configuration and settings.
#[derive(Debug, Clone, PartialEq)]
struct Said {
    version: Option<String>,
    config: Option<String>,
    settings: Option<String>,
}

const NOTHING: Said = Said {
    version: None,
    config: None,
    settings: None,
};

fn row(m: &Mgr, name: &str) -> GatewayBackend {
    let row = answer(m).backends.into_iter().find(|b| b.name == name);
    let row = row.expect("the row");
    assert_eq!(row.models.len(), 1, "{row:?}");
    row
}

fn said(m: &Mgr, name: &str) -> Said {
    let row = row(m, name);
    Said {
        version: row.engine_version.clone(),
        config: row.models[0].config.clone(),
        settings: row.models[0].settings.clone(),
    }
}

fn running(m: &Mgr) -> Said {
    said(m, &format!("llama.cpp-{RUNNING}"))
}

fn stopped(m: &Mgr) -> Said {
    said(m, &format!("llama.cpp-{STOPPED}"))
}

fn assert_hash(said: &Said) -> String {
    let hash = said.settings.clone().expect("settings");
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    assert!(hash.len() == 8 && hash.bytes().all(hex), "{hash}");
    hash
}

/// What the running instance says once saved and started with `files`.
fn started(m: &Mgr, files: Files) -> Said {
    save(m, files);
    restart();
    running(m)
}

fn settings_of(m: &Mgr, files: Files) -> String {
    assert_hash(&started(m, files))
}

fn applied_path() -> std::path::PathBuf {
    applied_file_of(Engine::LlamaCpp, RUNNING).expect("a state folder")
}

fn applied() -> String {
    std::fs::read_to_string(applied_path()).expect("applied")
}

fn set_applied(text: &str) {
    let path = applied_path();
    std::fs::create_dir_all(path.parent().unwrap()).expect("the state folder");
    std::fs::write(path, text).expect("applied");
}

fn serves_path(id: &str) -> std::path::PathBuf {
    crate::paths::engine_config_dir().join(format!("serves@{id}.txt"))
}

/// The instance as an install before SH7 left it: a three-line `applied` and no
/// `serves@`.
fn as_before_the_upgrade() {
    let three: String = applied()
        .lines()
        .take(3)
        .map(|l| format!("{l}\n"))
        .collect();
    set_applied(&three);
    let _ = std::fs::remove_file(serves_path(RUNNING));
}

fn pair_bytes() -> Vec<Vec<u8>> {
    ["models", "launch"]
        .map(|kind| {
            let name = format!("{kind}@{RUNNING}.ini");
            std::fs::read(crate::paths::engine_config_dir().join(name)).expect("the pair")
        })
        .to_vec()
}

pub(crate) fn sh7_each_row_says_its_version_and_settings_phase() {
    let _root = fresh_root();
    versions(Engine::LlamaCpp, "0.5.1");
    let m = mgr(&[RUNNING]);
    started(&m, FILES);
    for row in [running(&m), stopped(&m)] {
        assert_eq!(row.version.as_deref(), Some("0.5.1"));
        assert_eq!(row.config.as_deref(), Some(OLD));
        assert_hash(&row);
    }
}

pub(crate) fn sh7_no_version_file_is_no_version_and_the_settings_stay_phase() {
    let _root = fresh_root();
    let row = started(&mgr(&[RUNNING]), FILES);
    assert_eq!(row.version, None);
    assert_hash(&row);
}

pub(crate) fn sh7_the_render_writes_who_the_pair_is_phase() {
    let _root = fresh_root();
    let m = mgr(&[RUNNING]);
    let row = started(&m, FILES);
    let serves = std::fs::read_to_string(serves_path(RUNNING)).expect("serves@");
    let digest = pair_digest(RUNNING).expect("the pair");
    let model = format!("model {OLD} {} {NAME}", assert_hash(&row));
    assert_eq!(serves.lines().collect::<Vec<_>>(), [&digest, &model]);
    let lines: Vec<String> = applied().lines().map(str::to_string).collect();
    assert_eq!(lines[0], digest);
    assert!(lines.contains(&model), "{lines:?}");
}

/// The installed version is what a next start would launch, never what runs.
pub(crate) fn sh7_a_package_installed_under_a_running_engine_is_not_its_version_phase() {
    let _root = fresh_root();
    versions(Engine::LlamaCpp, "0.5.1");
    let m = mgr(&[RUNNING]);
    started(&m, FILES);
    versions(Engine::LlamaCpp, "0.5.2");
    assert_eq!(running(&m).version.as_deref(), Some("0.5.1"));
    assert_eq!(stopped(&m).version.as_deref(), Some("0.5.2"));
}

pub(crate) fn sh7_a_changed_key_is_said_after_the_restart_and_not_before_phase() {
    let _root = fresh_root();
    versions(Engine::LlamaCpp, "0.5.1");
    let m = mgr(&[RUNNING]);
    let launched = started(&m, FILES);
    save(
        &m,
        Files {
            shadow: "display-name = twin model\nctx-size = 8192\n",
            ..FILES
        },
    );
    versions(Engine::LlamaCpp, "0.5.2");
    assert!(m.pending_restart(RUNNING), "the fixture waits");
    assert_eq!(running(&m), launched);
    let next = stopped(&m);
    assert_ne!(assert_hash(&next), assert_hash(&launched), "it starts new");
    restart();
    assert_eq!(running(&m), next);
}

pub(crate) fn sh7_a_swapped_shadow_is_not_named_before_the_restart_phase() {
    let _root = fresh_root();
    let m = mgr(&[RUNNING]);
    let launched = started(&m, FILES);
    save(
        &m,
        Files {
            entry: NEW,
            shadow: "display-name = twin model\nctx-size = 8192\n",
            ..FILES
        },
    );
    assert_eq!(running(&m), launched, "the old engine runs");
    assert_eq!(
        stopped(&m).config.as_deref(),
        Some(NEW),
        "it starts with it"
    );
    restart();
    assert_eq!(running(&m).config.as_deref(), Some(NEW));
}

/// The same keys give the same pair: what runs is the new Shadow's at once.
pub(crate) fn sh7_a_shadow_swapped_for_one_with_the_same_keys_is_the_new_one_at_once_phase() {
    let _root = fresh_root();
    versions(Engine::LlamaCpp, "0.5.1");
    let m = mgr(&[RUNNING]);
    let launched = started(&m, FILES);
    let pair = pair_bytes();
    save(
        &m,
        Files {
            entry: NEW,
            ..FILES
        },
    );
    assert_eq!(pair_bytes(), pair, "the fixture's pair stands");
    assert_eq!(
        running(&m),
        Said {
            config: Some(NEW.into()),
            ..launched
        }
    );
}

pub(crate) fn sh7_a_renamed_shadow_not_restarted_has_no_config_phase() {
    let _root = fresh_root();
    let m = mgr(&[RUNNING]);
    started(&m, FILES);
    save(
        &m,
        Files {
            shadow: "display-name = renamed\nctx-size = 4096\n",
            ..FILES
        },
    );
    let row = row(&m, &format!("llama.cpp-{RUNNING}"));
    assert_eq!(row.models[0].name, "renamed");
    assert_eq!(row.models[0].config, None);
}

pub(crate) fn sh7_a_change_the_fit_check_refuses_names_the_last_good_pair_phase() {
    let _root = fresh_root();
    versions(Engine::LlamaCpp, "0.5.1");
    let m = mgr(&[RUNNING]);
    let launched = started(&m, FILES);
    let serves = std::fs::read_to_string(serves_path(RUNNING)).ok();
    seed(Files {
        entry: NEW,
        shadow: "display-name = twin model\nctx-size = 262144\n",
        ..FILES
    });
    let refused = m.render_failures();
    assert!(refused.iter().any(|(id, _)| id == RUNNING), "{refused:?}");
    assert!(!m.pending_restart(RUNNING), "the pair stands");
    assert_eq!(running(&m), launched);
    assert_eq!(stopped(&m), launched, "it starts the last good pair");
    restart();
    assert_eq!(running(&m), launched, "also after a restart");
    let after = std::fs::read_to_string(serves_path(RUNNING)).ok();
    assert_eq!(after, serves, "never written for a refused pair");
}

pub(crate) fn sh7_a_running_instance_with_no_applied_says_nothing_phase() {
    let _root = fresh_root();
    versions(Engine::LlamaCpp, "0.5.1");
    let m = mgr(&[RUNNING]);
    save(&m, FILES);
    assert_eq!(running(&m), NOTHING);
    assert_eq!(stopped(&m).config.as_deref(), Some(OLD));
}

pub(crate) fn sh7_an_instance_launched_before_the_upgrade_is_named_at_once_phase() {
    let _root = fresh_root();
    versions(Engine::LlamaCpp, "0.5.1");
    let m = mgr(&[RUNNING]);
    let launched = started(&m, FILES);
    as_before_the_upgrade();
    let pair = pair_bytes();
    // The pass at the manager's start, over a pair that has not changed.
    assert!(m.render_failures().is_empty());
    assert!(serves_path(RUNNING).is_file(), "written for a skipped pair");
    assert_eq!(pair_bytes(), pair);
    assert!(!m.pending_restart(RUNNING), "the upgrade moves no pair");
    assert_eq!(
        running(&m),
        Said {
            version: None,
            ..launched.clone()
        }
    );
    restart();
    assert_eq!(running(&m), launched, "the same settings: no false mark");
}

pub(crate) fn sh7_an_instance_already_waiting_at_the_upgrade_says_nothing_phase() {
    let _root = fresh_root();
    versions(Engine::LlamaCpp, "0.5.1");
    let m = mgr(&[RUNNING]);
    started(&m, FILES);
    as_before_the_upgrade();
    save(
        &m,
        Files {
            shadow: "display-name = twin model\nctx-size = 8192\n",
            ..FILES
        },
    );
    assert_eq!(running(&m), NOTHING);
}

pub(crate) fn sh7_an_oversized_applied_file_is_refused_phase() {
    let _root = fresh_root();
    versions(Engine::LlamaCpp, "0.5.1");
    let m = mgr(&[RUNNING]);
    let launched = started(&m, FILES);
    let text = applied();
    assert_hash(&launched);
    set_applied(&format!("{text}{}\n", "x".repeat(64 * 1024)));
    assert_eq!(running(&m), NOTHING);
}

pub(crate) fn sh7_a_hostile_applied_file_names_nothing_phase() {
    let _root = fresh_root();
    let m = mgr(&[RUNNING]);
    started(&m, FILES);
    set_applied(&format!(
        "{}\n\n\nversion 0.5\u{1}1\nmodel zzzzzzzz 1111 {NAME}\nmodel\n",
        "0".repeat(64)
    ));
    assert_eq!(running(&m), NOTHING);
}

pub(crate) fn sh7_serves_goes_with_its_instance_phase() {
    let _root = fresh_root();
    let m = mgr(&[]);
    save(&m, FILES);
    assert!(serves_path(STOPPED).is_file());
    m.remove_instance(&Caller(":1.42".into()), STOPPED)
        .expect("removed");
    assert!(!serves_path(STOPPED).exists());
    assert!(serves_path(RUNNING).is_file());
}

pub(crate) fn sh7_a_key_of_each_of_the_three_files_is_in_the_settings_phase() {
    let _root = fresh_root();
    let m = mgr(&[RUNNING]);
    let first = settings_of(&m, FILES);
    assert_eq!(settings_of(&m, FILES), first, "an unchanged restart");
    for (what, files) in [
        (
            "the Shadow's",
            Files {
                shadow: "display-name = twin model\nctx-size = 8192\n",
                ..FILES
            },
        ),
        (
            "the model profile's",
            Files {
                model: "display-name = qwen\ntemp = 0.7\napi-key = secret-one\n",
                ..FILES
            },
        ),
        (
            "the server profile's",
            Files {
                server: "Hostname = 127.0.0.1\nName = Fast\nModelsMax = 3\n",
                ..FILES
            },
        ),
        (
            "the [*] section's",
            Files {
                star: "top-p = 0.8\n",
                ..FILES
            },
        ),
    ] {
        assert_ne!(settings_of(&m, files), first, "{what} key");
    }
}

pub(crate) fn sh7_a_star_key_the_section_sets_again_does_not_count_phase() {
    let _root = fresh_root();
    let m = mgr(&[RUNNING]);
    let one = settings_of(
        &m,
        Files {
            star: "top-p = 0.9\ntemp = 0.1\n",
            ..FILES
        },
    );
    let two = settings_of(
        &m,
        Files {
            star: "top-p = 0.9\ntemp = 0.2\n",
            ..FILES
        },
    );
    assert_eq!(one, two);
}

pub(crate) fn sh7_the_port_bind_and_hostname_are_not_in_the_settings_phase() {
    let _root = fresh_root();
    let m = mgr(&[RUNNING]);
    let first = settings_of(&m, FILES);
    let pair = pair_bytes();
    let moved = settings_of(
        &m,
        Files {
            server: "Hostname = 0.0.0.0\nName = Fast\nModelsMax = 2\n",
            record: "Port = 8590\nBind = localhost\n",
            ..FILES
        },
    );
    assert_ne!(pair_bytes(), pair, "the fixture moved the launch");
    assert_eq!(moved, first);
}

pub(crate) fn sh7_names_and_labels_are_not_in_the_settings_phase() {
    let _root = fresh_root();
    let m = mgr(&[RUNNING]);
    let first = settings_of(&m, FILES);
    let renamed = settings_of(
        &m,
        Files {
            shadow: "display-name = other\nctx-size = 4096\n",
            model: "display-name = else\ntemp = 0.5\napi-key = secret-one\n",
            server: "Hostname = 127.0.0.1\nName = Slow\nModelsMax = 2\n",
            ..FILES
        },
    );
    assert_eq!(renamed, first);
}

/// A hash of a key is still a way to test a guess of it, and it goes into the
/// journal: no secret is hashed.
pub(crate) fn sh7_a_secret_is_not_in_the_settings_phase() {
    let _root = fresh_root();
    let m = mgr(&[RUNNING]);
    let first = settings_of(&m, FILES);
    let model = settings_of(
        &m,
        Files {
            model: "display-name = qwen\ntemp = 0.5\napi-key = secret-two\n",
            ..FILES
        },
    );
    assert_eq!(model, first, "the model profile's api-key");
    let server = settings_of(
        &m,
        Files {
            server: "Hostname = 127.0.0.1\nName = Fast\nModelsMax = 2\nOpencodeApiKey = two\n",
            ..FILES
        },
    );
    assert_eq!(server, first, "the server profile's OpencodeApiKey");
}

/// The settings once started with `line` added to the Shadow's (0), the model
/// profile's (1), the server profile's (2) or the `[*]` (3) keys.
fn with_line(m: &Mgr, file: usize, line: &str) -> String {
    let mut files = FILES;
    let into = match file {
        0 => &mut files.shadow,
        1 => &mut files.model,
        2 => &mut files.server,
        _ => &mut files.star,
    };
    *into = Box::leak(format!("{into}{line}\n").into_boxed_str());
    settings_of(m, files)
}

/// `pai_core::secrets::is_secret`, and a name with `key` or `token` as a word.
pub(crate) fn sh7_no_secret_name_in_any_file_moves_the_settings_phase() {
    let _root = fresh_root();
    let m = mgr(&[RUNNING]);
    let plain = settings_of(&m, FILES);
    for key in [
        "apikey",
        "client-secret",
        "password",
        "auth-header",
        "hf-token",
        "webhook-url",
        "ssl-key-file",
        "token-file",
        "SslKeyFile",
    ] {
        for file in 0..4 {
            let one = with_line(&m, file, &format!("{key} = one"));
            let two = with_line(&m, file, &format!("{key} = two"));
            assert_eq!((&one, &two), (&plain, &plain), "{key} in file {file}");
        }
    }
}

pub(crate) fn sh7_a_key_that_only_looks_like_a_secrets_is_in_the_settings_phase() {
    let _root = fresh_root();
    let m = mgr(&[RUNNING]);
    for key in ["cache-type-k", "keep", "n-keep"] {
        for file in 0..2 {
            let one = with_line(&m, file, &format!("{key} = 1"));
            let two = with_line(&m, file, &format!("{key} = 2"));
            assert_ne!(one, two, "{key} in file {file}");
        }
    }
}

/// Strata's fixture: one instance of the profile `sp` serving the model profile
/// `swift` through the Shadow entry `entry`, with `keys` on it.
fn seed_strata(entry: &str, keys: &str) {
    let dir = crate::paths::engine_config_dir_of(Engine::Strata);
    put(
        &dir,
        "instance-profiles.ini",
        &format!("[sp]\nServerProfile = srv\n[sp/{entry}]\nsame-as = swift\n{keys}"),
    );
    put(&dir, "models.ini", "[swift]\nmodel = /models/qwen.gguf\n");
    put(&dir, "server@srv.ini", "[Server]\nBackend = hip\n");
    let install = crate::paths::strata_install_dir().expect("an install folder");
    put(&install.join("hip").join("bin"), "strata", "");
    put(
        &dir,
        "instances.ini",
        &format!("[{STRATA}]\nInstanceProfile = sp\nPort = 23620\nBind = localhost\n"),
    );
}

/// The digest of the inputs a start of the Strata instance would run with now.
fn strata_digest() -> String {
    let Ok(g) = crate::manager::strata_gather(STRATA) else {
        panic!("the Strata fixture gathers");
    };
    let state = crate::paths::instance_state_of(Engine::Strata, STRATA).expect("a state folder");
    pai_core::strata_cfg::inputs_digest(&pai_core::strata_cfg::RunInputs {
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
    })
}

/// Strata's `applied`: the three lines, then `more`.
fn strata_applied(digest: &str, more: &str) {
    let path = applied_file_of(Engine::Strata, STRATA).expect("a state folder");
    std::fs::create_dir_all(path.parent().unwrap()).expect("the state folder");
    std::fs::write(path, format!("{digest}\n127.0.0.1\n23620\n{more}")).expect("applied");
}

fn strata(m: &Mgr) -> Said {
    said(m, &format!("strata-{STRATA}"))
}

const LAUNCHED: &str = "version 0.1.92\nmodel d4e5f6a7 abcdef01 swift\n";

fn launched() -> Said {
    Said {
        version: Some("0.1.92".into()),
        config: Some(OLD.into()),
        settings: Some("abcdef01".into()),
    }
}

pub(crate) fn sh7_a_strata_row_says_its_version_and_settings_phase() {
    let _root = fresh_root();
    versions(Engine::Strata, "0.1.92");
    seed_strata(OLD, "");
    let row = strata(&mgr(&[]));
    assert_eq!(row.version.as_deref(), Some("0.1.92"));
    assert_eq!(row.config.as_deref(), Some(OLD));
    assert_hash(&row);
}

pub(crate) fn sh7_a_waiting_strata_instance_keeps_what_was_launched_phase() {
    let _root = fresh_root();
    versions(Engine::Strata, "0.1.93");
    seed_strata(OLD, "");
    let m = mgr(&[STRATA]);
    strata_applied(&strata_digest(), LAUNCHED);
    let now = strata(&m);
    assert_eq!(now.config.as_deref(), Some(OLD));
    assert_eq!(now.version.as_deref(), Some("0.1.92"), "the launched one");
    seed_strata(OLD, "ctx-size = 8192\n");
    assert_eq!(strata(&m), launched(), "a changed key");
}

pub(crate) fn sh7_a_swapped_strata_shadow_is_not_named_before_the_restart_phase() {
    let _root = fresh_root();
    versions(Engine::Strata, "0.1.93");
    seed_strata(OLD, "");
    strata_applied(&strata_digest(), LAUNCHED);
    seed_strata(NEW, "ctx-size = 8192\n");
    assert_eq!(strata(&mgr(&[STRATA])), launched());
}

pub(crate) fn sh7_a_strata_instance_launched_before_the_upgrade_phase() {
    let _root = fresh_root();
    versions(Engine::Strata, "0.1.92");
    seed_strata(OLD, "");
    let next = strata(&mgr(&[]));
    strata_applied(&strata_digest(), "");
    let m = mgr(&[STRATA]);
    assert_eq!(
        strata(&m),
        Said {
            version: None,
            ..next
        },
        "its inputs stand"
    );
    seed_strata(OLD, "ctx-size = 8192\n");
    assert_eq!(strata(&m), NOTHING, "it was already waiting");
}
