//! M7 e2e (`ARCHITECTURE.md`, "Amendment: UR2, F2c, F3b, F3c, F5 and UL0 resliced",
//! item 16): the re-key of the profile ids wired into the manager's start. Each
//! phase runs through `isolated` over a data root of its own, so `paths::` lands in
//! that root; the node file, the engine config dir and the models folder are all
//! under it. The ids are drawn from a scripted source (`with_id_random`), so the
//! new names are known: the draws follow the map's order, servers, models, then
//! instance profiles, each kind in name order.

use crate::manager::rekey::{apply_map, write_rekeyed};
use crate::manager::service::fakes::{FakeAuthority, FakeGpus, FakeResolver, FakeService};
use crate::manager::service::{ActionLog, FileGroup, Manager, UnitState, INSTANCES_FILE};
use pai_core::assign::render_profile;
use pai_core::node_config::models_dir_setting;
use pai_core::profile_ids::RekeyMap;
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

const MODELS: &str = "[old-model]\nmodel = a.gguf\n[old-model2]\nmodel = b.gguf\n";
const PROFILES: &str = "[old-inst]\nServerProfile = old-srv\n[old-inst/old-model]\nload-on-startup = true\n[old-inst/old-model2]\nctx-size = 8192\n[old-inst2]\nServerProfile = old-srv2\n[old-inst2/old-model]\nctx-size = 2048\n";
const INSTANCES: &str = "[default]\nInstanceProfile = old-inst\nPort = 8581\n[inst-b]\nInstanceProfile = old-inst2\nPort = 8582\n";
const SERVER: &str = "[Server]\nThreads = 4\nModelsDir = /srv/models-a\n";
const SERVER2: &str = "[Server]\nThreads = 2\nModelsDir = /srv/models-b\n";
const NODE: &str = "[Node]\nName = node\n";

/// The new ids the scripted source gives, in the order the map draws them.
const IDS: [[u8; 4]; 6] = [
    [0x1a, 0x2b, 0x3c, 0x4d],
    [0x2b, 0x3c, 0x4d, 0x5e],
    [0x5e, 0x6f, 0x7a, 0x8b],
    [0x6f, 0x7a, 0x8b, 0x9c],
    [0x9c, 0x0d, 0x1e, 0x2f],
    [0xa1, 0xb2, 0xc3, 0xd4],
];

/// The map a draw of [`IDS`] gives the fixture.
fn fixture_map() -> RekeyMap {
    let pairs = |v: &[(&str, &str)]| -> Vec<(String, String)> {
        v.iter()
            .map(|(o, n)| (o.to_string(), n.to_string()))
            .collect()
    };
    RekeyMap {
        server: pairs(&[("old-srv", "1a2b3c4d"), ("old-srv2", "2b3c4d5e")]),
        model: pairs(&[("old-model", "5e6f7a8b"), ("old-model2", "6f7a8b9c")]),
        instance: pairs(&[("old-inst", "9c0d1e2f"), ("old-inst2", "a1b2c3d4")]),
    }
}

/// The map file's text, as M1 writes it.
fn map_text(map: &RekeyMap) -> String {
    let section = |name: &str, rows: &[(String, String)]| {
        let mut out = format!("[{name}]\n");
        for (old, new) in rows {
            out.push_str(&format!("{old} = {new}\n"));
        }
        out
    };
    section("server", &map.server)
        + &section("model", &map.model)
        + &section("instance", &map.instance)
}

/// The engine config dir of the redirected tree, with the un-migrated fixture
/// written to it: the old names, the instance record and the node file.
fn seed() -> std::path::PathBuf {
    let config = crate::paths::engine_config_dir();
    fs::create_dir_all(&config).expect("engine config dir");
    fs::write(config.join("models.ini"), MODELS).expect("models");
    fs::write(config.join("instance-profiles.ini"), PROFILES).expect("profiles");
    fs::write(config.join(INSTANCES_FILE), INSTANCES).expect("record");
    fs::write(config.join("server@old-srv.ini"), SERVER).expect("server");
    fs::write(config.join("server@old-srv2.ini"), SERVER2).expect("server 2");
    let node = crate::paths::manager_ini();
    fs::create_dir_all(node.parent().expect("node dir")).expect("node dir");
    fs::write(&node, NODE).expect("node file");
    config
}

