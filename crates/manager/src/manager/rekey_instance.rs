//! The instance re-key of the node's profile ids (`ARCHITECTURE.md`, the UL0
//! steps 1 to 9): the record steps on the text of `instances.ini` (M5),
//! `rekey_instance`, one instance over `ServiceControl` (M6), and `rekey_all`,
//! the loop over the record a start runs (M8).

use super::rekey::{write_whole, POOL_MODE};
use super::service::{sync_dir, ServiceControl, ServiceError, UnitState, INSTANCES_FILE};
use pai_core::engine::Engine;
use pai_core::ids::is_generated_id;
use pai_core::ini;
use pai_core::paths::valid_instance_id;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// The longest wait for an instance to stop. The bound and its reason are in
/// `ARCHITECTURE.md` (slice M6), not here.
const STOP_BOUND: Duration = Duration::from_secs(620);
/// The time between two status reads while an instance stops.
const STOP_POLL: Duration = Duration::from_secs(1);
const REKEY_TO: &str = "RekeyTo";
const REKEY_FROM: &str = "RekeyFrom";
const REKEY_BOOT: &str = "RekeyBoot";
const REKEY_RUN: &str = "RekeyRun";

/// The intent (step 2): `RekeyTo = new` written into section `old`, once. An
/// intent already written keeps its id; a missing section changes nothing.
pub fn set_rekey_to(text: &str, old: &str, new: &str) -> String {
    if rekey_to(text, old).is_some() {
        return text.to_string();
    }
    ini::text::set_key(text, old, REKEY_TO, new)
}

/// The boot and run state read at step 3, written into `old`'s section as
/// `RekeyBoot` and `RekeyRun`, each replaced when it is there already.
pub fn set_rekey_state(text: &str, old: &str, boot: bool, run: bool) -> String {
    let text = ini::text::set_key(text, old, REKEY_BOOT, bool_text(boot));
    ini::text::set_key(&text, old, REKEY_RUN, bool_text(run))
}

/// The `RekeyTo` value of section `old`, `None` when it has none.
pub fn rekey_to(text: &str, old: &str) -> Option<String> {
    section_value(text, old, REKEY_TO)
}

/// The `(RekeyBoot, RekeyRun)` values of section `old`, `None` when absent.
pub fn rekey_state(text: &str, old: &str) -> Option<(bool, bool)> {
    let boot = parse_bool_value(&section_value(text, old, REKEY_BOOT)?)?;
    let run = parse_bool_value(&section_value(text, old, REKEY_RUN)?)?;
    Some((boot, run))
}

/// The commit (step 7): section `old` renamed `new`, its `RekeyTo` replaced by
/// `RekeyFrom = old`. `RekeyBoot` and `RekeyRun` stay until step 9 drops them,
/// so a resume after the commit still knows what to start. A missing section
/// changes nothing; a rename that fails leaves the text as it was.
pub fn commit_rekey(text: &str, old: &str, new: &str) -> String {
    commit_text(text, old, new).unwrap_or_else(|_| text.to_string())
}

/// [`commit_rekey`] with the rename's error kept: `AlreadyExists` when section
/// `new` is there already, the commit then not taking.
fn commit_text(text: &str, old: &str, new: &str) -> io::Result<String> {
    if !has_section(text, old) {
        return Ok(text.to_string());
    }
    let renamed = ini::text::rename_section(text, old, new)?;
    let text = ini::text::set_key(&renamed, new, REKEY_FROM, old);
    Ok(ini::text::remove_key(&text, new, REKEY_TO))
}

/// The drop of step 9: `RekeyFrom`, `RekeyBoot` and `RekeyRun` removed from
/// section `id`, the three in one text.
pub fn drop_rekey_keys(text: &str, id: &str) -> String {
    let text = ini::text::remove_key(text, id, REKEY_FROM);
    let text = ini::text::remove_key(&text, id, REKEY_BOOT);
    ini::text::remove_key(&text, id, REKEY_RUN)
}

