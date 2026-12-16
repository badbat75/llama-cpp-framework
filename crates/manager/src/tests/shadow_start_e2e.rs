//! STEP 31 review (architect, afe791fd, `ARCHITECTURE.md` "Review of the build"):
//! the Shadow migration the manager's start runs must not drop or prune an entry
//! when a step it follows failed, or when `models.ini` is absent. Each phase
//! redirects the data root, so it runs as an isolated test (the `#[test]`s are
//! at the end of `tests/mod.rs`).

use crate::manager::service::fakes::{FakeAuthority, FakeGpus, FakeResolver, FakeService};
use crate::manager::service::{FileGroup, Manager, UnitState, INSTANCES_FILE};
use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Mutex;

type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

const PROFILES_FILE: &str = "instance-profiles.ini";
/// An entry with no `same-as` under a model the pool holds: the Shadow migration
/// would turn it into a Shadow of `old-model` with a drawn id.
const PROFILES: &str =
    "[default]\nServerProfile = old-srv\n\n[default/old-model]\ndevice = cuda0\n";
/// The same entry under a profile id the manager already drew, so no re-key renames
/// the profile and the only change a start can make is the Shadow migration's.
const PROFILES_DRAWN: &str =
    "[1a2b3c4d]\nServerProfile = 8f4e2f10\n\n[1a2b3c4d/old-model]\ndevice = cuda0\n";
const POOL: &str = "[old-model]\nmodel = /models/a.gguf\n";
const SERVER: &str = "[Server]\nThreads = 4\nModelsDir = /srv/models-a\n";
const INSTANCES: &str = "[default]\nInstanceProfile = old-inst\nPort = 8581\n";
const NODE: &str = "[Node]\nName = node\n";
/// An instance on the profile `default`, the entry the re-key renames.
const INSTANCE_ON_DEFAULT: &str = "[a1b2c3d4]\nInstanceProfile = default\nPort = 8581\n";
/// An instance on the drawn profile `1a2b3c4d`: the render of a start with no
/// `models.ini` must still reach it.
const INSTANCE_ON_DRAWN: &str = "[a1b2c3d4]\nInstanceProfile = 1a2b3c4d\nPort = 8581\n";

/// Ids for the start's draws: the re-key's map takes the first six when it runs,
/// the Shadow migration draws after them.
fn draws() -> Vec<[u8; 4]> {
    (1..=16u8).map(|n| [0x70, 0x00, 0x00, n]).collect()
}

/// A group seam that refuses every server profile file: the first re-key apply
/// write fails and the map stays on disk.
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

/// A manager over the redirected tree with the given group seam and ids.
fn manager(group: impl FileGroup + Send + Sync + 'static) -> Core {
    let queue = Mutex::new(VecDeque::from(draws()));
    Manager::new(
        FakeService {
            state: UnitState::Inactive,
            ..FakeService::new()
        },
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(group)
    .with_gpus(FakeGpus::new(&[("CUDA0", 16 << 30)]))
    .with_id_random(move || queue.lock().unwrap().pop_front())
}

/// The engine config dir of the redirected tree, created.
fn config_dir() -> std::path::PathBuf {
    let config = crate::paths::engine_config_dir();
    fs::create_dir_all(&config).expect("engine config dir");
    config
}

/// A start with `models.ini` absent: the pool reads as empty, and the Shadow
/// migration must leave `instance-profiles.ini` as it stands.
pub(crate) fn shadow_start_no_models_pool_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = config_dir();
    // Only drawn ids on the node: the re-key has nothing to rename, so it succeeds
    // and the Shadow migration is the step that runs over the absent pool.
    fs::write(
        config.join("server@8f4e2f10.ini"),
        "[Server]\nHostname = 127.0.0.1\nPort = 8699\n",
    )
    .expect("server");
    fs::write(config.join(INSTANCES_FILE), INSTANCE_ON_DRAWN).expect("record");
    fs::write(config.join(PROFILES_FILE), PROFILES_DRAWN).expect("profiles");
    let node = crate::paths::manager_ini();
    fs::create_dir_all(node.parent().expect("node dir")).expect("node dir");
    fs::write(&node, NODE).expect("node file");
    assert!(
        !config.join("models.ini").exists(),
        "precondition: models.ini is absent"
    );

    let m = manager(AcceptAll);
    let _ = m.start_up();

    assert!(
        !m.rekey_failed(),
        "precondition: the re-key succeeded, so the Shadow migration ran over the absent pool"
    );
    assert_eq!(
        fs::read_to_string(config.join(PROFILES_FILE)).expect("profiles"),
        PROFILES_DRAWN,
        "a start with no models.ini changed instance-profiles.ini (an entry was dropped or converted)"
    );
    assert!(
        config.join("models@a1b2c3d4.ini").is_file(),
        "a start with no models.ini suppressed the render of a1b2c3d4 (the Shadow migration \
         reports failure on an absent pool, so the render is skipped)"
    );
}