/// The action log seam: the lines the manager records, in order.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl ActionLog for Log {
    fn record(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_string());
    }
}

/// A group seam that refuses every server profile file: the first M4 write fails.
struct RefuseServers;

impl FileGroup for RefuseServers {
    fn set_group(&self, path: &Path, _group: &str) -> io::Result<()> {
        let server = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("server@"));
        if server {
            return Err(io::Error::other("group refused"));
        }
        Ok(())
    }
}

/// A group seam that accepts every write.
struct AcceptAll;

impl FileGroup for AcceptAll {
    fn set_group(&self, _path: &Path, _group: &str) -> io::Result<()> {
        Ok(())
    }
}

/// The fake service manager with every unit stopped and none enabled.
fn stopped() -> FakeService {
    FakeService {
        state: UnitState::Inactive,
        ..FakeService::new()
    }
}

/// A manager over the redirected tree: the given group, the given log, and the
/// given ids drawn in order (`None` once they run out).
fn manager(group: impl FileGroup + Send + Sync + 'static, log: &Log, ids: &[[u8; 4]]) -> Core {
    let queue = Mutex::new(VecDeque::from(ids.to_vec()));
    Manager::new(stopped(), FakeAuthority::new(true), FakeResolver::lan())
        .with_group(group)
        .with_gpus(FakeGpus::new(&[("CUDA0", 16 << 30)]))
        .with_log(log.clone())
        .with_id_random(move || queue.lock().unwrap().pop_front())
}

/// The render of instance profile `profile` from the pools in `dir`.
fn render_of(dir: &Path, profile: &str) -> String {
    let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap_or_default();
    render_profile(&read("models.ini"), &read("instance-profiles.ini"), profile)
}

/// Every regular file of `dir` with its bytes and its modification time.
fn stamps(dir: &Path) -> BTreeMap<String, (Vec<u8>, Option<SystemTime>)> {
    fs::read_dir(dir)
        .expect("read dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.is_file())
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let when = fs::metadata(&p).and_then(|m| m.modified()).ok();
            (name, (fs::read(&p).expect("read"), when))
        })
        .collect()
}

/// The bytes of every regular file of `dir`, by name.
fn bytes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    stamps(dir)
        .into_iter()
        .map(|(name, (text, _))| (name, text))
        .collect()
}

/// The pool and server files of the fixture after an M4 apply, from the M4
/// oracle: the bytes an uninterrupted re-key writes, in a tree of its own.
fn oracle() -> BTreeMap<String, Vec<u8>> {
    let dir = crate::paths::engine_config_dir().join("oracle");
    fs::create_dir_all(&dir).expect("oracle dir");
    fs::write(dir.join("models.ini"), MODELS).expect("models");
    fs::write(dir.join("instance-profiles.ini"), PROFILES).expect("profiles");
    fs::write(dir.join(INSTANCES_FILE), INSTANCES).expect("record");
    fs::write(dir.join("server@old-srv.ini"), SERVER).expect("server");
    fs::write(dir.join("server@old-srv2.ini"), SERVER2).expect("server 2");
    let mut write = |path: &Path, text: &str| write_rekeyed(path, text, &AcceptAll);
    apply_map(&dir, &fixture_map(), &mut write).expect("oracle apply");
    bytes(&dir)
}

