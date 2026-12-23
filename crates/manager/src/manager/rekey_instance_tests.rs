//! Tests of `rekey_instance.rs`: the instance record steps on the text of
//! `instances.ini` (M5) and `rekey_instance` over a fake service manager (M6).
//! Every test works in a temp dir; the clock is a cell the fake sleep advances,
//! so no test sleeps and none resolves the data root.

use super::{
    commit_rekey, drop_rekey_keys, rekey_all, rekey_instance, rekey_state, rekey_to,
    set_rekey_state, set_rekey_to, Env, Outcome, RekeyInstanceError,
};
use crate::manager::service::{ServiceControl, ServiceError, UnitState};
use pai_core::ini;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

const OLD: &str = "default";
const NEW: &str = "1a2b3c4d";

/// Two instances; `default` carries the label, the profile and the port.
const RECORD: &str = "; the record\n[default]\nLabel = llm\nInstanceProfile = desk\nPort = 8581\n\n[inkling]\nLabel = other\nPort = 8580\n";
/// `RECORD` after step 2: the intent is written.
const RECORD_WITH_INTENT: &str = "; the record\n[default]\nLabel = llm\nInstanceProfile = desk\nPort = 8581\nRekeyTo = 1a2b3c4d\n\n[inkling]\nLabel = other\nPort = 8580\n";
/// After step 3: the boot and run state are written as well.
const STAGED: &str = "; the record\n[default]\nLabel = llm\nInstanceProfile = desk\nPort = 8581\nRekeyTo = 1a2b3c4d\nRekeyBoot = true\nRekeyRun = true\n\n[inkling]\nLabel = other\nPort = 8580\n";
/// `STAGED` after step 7: renamed, `RekeyTo` replaced by `RekeyFrom = default`,
/// the boot and run keys kept for step 9.
const COMMITTED: &str = "; the record\n[1a2b3c4d]\nLabel = llm\nInstanceProfile = desk\nPort = 8581\nRekeyFrom = default\nRekeyBoot = true\nRekeyRun = true\n\n[inkling]\nLabel = other\nPort = 8580\n";
/// `COMMITTED` after step 9's drop: the new section with its own keys only.
const DONE: &str = "; the record\n[1a2b3c4d]\nLabel = llm\nInstanceProfile = desk\nPort = 8581\n\n[inkling]\nLabel = other\nPort = 8580\n";

fn without_line(text: &str, line: &str) -> String {
    assert_eq!(text.matches(line).count(), 1, "one `{line}` in {text:?}");
    text.replacen(line, "", 1)
}

fn ids(text: &str) -> Vec<String> {
    ini::parse_sections(text)
        .into_iter()
        .map(|section| section.id)
        .collect()
}

// M5: the record text steps.

/// M5.1: a section that is not there is not created: the text is unchanged.
#[test]
fn m5_1_set_rekey_to_leaves_the_text_alone_when_the_section_is_missing() {
    assert_eq!(set_rekey_to(RECORD, "absent", NEW), RECORD);
}

/// M5.2: the intent goes into the section and nothing else changes.
#[test]
fn m5_2_set_rekey_to_writes_the_intent_into_its_section_only() {
    let out = set_rekey_to(RECORD, OLD, NEW);
    assert_eq!(rekey_to(&out, OLD).as_deref(), Some(NEW));
    assert_eq!(without_line(&out, "RekeyTo = 1a2b3c4d\n"), RECORD);
}

/// M5.3: the id is chosen once: an intent already written keeps its id.
#[test]
fn m5_3_set_rekey_to_keeps_the_id_already_written() {
    let first = set_rekey_to(RECORD, OLD, NEW);
    let second = set_rekey_to(&first, OLD, "0badcafe");
    assert_eq!(second, first);
    assert_eq!(rekey_to(&second, OLD).as_deref(), Some(NEW));
}

/// M5.4: the same intent written twice gives the same text.
#[test]
fn m5_4_set_rekey_to_twice_with_the_same_id_gives_the_same_text() {
    let once = set_rekey_to(RECORD, OLD, NEW);
    assert_eq!(set_rekey_to(&once, OLD, NEW), once);
}

/// M5.5: the boot and run state are written as `true` or `false` and read back as written.
#[test]
fn m5_5_set_rekey_state_writes_boot_and_run_and_reads_them_back() {
    let out = set_rekey_state(RECORD_WITH_INTENT, OLD, true, false);
    assert!(out.contains("RekeyBoot = true\n"), "{out}");
    assert!(out.contains("RekeyRun = false\n"), "{out}");
    assert_eq!(rekey_state(&out, OLD), Some((true, false)));
}

/// M5.6: the same state written twice gives the same text.
#[test]
fn m5_6_set_rekey_state_twice_with_the_same_values_gives_the_same_text() {
    let once = set_rekey_state(RECORD_WITH_INTENT, OLD, true, false);
    assert_eq!(set_rekey_state(&once, OLD, true, false), once);
}

/// M5.7: a state written again with other values replaces the old lines, never duplicates them.
#[test]
fn m5_7_set_rekey_state_with_new_values_replaces_the_lines() {
    let first = set_rekey_state(RECORD_WITH_INTENT, OLD, true, false);
    let second = set_rekey_state(&first, OLD, false, true);
    assert_eq!(second.matches("RekeyBoot").count(), 1, "{second}");
    assert_eq!(second.matches("RekeyRun").count(), 1, "{second}");
    assert_eq!(rekey_state(&second, OLD), Some((false, true)));
}

/// M5.8: the commit renames the section from the old id to the new one.
#[test]
fn m5_8_commit_rekey_renames_the_section() {
    let out = commit_rekey(STAGED, OLD, NEW);
    assert_eq!(ids(&out), [NEW, "inkling"]);
}

/// M5.9: the commit drops `RekeyTo`, writes `RekeyFrom` with the old id, and keeps
/// the boot and run keys and the other keys of the section.
#[test]
fn m5_9_commit_rekey_writes_rekey_from_and_keeps_boot_and_run() {
    let out = commit_rekey(STAGED, OLD, NEW);
    assert!(!out.contains("RekeyTo"), "{out}");
    assert!(out.contains("RekeyFrom = default\n"), "{out}");
    let sections = ini::parse_sections(&out);
    let keys: BTreeSet<&str> = sections[0].keys.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        BTreeSet::from([
            "InstanceProfile",
            "Label",
            "Port",
            "RekeyBoot",
            "RekeyFrom",
            "RekeyRun",
        ])
    );
}

/// M5.10: the commit changes only the header and the `RekeyTo` line: every other
/// byte is kept, the `RekeyFrom` line wherever it lands.
#[test]
fn m5_10_commit_rekey_keeps_every_other_byte() {
    let out = commit_rekey(STAGED, OLD, NEW);
    let expected = STAGED
        .replace("[default]", "[1a2b3c4d]")
        .replace("RekeyTo = 1a2b3c4d\n", "");
    assert_eq!(without_line(&out, "RekeyFrom = default\n"), expected);
}

/// M5.11: a commit read again, the old section gone, changes nothing.
#[test]
fn m5_11_commit_rekey_twice_changes_nothing() {
    assert_eq!(commit_rekey(COMMITTED, OLD, NEW), COMMITTED);
}

/// M5.12: step 9's drop removes `RekeyFrom`, `RekeyBoot` and `RekeyRun` of the
/// new section, in one write, and nothing else.
#[test]
fn m5_12_drop_rekey_keys_removes_the_three_keys_only() {
    assert_eq!(drop_rekey_keys(COMMITTED, NEW), DONE);
}

/// M5.13: the drop on a section that holds no rekey keys changes nothing.
#[test]
fn m5_13_drop_rekey_keys_without_the_keys_changes_nothing() {
    assert_eq!(drop_rekey_keys(DONE, NEW), DONE);
}

/// M5.14: the boot and run state written into a section that is not there
/// creates nothing.
#[test]
fn m5_14_set_rekey_state_on_a_missing_section_creates_nothing() {
    assert_eq!(set_rekey_state(RECORD, "absent", true, true), RECORD);
}

/// M5.15: the commit of a section that is not there changes nothing.
#[test]
fn m5_15_commit_rekey_on_a_missing_section_changes_nothing() {
    assert_eq!(
        commit_rekey(RECORD_WITH_INTENT, "absent", NEW),
        RECORD_WITH_INTENT
    );
}

// M6: rekey_instance over a fake service manager.

/// The fake service manager: units by id, the calls it was asked, a stop that
/// never ends (`stuck`), a stop that fails (`failing_stop`), a stop that takes
/// `polls` status calls, and the `writing` lock whose state each start sees.
#[derive(Default)]
struct Units {
    calls: Mutex<Vec<Call>>,
    active: Mutex<BTreeSet<String>>,
    enabled: Mutex<BTreeSet<String>>,
    stopping: Mutex<BTreeMap<String, usize>>,
    stuck: BTreeSet<String>,
    /// Ids whose stop never ends, set by a test while the run is under way.
    stuck_later: Mutex<BTreeSet<String>>,
    failing_stop: BTreeSet<String>,
    polls: usize,
    /// Ids whose stop is refused, and whose unit begins to deactivate while it is refused.
    stopping_on_refusal: BTreeSet<String>,
    writing: Mutex<()>,
    free_at_start: Mutex<Vec<bool>>,
    free_at_status: Mutex<Vec<bool>>,
    /// Set by a test: the new id's `set_boot_enabled` is refused (on Windows it creates the service).
    new_refused: Mutex<bool>,
    /// Set by a test: `remove` is refused (a crash between create and remove).
    remove_fails: Mutex<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    Start(String),
    Stop(String),
    Status(String),
    BootEnabled(String),
    SetBootEnabled(String, bool),
    Remove(String),
}

impl Units {
    fn record(&self, call: Call) {
        self.calls.lock().unwrap().push(call);
    }
    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
    fn is_active(&self, id: &str) -> bool {
        self.active.lock().unwrap().contains(id)
    }
    fn is_enabled(&self, id: &str) -> bool {
        self.enabled.lock().unwrap().contains(id)
    }
    fn starts(&self) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::Start(id) => Some(id),
                _ => None,
            })
            .collect()
    }
    fn stops_of(&self, id: &str) -> usize {
        self.calls()
            .iter()
            .filter(|call| matches!(call, Call::Stop(name) if name == id))
            .count()
    }
    /// The user starts a unit by hand, outside the re-key.
    fn user_starts(&self, id: &str) {
        self.active.lock().unwrap().insert(id.to_string());
    }
}

