//! The instance re-key through the manager's own reads (M6 with the real
//! applied digest, and M5's record keys seen by the list, the render and the
//! ensure-style reads). Each phase runs through `isolated` in a child over a
//! data root of its own, so the `paths::` the digests and the reads resolve land
//! in that root.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGpus, FakeGroup, FakeResolver, FakeService,
};
use crate::manager::service::{write_gguf_kv, Manager, UnitState, INSTANCES_FILE};
use std::fs;
use std::path::Path;

type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The fake service manager with every unit stopped and none enabled.
fn stopped() -> FakeService {
    FakeService {
        state: UnitState::Inactive,
        ..FakeService::new()
    }
}

/// A manager over the redirected tree with one GPU that holds any render here.
fn manager(service: FakeService) -> Core {
    Manager::new(service, FakeAuthority::new(true), FakeResolver::lan())
        .with_group(FakeGroup::new())
        .with_gpus(FakeGpus::new(&[("CUDA0", 16 << 30)]))
}

/// M6 e2e: the manager never writes `applied`. A re-keyed instance has no applied
/// record after the re-key, so it shows `pendingRestart` until its launch records
/// the pair; a symlink planted at the record's path is neither followed nor replaced.
#[cfg(target_os = "linux")]
pub(crate) fn rekey_instance_applied_e2e() {
    use crate::manager::rekey_instance::{rekey_instance, Env, Outcome};
    use crate::manager::service::{write_applied, APPLIED_FILE};
    use std::cell::Cell;
    use std::sync::Mutex;
    use std::time::Duration;
    const OLD: &str = "default";
    const NEW: &str = "1a2b3c4d";
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = crate::paths::engine_config_dir();
    let state = crate::paths::instance_state_dir();
    fs::create_dir_all(&config).expect("engine config dir");
    fs::write(
        config.join(INSTANCES_FILE),
        format!("[{OLD}]\nInstanceProfile = a1b2c3d4\nPort = 8581\nRekeyTo = {NEW}\n\n[inkling]\nPort = 8580\n"),
    )
    .expect("record");
    fs::write(config.join(format!("models@{OLD}.ini")), "old pair\n").expect("old models");
    fs::write(config.join(format!("launch@{OLD}.ini")), "old launch\n").expect("old launch");
    // The applied path of the old folder, a link to a file outside the tree: the
    // folder moves with it, so the new id has the link at its record's path.
    let victim = dir.path().join("victim.txt");
    fs::write(&victim, "keep\n").expect("victim");
    fs::create_dir_all(state.join(OLD)).expect("old state folder");
    std::os::unix::fs::symlink(&victim, state.join(OLD).join(APPLIED_FILE)).expect("link");

    let service = stopped();
    let writing = Mutex::new(());
    let clock = Cell::new(Duration::ZERO);
    let now = || clock.get();
    let sleep = |d: Duration| clock.set(clock.get() + d);
    let render = |id: &str, _text: &str| -> std::io::Result<()> {
        fs::write(config.join(format!("models@{id}.ini")), "new pair\n")?;
        fs::write(config.join(format!("launch@{id}.ini")), "new launch\n")
    };
    let logs = dir.path().join("logs");
    let env = Env {
        config_dir: &config,
        state_root: &state,
        logs_dir: &logs,
        state_dir_user_set: false,
        service: &service,
        writing: &writing,
        now: &now,
        sleep: &sleep,
        render: &render,
        checkpoint: &|_| true,
        log: &|_| {},
    };
    assert!(
        matches!(rekey_instance(&env, OLD), Ok(Outcome::Moved)),
        "the re-key ends"
    );

    let link = state.join(NEW).join(APPLIED_FILE);
    assert!(
        link.symlink_metadata()
            .is_ok_and(|meta| meta.file_type().is_symlink()),
        "the link is still a link"
    );
    assert_eq!(
        fs::read_to_string(&victim).expect("victim"),
        "keep\n",
        "the link was not followed"
    );
    let m = manager(stopped());
    assert!(
        m.pending_restart(NEW),
        "no applied record: pending until the launch records it"
    );
    let row = m
        .instances()
        .into_iter()
        .find(|i| i.id == NEW)
        .expect("the new id is listed");
    assert!(row.pending_restart, "the list shows the pending restart");

    // The launch records the pair (a file of its own, the link gone).
    fs::remove_file(&link).expect("the link");
    write_applied(NEW).expect("the launch's record");
    assert!(
        !m.pending_restart(NEW),
        "recorded by the launch: no pending restart"
    );
}