/// The start over the un-migrated fixture ends in the new ids, with the same
/// renders the old names gave (M4.1 compared through the manager's start).
pub(crate) fn rekey_wire_renders_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed();
    let before = [
        render_of(&config, "old-inst"),
        render_of(&config, "old-inst2"),
    ];
    assert!(
        before.iter().all(|text| !text.is_empty()),
        "the fixture renders"
    );

    let log = Log::default();
    let m = manager(AcceptAll, &log, &IDS);
    let failures = m.start_up();

    assert!(
        config.join("server@1a2b3c4d.ini").is_file(),
        "old-srv is renamed to its new id"
    );
    assert!(
        !config.join("server@old-srv.ini").exists(),
        "the old name is gone"
    );
    assert!(failures.is_empty(), "the renders land: {failures:?}");
    assert_eq!(
        [
            render_of(&config, "9c0d1e2f"),
            render_of(&config, "a1b2c3d4"),
        ],
        before,
        "the same renders under the new ids"
    );
    assert!(!config.join("rekey-map.ini").exists(), "the map is removed");
}

/// Day-one green guard (it holds today and must hold after the wire): a second
/// start over a tree the first start left writes no byte and changes no mtime.
pub(crate) fn rekey_wire_second_start_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed();
    let log = Log::default();
    let first = manager(AcceptAll, &log, &IDS);
    let _ = first.start_up();
    let settled = stamps(&config);
    assert!(!settled.is_empty(), "the first start left a tree");

    let second = manager(AcceptAll, &log, &IDS);
    let _ = second.start_up();
    assert_eq!(stamps(&config), settled, "the second start writes nothing");
}

/// The success path's order: the fill is written (M3) and the map is removed by
/// the apply that ran after the draw (M1 before M4).
pub(crate) fn rekey_wire_order_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed();
    let log = Log::default();
    let m = manager(AcceptAll, &log, &IDS);
    let _ = m.start_up();

    assert!(
        models_dir_setting(&fs::read_to_string(crate::paths::manager_ini()).expect("node"))
            .is_some(),
        "the fill wrote the node's ModelsDir"
    );
    assert!(!config.join("rekey-map.ini").exists(), "the map is removed");
}

/// The success path's backups: each holds the bytes the file had before the
/// migration, so the backups are taken before the fill (M2 before M3) and before
/// the map is applied (M2 before M4).
pub(crate) fn rekey_wire_backups_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed();
    let log = Log::default();
    let m = manager(AcceptAll, &log, &IDS);
    let _ = m.start_up();

    let node = crate::paths::manager_ini();
    let node_backup = node.with_file_name("manager.ini.pre-uuid");
    assert!(node_backup.is_file(), "the node file has its backup");
    assert!(
        models_dir_setting(&fs::read_to_string(&node_backup).expect("node backup")).is_none(),
        "the backup holds the pre-fill node file"
    );
    assert_eq!(
        fs::read_to_string(config.join("instances.ini.pre-uuid")).expect("record backup"),
        INSTANCES,
        "the record's backup holds the pre-map bytes"
    );
    assert_eq!(
        fs::read_to_string(config.join("models.ini.pre-uuid")).expect("models backup"),
        MODELS,
        "the pool's backup holds the pre-map bytes"
    );
    assert_eq!(
        fs::read_to_string(config.join("server@old-srv.ini.pre-uuid")).expect("server backup"),
        SERVER,
        "the server profile's backup holds the pre-map bytes"
    );
}

/// A failed fill is a failed step: the map is never drawn, and no server profile
/// is renamed (M3 before M1 and M4). The flag M8 reads is set.
pub(crate) fn rekey_wire_failed_fill_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed();
    // The node file is a directory: its read fails, so the fill fails.
    let node = crate::paths::manager_ini();
    fs::remove_file(&node).expect("node file");
    fs::create_dir_all(&node).expect("node as a directory");
    let log = Log::default();
    let m = manager(AcceptAll, &log, &IDS);
    let _ = m.start_up();

    assert!(m.rekey_failed(), "the failed fill sets the flag");
    assert!(
        log.0
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.starts_with("action=\"migrate\"")),
        "the failure is reported as a migration failure: {:?}",
        log.0.lock().unwrap()
    );
    assert!(
        !config.join("rekey-map.ini").exists(),
        "no map after a failed fill"
    );
    assert!(
        config.join("server@old-srv.ini").is_file(),
        "no server profile renamed"
    );
    assert_eq!(
        fs::read_to_string(config.join("models.ini")).expect("models"),
        MODELS,
        "the pool is untouched"
    );
}