impl ServiceControl for Units {
    fn start(&self, _engine: pai_core::engine::Engine, id: &str) -> Result<(), ServiceError> {
        self.record(Call::Start(id.into()));
        self.free_at_start
            .lock()
            .unwrap()
            .push(self.writing.try_lock().is_ok());
        self.active.lock().unwrap().insert(id.into());
        Ok(())
    }
    fn stop(&self, _engine: pai_core::engine::Engine, id: &str) -> Result<(), ServiceError> {
        self.record(Call::Stop(id.into()));
        if self.failing_stop.contains(id) {
            if self.stopping_on_refusal.contains(id) {
                self.stopping.lock().unwrap().insert(id.into(), 3);
            }
            return Err(ServiceError(format!(
                "llama.cpp@{id}.service failed to stop"
            )));
        }
        if self.stuck.contains(id) || self.stuck_later.lock().unwrap().contains(id) {
            return Ok(());
        }
        let running = self.active.lock().unwrap().contains(id);
        if running {
            if self.polls == 0 {
                self.active.lock().unwrap().remove(id);
            } else {
                self.stopping.lock().unwrap().insert(id.into(), self.polls);
            }
        }
        Ok(())
    }
    fn restart(&self, _engine: pai_core::engine::Engine, _id: &str) -> Result<(), ServiceError> {
        Err(ServiceError("no restart in the re-key".into()))
    }
    fn status(
        &self,
        _engine: pai_core::engine::Engine,
        id: &str,
    ) -> Result<UnitState, ServiceError> {
        self.record(Call::Status(id.into()));
        self.free_at_status
            .lock()
            .unwrap()
            .push(self.writing.try_lock().is_ok());
        let mut stopping = self.stopping.lock().unwrap();
        if let Some(left) = stopping.get(id).copied() {
            if left > 1 {
                stopping.insert(id.into(), left - 1);
                return Ok(UnitState::Deactivating);
            }
            stopping.remove(id);
            self.active.lock().unwrap().remove(id);
            return Ok(UnitState::Inactive);
        }
        drop(stopping);
        Ok(if self.is_active(id) {
            UnitState::Active
        } else {
            UnitState::Inactive
        })
    }
    fn boot_enabled(
        &self,
        _engine: pai_core::engine::Engine,
        id: &str,
    ) -> Result<bool, ServiceError> {
        self.record(Call::BootEnabled(id.into()));
        Ok(self.is_enabled(id))
    }
    fn set_boot_enabled(
        &self,
        _engine: pai_core::engine::Engine,
        id: &str,
        enabled: bool,
    ) -> Result<(), ServiceError> {
        self.record(Call::SetBootEnabled(id.into(), enabled));
        if id == NEW && *self.new_refused.lock().unwrap() {
            return Err(ServiceError(format!("set_boot_enabled refused for {id}")));
        }
        let mut set = self.enabled.lock().unwrap();
        if enabled {
            set.insert(id.into());
        } else {
            set.remove(id);
        }
        Ok(())
    }
    fn remove(&self, _engine: pai_core::engine::Engine, id: &str) -> Result<(), ServiceError> {
        self.record(Call::Remove(id.into()));
        if *self.remove_fails.lock().unwrap() {
            return Err(ServiceError(format!("DeleteService refused for {id}")));
        }
        self.active.lock().unwrap().remove(id);
        self.enabled.lock().unwrap().remove(id);
        Ok(())
    }
}

/// Step 6 as the M8 pair copy: `models@<old>.ini` and `launch@<old>.ini` copied
/// byte for byte to the new id; an absent old file is not copied.
fn copy_pair(config: &Path, old: &str, new: &str) -> io::Result<()> {
    for file in ["models", "launch"] {
        let from = config.join(format!("{file}@{old}.ini"));
        if from.exists() {
            fs::copy(&from, config.join(format!("{file}@{new}.ini")))?;
        }
    }
    Ok(())
}

/// One instance on disk and in the fake: the config folder, the state root,
/// the fake units, the clock and the log lines.
struct Fixture {
    dir: tempfile::TempDir,
    config: std::path::PathBuf,
    state: std::path::PathBuf,
    logs: std::path::PathBuf,
    units: Units,
    clock: Cell<Duration>,
    log: RefCell<Vec<String>>,
    fail_render: Cell<bool>,
    user_state_dir: Cell<bool>,
    /// Old ids whose server profile sets `StateDir` (per instance, M8).
    user_set_ids: RefCell<Vec<String>>,
    /// Set by a test: the first wait of the stop rewrites the record without `default`
    /// (a user removed the instance while it stopped).
    remove_during_wait: Cell<bool>,
    /// Whether `writing` was held when the render ran.
    render_saw_lock: Cell<Option<bool>>,
    /// The old and the new id the pair copy (step 6) was given, and the record on disk at that moment.
    render_text: RefCell<Option<(String, String, String)>>,
}

impl Fixture {
    /// The old instance with its intent written (after step 2), running or not,
    /// enabled at boot or not, with a render and a state folder of its own.
    fn new(running: bool, boot: bool) -> Fixture {
        let dir = tempfile::tempdir().expect("tempdir");
        let config = dir.path().join("engine");
        let state = dir.path().join("state");
        let logs = dir.path().join("logs");
        fs::create_dir_all(&logs).expect("logs dir");
        fs::create_dir_all(&config).expect("config dir");
        fs::create_dir_all(state.join(OLD)).expect("state dir");
        fs::write(config.join("instances.ini"), RECORD_WITH_INTENT).expect("record");
        fs::write(config.join(format!("models@{OLD}.ini")), "old render\n").expect("render");
        fs::write(config.join(format!("launch@{OLD}.ini")), "old launch\n").expect("launch");
        fs::write(state.join(OLD).join("slots.bin"), "kv\n").expect("state file");
        let units = Units::default();
        if running {
            units.active.lock().unwrap().insert(OLD.into());
        }
        if boot {
            units.enabled.lock().unwrap().insert(OLD.into());
        }
        Fixture {
            dir,
            config,
            state,
            logs,
            units,
            clock: Cell::new(Duration::ZERO),
            log: RefCell::new(Vec::new()),
            fail_render: Cell::new(false),
            user_state_dir: Cell::new(false),
            user_set_ids: RefCell::new(Vec::new()),
            remove_during_wait: Cell::new(false),
            render_saw_lock: Cell::new(None),
            render_text: RefCell::new(None),
        }
    }

    fn record(&self) -> String {
        fs::read_to_string(self.config.join("instances.ini")).expect("record")
    }

    fn write_record(&self, text: &str) {
        fs::write(self.config.join("instances.ini"), text).expect("record");
    }

    fn tree(&self) -> BTreeSet<String> {
        fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) {
            for entry in fs::read_dir(dir).expect("read dir") {
                let path = entry.expect("entry").path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    let rel = path.strip_prefix(root).expect("under the root");
                    out.insert(rel.to_string_lossy().into_owned());
                }
            }
        }
        let mut out = BTreeSet::new();
        walk(self.dir.path(), self.dir.path(), &mut out);
        out
    }

    fn run(&self) -> Result<Outcome, RekeyInstanceError> {
        self.run_with(&|_| true)
    }

    fn run_with(&self, checkpoint: &dyn Fn(u8) -> bool) -> Result<Outcome, RekeyInstanceError> {
        self.run_as(OLD, checkpoint)
    }

    /// The M8 loop over the record as it stands, with the same seams as `run_as`.
    fn run_all(&self, draw: &dyn Fn() -> Option<String>) -> Vec<(String, RekeyInstanceError)> {
        let now = || self.clock.get();
        let sleep = |d: Duration| self.clock.set(self.clock.get() + d);
        let render = |old: &str, new: &str| -> io::Result<()> {
            if self.fail_render.get() {
                return Err(io::Error::other("copy refused"));
            }
            copy_pair(&self.config, old, new)
        };
        let log = |line: &str| self.log.borrow_mut().push(line.to_string());
        let strata = self.dir.path().join("strata");
        let env = Env {
            config_dir: &self.config,
            strata_config_dir: &strata,
            state_root: &self.state,
            logs_dir: &self.logs,
            state_dir_user_set: &|id| {
                self.user_state_dir.get() || self.user_set_ids.borrow().iter().any(|s| s == id)
            },
            service: &self.units,
            writing: &self.units.writing,
            now: &now,
            sleep: &sleep,
            render: &render,
            checkpoint: &|_| true,
            log: &log,
        };
        rekey_all(&env, draw)
    }

    fn run_as(
        &self,
        old: &str,
        checkpoint: &dyn Fn(u8) -> bool,
    ) -> Result<Outcome, RekeyInstanceError> {
        let now = || self.clock.get();
        let sleep = |d: Duration| {
            self.clock.set(self.clock.get() + d);
            if self.remove_during_wait.replace(false) {
                self.write_record("[inkling]\nLabel = other\nPort = 8580\n");
            }
        };
        let render = |old: &str, new: &str| -> io::Result<()> {
            self.render_saw_lock
                .set(Some(self.units.writing.try_lock().is_err()));
            *self.render_text.borrow_mut() =
                Some((old.to_string(), new.to_string(), self.record()));
            if self.fail_render.get() {
                return Err(io::Error::other("render refused"));
            }
            copy_pair(&self.config, old, new)
        };
        let log = |line: &str| self.log.borrow_mut().push(line.to_string());
        let strata = self.dir.path().join("strata");
        let env = Env {
            config_dir: &self.config,
            strata_config_dir: &strata,
            state_root: &self.state,
            logs_dir: &self.logs,
            state_dir_user_set: &|_| self.user_state_dir.get(),
            service: &self.units,
            writing: &self.units.writing,
            now: &now,
            sleep: &sleep,
            render: &render,
            checkpoint,
            log: &log,
        };
        rekey_instance(&env, old)
    }
}

/// The end state of a finished re-key: the new section with its keys only, the
/// other section kept, the render moved, the state folder moved, the units as
/// the old instance was, one start of the new id when it ran.
fn assert_end(fx: &Fixture, running: bool, boot: bool) {
    let record = fx.record();
    assert_eq!(ids(&record), [NEW, "inkling"], "{record}");
    let sections = ini::parse_sections(&record);
    let keys: Vec<&str> = sections[0].keys.keys().map(String::as_str).collect();
    assert_eq!(keys, ["InstanceProfile", "Label", "Port"], "{record}");
    assert!(!record.contains("Rekey"), "{record}");
    assert!(
        record.contains("[inkling]\nLabel = other\nPort = 8580\n"),
        "{record}"
    );
    assert!(fx.config.join(format!("models@{NEW}.ini")).exists());
    assert!(!fx.config.join(format!("models@{OLD}.ini")).exists());
    assert!(fx.config.join(format!("launch@{NEW}.ini")).exists());
    assert!(!fx.config.join(format!("launch@{OLD}.ini")).exists());
    assert!(fx.state.join(NEW).join("slots.bin").exists());
    assert!(!fx.state.join(OLD).exists());
    assert_eq!(fx.units.is_active(NEW), running);
    assert!(!fx.units.is_active(OLD));
    assert_eq!(fx.units.is_enabled(NEW), boot);
    assert!(!fx.units.is_enabled(OLD));
    let starts = if running {
        vec![NEW.to_string()]
    } else {
        Vec::new()
    };
    assert_eq!(fx.units.starts(), starts);
}