/// A re-key that failed with its map left on disk: the pool and the entry ids
/// are out of step, so the Shadow migration must not run at all and the entries
/// stay as they are for the retry.
pub(crate) fn shadow_start_failed_rekey_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = config_dir();
    fs::write(config.join("models.ini"), POOL).expect("pool");
    fs::write(config.join("server@old-srv.ini"), SERVER).expect("server");
    fs::write(config.join(INSTANCES_FILE), INSTANCES).expect("record");
    fs::write(config.join(PROFILES_FILE), PROFILES).expect("profiles");
    let node = crate::paths::manager_ini();
    fs::create_dir_all(node.parent().expect("node dir")).expect("node dir");
    fs::write(&node, NODE).expect("node file");

    let m = manager(RefuseServers);
    let _ = m.start_up();

    assert!(
        config.join("rekey-map.ini").is_file(),
        "precondition: the re-key failed with its map on disk"
    );
    assert_eq!(
        fs::read_to_string(config.join(PROFILES_FILE)).expect("profiles"),
        PROFILES,
        "the Shadow migration ran after a failed re-key and changed instance-profiles.ini"
    );
}

/// A migration that failed (the record is a directory, so `migrate_model` stops
/// at it): the Shadow migration must not run after it.
pub(crate) fn shadow_start_failed_migration_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = config_dir();
    fs::write(config.join("models.ini"), POOL).expect("pool");
    fs::write(config.join(PROFILES_FILE), PROFILES).expect("profiles");
    fs::create_dir_all(config.join(INSTANCES_FILE)).expect("record as a directory");

    let m = manager(AcceptAll);
    let _ = m.start_up();

    assert!(
        m.rekey_failed(),
        "precondition: a failed migration sets the flag"
    );
    assert_eq!(
        fs::read_to_string(config.join(PROFILES_FILE)).expect("profiles"),
        PROFILES,
        "the Shadow migration ran after a failed migration and changed instance-profiles.ini"
    );
}

/// A re-key that failed before its map was drawn: the backup of
/// `instance-profiles.ini` is a directory, so `back_up` stops with no
/// `rekey-map.ini` on disk. The re-key's answer lets the render run, so the
/// instance is rendered, while the Shadow migration is skipped and the pool
/// stays byte-identical.
pub(crate) fn shadow_start_failed_rekey_without_map_renders_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = config_dir();
    fs::write(config.join("models.ini"), POOL).expect("pool");
    fs::write(config.join("server@old-srv.ini"), SERVER).expect("server");
    fs::write(config.join(INSTANCES_FILE), INSTANCE_ON_DEFAULT).expect("record");
    fs::write(config.join(PROFILES_FILE), PROFILES).expect("profiles");
    fs::create_dir_all(config.join("instance-profiles.ini.pre-uuid"))
        .expect("backup as a directory");

    let m = manager(AcceptAll);
    let _ = m.start_up();

    assert!(
        !config.join("rekey-map.ini").exists(),
        "precondition: the re-key failed with no map on disk"
    );
    assert!(m.rekey_failed(), "precondition: the re-key failed");
    assert_eq!(
        fs::read_to_string(config.join(PROFILES_FILE)).expect("profiles"),
        PROFILES,
        "the Shadow migration ran after a failed re-key and changed instance-profiles.ini"
    );
    assert!(
        config.join("models@a1b2c3d4.ini").is_file(),
        "a failed re-key with no map on disk suppressed the render of a1b2c3d4"
    );
}

/// A failed `migrate_model` skips the Shadow migration, so start 1 leaves the
/// pool unconverted; once the cause is removed, start 2 runs the re-key and the
/// Shadow migration, and the pool gets its Shadows.
pub(crate) fn shadow_start_failed_migration_then_retry_converts_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = config_dir();
    fs::write(config.join("models.ini"), POOL).expect("pool");
    fs::write(config.join("server@old-srv.ini"), SERVER).expect("server");
    fs::write(config.join(PROFILES_FILE), PROFILES).expect("profiles");
    fs::create_dir_all(config.join(INSTANCES_FILE)).expect("record as a directory");
    let node = crate::paths::manager_ini();
    fs::create_dir_all(node.parent().expect("node dir")).expect("node dir");
    fs::write(&node, NODE).expect("node file");

    let first = manager(AcceptAll);
    let _ = first.start_up();
    assert!(
        first.rekey_failed(),
        "precondition: a failed migration sets the flag"
    );
    assert_eq!(
        fs::read_to_string(config.join(PROFILES_FILE)).expect("profiles"),
        PROFILES,
        "start 1: the pool changed after a failed migration"
    );

    fs::remove_dir_all(config.join(INSTANCES_FILE)).expect("remove the cause");
    fs::write(config.join(INSTANCES_FILE), INSTANCE_ON_DEFAULT).expect("record");

    let second = manager(AcceptAll);
    let _ = second.start_up();
    let converted = fs::read_to_string(config.join(PROFILES_FILE)).expect("profiles");
    assert!(
        converted.contains("same-as = "),
        "start 2 did not convert the pool to Shadows: {converted:?}"
    );
}