/// A failed draw of the map (the id source runs dry) stops before the apply, and
/// the fill written before it stays: the fill ran first (M3 before M1).
pub(crate) fn rekey_wire_failed_map_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed();
    let log = Log::default();
    let m = manager(AcceptAll, &log, &[]);
    let _ = m.start_up();

    assert!(m.rekey_failed(), "the failed draw sets the flag");
    assert!(
        models_dir_setting(&fs::read_to_string(crate::paths::manager_ini()).expect("node"))
            .is_some(),
        "the fill ran before the draw"
    );
    assert!(!config.join("rekey-map.ini").exists(), "no map is written");
    assert!(
        config.join("server@old-srv.ini").is_file(),
        "no server profile renamed"
    );
    assert_eq!(
        fs::read_to_string(config.join("instances.ini")).expect("record"),
        INSTANCES,
        "the record is untouched"
    );
}

/// A failed write of the apply (M4's first server profile is refused) leaves the
/// later files untouched, keeps the map so the next start retries, and the
/// service still answers. The flag M8 reads is set.
pub(crate) fn rekey_wire_failed_apply_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed();
    let log = Log::default();
    let m = manager(RefuseServers, &log, &IDS);
    let _ = m.start_up();

    assert!(m.rekey_failed(), "the failed apply sets the flag");
    assert!(
        config.join("rekey-map.ini").is_file(),
        "the map stays, so the next start retries"
    );
    assert_eq!(
        fs::read_to_string(config.join("models.ini")).expect("models"),
        MODELS,
        "the pool is left alone after the failure"
    );
    assert_eq!(
        fs::read_to_string(config.join(INSTANCES_FILE)).expect("record"),
        INSTANCES,
        "the record is left alone after the failure"
    );
    // The service still starts: it answers its reads.
    let _ = m.instances();
}

/// A resume: a crash after the first server profile was written, with the map
/// still present, finishes to the bytes an uninterrupted re-key writes.
pub(crate) fn rekey_wire_resume_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed();
    let expected = oracle();
    fs::write(config.join("rekey-map.ini"), map_text(&fixture_map())).expect("map");
    fs::write(
        config.join("server@1a2b3c4d.ini"),
        &expected["server@1a2b3c4d.ini"],
    )
    .expect("the first write of the crash");

    let log = Log::default();
    let m = manager(AcceptAll, &log, &[]);
    let _ = m.start_up();

    assert!(
        !config.join("server@old-srv.ini").exists(),
        "the old name is removed"
    );
    assert!(!config.join("rekey-map.ini").exists(), "the map is removed");
    for name in [
        "models.ini",
        "instance-profiles.ini",
        INSTANCES_FILE,
        "server@1a2b3c4d.ini",
        "server@2b3c4d5e.ini",
    ] {
        assert_eq!(
            fs::read(config.join(name)).expect("resumed file"),
            expected[name],
            "{name} ends in the uninterrupted bytes"
        );
    }
    assert!(!m.rekey_failed(), "a resumed start does not fail");
}

/// The engine config dir with the ids tree written: the files an uninterrupted
/// re-key leaves, the node file with a folder the fill must give it.
fn seed_ids() -> std::path::PathBuf {
    let config = seed();
    let expected = oracle();
    for name in [
        "models.ini",
        "instance-profiles.ini",
        INSTANCES_FILE,
        "server@1a2b3c4d.ini",
        "server@2b3c4d5e.ini",
    ] {
        fs::write(config.join(name), &expected[name]).expect("the ids tree");
    }
    fs::remove_file(config.join("server@old-srv.ini")).expect("old server profile");
    fs::remove_file(config.join("server@old-srv2.ini")).expect("old server profile 2");
    fs::write(crate::paths::manager_ini(), NODE).expect("node file");
    config
}