/// M6.1: an instance whose section has no intent is refused: nothing runs, nothing moves.
#[test]
fn m6_1_refuses_an_instance_with_no_intent() {
    let fx = Fixture::new(true, true);
    fx.write_record(RECORD);
    let before = fx.tree();
    assert!(matches!(fx.run(), Err(RekeyInstanceError::NoIntent)));
    assert!(fx.units.calls().is_empty());
    assert_eq!(fx.tree(), before);
    assert_eq!(fx.record(), RECORD);
}

/// M6.2: a stop that fails is an error; nothing is moved, removed or started.
#[test]
fn m6_2_a_failing_stop_moves_nothing() {
    let mut fx = Fixture::new(true, true);
    fx.units.failing_stop.insert(OLD.into());
    let before = fx.tree();
    assert!(matches!(fx.run(), Err(RekeyInstanceError::Service(_))));
    assert_eq!(fx.tree(), before);
    assert_eq!(rekey_to(&fx.record(), OLD).as_deref(), Some(NEW));
    assert!(ids(&fx.record()).iter().all(|id| id != NEW));
    assert!(!fx.units.calls().contains(&Call::Remove(OLD.into())));
    assert!(fx.units.starts().is_empty());
}

/// M6.3: the state folder moves (step 5) before the render (step 6); a render that
/// fails leaves the folder moved, commits nothing, and a rerun ends the same.
#[test]
fn m6_3_a_failing_render_leaves_the_folder_moved_commits_nothing_and_resumes() {
    let fx = Fixture::new(true, true);
    fx.fail_render.set(true);
    assert!(matches!(fx.run(), Err(RekeyInstanceError::Io(_))));
    assert!(fx.state.join(NEW).join("slots.bin").exists(), "moved");
    assert!(!fx.state.join(OLD).exists(), "moved");
    assert_eq!(rekey_to(&fx.record(), OLD).as_deref(), Some(NEW));
    assert!(ids(&fx.record()).iter().all(|id| id != NEW));
    assert!(!fx.units.calls().contains(&Call::Remove(OLD.into())));
    assert!(fx.units.starts().is_empty());
    fx.fail_render.set(false);
    assert_eq!(fx.run().expect("rerun"), Outcome::Moved);
    assert_end(&fx, true, true);
}

/// M6.4: a stop that never ends moves nothing, keeps `RekeyTo` and logs the old id.
#[test]
fn m6_4_a_stop_that_never_ends_moves_nothing_and_logs() {
    let mut fx = Fixture::new(true, true);
    fx.units.stuck.insert(OLD.into());
    let before = fx.tree();
    assert_eq!(
        fx.run().expect("a timeout is not an error"),
        Outcome::StopTimedOut
    );
    assert_eq!(fx.tree(), before);
    assert_eq!(rekey_to(&fx.record(), OLD).as_deref(), Some(NEW));
    assert!(ids(&fx.record()).iter().all(|id| id != NEW));
    assert!(!fx.units.calls().contains(&Call::Remove(OLD.into())));
    assert!(fx.units.starts().is_empty());
    assert!(
        fx.log.borrow().iter().any(|line| line.contains(OLD)),
        "log: {:?}",
        fx.log.borrow()
    );
}

/// M6.5: the wait for a stop is bounded at 620 s of the injected clock.
#[test]
fn m6_5_the_wait_for_a_stop_is_bounded_at_620_seconds() {
    let mut fx = Fixture::new(true, true);
    fx.units.stuck.insert(OLD.into());
    assert_eq!(
        fx.run().expect("a timeout is not an error"),
        Outcome::StopTimedOut
    );
    assert!(fx.clock.get() > Duration::ZERO, "the wait slept");
    assert!(
        fx.clock.get() <= Duration::from_secs(620),
        "{:?}",
        fx.clock.get()
    );
}

/// M6.6: a stop that ends after a few polls goes on to the move.
#[test]
fn m6_6_a_stop_that_ends_after_some_polls_goes_on() {
    let mut fx = Fixture::new(true, true);
    fx.units.polls = 3;
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_end(&fx, true, true);
}

/// M6.7: the state folder of the old id is renamed to the new id.
#[test]
fn m6_7_the_state_folder_moves_to_the_new_id() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_eq!(
        fs::read_to_string(fx.state.join(NEW).join("slots.bin")).expect("moved file"),
        "kv\n"
    );
    assert!(!fx.state.join(OLD).exists());
}

/// M6.8: a new state folder that already exists is not replaced, and the old one stays.
#[test]
fn m6_8_an_existing_new_state_folder_is_kept_and_the_move_is_skipped() {
    let fx = Fixture::new(true, true);
    fs::create_dir_all(fx.state.join(NEW)).expect("new state folder");
    fs::write(fx.state.join(NEW).join("keep.bin"), "mine\n").expect("keep");
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_eq!(
        fs::read_to_string(fx.state.join(NEW).join("keep.bin")).expect("kept file"),
        "mine\n"
    );
    assert!(fx.state.join(OLD).join("slots.bin").exists());
}

/// M6.9: a state folder the user set in `StateDir` is not moved.
#[test]
fn m6_9_a_user_set_state_dir_is_not_moved() {
    let fx = Fixture::new(true, true);
    fx.user_state_dir.set(true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert!(fx.state.join(OLD).join("slots.bin").exists());
    assert!(!fx.state.join(NEW).exists());
}

/// M6.10: the old pair is copied byte for byte under the new id and removed.
#[test]
fn m6_10_render_writes_the_new_pair_and_removes_the_old_one() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    for (file, bytes) in [("models", "old render\n"), ("launch", "old launch\n")] {
        assert_eq!(
            fs::read_to_string(fx.config.join(format!("{file}@{NEW}.ini"))).expect("copy"),
            bytes
        );
        assert!(!fx.config.join(format!("{file}@{OLD}.ini")).exists());
    }
}

/// M6.28: the old pair stays on disk until the commit and is removed after it.
#[test]
fn m6_28_the_old_pair_is_removed_only_after_the_commit() {
    let fx = Fixture::new(true, true);
    let seen = RefCell::new(Vec::new());
    let watch = |step: u8| {
        if matches!(step, 5 | 7) {
            let pair = fx.config.join(format!("models@{OLD}.ini")).exists()
                && fx.config.join(format!("launch@{OLD}.ini")).exists();
            seen.borrow_mut().push((step, pair));
        }
        true
    };
    assert_eq!(fx.run_with(&watch).expect("run"), Outcome::Moved);
    assert_eq!(*seen.borrow(), vec![(5, true), (7, true)]);
    assert!(!fx.config.join(format!("models@{OLD}.ini")).exists());
    assert!(!fx.config.join(format!("launch@{OLD}.ini")).exists());
}

/// M6.25: a new state folder and an old one both present (a resumed or leftover
/// run) are both kept, and the skipped move is logged.
#[test]
fn m6_25_both_state_folders_present_keeps_both_and_logs_the_skip() {
    let fx = Fixture::new(true, true);
    fs::create_dir_all(fx.state.join(NEW)).expect("new state folder");
    fs::write(fx.state.join(NEW).join("keep.bin"), "mine\n").expect("keep");
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_eq!(
        fs::read_to_string(fx.state.join(NEW).join("keep.bin")).expect("kept file"),
        "mine\n"
    );
    assert_eq!(
        fs::read_to_string(fx.state.join(OLD).join("slots.bin")).expect("old file"),
        "kv\n"
    );
    assert!(
        fx.log
            .borrow()
            .iter()
            .any(|line| line.contains(OLD) && line.contains(NEW)),
        "log: {:?}",
        fx.log.borrow()
    );
}

/// M6.26: an old id with no section of its own (no intent) is refused: nothing runs, nothing moves.
#[test]
fn m6_26_an_unknown_old_id_is_refused_and_nothing_moves() {
    let fx = Fixture::new(true, true);
    let before = fx.tree();
    assert!(matches!(
        fx.run_as("nope", &|_| true),
        Err(RekeyInstanceError::NoIntent)
    ));
    assert!(fx.units.calls().is_empty());
    assert_eq!(fx.tree(), before);
    assert_eq!(fx.record(), RECORD_WITH_INTENT);
}

/// M6.11: the commit leaves the section under the new id with its keys and no rekey keys.
#[test]
fn m6_11_the_commit_renames_the_section_and_drops_the_rekey_keys() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    let record = fx.record();
    assert_eq!(ids(&record), [NEW, "inkling"]);
    assert!(!record.contains("Rekey"), "{record}");
}

/// M6.12: after the commit the old id is stopped again and removed, even when a user started it meanwhile.
#[test]
fn m6_12_the_old_id_is_stopped_again_and_removed_after_the_commit() {
    let fx = Fixture::new(true, true);
    let user_starts_old = |step: u8| {
        if step == 7 {
            fx.units.user_starts(OLD);
        }
        true
    };
    assert_eq!(fx.run_with(&user_starts_old).expect("run"), Outcome::Moved);
    assert!(fx.units.stops_of(OLD) >= 2, "calls: {:?}", fx.units.calls());
    assert!(fx.units.calls().contains(&Call::Remove(OLD.into())));
    assert!(!fx.units.is_active(OLD));
}

/// M6.13: the new id gets the old unit's boot flag, on.
#[test]
fn m6_13_the_new_id_is_enabled_at_boot_when_the_old_one_was() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert!(fx
        .units
        .calls()
        .contains(&Call::SetBootEnabled(NEW.into(), true)));
    assert!(fx.units.is_enabled(NEW));
}

/// M6.14: the new id gets the old unit's boot flag, off.
#[test]
fn m6_14_the_new_id_is_not_enabled_at_boot_when_the_old_one_was_not() {
    let fx = Fixture::new(true, false);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert!(fx
        .units
        .calls()
        .contains(&Call::SetBootEnabled(NEW.into(), false)));
    assert!(!fx.units.is_enabled(NEW));
}

/// M6.15: an instance that was not running is not started under the new id.
#[test]
fn m6_15_a_stopped_instance_is_not_started() {
    let fx = Fixture::new(false, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert!(fx.units.starts().is_empty());
    assert!(!fx.units.is_active(NEW));
}

/// M6.16: a running instance is started under the new id, exactly once.
#[test]
fn m6_16_a_running_instance_is_started_once_under_the_new_id() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_eq!(fx.units.starts(), [NEW.to_string()]);
}

