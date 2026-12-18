//! The instance re-key through the manager's own reads (M6 with the real
//! applied digest, and M5's record keys seen by the list, the render and the
//! ensure-style reads). Each phase runs through `isolated` in a child over a
//! data root of its own, so the `paths::` the digests and the reads resolve land
//! in that root.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGpus, FakeGroup, FakeResolver, FakeService,
};
use crate::manager::service::{write_gguf_kv, Manager, UnitState, INSTANCES_FILE};
#[cfg(unix)]
use pai_core::engine::Engine;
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
    // Step 6 copies the old pair under the new id (M8).
    let render = |old: &str, new: &str| -> std::io::Result<()> {
        fs::copy(
            config.join(format!("models@{old}.ini")),
            config.join(format!("models@{new}.ini")),
        )?;
        fs::copy(
            config.join(format!("launch@{old}.ini")),
            config.join(format!("launch@{new}.ini")),
        )
        .map(|_| ())
    };
    let logs = dir.path().join("logs");
    let strata = dir.path().join("strata");
    let env = Env {
        config_dir: &config,
        strata_config_dir: &strata,
        state_root: &state,
        logs_dir: &logs,
        state_dir_user_set: &|_| false,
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
    assert!(
        !row.pending_restart,
        "PR1: the list reads a stopped instance as no pending restart"
    );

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
        "[a1b2c3d4]\nServerProfile = 5d2e3f40\n\n[a1b2c3d4/b2c3d4e5]\nsame-as = b2c3d4e5\nctx-size = 1024\n",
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

/// M8 e2e: `default` is removed like any other instance: stopped, it leaves the
/// record and its pair, and no refusal names it (`instance-protected` is gone).
pub(crate) fn remove_default_e2e() {
    use crate::manager::service::Caller;
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = crate::paths::engine_config_dir();
    fs::create_dir_all(&config).expect("engine config dir");
    fs::write(
        config.join(INSTANCES_FILE),
        "[default]\nInstanceProfile = a1b2c3d4\nPort = 8581\n\n[inkling]\nPort = 8580\n",
    )
    .expect("record");
    fs::write(config.join("models@default.ini"), "pair\n").expect("models");
    fs::write(config.join("launch@default.ini"), "pair\n").expect("launch");
    let m = manager(stopped());
    let caller = Caller(":1.42".into());
    assert_eq!(
        m.remove_instance(&caller, "default"),
        Ok(()),
        "default is removable like any other instance"
    );
    let record = fs::read_to_string(config.join(INSTANCES_FILE)).expect("record");
    assert!(!record.contains("[default]"), "{record}");
    assert!(record.contains("[inkling]"), "{record}");
    assert!(!config.join("models@default.ini").exists());
    assert!(!config.join("launch@default.ini").exists());
}

/// M8 e2e: `Manager::rekey_instances` with the real seams moves a plain instance
/// under the id the draw gives: its pair is rendered under the new id and the old
/// one is gone, its state folder moves, and no row or render failure names the
/// old id.
pub(crate) fn rekey_instances_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = crate::paths::engine_config_dir();
    let state = crate::paths::instance_state_dir();
    seed(
        dir.path(),
        "[desk]\nInstanceProfile = a1b2c3d4\nPort = 8581\n",
    );
    fs::write(config.join("models@desk.ini"), "old pair\n").expect("old models");
    fs::write(config.join("launch@desk.ini"), "old launch\n").expect("old launch");
    fs::create_dir_all(state.join("desk")).expect("old state folder");
    fs::write(state.join("desk").join("slots.bin"), "kv\n").expect("state file");

    let m = manager(stopped()).with_id_random(|| Some([0x1a, 0x2b, 0x3c, 0x4d]));
    let failures = m.rekey_instances();
    assert!(failures.is_empty(), "{failures:?}");

    let record = fs::read_to_string(config.join(INSTANCES_FILE)).expect("record");
    assert!(
        record.contains("[1a2b3c4d]\n") && !record.contains("[desk]"),
        "{record}"
    );
    assert!(!record.contains("Rekey"), "{record}");
    assert!(
        config.join("models@1a2b3c4d.ini").exists(),
        "rendered under the new id"
    );
    assert!(
        !config.join("models@desk.ini").exists(),
        "the old pair is gone"
    );
    assert!(
        state.join("1a2b3c4d").join("slots.bin").exists(),
        "the state folder moved"
    );
    assert!(
        !m.render_failures().iter().any(|(id, _)| id == "desk"),
        "no render failure names the old id"
    );
    let rows = m.instances();
    assert!(
        rows.iter().any(|row| row.id == "1a2b3c4d"),
        "the new id is listed"
    );
    assert!(
        !rows.iter().any(|row| row.id == "desk"),
        "the old id is not"
    );
}