/// S1: a tree of ids with a server profile that has a folder and a node file
/// without one: the start fills the node file.
pub(crate) fn rekey_wire_fill_ids_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let _config = seed_ids();
    let log = Log::default();
    let m = manager(AcceptAll, &log, &[]);
    let _ = m.start_up();
    assert!(
        models_dir_setting(&fs::read_to_string(crate::paths::manager_ini()).expect("node"))
            .is_some(),
        "the start fills the node's ModelsDir of a tree of ids"
    );
}

/// S1 guard (day-one green): a second start over the same tree writes nothing.
pub(crate) fn rekey_wire_ids_second_start_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed_ids();
    let log = Log::default();
    let _ = manager(AcceptAll, &log, &[]).start_up();
    let settled = stamps(&config);
    let _ = manager(AcceptAll, &log, &[]).start_up();
    assert_eq!(stamps(&config), settled, "the second start writes nothing");
}

/// S1 (reviewer): a tree of ids whose profiles name no folder, and no
/// `[Node] ModelsDir`: the start fills the node file from the old engine
/// folder, the one that holds files, when the default folder holds none.
fn seed_ids_without_folder() -> std::path::PathBuf {
    let config = seed_ids();
    for name in ["server@1a2b3c4d.ini", "server@2b3c4d5e.ini"] {
        fs::write(config.join(name), "[Server]\nPort = 8080\n").expect("server without a folder");
    }
    config
}

/// The old engine folder, with one model in it.
fn old_folder_with_a_model() -> std::path::PathBuf {
    let old = crate::paths::instance_models_dir();
    fs::create_dir_all(&old).expect("old folder");
    fs::write(old.join("old.gguf"), b"g").expect("old model");
    old
}

pub(crate) fn rekey_wire_fill_old_folder_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let _config = seed_ids_without_folder();
    let old = old_folder_with_a_model();
    let _ = manager(AcceptAll, &Log::default(), &[]).start_up();
    let node = fs::read_to_string(crate::paths::manager_ini()).expect("node file");
    assert_eq!(
        models_dir_setting(&node).map(|setting| setting.dir),
        Some(old),
        "the start writes the old folder as the node's ModelsDir: {node}"
    );
}

/// S1 guard (reviewer): the default folder holds files, so the old folder is
/// not the fill and the node file is left as it is.
pub(crate) fn rekey_wire_fill_old_folder_default_guard_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let _config = seed_ids_without_folder();
    let _old = old_folder_with_a_model();
    let default = crate::paths::default_models_dir();
    fs::create_dir_all(&default).expect("default folder");
    fs::write(default.join("d.gguf"), b"g").expect("default model");
    let before = fs::read_to_string(crate::paths::manager_ini()).expect("node file");
    let _ = manager(AcceptAll, &Log::default(), &[]).start_up();
    assert_eq!(
        fs::read_to_string(crate::paths::manager_ini()).expect("node file"),
        before,
        "a non-empty default folder: nothing is written"
    );
}

/// S1 guard (reviewer): the old folder exists but is empty, so nothing is
/// written.
pub(crate) fn rekey_wire_fill_old_folder_empty_guard_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let _config = seed_ids_without_folder();
    fs::create_dir_all(crate::paths::instance_models_dir()).expect("empty old folder");
    let before = fs::read_to_string(crate::paths::manager_ini()).expect("node file");
    let _ = manager(AcceptAll, &Log::default(), &[]).start_up();
    assert_eq!(
        fs::read_to_string(crate::paths::manager_ini()).expect("node file"),
        before,
        "an empty old folder: nothing is written"
    );
}

/// S1 guard (reviewer): a second start over the filled tree writes nothing.
pub(crate) fn rekey_wire_fill_old_folder_second_start_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let _config = seed_ids_without_folder();
    let _old = old_folder_with_a_model();
    let log = Log::default();
    let _ = manager(AcceptAll, &log, &[]).start_up();
    let settled = fs::read_to_string(crate::paths::manager_ini()).expect("node file");
    let _ = manager(AcceptAll, &log, &[]).start_up();
    assert_eq!(
        fs::read_to_string(crate::paths::manager_ini()).expect("node file"),
        settled,
        "the second start writes nothing"
    );
}