/// M6.17: the `writing` lock is free while the new id starts.
#[test]
fn m6_17_the_writing_lock_is_not_held_across_the_start() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_eq!(*fx.units.free_at_start.lock().unwrap(), vec![true]);
}

/// Crash after `at`, then a rerun with no crash: the same end, one start in all.
fn crash_then_resume(at: u8) {
    let fx = Fixture::new(true, true);
    let crash = |step: u8| step != at;
    assert!(
        matches!(fx.run_with(&crash), Err(RekeyInstanceError::Crashed(step)) if step == at),
        "the run crashes after {at}"
    );
    assert_eq!(fx.run().expect("rerun"), Outcome::Moved, "rerun after {at}");
    assert_end(&fx, true, true);
}

/// M6.18: a crash after step 2 (the intent written) resumes to the same end.
#[test]
fn m6_18_crash_after_step_2_resumes_to_the_same_end() {
    crash_then_resume(2);
}

/// M6.19: a crash after step 3 (boot and run written) resumes to the same end.
#[test]
fn m6_19_crash_after_step_3_resumes_to_the_same_end() {
    crash_then_resume(3);
}

/// M6.20: a crash after step 4 (old id stopped) resumes with the kept run state, one start.
#[test]
fn m6_20_crash_after_step_4_resumes_to_the_same_end() {
    crash_then_resume(4);
}

/// M6.21: a crash after step 5 (state folder moved) resumes to the same end.
#[test]
fn m6_21_crash_after_step_5_resumes_to_the_same_end() {
    crash_then_resume(5);
}

/// M6.22: a crash after step 7 (commit written) resumes from step 8 to the same end.
#[test]
fn m6_22_crash_after_step_7_resumes_to_the_same_end() {
    crash_then_resume(7);
}

/// M6.23: a crash after step 8 (units set, old removed) resumes to the same end.
#[test]
fn m6_23_crash_after_step_8_resumes_to_the_same_end() {
    crash_then_resume(8);
}

/// M6.24: a crash after step 9's start does not start the new id a second time.
#[test]
fn m6_24_crash_after_the_start_of_step_9_does_not_start_twice() {
    crash_then_resume(9);
}

const INKLING: &str = "inkling";
const INKLING_NEW: &str = "5e6f7a8b";
/// Two instances, both with their intent written.
const TWO_INTENTS: &str = "[default]\nLabel = llm\nInstanceProfile = desk\nPort = 8581\nRekeyTo = 1a2b3c4d\n\n[inkling]\nLabel = other\nPort = 8580\nRekeyTo = 5e6f7a8b\n";

/// The fixture of `default`, plus `inkling` (running, not enabled at boot) with
/// its own state folder and pair, and the record `record`.
fn two_instances(record: &str) -> Fixture {
    let fx = Fixture::new(true, true);
    fs::write(
        fx.config.join(format!("models@{INKLING}.ini")),
        "old render\n",
    )
    .expect("render");
    fs::write(
        fx.config.join(format!("launch@{INKLING}.ini")),
        "old launch\n",
    )
    .expect("launch");
    fs::create_dir_all(fx.state.join(INKLING)).expect("state folder");
    fs::write(fx.state.join(INKLING).join("slots.bin"), "inkling kv\n").expect("state file");
    fx.units.active.lock().unwrap().insert(INKLING.to_string());
    fx.write_record(record);
    fx
}

/// M6.29: two instances, both committed and crashed: each rerun resumes to its own old id.
#[test]
fn m6_29_two_committed_instances_each_resume_to_their_own_old_id() {
    let fx = two_instances(TWO_INTENTS);
    let crash_at_7 = |step: u8| step != 7;
    assert!(matches!(
        fx.run_as(OLD, &crash_at_7),
        Err(RekeyInstanceError::Crashed(7))
    ));
    assert!(matches!(
        fx.run_as(INKLING, &crash_at_7),
        Err(RekeyInstanceError::Crashed(7))
    ));
    assert_eq!(ids(&fx.record()), [NEW, INKLING_NEW], "{}", fx.record());

    assert_eq!(fx.run().expect("default's rerun"), Outcome::Moved);
    assert_eq!(fx.units.starts(), [NEW.to_string()]);
    assert!(
        fx.record().contains("RekeyFrom = inkling\n"),
        "{}",
        fx.record()
    );
    assert!(!fx.units.is_enabled(INKLING_NEW));

    assert_eq!(
        fx.run_as(INKLING, &|_| true).expect("inkling's rerun"),
        Outcome::Moved
    );
    assert_eq!(
        fx.units.starts(),
        [NEW.to_string(), INKLING_NEW.to_string()]
    );
    assert_eq!(ids(&fx.record()), [NEW, INKLING_NEW]);
    assert!(!fx.record().contains("Rekey"), "{}", fx.record());
}

/// M6.30: one instance committed and crashed, the other's stop never ends: the
/// committed one resumes; the other keeps its intent, its state folder and its pair.
#[test]
fn m6_30_one_committed_and_one_timed_out_before_its_commit() {
    let mut fx = two_instances(TWO_INTENTS);
    fx.units.stuck.insert(INKLING.to_string());
    let crash_at_7 = |step: u8| step != 7;
    assert!(matches!(
        fx.run_as(OLD, &crash_at_7),
        Err(RekeyInstanceError::Crashed(7))
    ));
    assert_eq!(
        fx.run_as(INKLING, &|_| true)
            .expect("a timeout is not an error"),
        Outcome::StopTimedOut
    );
    assert_eq!(
        rekey_to(&fx.record(), INKLING).as_deref(),
        Some(INKLING_NEW)
    );
    assert!(fx.state.join(INKLING).join("slots.bin").exists());
    assert!(fx.config.join(format!("models@{INKLING}.ini")).exists());
    assert!(!fx.units.calls().contains(&Call::Remove(INKLING.into())));

    assert_eq!(fx.run().expect("default's rerun"), Outcome::Moved);
    assert_eq!(fx.units.starts(), [NEW.to_string()]);
    assert_eq!(
        rekey_to(&fx.record(), INKLING).as_deref(),
        Some(INKLING_NEW)
    );
}

/// M6.31: a user removes the instance while it stops: no state move, no commit,
/// no boot flag and no start, the section not recreated, and the run logged.
#[test]
fn m6_31_a_section_removed_during_the_stop_wait_is_not_moved_committed_or_started() {
    let mut fx = Fixture::new(true, true);
    fx.units.polls = 2;
    fx.remove_during_wait.set(true);
    let result = fx.run();
    assert!(matches!(result, Ok(Outcome::Removed)), "{result:?}");
    let record = fx.record();
    assert!(
        ids(&record).iter().all(|id| id != OLD && id != NEW),
        "{record}"
    );
    assert!(
        fx.state.join(OLD).join("slots.bin").exists(),
        "the folder stays"
    );
    assert!(!fx.state.join(NEW).exists());
    assert!(fx.units.starts().is_empty());
    assert!(!fx
        .units
        .calls()
        .iter()
        .any(|call| matches!(call, Call::SetBootEnabled(..) | Call::Remove(_))));
    assert!(
        fx.log.borrow().iter().any(|line| line.contains(OLD)),
        "log: {:?}",
        fx.log.borrow()
    );
}

/// M6.32: a stop after the commit that never ends is an error: the keys stay, the
/// log does not say "nothing moved", and a rerun ends with one start.
#[test]
fn m6_32_a_stop_after_the_commit_that_never_ends_is_an_error_and_a_rerun_starts_once() {
    let fx = Fixture::new(true, true);
    let stuck_after_commit = |step: u8| {
        if step == 7 {
            fx.units.user_starts(OLD);
            fx.units.stuck_later.lock().unwrap().insert(OLD.to_string());
        }
        true
    };
    assert!(matches!(
        fx.run_with(&stuck_after_commit),
        Err(RekeyInstanceError::Service(_))
    ));
    let record = fx.record();
    assert_eq!(ids(&record), [NEW, "inkling"], "{record}");
    assert!(record.contains("RekeyFrom = default\n"), "{record}");
    assert!(record.contains("RekeyBoot = true\n"), "{record}");
    assert!(record.contains("RekeyRun = true\n"), "{record}");
    assert!(!fx.units.calls().contains(&Call::Remove(OLD.into())));
    assert!(fx.units.starts().is_empty());
    assert!(
        fx.log
            .borrow()
            .iter()
            .all(|line| !line.contains("nothing moved")),
        "log: {:?}",
        fx.log.borrow()
    );

    fx.units.stuck_later.lock().unwrap().clear();
    assert_eq!(fx.run().expect("rerun"), Outcome::Moved);
    assert_end(&fx, true, true);
}

/// Runs `old` over `record` and asserts the run is refused: an error, with no
/// service call, and the tree and the record as they were.
fn assert_refused_untouched(record: &str, old: &str) {
    let fx = Fixture::new(true, true);
    fx.write_record(record);
    let (tree, before) = (fx.tree(), fx.record());
    assert!(fx.run_as(old, &|_| true).is_err(), "refused");
    assert!(fx.units.calls().is_empty(), "calls: {:?}", fx.units.calls());
    assert_eq!(fx.tree(), tree);
    assert_eq!(fx.record(), before);
}

/// M6.33: a `RekeyTo` that is no generated id is refused and touches nothing.
#[test]
fn m6_33_a_rekey_to_that_is_no_generated_id_is_refused_and_touches_nothing() {
    assert_refused_untouched(
        &RECORD_WITH_INTENT.replace("RekeyTo = 1a2b3c4d", "RekeyTo = ../x"),
        OLD,
    );
}

/// M6.34: a `RekeyFrom` that is no instance id is refused and touches nothing.
#[test]
fn m6_34_a_rekey_from_that_is_no_instance_id_is_refused_and_touches_nothing() {
    assert_refused_untouched(
        "[1a2b3c4d]\nLabel = llm\nRekeyFrom = ../x\nRekeyBoot = true\nRekeyRun = true\n\n[inkling]\nPort = 8580\n",
        "../x",
    );
}

/// M6.35: a `RekeyFrom` with neither `RekeyBoot` nor `RekeyRun` is refused and touches nothing.
#[test]
fn m6_35_a_rekey_from_without_boot_and_run_is_refused_and_touches_nothing() {
    assert_refused_untouched(
        "[1a2b3c4d]\nLabel = llm\nRekeyFrom = default\n\n[inkling]\nPort = 8580\n",
        OLD,
    );
}

