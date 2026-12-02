//! Tests of `rekey_instance.rs`: the instance record steps on the text of
//! `instances.ini` (M5) and `rekey_instance` over a fake service manager (M6).
//! Every test works in a temp dir; the clock is a cell the fake sleep advances,
//! so no test sleeps and none resolves the data root.

use super::{
    commit_rekey, drop_rekey_keys, rekey_instance, rekey_state, rekey_to, set_rekey_state,
    set_rekey_to, Env, Outcome, RekeyInstanceError,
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
    writing: Mutex<()>,
    free_at_start: Mutex<Vec<bool>>,
    free_at_status: Mutex<Vec<bool>>,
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
    fn start(&self, id: &str) -> Result<(), ServiceError> {
        self.record(Call::Start(id.into()));
        self.free_at_start
            .lock()
            .unwrap()
            .push(self.writing.try_lock().is_ok());
        self.active.lock().unwrap().insert(id.into());
        Ok(())
    }
    fn stop(&self, id: &str) -> Result<(), ServiceError> {
        self.record(Call::Stop(id.into()));
        if self.failing_stop.contains(id) {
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
    fn restart(&self, _id: &str) -> Result<(), ServiceError> {
        Err(ServiceError("no restart in the re-key".into()))
    }
    fn status(&self, id: &str) -> Result<UnitState, ServiceError> {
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
    fn boot_enabled(&self, id: &str) -> Result<bool, ServiceError> {
        self.record(Call::BootEnabled(id.into()));
        Ok(self.is_enabled(id))
    }
    fn set_boot_enabled(&self, id: &str, enabled: bool) -> Result<(), ServiceError> {
        self.record(Call::SetBootEnabled(id.into(), enabled));
        let mut set = self.enabled.lock().unwrap();
        if enabled {
            set.insert(id.into());
        } else {
            set.remove(id);
        }
        Ok(())
    }
    fn remove(&self, id: &str) -> Result<(), ServiceError> {
        self.record(Call::Remove(id.into()));
        self.active.lock().unwrap().remove(id);
        self.enabled.lock().unwrap().remove(id);
        Ok(())
    }
}

/// One instance on disk and in the fake: the config folder, the state root,
/// the fake units, the clock and the log lines.
struct Fixture {
    dir: tempfile::TempDir,
    config: std::path::PathBuf,
    state: std::path::PathBuf,
    units: Units,
    clock: Cell<Duration>,
    log: RefCell<Vec<String>>,
    fail_render: Cell<bool>,
    user_state_dir: Cell<bool>,
    /// Set by a test: the first wait of the stop rewrites the record without `default`
    /// (a user removed the instance while it stopped).
    remove_during_wait: Cell<bool>,
    /// Whether `writing` was held when the render ran.
    render_saw_lock: Cell<Option<bool>>,
    /// The committed record text the render was given, and the record on disk at that moment.
    render_text: RefCell<Option<(String, String)>>,
}

impl Fixture {
    /// The old instance with its intent written (after step 2), running or not,
    /// enabled at boot or not, with a render and a state folder of its own.
    fn new(running: bool, boot: bool) -> Fixture {
        let dir = tempfile::tempdir().expect("tempdir");
        let config = dir.path().join("engine");
        let state = dir.path().join("state");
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
            units,
            clock: Cell::new(Duration::ZERO),
            log: RefCell::new(Vec::new()),
            fail_render: Cell::new(false),
            user_state_dir: Cell::new(false),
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
        let render = |id: &str, text: &str| -> io::Result<()> {
            self.render_saw_lock
                .set(Some(self.units.writing.try_lock().is_err()));
            *self.render_text.borrow_mut() = Some((text.to_string(), self.record()));
            if self.fail_render.get() {
                return Err(io::Error::other("render refused"));
            }
            fs::write(self.config.join(format!("models@{id}.ini")), "rendered\n")?;
            fs::write(self.config.join(format!("launch@{id}.ini")), "rendered\n")
        };
        let log = |line: &str| self.log.borrow_mut().push(line.to_string());
        let env = Env {
            config_dir: &self.config,
            state_root: &self.state,
            state_dir_user_set: self.user_state_dir.get(),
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

/// M6.10: the pair is rendered under the new id and the old pair is removed.
#[test]
fn m6_10_render_writes_the_new_pair_and_removes_the_old_one() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    for file in ["models", "launch"] {
        assert_eq!(
            fs::read_to_string(fx.config.join(format!("{file}@{NEW}.ini"))).expect("render"),
            "rendered\n"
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

/// M6.51: the render gets the committed record text, with section `new` holding
/// `RekeyFrom = default`, while the file on disk does not yet hold it.
#[test]
fn m6_51_the_render_is_given_the_committed_text_before_the_file_holds_it() {
    let fx = Fixture::new(true, true);
    assert_eq!(fx.run().expect("run"), Outcome::Moved);
    let (given, on_disk) = fx.render_text.borrow().clone().expect("the render ran");
    assert_eq!(ids(&given), [NEW, "inkling"], "{given}");
    let section = ini::parse_sections(&given)
        .into_iter()
        .find(|section| section.id == NEW)
        .expect("section new");
    assert_eq!(
        section.keys.get("RekeyFrom").map(String::as_str),
        Some(OLD),
        "{given}"
    );
    assert_eq!(ids(&on_disk), [OLD, "inkling"], "{on_disk}");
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