/// The seams of one re-key: the files, the service manager, the clock, the
/// render, the log, the `writing` lock, and the checkpoint a test uses to crash
/// the run after a step (the checkpoint answers `false` to crash there).
pub struct Env<'a, S: ServiceControl> {
    /// The engine's config folder: `instances.ini` and `models@<id>.ini`.
    pub config_dir: &'a Path,
    /// Strata's config folder: its `instances.ini` ids are skipped by the draw (an id names one
    /// instance of the node, whatever its engine).
    pub strata_config_dir: &'a Path,
    /// The state root: `<root>/<id>` is an instance's default state folder.
    pub state_root: &'a Path,
    /// The engine's log folder: `llama-server@<id>.log` and `.previous.log` are
    /// renamed to the new id at step 5.
    pub logs_dir: &'a Path,
    /// True when the server profile of the instance with this old id sets
    /// `StateDir` itself. // M8 STUB: was one flag for the node.
    pub state_dir_user_set: &'a dyn Fn(&str) -> bool,
    pub service: &'a S,
    /// The manager's `writing` lock; never held across a stop's wait or a start.
    pub writing: &'a Mutex<()>,
    /// Elapsed time since an origin of the caller's choosing.
    pub now: &'a dyn Fn() -> Duration,
    pub sleep: &'a dyn Fn(Duration),
    /// Copies the pair of `old` to `new`, `models@<old>.ini` and `launch@<old>.ini`
    /// byte for byte, the files `new` gets: an old file that is not there is not
    /// copied. Called with `writing` held, before the record holds the commit;
    /// it must not take the lock.
    pub render: &'a dyn Fn(&str, &str) -> io::Result<()>,
    /// Called after steps 2, 3, 4, 5, 7, 8 and after the start of step 9.
    pub checkpoint: &'a dyn Fn(u8) -> bool,
    pub log: &'a dyn Fn(&str),
}

/// How a re-key that ran to its end, or stopped by design.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Every step ran: the new id is the instance.
    Moved,
    /// The old id did not stop within the bound: nothing moved, `RekeyTo` kept.
    StopTimedOut,
    /// The instance was removed during the re-key: nothing committed, enabled
    /// or started.
    Removed,
}

/// Why a re-key stopped without finishing.
#[derive(Debug)]
pub enum RekeyInstanceError {
    /// The section named by the id has no `RekeyTo`: the intent was never written.
    NoIntent,
    /// An id or a rekey key of the record cannot be acted on: nothing was touched.
    Malformed(String),
    /// A write, a render or a state folder check failed.
    Io(io::Error),
    /// The service manager failed.
    Service(ServiceError),
    /// The checkpoint after this step answered `false`.
    Crashed(u8),
}

/// `rekey_instance` for one instance `old` (steps 3 to 9). A section of `old`
/// holding `RekeyTo` resumes from step 2's checkpoint; after the commit `old` has
/// no section, and the section whose `RekeyFrom` is `old` is the new id, resumed
/// from step 8. Holds `writing` for each write, never across a stop's wait or
/// the start.
pub fn rekey_instance<S: ServiceControl>(
    env: &Env<'_, S>,
    old: &str,
) -> Result<Outcome, RekeyInstanceError> {
    if !valid_instance_id(old) {
        return Err(RekeyInstanceError::Malformed(format!(
            "{old} is no instance id"
        )));
    }
    let text = record_now(env).map_err(RekeyInstanceError::Io)?;
    check_rekey_keys(&text).map_err(RekeyInstanceError::Malformed)?;
    let Some(new) = rekey_to(&text, old) else {
        return match committed_new(&text, old) {
            Some((new, boot, run)) => finish(env, old, &new, boot, run),
            None => Err(RekeyInstanceError::NoIntent),
        };
    };
    checkpoint(env, 2)?;
    // A resume keeps the RekeyBoot and RekeyRun written at step 3: a stop that
    // hung may have ended by itself, and the unit may have changed since.
    let (boot, run) = match rekey_state(&text, old) {
        Some(state) => state,
        None => {
            let boot = env
                .service
                .boot_enabled(Engine::LlamaCpp, old)
                .map_err(RekeyInstanceError::Service)?;
            let run = running(
                env.service
                    .status(Engine::LlamaCpp, old)
                    .map_err(RekeyInstanceError::Service)?,
            );
            edit_record(env, |t| set_rekey_state(t, old, boot, run))
                .map_err(RekeyInstanceError::Io)?;
            (boot, run)
        }
    };
    checkpoint(env, 3)?;
    // One bound for every stop of this run, the re-read before the move included.
    let started = (env.now)();
    if !ensure_stopped(env, old, started)? {
        (env.log)(&format!(
            "rekey: instance {old} did not stop within {} s: nothing moved, RekeyTo kept",
            STOP_BOUND.as_secs()
        ));
        return Ok(Outcome::StopTimedOut);
    }
    if now_value(env, old, REKEY_TO)?.as_deref() != Some(new.as_str()) {
        (env.log)(&format!(
            "rekey: instance {old} was removed while it stopped: nothing moved, nothing started"
        ));
        return Ok(Outcome::Removed);
    }
    checkpoint(env, 4)?;
    if !ensure_stopped(env, old, started)? {
        (env.log)(&format!(
            "rekey: instance {old} did not stop within {} s: nothing moved, RekeyTo kept",
            STOP_BOUND.as_secs()
        ));
        return Ok(Outcome::StopTimedOut);
    }
    move_state(env, old, &new).map_err(RekeyInstanceError::Io)?;
    move_logs(env, old, &new);
    checkpoint(env, 5)?;
    if !render_and_commit(env, old, &new).map_err(RekeyInstanceError::Io)? {
        (env.log)(&format!(
            "rekey: instance {old} was removed before its commit: nothing committed, a state folder moved at step 5 is under {new}"
        ));
        return Ok(Outcome::Removed);
    }
    checkpoint(env, 7)?;
    finish(env, old, &new, boot, run)
}