/// M6.36: a `RekeyFrom` with `RekeyBoot` but no `RekeyRun` is refused and touches nothing.
#[test]
fn m6_36_a_rekey_from_with_boot_but_no_run_is_refused_and_touches_nothing() {
    assert_refused_untouched(
        "[1a2b3c4d]\nLabel = llm\nRekeyFrom = default\nRekeyBoot = true\n\n[inkling]\nPort = 8580\n",
        OLD,
    );
}

/// M6.37: a section with boot and run whose `RekeyFrom` names another id is not
/// the new id of `default`: nothing runs for `default`.
#[test]
fn m6_37_a_section_with_boot_and_run_naming_another_id_is_not_the_new_id() {
    assert_refused_untouched(
        "[1a2b3c4d]\nLabel = llm\nRekeyFrom = inkling\nRekeyBoot = true\nRekeyRun = true\n\n[inkling]\nPort = 8580\n",
        OLD,
    );
}

/// The record after a user removed `default`: `inkling` only.
const WITHOUT_NEW: &str = "[inkling]\nLabel = other\nPort = 8580\n";

/// M6.38: an `old` that is no instance id is refused before anything is touched.
#[test]
fn m6_38_an_old_id_that_is_no_instance_id_is_refused_before_anything_is_touched() {
    for old in ["../x", "a/b"] {
        let fx = Fixture::new(true, true);
        let (tree, record) = (fx.tree(), fx.record());
        assert!(
            matches!(
                fx.run_as(old, &|_| true),
                Err(RekeyInstanceError::Malformed(_))
            ),
            "old {old}"
        );
        assert!(
            fx.units.calls().is_empty(),
            "old {old}: {:?}",
            fx.units.calls()
        );
        assert_eq!(fx.tree(), tree, "old {old}");
        assert_eq!(fx.record(), record, "old {old}");
    }
}

/// M6.39: a committed section whose own id is no instance id is refused and touches nothing.
#[test]
fn m6_39_a_committed_section_with_an_invalid_id_is_refused_and_touches_nothing() {
    assert_refused_untouched(
        "[../x]\nLabel = llm\nRekeyFrom = default\nRekeyBoot = true\nRekeyRun = true\n\n[inkling]\nPort = 8580\n",
        OLD,
    );
}

/// M6.40: the instance removed after its commit, before step 8's boot flag: no
/// enable and no start; the old unit removed, both pairs gone; Removed, logged.
#[test]
fn m6_40_removed_after_the_commit_enables_and_starts_nothing_and_cleans_up() {
    let fx = Fixture::new(true, true);
    let remove_at_7 = |step: u8| {
        if step == 7 {
            fx.write_record(WITHOUT_NEW);
        }
        true
    };
    assert_eq!(fx.run_with(&remove_at_7).expect("run"), Outcome::Removed);
    let calls = fx.units.calls();
    assert!(
        !calls
            .iter()
            .any(|call| matches!(call, Call::SetBootEnabled(..) | Call::Start(_))),
        "{calls:?}"
    );
    assert!(calls.contains(&Call::Remove(OLD.into())), "{calls:?}");
    for file in ["models", "launch"] {
        assert!(!fx.config.join(format!("{file}@{OLD}.ini")).exists());
        assert!(!fx.config.join(format!("{file}@{NEW}.ini")).exists());
    }
    assert!(
        fx.log.borrow().iter().any(|line| line.contains("removed")),
        "log: {:?}",
        fx.log.borrow()
    );
}

/// M6.41: the instance removed after step 8, before step 9's start: no start.
#[test]
fn m6_41_removed_before_the_start_of_step_9_starts_nothing() {
    let fx = Fixture::new(true, true);
    let remove_at_8 = |step: u8| {
        if step == 8 {
            fx.write_record(WITHOUT_NEW);
        }
        true
    };
    assert_eq!(fx.run_with(&remove_at_8).expect("run"), Outcome::Removed);
    assert!(fx.units.starts().is_empty(), "{:?}", fx.units.calls());
}

/// M6.42: a commit onto a record whose section `new` already exists is refused:
/// nothing committed, and no finish step runs.
#[test]
fn m6_42_a_commit_onto_an_existing_new_section_is_refused_and_commits_nothing() {
    let fx = Fixture::new(true, true);
    fx.write_record(&format!(
        "{RECORD_WITH_INTENT}\n[{NEW}]\nLabel = other\nPort = 9999\n"
    ));
    assert!(fx.run().is_err(), "refused");
    let record = fx.record();
    assert_eq!(rekey_to(&record, OLD).as_deref(), Some(NEW), "{record}");
    assert!(!record.contains("RekeyFrom"), "{record}");
    assert!(record.contains("Port = 9999"), "{record}");
    assert!(
        !fx.units.calls().iter().any(|call| matches!(
            call,
            Call::SetBootEnabled(..) | Call::Remove(_) | Call::Start(_)
        )),
        "{:?}",
        fx.units.calls()
    );
}

/// M6.43: a user starts the old unit between its settled wait and the move: it is
/// stopped again, and the state folder moves only once the unit is settled.
#[test]
fn m6_43_a_unit_started_after_it_settled_is_stopped_again_before_the_folder_moves() {
    let fx = Fixture::new(true, true);
    let active_at_move = Cell::new(None);
    let user_starts = |step: u8| {
        match step {
            4 => fx.units.user_starts(OLD),
            5 => active_at_move.set(Some(fx.units.is_active(OLD))),
            _ => {}
        }
        true
    };
    assert_eq!(fx.run_with(&user_starts).expect("run"), Outcome::Moved);
    assert_eq!(
        active_at_move.get(),
        Some(false),
        "the folder moved while the unit ran"
    );
    assert!(fx.units.stops_of(OLD) >= 2, "{:?}", fx.units.calls());
}

/// Replaces the state folder `name` with a link: to a folder, or (`dangling`) to nothing.
#[cfg(target_os = "linux")]
fn link_state(fx: &Fixture, name: &str, dangling: bool) -> std::path::PathBuf {
    let target = fx
        .dir
        .path()
        .join(if dangling { "gone" } else { "elsewhere" });
    if !dangling {
        fs::create_dir_all(&target).expect("link target");
    }
    let link = fx.state.join(name);
    let _ = fs::remove_dir_all(&link);
    std::os::unix::fs::symlink(&target, &link).expect("link");
    link
}

/// Asserts a run refused over a state folder that is a link: an error, the link
/// still there with the same target, nothing committed and no unit started.
#[cfg(target_os = "linux")]
fn assert_link_refused(name: &str, dangling: bool) {
    let fx = Fixture::new(true, true);
    let link = link_state(&fx, name, dangling);
    let before = fs::read_link(&link).expect("link");
    assert!(fx.run().is_err(), "refused");
    assert_eq!(fs::read_link(&link).expect("still a link"), before);
    let record = fx.record();
    assert_eq!(
        rekey_to(&record, OLD).as_deref(),
        Some(NEW),
        "not committed: {record}"
    );
    assert!(!record.contains("RekeyFrom"), "{record}");
    assert!(fx.units.starts().is_empty());
}

/// M6.44: a live link at the old state folder is refused and left as it is.
#[cfg(target_os = "linux")]
#[test]
fn m6_44_a_live_link_at_the_old_state_folder_is_refused_and_untouched() {
    assert_link_refused(OLD, false);
}

/// M6.45: a dangling link at the old state folder is refused and left as it is.
#[cfg(target_os = "linux")]
#[test]
fn m6_45_a_dangling_link_at_the_old_state_folder_is_refused_and_untouched() {
    assert_link_refused(OLD, true);
}

/// M6.46: a live link at the new state folder is refused and left as it is.
#[cfg(target_os = "linux")]
#[test]
fn m6_46_a_live_link_at_the_new_state_folder_is_refused_and_untouched() {
    assert_link_refused(NEW, false);
}

/// M6.47: a dangling link at the new state folder is refused and left as it is.
#[cfg(target_os = "linux")]
#[test]
fn m6_47_a_dangling_link_at_the_new_state_folder_is_refused_and_untouched() {
    assert_link_refused(NEW, true);
}

/// M6.48: a resume after a timed-out stop uses the kept RekeyBoot and RekeyRun,
/// not the state read later: the hung stop ended by itself and the user changed
/// the unit meanwhile.
#[test]
fn m6_48_a_resume_after_a_timed_out_stop_uses_the_kept_boot_and_run() {
    let mut fx = Fixture::new(true, true);
    fx.units.stuck.insert(OLD.to_string());
    assert_eq!(
        fx.run().expect("a timeout is not an error"),
        Outcome::StopTimedOut
    );
    fx.units.stuck.remove(OLD);
    fx.units.active.lock().unwrap().remove(OLD);
    fx.units.enabled.lock().unwrap().remove(OLD);
    assert_eq!(fx.run().expect("resume"), Outcome::Moved);
    assert!(
        fx.units
            .calls()
            .contains(&Call::SetBootEnabled(NEW.into(), true)),
        "{:?}",
        fx.units.calls()
    );
    assert_eq!(fx.units.starts(), [NEW.to_string()]);
}

/// M6.49: the stop wait runs with `writing` free: every status read sees it free.
#[test]
fn m6_49_the_stop_wait_runs_with_writing_free() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    let free = fx.units.free_at_status.lock().unwrap().clone();
    assert!(!free.is_empty() && free.iter().all(|f| *f), "{free:?}");
}

/// M6.50: the render runs with `writing` held, and the other sections of the
/// record survive the commit.
#[test]
fn m6_50_the_render_holds_writing_and_the_other_sections_survive_the_commit() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_eq!(
        fx.render_saw_lock.get(),
        Some(true),
        "writing held in the render"
    );
    assert!(
        fx.record()
            .contains("[inkling]\nLabel = other\nPort = 8580\n"),
        "{}",
        fx.record()
    );
}

/// M6.51: the pair copy is given the old and the new id, and runs before the
/// file holds the commit: the record on disk still names `RekeyTo`, with no
/// `RekeyFrom` yet.
#[test]
fn m6_51_the_pair_copy_is_given_both_ids_before_the_file_holds_the_commit() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    let (old, new, on_disk) = fx.render_text.borrow().clone().expect("the copy ran");
    assert_eq!((old.as_str(), new.as_str()), (OLD, NEW));
    assert_eq!(ids(&on_disk), [OLD, "inkling"], "{on_disk}");
    assert_eq!(rekey_to(&on_disk, OLD).as_deref(), Some(NEW), "{on_disk}");
    assert!(!on_disk.contains("RekeyFrom"), "{on_disk}");
}