/// DM5: the M8 draw skips the ids of Strata's instance record. The random source first offers
/// `1a2b3c4d`, the id of a Strata instance, then a free one: the re-keyed llama.cpp instance
/// takes the free one, and Strata's record is untouched.
pub(crate) fn dm5_the_rekey_draw_skips_a_strata_instance_id_e2e() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = crate::paths::engine_config_dir();
    seed(
        dir.path(),
        "[desk]\nInstanceProfile = a1b2c3d4\nPort = 8581\n",
    );
    let strata = crate::paths::engine_config_dir_of(pai_core::engine::Engine::Strata);
    fs::create_dir_all(&strata).expect("Strata's folder");
    const STRATA_RECORD: &str = "[1a2b3c4d]\nInstanceProfile = sp\nPort = 23620\nEngine = strata\n";
    fs::write(strata.join(INSTANCES_FILE), STRATA_RECORD).expect("Strata's record");

    let calls = AtomicUsize::new(0);
    let m = manager(stopped()).with_id_random(move || {
        Some(if calls.fetch_add(1, Ordering::SeqCst) == 0 {
            [0x1a, 0x2b, 0x3c, 0x4d]
        } else {
            [0x5e, 0x6f, 0x70, 0x81]
        })
    });
    let failures = m.rekey_instances();
    assert!(failures.is_empty(), "{failures:?}");
    let record = fs::read_to_string(config.join(INSTANCES_FILE)).expect("record");
    assert!(
        record.contains("[5e6f7081]\n") && !record.contains("1a2b3c4d"),
        "the instance took the free id, not Strata's: {record}"
    );
    assert_eq!(
        fs::read_to_string(strata.join(INSTANCES_FILE)).expect("Strata's record"),
        STRATA_RECORD,
        "Strata's record is untouched"
    );
}