/// M8 (`ARCHITECTURE.md`, UL0 step 19): the loop a start runs after its name is
/// owned. The sections holding `RekeyFrom` go first, each resumed from step 8
/// with that value. Then each non-generated id of a fresh read: a section with
/// no `RekeyTo` gets one drawn by `draw` (under `writing`, the drawn id checked
/// against the node's ids and must not clash, drawn again on a clash; `draw`
/// takes no lock), written in one write, then `rekey_instance`. A failure is
/// returned with its id and logged, and the loop goes on.
pub fn rekey_all<S: ServiceControl>(
    env: &Env<'_, S>,
    draw: &dyn Fn() -> Option<String>,
) -> Vec<(String, RekeyInstanceError)> {
    let mut failures = Vec::new();
    let mut fail = |id: String, e: RekeyInstanceError| {
        (env.log)(&format!("rekey: instance {id} not re-keyed: {e:?}"));
        failures.push((id, e));
    };
    let Ok(text) = record_now(env) else {
        (env.log)("rekey: instances.ini cannot be read: nothing re-keyed");
        return Vec::new();
    };
    let froms: Vec<String> = ini::parse_sections(&text)
        .into_iter()
        .filter_map(|section| section.keys.get(REKEY_FROM).map(|v| v.trim().to_string()))
        .collect();
    for old in froms {
        if let Err(e) = rekey_instance(env, &old) {
            fail(old, e);
        }
    }
    // Each pass reads the record afresh. A failed id stays non-generated, so it
    // is tried once per run: `tried` keeps the loop from asking it again.
    let mut tried: Vec<String> = Vec::new();
    while let Ok(text) = record_now(env) {
        let next = ini::parse_sections(&text)
            .into_iter()
            .map(|section| section.id)
            .find(|id| !is_generated_id(id) && !tried.contains(id));
        let Some(id) = next else {
            break;
        };
        tried.push(id.clone());
        if rekey_to(&text, &id).is_none() {
            match intent(env, &id, draw) {
                Ok(Intent::Written) => {}
                Ok(Intent::Gone) => continue,
                Ok(Intent::NoId) => {
                    fail(
                        id,
                        RekeyInstanceError::Malformed("no free generated id was drawn".into()),
                    );
                    continue;
                }
                Err(e) => {
                    fail(id, RekeyInstanceError::Io(e));
                    continue;
                }
            }
        }
        if let Err(e) = rekey_instance(env, &id) {
            fail(id, e);
        }
    }
    failures
}