/// M6.52: section `new` present after the commit but without `RekeyFrom` (a
/// user stripped it): refused, and nothing is removed, enabled or started.
#[test]
fn m6_52_a_new_section_without_rekey_from_after_the_commit_is_refused_untouched() {
    let fx = Fixture::new(true, true);
    let stripped = format!(
        "[{NEW}]\nLabel = llm\nInstanceProfile = desk\nPort = 8581\nRekeyBoot = true\nRekeyRun = true\n\n[inkling]\nLabel = other\nPort = 8580\n"
    );
    let strip_at_7 = |step: u8| {
        if step == 7 {
            fx.write_record(&stripped);
        }
        true
    };
    assert!(fx.run_with(&strip_at_7).is_err(), "refused");
    assert_eq!(fx.record(), stripped);
    let calls = fx.units.calls();
    assert!(
        !calls.iter().any(|call| matches!(
            call,
            Call::Remove(_) | Call::SetBootEnabled(..) | Call::Start(_)
        )),
        "{calls:?}"
    );
    assert!(fx.config.join(format!("models@{OLD}.ini")).exists());
    assert!(fx.config.join(format!("launch@{OLD}.ini")).exists());
    assert!(fx.units.starts().is_empty());
}

// M6w: the new id's unit is created by its set_boot_enabled (on Windows it creates
// a missing service), before the old one is removed; the logs move at step 5.

/// The position of the first call equal to `call`; a call that is missing fails.
fn at(calls: &[Call], call: &Call) -> usize {
    calls
        .iter()
        .position(|c| c == call)
        .unwrap_or_else(|| panic!("{call:?} is not called in {calls:?}"))
}

fn read(path: std::path::PathBuf) -> String {
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// M6w.1: the new unit is created (its boot state set, enabled) before the old one
/// is removed, and the new one starts after that removal.
#[test]
fn m6w_1_the_new_service_is_created_before_the_old_one_is_removed() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    let calls = fx.units.calls();
    let created = at(&calls, &Call::SetBootEnabled(NEW.into(), true));
    let removed = at(&calls, &Call::Remove(OLD.into()));
    let started = at(&calls, &Call::Start(NEW.into()));
    assert!(created < removed, "create before remove: {calls:?}");
    assert!(removed < started, "remove before the start: {calls:?}");
}

/// M6w.2: the new id's boot state is set, on or off as the old one was, before the
/// old unit is removed.
#[test]
fn m6w_2_the_boot_state_is_set_on_the_new_id_before_the_old_unit_is_removed() {
    for boot in [true, false] {
        let fx = Fixture::new(false, boot);
        assert_eq!(fx.run().expect("run"), Outcome::Moved);
        let calls = fx.units.calls();
        let set = at(&calls, &Call::SetBootEnabled(NEW.into(), boot));
        let removed = at(&calls, &Call::Remove(OLD.into()));
        assert!(set < removed, "boot {boot}: {calls:?}");
        assert_eq!(fx.units.is_enabled(NEW), boot, "boot {boot}");
    }
}

/// M6w.3: the refused creation (the new id's boot state refused) ends the re-key
/// with its error before the old unit is removed; the old pair stays, nothing
/// starts, and the commit of step 7 stands.
#[test]
fn m6w_3_a_failed_creation_leaves_the_old_service() {
    let fx = Fixture::new(true, true);
    *fx.units.new_refused.lock().unwrap() = true;
    assert!(
        matches!(fx.run(), Err(RekeyInstanceError::Service(_))),
        "a refused creation ends the re-key with its error"
    );
    let calls = fx.units.calls();
    assert!(!calls.contains(&Call::Remove(OLD.into())), "{calls:?}");
    assert!(fx.units.starts().is_empty(), "{calls:?}");
    assert!(fx.config.join(format!("models@{OLD}.ini")).exists());
    assert!(fx.config.join(format!("launch@{OLD}.ini")).exists());
    let record = fx.record();
    assert!(record.contains(&format!("[{NEW}]")), "{record}");
    assert!(record.contains(&format!("RekeyFrom = {OLD}")), "{record}");
}

/// M6w.4: after a refused creation the rerun creates the new unit, removes the old
/// one and ends in the same state as an undisturbed run.
#[test]
fn m6w_4_a_failed_creation_resumes_to_the_same_end() {
    let fx = Fixture::new(true, true);
    *fx.units.new_refused.lock().unwrap() = true;
    assert!(fx.run().is_err(), "the refused creation ends the first run");
    *fx.units.new_refused.lock().unwrap() = false;
    assert_eq!(fx.run().expect("the rerun"), Outcome::Moved);
    assert_end(&fx, true, true);
}

/// M6w.5: a removal refused after the creation (a crash between the two) resumes
/// to the same end, with the new unit started once and not before.
#[test]
fn m6w_5_a_crash_between_create_and_removal_resumes_to_the_same_end() {
    let fx = Fixture::new(true, true);
    *fx.units.remove_fails.lock().unwrap() = true;
    assert!(fx.run().is_err(), "the refused removal ends the first run");
    assert!(fx
        .units
        .calls()
        .contains(&Call::SetBootEnabled(NEW.into(), true)));
    assert!(fx.units.starts().is_empty());
    *fx.units.remove_fails.lock().unwrap() = false;
    assert_eq!(fx.run().expect("the rerun"), Outcome::Moved);
    assert_end(&fx, true, true);
}

/// M6w.6: the instance's log moves to the new id at step 5, and a missing previous
/// log is no error: only the log that is there is renamed.
#[test]
fn m6w_6_the_log_moves_to_the_new_id_and_a_missing_previous_log_is_no_error() {
    let fx = Fixture::new(false, false);
    fs::write(
        fx.logs.join(format!("llama-server@{OLD}.log")),
        "last run\n",
    )
    .expect("log");
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_eq!(
        read(fx.logs.join(format!("llama-server@{NEW}.log"))),
        "last run\n"
    );
    assert!(!fx.logs.join(format!("llama-server@{OLD}.log")).exists());
    assert!(!fx
        .logs
        .join(format!("llama-server@{NEW}.previous.log"))
        .exists());
}

/// M6w.7: both logs, the last run's and the one before it, move to the new id with
/// their contents.
#[test]
fn m6w_7_both_logs_move_to_the_new_id() {
    let fx = Fixture::new(false, false);
    fs::write(
        fx.logs.join(format!("llama-server@{OLD}.log")),
        "last run\n",
    )
    .expect("log");
    fs::write(
        fx.logs.join(format!("llama-server@{OLD}.previous.log")),
        "run before\n",
    )
    .expect("previous");
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_eq!(
        read(fx.logs.join(format!("llama-server@{NEW}.log"))),
        "last run\n"
    );
    assert_eq!(
        read(fx.logs.join(format!("llama-server@{NEW}.previous.log"))),
        "run before\n"
    );
    assert!(!fx.logs.join(format!("llama-server@{OLD}.log")).exists());
    assert!(!fx
        .logs
        .join(format!("llama-server@{OLD}.previous.log"))
        .exists());
}

/// M6w.8: a crash after step 5 leaves the logs under the new id; the rerun finds the
/// old names gone and ends in the same state.
#[test]
fn m6w_8_a_crash_after_the_log_move_resumes_to_the_same_end() {
    let fx = Fixture::new(true, true);
    fs::write(
        fx.logs.join(format!("llama-server@{OLD}.log")),
        "last run\n",
    )
    .expect("log");
    fs::write(
        fx.logs.join(format!("llama-server@{OLD}.previous.log")),
        "run before\n",
    )
    .expect("previous");
    let crash_after_5 = |step: u8| step != 5;
    assert!(matches!(
        fx.run_with(&crash_after_5),
        Err(RekeyInstanceError::Crashed(5))
    ));
    assert_eq!(fx.run().expect("the rerun"), Outcome::Moved);
    assert_end(&fx, true, true);
    assert_eq!(
        read(fx.logs.join(format!("llama-server@{NEW}.log"))),
        "last run\n"
    );
    assert_eq!(
        read(fx.logs.join(format!("llama-server@{NEW}.previous.log"))),
        "run before\n"
    );
}

/// M6w.9: a log whose new name is taken is kept where it is, both logs untouched,
/// the skip logged, and the re-key goes on.
#[test]
fn m6w_9_an_existing_target_log_keeps_both_and_the_re_key_goes_on() {
    let fx = Fixture::new(false, false);
    fs::write(fx.logs.join(format!("llama-server@{OLD}.log")), "old run\n").expect("old");
    fs::write(fx.logs.join(format!("llama-server@{NEW}.log")), "new run\n").expect("new");
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_eq!(
        read(fx.logs.join(format!("llama-server@{OLD}.log"))),
        "old run\n"
    );
    assert_eq!(
        read(fx.logs.join(format!("llama-server@{NEW}.log"))),
        "new run\n"
    );
    let log = fx.log.borrow().clone();
    assert!(
        log.iter()
            .any(|line| line.contains(&format!("llama-server@{OLD}.log"))),
        "the skipped log is logged: {log:?}"
    );
}

/// M6w.10: a log rename the file system refuses is logged and the re-key goes on
/// (a read-only logs folder; where a write still succeeds, as for root, it is skipped).
#[cfg(unix)]
#[test]
fn m6w_10_a_failed_log_rename_is_logged_and_the_re_key_goes_on() {
    use std::os::unix::fs::PermissionsExt;
    let fx = Fixture::new(false, false);
    let old_log = fx.logs.join(format!("llama-server@{OLD}.log"));
    fs::write(&old_log, "last run\n").expect("log");
    fs::set_permissions(&fx.logs, fs::Permissions::from_mode(0o500)).expect("read-only");
    let probe = fx.logs.join("probe");
    if fs::write(&probe, "").is_ok() {
        let _ = fs::remove_file(&probe);
        fs::set_permissions(&fx.logs, fs::Permissions::from_mode(0o700)).expect("writable");
        eprintln!("m6w_10 skipped: the logs folder accepts a write here (root)");
        return;
    }
    let outcome = fx.run();
    fs::set_permissions(&fx.logs, fs::Permissions::from_mode(0o700)).expect("writable");
    assert_eq!(outcome.expect("run"), Outcome::Moved);
    assert_eq!(read(old_log), "last run\n");
    let log = fx.log.borrow().clone();
    assert!(
        log.iter()
            .any(|line| line.contains(&format!("llama-server@{OLD}.log"))),
        "the refused rename is logged: {log:?}"
    );
}