/// S2: after a failed apply the map stays, and the next start does not render
/// (every `models@` file keeps its bytes and mtime); the retry ends in the ids
/// with the same renders as before.
pub(crate) fn rekey_wire_failed_apply_renders_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed();
    let before = [
        render_of(&config, "old-inst"),
        render_of(&config, "old-inst2"),
    ];
    fs::write(config.join("models@default.ini"), "sentinel\n").expect("a render");
    let renders = stamps(&config);
    let renders: BTreeMap<_, _> = renders
        .into_iter()
        .filter(|(name, _)| name.starts_with("models@"))
        .collect();
    assert!(!renders.is_empty(), "the fixture has renders");

    let log = Log::default();
    let failed = manager(RefuseServers, &log, &IDS);
    let _ = failed.start_up();
    assert!(failed.rekey_failed(), "the failed apply sets the flag");
    let after: BTreeMap<_, _> = stamps(&config)
        .into_iter()
        .filter(|(name, _)| name.starts_with("models@"))
        .collect();
    assert_eq!(after, renders, "the failed start renders nothing");

    let retry = manager(AcceptAll, &log, &IDS);
    let _ = retry.start_up();
    assert!(
        config.join("server@1a2b3c4d.ini").is_file(),
        "the retry renames"
    );
    assert_eq!(
        [
            render_of(&config, "9c0d1e2f"),
            render_of(&config, "a1b2c3d4"),
        ],
        before,
        "the retry gives the same renders under the new ids"
    );
}

/// The migration's own failure: the pool it reads is a directory, so the
/// migration stops, the re-key does not run and the flag is set.
pub(crate) fn rekey_wire_migrate_failed_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed();
    fs::remove_file(config.join(INSTANCES_FILE)).expect("record");
    fs::create_dir_all(config.join(INSTANCES_FILE)).expect("record as a directory");
    let log = Log::default();
    let m = manager(AcceptAll, &log, &IDS);
    let _ = m.start_up();
    assert!(m.rekey_failed(), "a failed migration sets the flag");
    assert!(
        config.join("server@old-srv.ini").is_file(),
        "no server profile renamed"
    );
    assert!(!config.join("rekey-map.ini").exists(), "no map drawn");
}

/// A failure's migration record names the file that failed: the node file's
/// backup here, a directory where it should be.
pub(crate) fn rekey_wire_record_node_backup_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let _config = seed();
    let node = crate::paths::manager_ini();
    fs::create_dir_all(node.with_file_name("manager.ini.pre-uuid")).expect("backup as a directory");
    let log = Log::default();
    let m = manager(AcceptAll, &log, &IDS);
    let _ = m.start_up();
    assert!(
        log.0
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.starts_with("action=\"migrate\"") && l.contains("target=\"manager.ini")),
        "{:?}",
        log.0.lock().unwrap()
    );
}

/// A failure's migration record names the server profile that failed.
pub(crate) fn rekey_wire_record_server_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let _config = seed();
    let log = Log::default();
    let m = manager(RefuseServers, &log, &IDS);
    let _ = m.start_up();
    assert!(
        log.0
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.starts_with("action=\"migrate\"") && l.contains("target=\"server@")),
        "{:?}",
        log.0.lock().unwrap()
    );
}

/// A failure's migration record names the pool that failed, not its folder.
pub(crate) fn rekey_wire_record_pool_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = seed();
    fs::remove_file(config.join(INSTANCES_FILE)).expect("record");
    fs::create_dir_all(config.join(INSTANCES_FILE)).expect("record as a directory");
    let log = Log::default();
    let m = manager(AcceptAll, &log, &IDS);
    let _ = m.start_up();
    assert!(
        log.0
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.starts_with("action=\"migrate\"") && l.contains("target=\"instances.ini\"")),
        "{:?}",
        log.0.lock().unwrap()
    );
}