/// What the intent step (M8, step 2 of the loop) found under `writing`.
enum Intent {
    /// `RekeyTo` written into the section.
    Written,
    /// The section was removed while the id was drawn: nothing written.
    Gone,
    /// No id the source drew was free.
    NoId,
}

/// How many draws the intent step makes before it gives up on an instance.
const DRAW_TRIES: usize = 64;

/// Draws a generated id for section `id` under `writing`, re-reads the record
/// after the draw (a client may have removed the section meanwhile), and writes
/// `RekeyTo` in one write. A drawn id that clashes with an id, or a `RekeyTo` or
/// `RekeyFrom` value, of either engine's record is drawn again.
fn intent<S: ServiceControl>(
    env: &Env<'_, S>,
    id: &str,
    draw: &dyn Fn() -> Option<String>,
) -> io::Result<Intent> {
    let _guard = lock(env.writing);
    for _ in 0..DRAW_TRIES {
        let Some(candidate) = draw() else {
            return Ok(Intent::NoId);
        };
        let text = read_record(env.config_dir)?;
        if !has_section(&text, id) {
            return Ok(Intent::Gone);
        }
        // An id names one instance of the node, whatever its engine: Strata's record is skipped too.
        let strata = read_record(env.strata_config_dir)?;
        if !is_generated_id(&candidate) || taken(&text, &candidate) || taken(&strata, &candidate) {
            continue;
        }
        write_whole(
            &env.config_dir.join(INSTANCES_FILE),
            &set_rekey_to(&text, id, &candidate),
            None,
            POOL_MODE,
        )?;
        return Ok(Intent::Written);
    }
    Ok(Intent::NoId)
}

/// True when the record names `candidate` as a section, or as the `RekeyTo` or
/// `RekeyFrom` of one.
pub fn taken(text: &str, candidate: &str) -> bool {
    ini::parse_sections(text).iter().any(|section| {
        section.id == candidate
            || [REKEY_TO, REKEY_FROM].iter().any(|key| {
                section
                    .keys
                    .get(*key)
                    .is_some_and(|value| value.trim() == candidate)
            })
    })
}

/// Steps 8 and 9 from the commit on: the record re-read before each write that
/// enables or starts the new id; the old id stopped and removed, the new id's
/// boot flag set, the pair of the old id removed, the new id started when it
/// ran, and the rekey keys dropped.
fn finish<S: ServiceControl>(
    env: &Env<'_, S>,
    old: &str,
    new: &str,
    boot: bool,
    run: bool,
) -> Result<Outcome, RekeyInstanceError> {
    if !committed_now(env, old, new)? {
        return removed_after_commit(env, old, new);
    }
    if !ensure_stopped(env, old, (env.now)())? {
        (env.log)(&format!(
            "rekey: instance {old} did not stop within {} s after its commit: RekeyFrom kept, a rerun resumes at step 8",
            STOP_BOUND.as_secs()
        ));
        return Err(RekeyInstanceError::Service(ServiceError(format!(
            "{old} still runs after the {} s bound",
            STOP_BOUND.as_secs()
        ))));
    }
    env.service
        .set_boot_enabled(Engine::LlamaCpp, new, boot)
        .map_err(RekeyInstanceError::Service)?;
    env.service
        .remove(Engine::LlamaCpp, old)
        .map_err(RekeyInstanceError::Service)?;
    remove_pair(env, old).map_err(RekeyInstanceError::Io)?;
    checkpoint(env, 8)?;
    if !committed_now(env, old, new)? {
        return removed_after_commit(env, old, new);
    }
    // A resume that comes back here may start the new id again when the unit
    // died before it; the run state is the one kept at step 3.
    let state = env
        .service
        .status(Engine::LlamaCpp, new)
        .map_err(RekeyInstanceError::Service)?;
    if run && !running(state) {
        env.service
            .start(Engine::LlamaCpp, new)
            .map_err(RekeyInstanceError::Service)?;
    }
    checkpoint(env, 9)?;
    edit_record(env, |t| drop_rekey_keys(t, new)).map_err(RekeyInstanceError::Io)?;
    (env.log)(&format!("rekey: instance {old} is now {new}"));
    Ok(Outcome::Moved)
}