/// M8 e2e (decision B): a section holding `RekeyTo` (or `RekeyFrom`) refuses
/// the verbs that act on its instance with the keyed `instance-rekeying`, named
/// by its display name, and writes nothing. `Stop` stays allowed and another
/// instance is unaffected.
pub(crate) fn m8_rekeying_refusals_e2e() {
    use crate::manager::service::{Caller, ManagerError};
    use pai_core::checks::Refusal;
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = crate::paths::engine_config_dir();
    fs::create_dir_all(&config).expect("engine config dir");
    let refused = || {
        ManagerError::Invalid(Refusal {
            key: "instance-rekeying",
            values: vec!["llama.cpp :8581".into()],
        })
    };
    let caller = Caller(":1.42".into());
    let record = |text: &str| fs::write(config.join(INSTANCES_FILE), text).expect("record");
    let text = || fs::read_to_string(config.join(INSTANCES_FILE)).expect("record");
    let m = manager(stopped());

    // The old section holds the intent (`RekeyTo`).
    record("[default]\nInstanceProfile = a1b2c3d4\nPort = 8581\nRekeyTo = 1a2b3c4d\n\n[inkling]\nPort = 8580\n");
    let before = text();
    assert_eq!(m.start(&caller, "default").err(), Some(refused()), "start");
    assert_eq!(
        m.restart(&caller, "default").err(),
        Some(refused()),
        "restart"
    );
    assert_eq!(
        m.set_boot_enabled(&caller, "default", true).err(),
        Some(refused()),
        "boot"
    );
    assert_eq!(
        m.set_instance_profile(&caller, "default", "a1b2c3d4", "")
            .err(),
        Some(refused()),
        "profile"
    );
    assert_eq!(
        m.set_instance_address(&caller, "default", "127.0.0.1", "8581", "")
            .err(),
        Some(refused()),
        "address"
    );
    assert_eq!(
        m.set_instance_label(&caller, "default", "llm").err(),
        Some(refused()),
        "label"
    );
    assert_eq!(
        m.remove_instance(&caller, "default").err(),
        Some(refused()),
        "remove"
    );
    assert!(m.stop(&caller, "default").is_ok(), "stop stays allowed");
    assert_eq!(text(), before, "the refusals wrote nothing");
    assert!(
        m.set_boot_enabled(&caller, "inkling", true).is_ok(),
        "another instance is unaffected"
    );

    // The committed section holds `RekeyFrom`: its id is refused the same way.
    record("[1a2b3c4d]\nInstanceProfile = a1b2c3d4\nPort = 8581\nRekeyFrom = default\nRekeyBoot = false\nRekeyRun = false\n\n[inkling]\nPort = 8580\n");
    assert_eq!(
        m.start(&caller, "1a2b3c4d").err(),
        Some(refused()),
        "start of a committed section"
    );
    assert_eq!(
        m.remove_instance(&caller, "1a2b3c4d").err(),
        Some(refused()),
        "remove of a committed section"
    );
}

/// M8 e2e (decision C): the id a create draws is not a `RekeyTo` or `RekeyFrom`
/// value of the node's record: the first draw names the value of a section's
/// intent, the next draw is the id the create takes.
pub(crate) fn m8_generated_id_avoids_rekey_values_e2e() {
    use crate::manager::service::{fakes::Draws, Caller};
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let caller = Caller(":1.42".into());
    let cases = [
        // A section's intent names the first draw.
        "[desk]\nInstanceProfile = a1b2c3d4\nPort = 8581\nRekeyTo = 1a2b3c4d\n\n[inkling]\nPort = 8580\n",
        // A committed section names it as its old id.
        "[desk]\nInstanceProfile = a1b2c3d4\nPort = 8581\nRekeyFrom = 1a2b3c4d\n\n[inkling]\nPort = 8580\n",
    ];
    for record in cases {
        seed(dir.path(), record);
        let m = manager(stopped())
            .with_id_random(Draws(&[[0x1a, 0x2b, 0x3c, 0x4d], [0x5e, 0x6f, 0x7a, 0x8b]]).call());
        let created = m.create_instance_generated(&caller, "llama.cpp", "a1b2c3d4", "", "", "");
        assert_eq!(
            created.map(|(id, _)| id),
            Ok("5e6f7a8b".to_string()),
            "{record}"
        );
    }
}