/// M6w.11: a stop refused while the unit is Deactivating is not an error: the stop
/// was asked before the state folder moved, the unit settles, and the re-key goes on.
#[test]
fn m6w_11_a_refused_stop_of_a_deactivating_unit_is_waited_for() {
    let mut fx = Fixture::new(true, true);
    fx.units.failing_stop.insert(OLD.into());
    let stops_at_move = Cell::new(None);
    let under_way = |step: u8| {
        if step == 3 {
            fx.units.stopping.lock().unwrap().insert(OLD.to_string(), 3);
        }
        if step == 5 {
            stops_at_move.set(Some(fx.units.stops_of(OLD)));
        }
        true
    };
    assert_eq!(fx.run_with(&under_way).expect("run"), Outcome::Moved);
    assert!(
        stops_at_move.get().is_some_and(|n| n >= 1),
        "a stop asked before the move: {:?}",
        fx.units.calls()
    );
    assert_end(&fx, true, true);
}

/// M6w.12: a stop refused while the unit is still Active is an error.
#[test]
fn m6w_12_a_refused_stop_of_an_active_unit_is_an_error() {
    let mut fx = Fixture::new(true, true);
    fx.units.failing_stop.insert(OLD.into());
    assert!(
        matches!(fx.run(), Err(RekeyInstanceError::Service(_))),
        "a refused stop of a running unit ends the re-key with its error"
    );
    assert!(fx.config.join(format!("models@{OLD}.ini")).exists());
    assert!(fx.units.starts().is_empty());
}

/// M6w.13: a stop refused after which the unit began to deactivate is waited for,
/// and the re-key goes on.
#[test]
fn m6w_13_a_stop_refused_while_the_unit_began_deactivating_is_waited_for() {
    let mut fx = Fixture::new(true, true);
    fx.units.failing_stop.insert(OLD.into());
    fx.units.stopping_on_refusal.insert(OLD.into());
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_end(&fx, true, true);
}

/// M6w.14: a Deactivating unit that never settles times out: nothing moves and
/// the intent is kept.
#[test]
fn m6w_14_a_deactivating_unit_that_never_settles_times_out_and_moves_nothing() {
    let fx = Fixture::new(true, true);
    let never = |step: u8| {
        if step == 3 {
            fx.units
                .stopping
                .lock()
                .unwrap()
                .insert(OLD.to_string(), 100_000);
        }
        true
    };
    assert_eq!(fx.run_with(&never).expect("run"), Outcome::StopTimedOut);
    assert_eq!(rekey_to(&fx.record(), OLD).as_deref(), Some(NEW));
    assert!(fx.state.join(OLD).exists());
    assert!(fx.config.join(format!("models@{OLD}.ini")).exists());
}

/// M6w.15: a resume after the previous log moved (the last run's log still under
/// the old name) renames the last run's log and leaves the moved one alone.
#[test]
fn m6w_15_a_resume_with_the_previous_log_already_moved_moves_the_last_run_only() {
    let fx = Fixture::new(false, false);
    fs::write(
        fx.logs.join(format!("llama-server@{OLD}.log")),
        "last run\n",
    )
    .expect("log");
    fs::write(
        fx.logs.join(format!("llama-server@{NEW}.previous.log")),
        "run before\n",
    )
    .expect("moved previous");
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_eq!(
        read(fx.logs.join(format!("llama-server@{NEW}.log"))),
        "last run\n"
    );
    assert_eq!(
        read(fx.logs.join(format!("llama-server@{NEW}.previous.log"))),
        "run before\n"
    );
    assert!(!fx.logs.join(format!("llama-server@{OLD}.log")).exists());
}

/// M6w.16: a link in place of the log is skipped and logged; the link and its
/// target are untouched.
#[cfg(unix)]
#[test]
fn m6w_16_a_link_in_place_of_a_log_is_skipped_and_logged() {
    let fx = Fixture::new(false, false);
    let victim = fx.dir.path().join("victim.txt");
    fs::write(&victim, "keep\n").expect("victim");
    let old_log = fx.logs.join(format!("llama-server@{OLD}.log"));
    std::os::unix::fs::symlink(&victim, &old_log).expect("link");
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert!(old_log
        .symlink_metadata()
        .expect("the link stays")
        .file_type()
        .is_symlink());
    assert_eq!(read(victim), "keep\n");
    assert!(!fx.logs.join(format!("llama-server@{NEW}.log")).exists());
    let log = fx.log.borrow().clone();
    assert!(
        log.iter()
            .any(|line| line.contains(&format!("llama-server@{OLD}.log"))),
        "the skipped link is logged: {log:?}"
    );
}

/// M6w.17: a link at the new name's target is skipped and logged; the old log
/// stays where it is.
#[cfg(unix)]
#[test]
fn m6w_17_a_link_at_the_target_log_is_skipped_and_logged() {
    let fx = Fixture::new(false, false);
    let victim = fx.dir.path().join("victim.txt");
    fs::write(&victim, "keep\n").expect("victim");
    let old_log = fx.logs.join(format!("llama-server@{OLD}.log"));
    fs::write(&old_log, "last run\n").expect("log");
    let new_log = fx.logs.join(format!("llama-server@{NEW}.log"));
    std::os::unix::fs::symlink(&victim, &new_log).expect("link");
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert_eq!(read(old_log.clone()), "last run\n");
    assert!(new_log
        .symlink_metadata()
        .expect("the link stays")
        .file_type()
        .is_symlink());
    assert_eq!(read(victim), "keep\n");
    let log = fx.log.borrow().clone();
    assert!(
        log.iter()
            .any(|line| line.contains(&format!("llama-server@{OLD}.log"))),
        "the skipped rename is logged: {log:?}"
    );
}

/// M6w.18: an Inactive instance still gets a stop before its state folder moves: a
/// stop cancels a start the service manager has pending for the unit.
#[test]
fn m6w_18_an_inactive_instance_is_stopped_before_the_state_moves() {
    let fx = Fixture::new(false, false);
    let stops_at_move = Cell::new(None);
    let at_move = |step: u8| {
        if step == 5 {
            stops_at_move.set(Some(fx.units.stops_of(OLD)));
        }
        true
    };
    assert_eq!(fx.run_with(&at_move).expect("run"), Outcome::Moved);
    assert!(
        stops_at_move.get().is_some_and(|n| n >= 1),
        "a stop asked before the move: {:?}",
        fx.units.calls()
    );
}

/// M6w.19: a stop of an Inactive instance refused is no error: the status settles
/// (Inactive), and the re-key goes on after the refused stop was asked.
#[test]
fn m6w_19_a_refused_stop_of_an_inactive_instance_goes_on() {
    let mut fx = Fixture::new(false, false);
    fx.units.failing_stop.insert(OLD.into());
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    assert!(fx.units.stops_of(OLD) >= 1, "{:?}", fx.units.calls());
    assert_end(&fx, false, false);
}

// M8: the loop over the whole record (`rekey_all`) over the same fake.

/// Two plain instances, no intent yet: `default` (running and enabled in the
/// fixture) and `inkling` (stopped).
const PLAIN_TWO: &str = "; the record\n[default]\nLabel = llm\nInstanceProfile = desk\nPort = 8581\n\n[inkling]\nLabel = other\nPort = 8580\n";
/// `default` with its intent written already (its id kept, no draw), `inkling` plain.
const RESUMED_TWO: &str = "; the record\n[default]\nLabel = llm\nInstanceProfile = desk\nPort = 8581\nRekeyTo = 1a2b3c4d\n\n[inkling]\nLabel = other\nPort = 8580\n";

/// A draw that answers `ids` in order, then none, counting its calls in `count`.
fn draws<'a>(ids: &[&str], count: &'a Cell<usize>) -> impl Fn() -> Option<String> + 'a {
    let queue = RefCell::new(
        ids.iter()
            .map(|id| id.to_string())
            .collect::<std::collections::VecDeque<_>>(),
    );
    move || {
        count.set(count.get() + 1);
        queue.borrow_mut().pop_front()
    }
}

/// Whether a call of the fake concerns unit `id`.
fn concerns(call: &Call, id: &str) -> bool {
    match call {
        Call::Start(i)
        | Call::Stop(i)
        | Call::Status(i)
        | Call::BootEnabled(i)
        | Call::SetBootEnabled(i, _)
        | Call::Remove(i) => i == id,
    }
}

/// M8.1: the loop draws an id for each plain instance and moves it: the running
/// and enabled one stays so under its new id, the stopped one stays stopped.
#[test]
fn m8_1_the_loop_moves_every_plain_instance_under_a_drawn_id() {
    let fx = Fixture::new(true, true);
    fx.write_record(PLAIN_TWO);
    let count = Cell::new(0);
    let failures = fx.run_all(&draws(&[NEW, INKLING_NEW], &count));
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(count.get(), 2, "one draw per plain instance");
    let record = fx.record();
    assert_eq!(ids(&record), [NEW, INKLING_NEW], "{record}");
    assert!(!record.contains("RekeyTo"), "{record}");
    assert!(fx.units.is_active(NEW) && fx.units.is_enabled(NEW));
    assert!(!fx.units.is_active(INKLING_NEW) && !fx.units.is_enabled(INKLING_NEW));
    assert_eq!(fx.units.starts(), [NEW.to_string()]);
}

/// M8.2: a section holding `RekeyFrom` is resumed before the other instances:
/// the old unit of the committed one is removed before `inkling` is touched.
#[test]
fn m8_2_a_rekey_from_section_is_resumed_before_the_other_instances() {
    let fx = Fixture::new(true, true);
    fx.write_record(
        "; the record\n[1a2b3c4d]\nLabel = llm\nInstanceProfile = desk\nPort = 8581\nRekeyFrom = default\nRekeyBoot = true\nRekeyRun = true\n\n[inkling]\nLabel = other\nPort = 8580\n",
    );
    let count = Cell::new(0);
    let failures = fx.run_all(&draws(&[INKLING_NEW], &count));
    assert!(failures.is_empty(), "{failures:?}");
    let calls = fx.units.calls();
    let removed = calls
        .iter()
        .position(|c| *c == Call::Remove(OLD.into()))
        .expect("the old unit of the committed section is removed");
    let first_inkling = calls
        .iter()
        .position(|c| concerns(c, "inkling"))
        .expect("inkling is asked");
    assert!(removed < first_inkling, "{calls:?}");
    assert_eq!(ids(&fx.record()), [NEW, INKLING_NEW], "{}", fx.record());
    assert_eq!(fx.units.starts(), [NEW.to_string()]);
}

/// M8.3: a failing instance is returned and logged, and the next one is still
/// moved; the failing one keeps the id it drew.
#[test]
fn m8_3_a_failing_instance_does_not_stop_the_next() {
    let mut fx = Fixture::new(true, true);
    fx.write_record(PLAIN_TWO);
    fx.units.failing_stop.insert(OLD.to_string());
    let count = Cell::new(0);
    let failures = fx.run_all(&draws(&[NEW, INKLING_NEW], &count));
    assert!(
        failures.iter().any(|(id, _)| id == OLD),
        "the failure names its id: {failures:?}"
    );
    assert!(
        fx.log.borrow().iter().any(|line| line.contains(OLD)),
        "the failure is logged: {:?}",
        fx.log.borrow()
    );
    let record = fx.record();
    assert_eq!(rekey_to(&record, OLD).as_deref(), Some(NEW), "{record}");
    assert_eq!(ids(&record), [OLD, INKLING_NEW], "{record}");
}