/// A GGUF with the keys the memory check reads, and one tensor.
fn write_model(path: &Path) {
    write_gguf_kv(
        path,
        "llama",
        &[
            ("llama.context_length", 262_144),
            ("llama.block_count", 2),
            ("llama.embedding_length", 2048),
            ("llama.attention.head_count", 32),
            ("llama.attention.head_count_kv", 4),
            ("llama.attention.key_length", 128),
            ("llama.attention.value_length", 128),
        ],
        &[("token_embd.weight", 200 << 20)],
    );
}

/// The install of the list and render reads: one instance `desk` on the
/// `a1b2c3d4` profile; `record` is the text of `instances.ini`.
fn seed(root: &Path, record: &str) -> std::path::PathBuf {
    let config = crate::paths::engine_config_dir();
    fs::create_dir_all(&config).expect("engine config dir");
    let model = root.join("alpha.gguf");
    write_model(&model);
    let path = model.to_string_lossy().into_owned();
    let write = |name: &str, text: &str| fs::write(config.join(name), text).expect(name);
    write(
        "models.ini",
        &format!("[*]\ntop-p = 0.9\n\n[b2c3d4e5]\nmodel = {path}\ntemp = 0.7\n"),
    );
    write(
        "server@5d2e3f40.ini",
        "[Server]\nHostname = 127.0.0.1\nPort = 8581\nDevices = CUDA0\n",
    );
    write(
        "instance-profiles.ini",
        "[a1b2c3d4]\nServerProfile = 5d2e3f40\n\n[a1b2c3d4/b2c3d4e5]\nctx-size = 1024\n",
    );
    write(INSTANCES_FILE, record);
    config
}

/// The rows the list answers and the render the instance gets, from a fresh manager.
fn listed_and_rendered(config: &Path) -> (Vec<pai_core::client::InstanceInfo>, Vec<u8>) {
    let _ = fs::remove_file(config.join("models@desk.ini"));
    let _ = fs::remove_file(config.join("launch@desk.ini"));
    let m = manager(stopped());
    assert!(m.start_up().is_empty(), "the install renders");
    let rendered = fs::read(config.join("models@desk.ini")).expect("the render");
    (m.instances(), rendered)
}

/// M5 e2e: a section holding the three rekey keys is listed as the same row and
/// renders the same bytes as the section without them, and no read of the
/// manager rewrites the record.
pub(crate) fn rekey_instance_records_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let plain = "[desk]\nInstanceProfile = a1b2c3d4\nPort = 8581\n";
    let committed = "[desk]\nInstanceProfile = a1b2c3d4\nPort = 8581\nRekeyFrom = old\nRekeyBoot = true\nRekeyRun = false\n";
    let keyed = "[desk]\nInstanceProfile = a1b2c3d4\nPort = 8581\nRekeyTo = 1a2b3c4d\nRekeyBoot = true\nRekeyRun = false\n";

    let config = seed(dir.path(), plain);
    let (rows_plain, render_plain) = listed_and_rendered(&config);

    fs::write(config.join(INSTANCES_FILE), keyed).expect("the keyed record");
    let (rows_keyed, render_keyed) = listed_and_rendered(&config);
    assert_eq!(rows_plain.len(), 1, "the plain record lists desk");
    assert!(!render_plain.is_empty(), "the plain record renders");
    assert_eq!(rows_keyed, rows_plain, "the same row");
    assert_eq!(render_keyed, render_plain, "the same render bytes");

    fs::write(config.join(INSTANCES_FILE), committed).expect("the committed record");
    let (rows_committed, render_committed) = listed_and_rendered(&config);
    assert_eq!(rows_committed, rows_plain, "the same row after the commit");
    assert_eq!(
        render_committed, render_plain,
        "the same render bytes after the commit"
    );

    // Ensure-style reads: none of them rewrites the record.
    let before = fs::read(config.join(INSTANCES_FILE)).expect("record");
    let m = manager(stopped());
    let _ = m.instances();
    let _ = m.render_failures();
    assert!(m.start_up().is_empty());
    let _ = m.pending_restart("desk");
    assert_eq!(
        fs::read(config.join(INSTANCES_FILE)).expect("record"),
        before
    );
}