/// M8 e2e (decision A, coordinator r3 (b)): the pair copy of step 6 gives the
/// new id the old pair's bytes and the normal writer's modes (`models@` 0644,
/// `launch@` 0640), seen by the service manager at each call for the new id;
/// the normal start pass after the loop then renders the pair fresh.
#[cfg(unix)]
pub(crate) fn m8_pair_copy_is_byte_for_byte_e2e() {
    use crate::manager::service::ServiceControl;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;
    /// The fake service manager, noting the new id's pair at each of its calls.
    struct PairAt<'a> {
        inner: FakeService,
        config: std::path::PathBuf,
        seen: &'a Mutex<Vec<(String, String, u32, u32)>>,
    }
    impl PairAt<'_> {
        fn note(&self, id: &str) {
            if id != "1a2b3c4d" {
                return;
            }
            let read = |file: &str| {
                fs::read_to_string(self.config.join(format!("{file}@{id}.ini")))
                    .unwrap_or_else(|_| "absent".into())
            };
            let mode = |file: &str| {
                fs::metadata(self.config.join(format!("{file}@{id}.ini")))
                    .map(|m| m.permissions().mode() & 0o777)
                    .unwrap_or(0)
            };
            self.seen.lock().unwrap().push((
                read("models"),
                read("launch"),
                mode("models"),
                mode("launch"),
            ));
        }
    }
    impl ServiceControl for PairAt<'_> {
        fn start(
            &self,
            _engine: pai_core::engine::Engine,
            id: &str,
        ) -> Result<(), crate::manager::service::ServiceError> {
            self.note(id);
            self.inner.start(Engine::LlamaCpp, id)
        }
        fn stop(
            &self,
            _engine: pai_core::engine::Engine,
            id: &str,
        ) -> Result<(), crate::manager::service::ServiceError> {
            self.inner.stop(Engine::LlamaCpp, id)
        }
        fn restart(
            &self,
            _engine: pai_core::engine::Engine,
            id: &str,
        ) -> Result<(), crate::manager::service::ServiceError> {
            self.note(id);
            self.inner.restart(Engine::LlamaCpp, id)
        }
        fn status(
            &self,
            _engine: pai_core::engine::Engine,
            id: &str,
        ) -> Result<UnitState, crate::manager::service::ServiceError> {
            self.note(id);
            self.inner.status(Engine::LlamaCpp, id)
        }
        fn boot_enabled(
            &self,
            _engine: pai_core::engine::Engine,
            id: &str,
        ) -> Result<bool, crate::manager::service::ServiceError> {
            self.inner.boot_enabled(Engine::LlamaCpp, id)
        }
        fn set_boot_enabled(
            &self,
            _engine: pai_core::engine::Engine,
            id: &str,
            enabled: bool,
        ) -> Result<(), crate::manager::service::ServiceError> {
            self.note(id);
            self.inner.set_boot_enabled(Engine::LlamaCpp, id, enabled)
        }
        fn remove(
            &self,
            _engine: pai_core::engine::Engine,
            id: &str,
        ) -> Result<(), crate::manager::service::ServiceError> {
            self.inner.remove(Engine::LlamaCpp, id)
        }
    }
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let config = crate::paths::engine_config_dir();
    seed(
        dir.path(),
        "[desk]\nInstanceProfile = a1b2c3d4\nPort = 8581\n",
    );
    fs::write(config.join("models@desk.ini"), "old pair\n").expect("old models");
    fs::write(config.join("launch@desk.ini"), "old launch\n").expect("old launch");
    for file in ["models@desk.ini", "launch@desk.ini"] {
        fs::set_permissions(config.join(file), fs::Permissions::from_mode(0o600)).expect("mode");
    }
    let seen = Mutex::new(Vec::new());
    let service = PairAt {
        inner: stopped(),
        config: config.clone(),
        seen: &seen,
    };
    let m = Manager::new(service, FakeAuthority::new(true), FakeResolver::lan())
        .with_group(FakeGroup::new())
        .with_gpus(FakeGpus::new(&[("CUDA0", 16 << 30)]))
        .with_id_random(crate::manager::service::fakes::Draws(&[[0x1a, 0x2b, 0x3c, 0x4d]]).call());
    let failures = m.rekey_instances();
    assert!(failures.is_empty(), "{failures:?}");

    let seen = seen.lock().unwrap().clone();
    assert!(
        !seen.is_empty(),
        "the service manager was asked for the new id"
    );
    for (models, launch, models_mode, launch_mode) in &seen {
        assert_eq!(models, "old pair\n", "the new id holds the old bytes");
        assert_eq!(launch, "old launch\n", "the new id holds the old bytes");
        assert_eq!(*models_mode, 0o644, "the writer's model mode");
        assert_eq!(*launch_mode, 0o640, "the writer's instance mode");
    }
    // The normal start pass renders the pair fresh after the loop.
    let failures = m.start_up();
    assert!(failures.is_empty(), "{failures:?}");
    let models = fs::read_to_string(config.join("models@1a2b3c4d.ini")).expect("models");
    assert_ne!(models, "old pair\n", "the start pass renders the pair");
    assert!(models.contains("[b2c3d4e5]"), "{models}");
}