/// The instance was removed after its commit: nothing is enabled or started.
/// The old unit is stopped and removed, both pairs and the new unit removed.
fn removed_after_commit<S: ServiceControl>(
    env: &Env<'_, S>,
    old: &str,
    new: &str,
) -> Result<Outcome, RekeyInstanceError> {
    if !ensure_stopped(env, old, (env.now)())? {
        return Err(RekeyInstanceError::Service(ServiceError(format!(
            "{old} still runs after the {} s bound",
            STOP_BOUND.as_secs()
        ))));
    }
    env.service
        .remove(Engine::LlamaCpp, old)
        .map_err(RekeyInstanceError::Service)?;
    remove_pair(env, old).map_err(RekeyInstanceError::Io)?;
    env.service
        .remove(Engine::LlamaCpp, new)
        .map_err(RekeyInstanceError::Service)?;
    remove_pair(env, new).map_err(RekeyInstanceError::Io)?;
    (env.log)(&format!(
        "rekey: instance {old} was removed after its commit: nothing enabled or started"
    ));
    Ok(Outcome::Removed)
}

/// True when `id` is stopped by the time this returns. The stop is always asked,
/// settled units included: on Windows `Scm::stop` also cancels a pending delayed
/// start (`gate.cancel`), which must happen here too. A refused stop is an error
/// only when the unit is still up; a unit that is settled or going down is waited
/// for. `Ok(false)` past `started` plus [`STOP_BOUND`] of the injected clock.
fn ensure_stopped<S: ServiceControl>(
    env: &Env<'_, S>,
    id: &str,
    started: Duration,
) -> Result<bool, RekeyInstanceError> {
    if let Err(refusal) = env.service.stop(Engine::LlamaCpp, id) {
        let now = env
            .service
            .status(Engine::LlamaCpp, id)
            .map_err(RekeyInstanceError::Service)?;
        if !(settled(now) || now == UnitState::Deactivating) {
            return Err(RekeyInstanceError::Service(refusal));
        }
    }
    wait_settled(env, id, started)
}

/// Reads the status of `id` until it is settled. `Ok(false)` when it has not
/// settled by `started` plus [`STOP_BOUND`]; the caller logs.
fn wait_settled<S: ServiceControl>(
    env: &Env<'_, S>,
    id: &str,
    started: Duration,
) -> Result<bool, RekeyInstanceError> {
    loop {
        let state = env
            .service
            .status(Engine::LlamaCpp, id)
            .map_err(RekeyInstanceError::Service)?;
        if settled(state) {
            return Ok(true);
        }
        if (env.now)().saturating_sub(started) >= STOP_BOUND {
            return Ok(false);
        }
        (env.sleep)(STOP_POLL);
    }
}

/// Step 5: the default state folder of `old` renamed to `new`. Skipped when the
/// user set `StateDir` and when `old` has no folder (a resumed run), kept beside
/// `new` (both logged) when `new` exists already. A state folder that is a link,
/// live or dangling, on either side is an error and nothing moves.
fn move_state<S: ServiceControl>(env: &Env<'_, S>, old: &str, new: &str) -> io::Result<()> {
    if (env.state_dir_user_set)(old) {
        return Ok(());
    }
    let _guard = lock(env.writing);
    let from = env.state_root.join(old);
    let to = env.state_root.join(new);
    for folder in [&from, &to] {
        if is_link(folder)? {
            return Err(io::Error::other(format!(
                "{} is a link: nothing moved",
                folder.display()
            )));
        }
    }
    if !from.exists() {
        return Ok(());
    }
    if to.exists() {
        (env.log)(&format!(
            "rekey: state folders {} and {} both exist: both kept",
            from.display(),
            to.display()
        ));
        return Ok(());
    }
    fs::rename(&from, &to)?;
    sync_dir(env.state_root)?;
    (env.log)(&format!(
        "rekey: state folder {} moved to {}",
        from.display(),
        to.display()
    ));
    Ok(())
}