/// M8.4: no stop wait holds `writing`: every status read of the wait finds
/// the lock free, so a save is not held up by it.
#[test]
fn m8_4_the_loop_holds_no_lock_across_a_stop_wait() {
    let mut fx = Fixture::new(true, true);
    fx.write_record(PLAIN_TWO);
    fx.units.polls = 2;
    let count = Cell::new(0);
    let failures = fx.run_all(&draws(&[NEW, INKLING_NEW], &count));
    assert!(failures.is_empty(), "{failures:?}");
    let frees = fx.units.free_at_status.lock().unwrap().clone();
    assert!(!frees.is_empty(), "the stop was waited for");
    assert!(frees.iter().all(|free| *free), "{frees:?}");
    let starts = fx.units.free_at_start.lock().unwrap().clone();
    assert!(starts.iter().all(|free| *free), "{starts:?}");
}

/// M8.5: a second run over a record with only generated ids changes nothing:
/// no id drawn, no call of the service manager, no change of the record.
#[test]
fn m8_5_a_second_run_draws_and_moves_nothing() {
    let fx = Fixture::new(true, true);
    fx.write_record(PLAIN_TWO);
    let count = Cell::new(0);
    assert!(fx.run_all(&draws(&[NEW, INKLING_NEW], &count)).is_empty());
    let calls = fx.units.calls().len();
    let record = fx.record();
    let failures = fx.run_all(&|| -> Option<String> { panic!("the second run draws no id") });
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(fx.units.calls().len(), calls, "no call on the second run");
    assert_eq!(fx.record(), record);
}

/// M8.6: a section with its `RekeyTo` keeps that id and draws none; only the
/// plain one draws.
#[test]
fn m8_6_a_section_with_its_intent_keeps_its_id_and_draws_none() {
    let fx = Fixture::new(true, true);
    fx.write_record(RESUMED_TWO);
    let count = Cell::new(0);
    let failures = fx.run_all(&draws(&[INKLING_NEW], &count));
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(count.get(), 1, "only inkling draws");
    assert_eq!(ids(&fx.record()), [NEW, INKLING_NEW], "{}", fx.record());
}

/// M8.7: a drawn id that clashes with an instance's id is drawn again, and the
/// instance holding it is left alone.
#[test]
fn m8_7_a_clashing_drawn_id_is_drawn_again() {
    let fx = Fixture::new(true, true);
    fx.write_record(
        "; the record\n[default]\nLabel = llm\nInstanceProfile = desk\nPort = 8581\n\n[5e6f7a8b]\nLabel = other\nPort = 8582\n",
    );
    let count = Cell::new(0);
    let failures = fx.run_all(&draws(&[INKLING_NEW, NEW], &count));
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(count.get(), 2, "the clash is drawn again");
    let record = fx.record();
    assert_eq!(ids(&record), [NEW, INKLING_NEW], "{record}");
    assert!(
        record.contains("[5e6f7a8b]\nLabel = other\nPort = 8582\n"),
        "{record}"
    );
    assert!(
        fx.units.calls().iter().all(|c| !concerns(c, INKLING_NEW)),
        "the instance holding the clashing id is not touched"
    );
}

/// M8.8: an instance removed between its read and its write is skipped: no
/// intent is written for it, nothing is stopped or moved for it.
#[test]
fn m8_8_an_instance_removed_before_its_write_is_skipped() {
    let fx = Fixture::new(true, true);
    fx.write_record(PLAIN_TWO);
    let config = fx.config.clone();
    let calls = Cell::new(0);
    // The first draw is the client's moment: it removes `default` before its write.
    let draw = || -> Option<String> {
        calls.set(calls.get() + 1);
        if calls.get() == 1 {
            fs::write(
                config.join("instances.ini"),
                "; the record\n[inkling]\nLabel = other\nPort = 8580\n",
            )
            .expect("the removal");
            Some(NEW.to_string())
        } else {
            Some(INKLING_NEW.to_string())
        }
    };
    let failures = fx.run_all(&draw);
    assert!(failures.is_empty(), "{failures:?}");
    assert!(
        fx.units.calls().iter().all(|c| !concerns(c, OLD)),
        "{:?}",
        fx.units.calls()
    );
    let record = fx.record();
    assert_eq!(ids(&record), [INKLING_NEW], "{record}");
    assert!(
        !record.contains(NEW) && !record.contains("RekeyTo"),
        "{record}"
    );
}

/// M8.9: the StateDir of one instance's server profile keeps only that
/// instance's folder; the other instance's folder moves, in the same run.
#[test]
fn m8_9_a_user_state_dir_is_per_instance_in_one_run() {
    let fx = Fixture::new(true, true);
    fx.write_record(PLAIN_TWO);
    fs::create_dir_all(fx.state.join(INKLING)).expect("inkling's state folder");
    fs::write(fx.state.join(INKLING).join("slots.bin"), "kv\n").expect("state file");
    fx.user_set_ids.borrow_mut().push(OLD.to_string());
    let count = Cell::new(0);
    let failures = fx.run_all(&draws(&[NEW, INKLING_NEW], &count));
    assert!(failures.is_empty(), "{failures:?}");
    assert!(
        fx.state.join(OLD).join("slots.bin").exists(),
        "default's folder is kept"
    );
    assert!(
        !fx.state.join(NEW).exists(),
        "default's folder is not moved"
    );
    assert!(
        !fx.state.join(INKLING).exists(),
        "inkling's folder moved away"
    );
    assert!(
        fx.state.join(INKLING_NEW).join("slots.bin").exists(),
        "inkling's folder moved under its new id"
    );
}

/// M6.53: the new pair holds the old pair's bytes at the start of step 9 (the
/// checkpoint after step 8), though a fresh render would differ: step 6 copies
/// and renders nothing.
#[test]
fn m6_53_the_new_pair_holds_the_old_bytes_at_the_start_of_step_9() {
    let fx = Fixture::new(true, true);
    let seen = RefCell::new(None);
    let watch = |step: u8| {
        if step == 8 {
            *seen.borrow_mut() = Some((
                read(fx.config.join(format!("models@{NEW}.ini"))),
                read(fx.config.join(format!("launch@{NEW}.ini"))),
            ));
        }
        true
    };
    assert_eq!(fx.run_with(&watch).expect("run"), Outcome::Moved);
    assert_eq!(
        seen.borrow().clone(),
        Some(("old render\n".to_string(), "old launch\n".to_string()))
    );
}

/// M6.54: an old pair that is not on disk is not copied: no new pair at step 9,
/// and the re-key still ends moved.
#[test]
fn m6_54_an_absent_old_pair_is_not_copied() {
    let fx = Fixture::new(true, true);
    fs::remove_file(fx.config.join(format!("models@{OLD}.ini"))).expect("old models");
    fs::remove_file(fx.config.join(format!("launch@{OLD}.ini"))).expect("old launch");
    let seen = RefCell::new(None);
    let watch = |step: u8| {
        if step == 8 {
            *seen.borrow_mut() = Some((
                fx.config.join(format!("models@{NEW}.ini")).exists(),
                fx.config.join(format!("launch@{NEW}.ini")).exists(),
            ));
        }
        true
    };
    assert_eq!(fx.run_with(&watch).expect("run"), Outcome::Moved);
    assert_eq!(seen.borrow().clone(), Some((false, false)));
}

/// M8.10: a unit still Deactivating at step 3 is recorded as not running
/// (`RekeyRun = false` is accepted, not refused), so the re-key ends moved and
/// nothing is started under the new id.
#[test]
fn m8_10_a_unit_deactivating_at_step_3_is_recorded_as_not_running() {
    let fx = Fixture::new(true, true);
    fx.units.stopping.lock().unwrap().insert(OLD.into(), 5);
    let seen = RefCell::new(String::new());
    let watch = |step: u8| {
        if step == 4 {
            *seen.borrow_mut() = fx.record();
        }
        true
    };
    assert_eq!(fx.run_with(&watch).expect("run"), Outcome::Moved);
    assert!(
        seen.borrow().contains("RekeyRun = false"),
        "{}",
        seen.borrow()
    );
    assert!(fx.units.starts().is_empty(), "{:?}", fx.units.calls());
}

/// M8.11: the loop copies the moved instance's pair byte for byte under its new
/// id, as `rekey_instance` does (step 6 renders nothing).
#[test]
fn m8_11_the_loop_copies_the_moved_pair_byte_for_byte() {
    let fx = Fixture::new(true, true);
    fx.write_record(PLAIN_TWO);
    let count = Cell::new(0);
    assert!(fx.run_all(&draws(&[NEW, INKLING_NEW], &count)).is_empty());
    assert_eq!(
        read(fx.config.join(format!("models@{NEW}.ini"))),
        "old render\n"
    );
    assert_eq!(
        read(fx.config.join(format!("launch@{NEW}.ini"))),
        "old launch\n"
    );
}

/// M8.12: a failed pair copy in the loop commits nothing for that instance: its
/// `RekeyTo` is kept, no section holds the new id, and the failure names it.
#[test]
fn m8_12_a_failed_pair_copy_in_the_loop_keeps_the_intent() {
    let fx = Fixture::new(true, true);
    fx.write_record(PLAIN_TWO);
    fx.fail_render.set(true);
    let count = Cell::new(0);
    let failures = fx.run_all(&draws(&[NEW, INKLING_NEW], &count));
    assert!(
        failures.iter().any(|(id, _)| id == OLD),
        "the failure names its id: {failures:?}"
    );
    let record = fx.record();
    assert_eq!(rekey_to(&record, OLD).as_deref(), Some(NEW), "{record}");
    assert!(ids(&record).iter().all(|id| id != NEW), "{record}");
}

/// GW6a: a re-key renames the section, so the instance keeps its exclusive group
/// and its gateway-start mark.
#[test]
fn gw6a_a_rekey_keeps_the_group_and_the_gateway_start_mark() {
    let staged = STAGED.replacen(
        "Label = llm\n",
        "Label = llm\nExclusiveGroup = llms\nGatewayStart = true\n",
        1,
    );
    let out = drop_rekey_keys(&commit_rekey(&staged, OLD, NEW), NEW);
    assert_eq!(
        out,
        DONE.replacen(
            "Label = llm\n",
            "Label = llm\nExclusiveGroup = llms\nGatewayStart = true\n",
            1
        )
    );
}