/// Step 5: the two logs of `old` in `logs_dir`, the last run's and the one
/// before it, renamed to `new`. A log that is not there is skipped; a link at
/// either name is skipped and logged, as [`move_state`] does; a target that
/// exists keeps both files (logged); a rename the file system refuses is
/// logged and the re-key goes on.
fn move_logs<S: ServiceControl>(env: &Env<'_, S>, old: &str, new: &str) {
    for suffix in ["log", "previous.log"] {
        let from = env.logs_dir.join(format!("llama-server@{old}.{suffix}"));
        let to = env.logs_dir.join(format!("llama-server@{new}.{suffix}"));
        let unmovable = match (is_link(&from), is_link(&to)) {
            (Ok(false), Ok(false)) => None,
            (Ok(true), _) | (_, Ok(true)) => Some("a link".to_string()),
            (Err(e), _) | (_, Err(e)) => Some(e.to_string()),
        };
        if let Some(reason) = unmovable {
            (env.log)(&format!(
                "rekey: log {} not moved to {}: {reason}",
                from.display(),
                to.display()
            ));
            continue;
        }
        if !from.exists() {
            continue;
        }
        if to.exists() {
            (env.log)(&format!(
                "rekey: log {} and {} both kept",
                from.display(),
                to.display()
            ));
            continue;
        }
        match fs::rename(&from, &to) {
            Ok(()) => (env.log)(&format!(
                "rekey: log {} moved to {}",
                from.display(),
                to.display()
            )),
            Err(e) => (env.log)(&format!(
                "rekey: log {} not moved to {}: {e}",
                from.display(),
                to.display()
            )),
        }
    }
}

/// Steps 6 and 7 under one hold of `writing`. `Ok(false)` when section `old`
/// no longer holds `RekeyTo = new`: nothing copied or written. Otherwise the
/// commit is computed first and must take (an `Err` when section `new` exists
/// already), then the pair of `old` is copied to `new` while the record still
/// names `RekeyTo`, and the commit written.
fn render_and_commit<S: ServiceControl>(
    env: &Env<'_, S>,
    old: &str,
    new: &str,
) -> io::Result<bool> {
    let _guard = lock(env.writing);
    let text = read_record(env.config_dir)?;
    if rekey_to(&text, old).as_deref() != Some(new) {
        return Ok(false);
    }
    let committed = commit_text(&text, old, new)?;
    (env.render)(old, new)?;
    write_whole(
        &env.config_dir.join(INSTANCES_FILE),
        &committed,
        None,
        POOL_MODE,
    )?;
    Ok(true)
}

/// The pair files of `id` removed; a missing file is no error.
fn remove_pair<S: ServiceControl>(env: &Env<'_, S>, id: &str) -> io::Result<()> {
    let _guard = lock(env.writing);
    let mut removed = false;
    let files = [
        format!("models@{id}.ini"),
        format!("launch@{id}.ini"),
        format!("serves@{id}.txt"),
    ];
    for file in files {
        match fs::remove_file(env.config_dir.join(&file)) {
            Ok(()) => removed = true,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    if removed {
        sync_dir(env.config_dir)?;
        (env.log)(&format!("rekey: pair of {id} removed"));
    }
    Ok(())
}

/// The record read under `writing`, or empty when `instances.ini` does not exist.
fn record_now<S: ServiceControl>(env: &Env<'_, S>) -> io::Result<String> {
    let _guard = lock(env.writing);
    read_record(env.config_dir)
}

/// The value of `key` in section `section` as the record holds it now.
fn now_value<S: ServiceControl>(
    env: &Env<'_, S>,
    section: &str,
    key: &str,
) -> Result<Option<String>, RekeyInstanceError> {
    let text = record_now(env).map_err(RekeyInstanceError::Io)?;
    Ok(section_value(&text, section, key))
}

/// True while section `new` holds `RekeyFrom = old`: the commit still stands.
/// False when section `new` is absent: the instance was removed. A section
/// `new` that is there without `RekeyFrom = old` is an error, nothing touched.
fn committed_now<S: ServiceControl>(
    env: &Env<'_, S>,
    old: &str,
    new: &str,
) -> Result<bool, RekeyInstanceError> {
    let text = record_now(env).map_err(RekeyInstanceError::Io)?;
    if section_value(&text, new, REKEY_FROM).as_deref() == Some(old) {
        return Ok(true);
    }
    if has_section(&text, new) {
        return Err(RekeyInstanceError::Malformed(format!(
            "[{new}] holds no {REKEY_FROM} = {old}"
        )));
    }
    Ok(false)
}

/// The record read, or empty when `instances.ini` does not exist.
fn read_record(config_dir: &Path) -> io::Result<String> {
    match fs::read_to_string(config_dir.join(INSTANCES_FILE)) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

/// Reads `instances.ini` under `writing`, takes its text through `edit`, and
/// writes it whole when the edit changed it. Answers the text after the edit.
fn edit_record(
    env: &Env<'_, impl ServiceControl>,
    edit: impl FnOnce(&str) -> String,
) -> io::Result<String> {
    let _guard = lock(env.writing);
    let text = read_record(env.config_dir)?;
    let edited = edit(&text);
    if edited != text {
        write_whole(
            &env.config_dir.join(INSTANCES_FILE),
            &edited,
            None,
            POOL_MODE,
        )?;
    }
    Ok(edited)
}

/// The new id of an instance whose commit is written: the section, other than
/// `old`, whose `RekeyFrom` is `old`, with its boot and run state.
fn committed_new(text: &str, old: &str) -> Option<(String, bool, bool)> {
    let section = ini::parse_sections(text).into_iter().find(|section| {
        section.id != old
            && section
                .keys
                .get(REKEY_FROM)
                .is_some_and(|value| value.trim() == old)
    })?;
    let (boot, run) = rekey_state(text, &section.id)?;
    Some((section.id, boot, run))
}

/// Refuses a record whose rekey keys could build a wrong path or unit name:
/// a `RekeyTo` that is no generated id; a section with `RekeyFrom` whose own id
/// is no instance id, or whose `RekeyFrom` is no instance id or comes without
/// both `RekeyBoot` and `RekeyRun`. Checked on every section, before anything
/// is touched.
fn check_rekey_keys(text: &str) -> Result<(), String> {
    for section in ini::parse_sections(text) {
        if let Some(to) = section.keys.get(REKEY_TO) {
            if !is_generated_id(to.trim()) {
                return Err(format!("[{}] {REKEY_TO} is no generated id", section.id));
            }
        }
        if let Some(from) = section.keys.get(REKEY_FROM) {
            if !valid_instance_id(&section.id) {
                return Err(format!("[{}] is no instance id", section.id));
            }
            if !valid_instance_id(from.trim()) {
                return Err(format!("[{}] {REKEY_FROM} is no instance id", section.id));
            }
            if !(section.keys.contains_key(REKEY_BOOT) && section.keys.contains_key(REKEY_RUN)) {
                return Err(format!(
                    "[{}] {REKEY_FROM} without {REKEY_BOOT} and {REKEY_RUN}",
                    section.id
                ));
            }
        }
    }
    Ok(())
}

/// True when `path` is a symbolic link, live or dangling; false when nothing is there.
fn is_link(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.file_type().is_symlink()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn checkpoint<S: ServiceControl>(env: &Env<'_, S>, step: u8) -> Result<(), RekeyInstanceError> {
    if (env.checkpoint)(step) {
        Ok(())
    } else {
        Err(RekeyInstanceError::Crashed(step))
    }
}

fn lock(writing: &Mutex<()>) -> MutexGuard<'_, ()> {
    writing.lock().unwrap_or_else(|e| e.into_inner())
}

/// True for the states that count as running (a start in progress included).
fn running(state: UnitState) -> bool {
    matches!(state, UnitState::Active | UnitState::Activating)
}

/// True for the states that count as stopped.
fn settled(state: UnitState) -> bool {
    matches!(state, UnitState::Inactive | UnitState::Failed)
}

fn has_section(text: &str, id: &str) -> bool {
    ini::parse_sections(text)
        .iter()
        .any(|section| section.id == id)
}

/// The non-blank value of `key` in section `section`, `None` when either is missing.
fn section_value(text: &str, section: &str, key: &str) -> Option<String> {
    ini::parse_sections(text)
        .into_iter()
        .find(|s| s.id == section)?
        .keys
        .get(key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn bool_text(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

fn parse_bool_value(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
#[path = "rekey_instance_tests.rs"]
mod tests;
