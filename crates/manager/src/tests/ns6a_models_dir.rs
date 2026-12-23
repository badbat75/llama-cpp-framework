//! NS6a (ARCHITECTURE.md "NS6 as designed on what NS4, NS5 and CM built"): the
//! manager's `SetNodeSetting` for `node.models-dir` (`manager.ini` `[Node]
//! ModelsDir`): the checks in order, the access probe behind its seam
//! (`ModelsDirProbe`, `Manager::with_models_dir_probe`), the one line written,
//! the empty value, a symlink stored as typed, a stopped job discarded from its
//! own folder, and the action record.
//!
//! Names the tests assume, the contract for the coder:
//! - `manager::models_dir_probe::ModelsDirProbe` (`probe(&self, &Path) -> Result<(), Refusal>`),
//!   wired by `Manager::with_models_dir_probe`; the production probe is the
//!   child that runs as `private-ai`, and `probe_folder` is the in-process check
//!   the child runs (list, create and remove a probe file);
//! - a refusal is `Invalid(Refusal)` with the key of the criterion; a stale
//!   `expected` is `Changed`; a running download job is
//!   `node-models-dir-busy` (no values);
//! - NS6w-2: the save is the same on Windows, and the probe's refusal is the answer.
//!
//! The phases redirect the data root, so each runs as an isolated test
//! (registered in `tests/mod.rs`). The probe's own test touches no data root.
#![cfg_attr(windows, allow(dead_code))]

#[cfg(not(windows))]
use crate::manager::download::JobState;
use crate::manager::download::{ChildResult, DownloadChild, DownloadRequest};
#[cfg(unix)]
use crate::manager::models_dir_probe::probe_folder;
use crate::manager::models_dir_probe::ModelsDirProbe;
use crate::manager::service::fakes::{FakeAuthority, FakeGroup, FakeResolver, FakeService};
use crate::manager::service::{ActionLog, AsRequester, Caller, Manager, ManagerError};
use pai_core::checks::Refusal;
use pai_core::hf::HfError;
use pai_core::hf_download::{Progress, PARTIALS_DIR};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";
/// The bound of every wait in these phases.
const BOUND: Duration = Duration::from_secs(20);

/// The probe fake: the folders it was asked, and the one answer it gives.
#[derive(Clone)]
struct FakeProbe {
    answer: bool,
    asked: Arc<Mutex<Vec<PathBuf>>>,
}

impl FakeProbe {
    fn answering(answer: bool) -> Self {
        Self {
            answer,
            asked: Arc::default(),
        }
    }
    fn asked(&self) -> Vec<PathBuf> {
        self.asked.lock().expect("asked").clone()
    }
}

impl ModelsDirProbe for FakeProbe {
    fn probe(&self, folder: &Path) -> Result<(), Refusal> {
        self.asked.lock().expect("asked").push(folder.to_path_buf());
        if self.answer {
            return Ok(());
        }
        Err(Refusal {
            key: "node-models-dir-no-access",
            values: vec![folder.display().to_string(), "private-ai".into()],
        })
    }
}

/// The action record's sink: the lines in order.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl ActionLog for Log {
    fn record(&self, line: &str) {
        self.0.lock().expect("log").push(line.to_string());
    }
}

/// A download child that writes a partial under the folder it was started in,
/// then stops when cancelled (the job ends `Cancelled`).
#[derive(Default)]
struct StoppingChild;

impl DownloadChild for StoppingChild {
    fn run(
        &self,
        _request: &DownloadRequest,
        models_dir: &Path,
        cancel: &AtomicBool,
        _progress: &mut dyn FnMut(&Progress),
    ) -> Result<ChildResult, HfError> {
        let partial = models_dir.join(PARTIALS_DIR).join("ns6a.gguf.partial");
        std::fs::create_dir_all(partial.parent().expect("parent")).expect("staging");
        std::fs::write(&partial, "abc").expect("partial");
        let started = Instant::now();
        while !cancel.load(Ordering::SeqCst) && started.elapsed() < BOUND {
            std::thread::sleep(Duration::from_millis(5));
        }
        Err(HfError::Cancelled)
    }
}

fn base(probe: FakeProbe, log: Log) -> Mgr {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_models_dir_probe(probe)
    .with_log(log)
}

fn caller() -> Caller {
    Caller(DESKTOP.into())
}

/// The data root of one phase and the user's folders, both kept alive by the
/// phase.
struct Fixture {
    _data: tempfile::TempDir,
    work: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let data = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(data.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    std::fs::create_dir_all(crate::paths::engine_config_dir()).expect("engine config dir");
    std::fs::write(crate::paths::engine_config_dir().join("models.ini"), "")
        .expect("an empty pool");
    Fixture {
        _data: data,
        work: tempfile::tempdir().expect("tempdir"),
    }
}

impl Fixture {
    /// A folder of the user's, created, named `name` under the work tree.
    fn folder(&self, name: &str) -> PathBuf {
        let path = self.work.path().join(name);
        std::fs::create_dir_all(&path).expect("a folder");
        path
    }
}

fn manager_ini() -> PathBuf {
    crate::paths::manager_ini()
}

fn seed_manager_ini(text: &str) {
    std::fs::write(manager_ini(), text).expect("seed manager.ini");
}

fn read_manager_ini() -> String {
    std::fs::read_to_string(manager_ini()).expect("manager.ini")
}

/// The `node.models-dir` save as the desktop caller makes it.
fn save(m: &Mgr, value: &str, expected: &str) -> Result<(), ManagerError> {
    m.set_node_setting(&caller(), "node.models-dir", value, expected)
}

fn is_refused_with(answer: &Result<(), ManagerError>, key: &str) -> bool {
    matches!(answer, Err(ManagerError::Invalid(r)) if r.key == key)
}

/// The request a download job is started with.
fn request() -> DownloadRequest {
    DownloadRequest {
        repo: "ggml-org/Qwen4-35B-A3B-GGUF".into(),
        file: "Qwen4-35B-A3B-Q8_0.gguf".into(),
        sidecars: Vec::new(),
        name: "qwen4".into(),
    }
}

/// Polls `cond` until it holds, failing at the bound.
fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
    let started = Instant::now();
    while !cond() {
        assert!(
            started.elapsed() < BOUND,
            "NS6a: timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

// ── The checks, in order, before any probe ──────────────────────────────────

/// 1a: a relative path is refused `node-models-dir-refused`, with no probe call
/// and nothing written.
pub(crate) fn ns6a_1a_a_relative_path_is_refused_with_no_probe_call_phase() {
    let _fx = fixture();
    let probe = FakeProbe::answering(true);
    let m = base(probe.clone(), Log::default());
    let answer = save(&m, "models/relative", "");
    assert!(
        is_refused_with(&answer, "node-models-dir-refused"),
        "NS6a 1a: a relative path is refused, got {answer:?}"
    );
    assert!(probe.asked().is_empty(), "NS6a 1a: no probe call");
    assert!(!manager_ini().exists(), "NS6a 1a: nothing written");
}

/// 1b: a value with a `;` or a `#` is refused `node-models-dir-refused`, with no
/// probe call and nothing written.
pub(crate) fn ns6a_1b_a_semicolon_or_hash_is_refused_with_no_probe_call_phase() {
    let fx = fixture();
    let folder = fx.folder("semi").display().to_string();
    let probe = FakeProbe::answering(true);
    let m = base(probe.clone(), Log::default());
    for value in [format!("{folder};x"), format!("{folder}#x")] {
        let answer = save(&m, &value, "");
        assert!(
            is_refused_with(&answer, "node-models-dir-refused"),
            "NS6a 1b: {value:?} is refused, got {answer:?}"
        );
    }
    assert!(probe.asked().is_empty(), "NS6a 1b: no probe call");
    assert!(!manager_ini().exists(), "NS6a 1b: nothing written");
}

/// 1c: a missing folder, and a regular file, are refused `node-models-dir-missing`,
/// with no probe call and nothing written.
pub(crate) fn ns6a_1c_a_missing_folder_or_a_file_is_refused_with_no_probe_call_phase() {
    let fx = fixture();
    let missing = fx.work.path().join("not-there").display().to_string();
    let file = fx.work.path().join("a-file.txt");
    std::fs::write(&file, "x").expect("a file");
    let probe = FakeProbe::answering(true);
    let m = base(probe.clone(), Log::default());
    for value in [missing, file.display().to_string()] {
        let answer = save(&m, &value, "");
        assert!(
            is_refused_with(&answer, "node-models-dir-missing"),
            "NS6a 1c: {value:?} is not a folder, got {answer:?}"
        );
    }
    assert!(probe.asked().is_empty(), "NS6a 1c: no probe call");
    assert!(!manager_ini().exists(), "NS6a 1c: nothing written");
}

// ── The probe ───────────────────────────────────────────────────────────────

/// 2: a folder the probe refuses is `node-models-dir-no-access`, the probe is
/// asked that folder once, and nothing is written.
pub(crate) fn ns6a_2_a_failing_probe_is_no_access_and_nothing_is_written_phase() {
    let fx = fixture();
    let folder = fx.folder("locked");
    let probe = FakeProbe::answering(false);
    let m = base(probe.clone(), Log::default());
    let answer = save(&m, &folder.display().to_string(), "");
    assert!(
        is_refused_with(&answer, "node-models-dir-no-access"),
        "NS6a 2: a refused probe is node-models-dir-no-access, got {answer:?}"
    );
    assert_eq!(
        probe.asked(),
        vec![folder],
        "NS6a 2: the probe is asked the folder once"
    );
    assert!(!manager_ini().exists(), "NS6a 2: nothing written");
}

/// The real probe: passes on a folder this account can write, fails on one it
/// cannot (mode 0555). No data root: a plain test. Skipped when the test runs
/// as root, which writes into any folder.
#[cfg(unix)]
#[test]
fn ns6a_10_the_real_probe_passes_on_a_writable_folder_and_fails_on_a_read_only_one() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let writable = dir.path().join("writable");
    std::fs::create_dir(&writable).expect("a folder");
    assert!(
        probe_folder(&writable),
        "NS6a 10: the probe passes on a folder this account writes"
    );
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).expect("a folder");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555))
        .expect("read-only mode");
    if std::fs::File::create(locked.join("root-probe")).is_ok() {
        eprintln!("NS6a 10: skipped, the test runs as root");
    } else {
        assert!(
            !probe_folder(&locked),
            "NS6a 10: the probe fails on a read-only folder"
        );
    }
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755))
        .expect("restore the mode");
}

/// 10b: the real probe leaves no probe file behind: after a pass, the folder
/// holds no entry at all (the `.pai-probe-*` file is removed).
#[cfg(unix)]
#[test]
fn ns6a_10b_the_real_probe_leaves_no_probe_file_behind() {
    let dir = tempfile::tempdir().expect("tempdir");
    let writable = dir.path().join("writable");
    std::fs::create_dir(&writable).expect("a folder");
    assert!(probe_folder(&writable), "NS6a 10b: the probe passes");
    let names: Vec<String> = std::fs::read_dir(&writable)
        .expect("NS6a 10b: the folder lists")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.is_empty(),
        "NS6a 10b: the probe file is removed, names left: {names:?}"
    );
}

/// The production probe's text: the child is spawned with the privilege drop in
/// `pre_exec` (groups first, `setuid` last), the environment cleared, and a root
/// account refused (CM3 pattern). Read as text: the spawn needs root to run.
#[cfg(unix)]
fn probe_text() -> &'static str {
    include_str!("../manager/models_dir_probe.rs")
}

/// 12: the probe child is spawned as the instance account: `pre_exec` makes
/// `setgroups`, `setgid` and `setuid` in that order, the environment is cleared,
/// and a uid-0 account is never run.
#[cfg(unix)]
#[test]
fn ns6a_12_the_probe_child_drops_privileges_in_pre_exec_with_a_cleared_environment() {
    let text = probe_text();
    let steps = [
        "cmd.pre_exec(",
        "setgroups(&groups)",
        "setgid(gid)",
        "setuid(uid)",
    ];
    let mut last = 0;
    for step in steps {
        let at = text
            .find(step)
            .unwrap_or_else(|| panic!("NS6a 12: {step} is in the production probe"));
        assert!(
            at >= last,
            "NS6a 12: {step} comes after the step before it (groups first, setuid last)"
        );
        last = at;
    }
    assert!(
        text.contains(".env_clear()"),
        "NS6a 12: the environment is cleared"
    );
    assert!(
        text.contains(".filter(|user| user.uid.as_raw() != 0)"),
        "NS6a 12: a uid-0 account is refused, never run"
    );
}

/// 12b: the probe file is made `O_CREAT|O_EXCL|O_NOFOLLOW`, and the child is
/// bounded at 5 s and killed past it.
#[cfg(unix)]
#[test]
fn ns6a_12b_the_probe_file_is_nofollow_and_the_child_is_bounded_at_five_seconds_then_killed() {
    let text = probe_text();
    assert!(text.contains("create_new(true)"), "NS6a 12b: O_EXCL");
    assert!(
        text.contains("custom_flags(OFlag::O_NOFOLLOW"),
        "NS6a 12b: the probe file is opened with O_NOFOLLOW (the code form, not a doc comment)"
    );
    let bound = text
        .lines()
        .find(|l| l.contains("const PROBE_BOUND"))
        .expect("NS6a 12b: the probe has its bound");
    assert!(
        bound.contains("from_secs(5)"),
        "NS6a 12b: the bound is 5 s: {bound}"
    );
    assert!(
        text.contains("elapsed() < PROBE_BOUND"),
        "NS6a 12b: the wait loop stops at PROBE_BOUND (the code form, not a doc comment)"
    );
    assert!(
        text.contains("child.kill()"),
        "NS6a 12b: past the bound the child is killed"
    );
}

/// 12c: no unbounded `wait()` on the probe child after the kill. A child stuck
/// on a hung mount can sit in uninterruptible sleep, so a bare `wait()` after
/// `kill()` would hold the writing and jobs locks forever. Pinned by text: the
/// wait loop is inline in `probe`, and a stand-in child (`sleep`) dies at once,
/// so a runtime test could not tell a bounded wait from a bare one.
/// Red now: `let _ = child.wait();` after `child.kill()`.
#[cfg(unix)]
#[test]
fn ns6a_12c_the_probe_child_is_not_waited_on_without_a_bound_after_the_kill() {
    let text = probe_text();
    assert!(
        !text.contains("child.wait()"),
        "NS6a 12c: a bare child.wait() after child.kill() is unbounded: bound the wait (try_wait) or do not wait"
    );
    let kill = text
        .find("child.kill()")
        .expect("NS6a 12c: the child is killed past the bound");
    assert!(
        text[kill..].contains("child.try_wait()"),
        "NS6a 12c: after child.kill() the child is reaped only through a bounded child.try_wait()"
    );
}

/// 17: a write-only folder (mode 0333) fails the real probe: the listing is
/// required, so a folder the account can write but not list is refused. Skipped
/// as root, which lists any folder.
#[cfg(unix)]
#[test]
fn ns6a_17_a_write_only_folder_fails_the_real_probe() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = dir.path().join("write-only");
    std::fs::create_dir(&folder).expect("a folder");
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o333))
        .expect("write-only mode");
    if std::fs::read_dir(&folder).is_ok() {
        eprintln!("NS6a 17: skipped, the test lists the folder (root)");
    } else {
        assert!(
            !probe_folder(&folder),
            "NS6a 17: a folder that cannot be listed fails the probe"
        );
    }
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755))
        .expect("restore the mode");
}

// ── A running job ──────────────────────────────────────────────────────────

/// 3: a save while a download job runs is `node-models-dir-busy`, and nothing is
/// written.
#[cfg(not(windows))]
pub(crate) fn ns6a_3_a_running_download_is_busy_and_nothing_is_written_phase() {
    let fx = fixture();
    let current = fx.folder("current");
    seed_manager_ini(&format!("[Node]\nModelsDir = {}\n", current.display()));
    let before = read_manager_ini();
    let m = Arc::new(
        base(FakeProbe::answering(true), Log::default()).with_download_child(StoppingChild),
    );
    let job = m
        .start_download(&caller(), request())
        .expect("NS6a 3: a job starts");
    let other = fx.folder("other");
    let answer = save(
        &m,
        &other.display().to_string(),
        &current.display().to_string(),
    );
    assert!(
        is_refused_with(&answer, "node-models-dir-busy"),
        "NS6a 3: a running job is node-models-dir-busy, got {answer:?}"
    );
    assert_eq!(read_manager_ini(), before, "NS6a 3: nothing written");
    m.cancel_download(&caller(), &job)
        .expect("NS6a 3: the job stops");
}

// ── The stale value and the write ───────────────────────────────────────────

/// 4: an `expected` that is not the file's own line is `Changed`, nothing written.
pub(crate) fn ns6a_4_a_stale_expected_is_changed_and_nothing_is_written_phase() {
    let fx = fixture();
    let current = fx.folder("current");
    let text = format!("[Node]\nModelsDir = {}\n", current.display());
    seed_manager_ini(&text);
    let other = fx.folder("other");
    let m = base(FakeProbe::answering(true), Log::default());
    let answer = save(&m, &other.display().to_string(), "/a/stale/folder");
    assert!(
        matches!(answer, Err(ManagerError::Changed)),
        "NS6a 4: a stale expected is Changed, got {answer:?}"
    );
    assert_eq!(read_manager_ini(), text, "NS6a 4: nothing written");
}

/// 5: a good value is one `ModelsDir` line, the file's other lines kept; at once
/// `ModelsDir()` answers it and the models listing holds a `.gguf` placed in it;
/// the service seam gets no call.
pub(crate) fn ns6a_5_a_good_value_is_written_as_one_line_and_takes_effect_at_once_phase() {
    let fx = fixture();
    seed_manager_ini("[Node]\nEnginePorts = 23700-23710\n");
    let folder = fx.folder("good");
    std::fs::write(folder.join("ns6a-model.gguf"), "gguf").expect("a model file");
    let probe = FakeProbe::answering(true);
    let m = base(probe.clone(), Log::default());
    let answer = save(&m, &folder.display().to_string(), "");
    assert!(answer.is_ok(), "NS6a 5: a good value is saved: {answer:?}");
    let text = read_manager_ini();
    let lines = text
        .lines()
        .filter(|l| l.trim_start().starts_with("ModelsDir"))
        .count();
    assert_eq!(lines, 1, "NS6a 5: one ModelsDir line: {text}");
    let keys = pai_core::ini::section_keys(&text, "Node");
    assert!(
        keys.contains(&("ModelsDir".into(), folder.display().to_string())),
        "NS6a 5: the folder is written: {text}"
    );
    assert!(
        keys.contains(&("EnginePorts".into(), "23700-23710".into())),
        "NS6a 5: the other line is kept: {text}"
    );
    assert_eq!(
        probe.asked(),
        vec![folder.clone()],
        "NS6a 5: the probe is asked the folder"
    );
    assert_eq!(
        m.models_dir(),
        folder.display().to_string(),
        "NS6a 5: ModelsDir() answers the new folder at once"
    );
    let listing = m
        .model_files(&caller().as_requester())
        .expect("NS6a 5: the models listing answers");
    assert!(
        listing
            .files
            .iter()
            .any(|f| f.path.ends_with("ns6a-model.gguf")),
        "NS6a 5: the listing holds the model in the new folder: {:?}",
        listing.files
    );
    assert!(
        m.service().calls.lock().expect("calls").is_empty(),
        "NS6a 5: the service seam gets no call"
    );
}

/// 6: an empty value removes the line with no probe call, and `ModelsDir()`
/// answers the default folder.
pub(crate) fn ns6a_6_an_empty_value_removes_the_line_with_no_probe_and_the_default_applies_phase() {
    let fx = fixture();
    let folder = fx.folder("was-set");
    seed_manager_ini(&format!(
        "[Node]\nModelsDir = {}\nEnginePorts = 23700-23710\n",
        folder.display()
    ));
    let probe = FakeProbe::answering(false);
    let m = base(probe.clone(), Log::default());
    let answer = save(&m, "", &folder.display().to_string());
    assert!(
        answer.is_ok(),
        "NS6a 6: the empty value is saved: {answer:?}"
    );
    assert!(probe.asked().is_empty(), "NS6a 6: no probe call");
    let keys = pai_core::ini::section_keys(&read_manager_ini(), "Node");
    assert!(
        !keys.iter().any(|(k, _)| k == "ModelsDir"),
        "NS6a 6: the ModelsDir line is removed: {keys:?}"
    );
    assert!(
        keys.contains(&("EnginePorts".into(), "23700-23710".into())),
        "NS6a 6: the other line is kept: {keys:?}"
    );
    assert_eq!(
        m.models_dir(),
        crate::paths::default_models_dir().display().to_string(),
        "NS6a 6: the default folder applies"
    );
}

/// 7: a symlink to a folder is stored as typed, not canonicalized (the link's
/// own path is what `ModelsDir()` answers).
#[cfg(unix)]
pub(crate) fn ns6a_7_a_symlink_to_a_folder_is_stored_as_typed_phase() {
    let fx = fixture();
    let real = fx.folder("real");
    let link = fx.work.path().join("link");
    std::os::unix::fs::symlink(&real, &link).expect("a symlink");
    let m = base(FakeProbe::answering(true), Log::default());
    let typed = link.display().to_string();
    let answer = save(&m, &typed, "");
    assert!(
        answer.is_ok(),
        "NS6a 7: a link to a folder is saved: {answer:?}"
    );
    let keys = pai_core::ini::section_keys(&read_manager_ini(), "Node");
    assert!(
        keys.contains(&("ModelsDir".into(), typed.clone())),
        "NS6a 7: the link is stored as typed: {keys:?}"
    );
    assert_eq!(
        m.models_dir(),
        typed,
        "NS6a 7: ModelsDir() answers the link"
    );
}

// ── The job's folder ─────────────────────────────────────────────────────────

/// 8: a job that stopped in the folder it started in is discarded from THAT
/// folder after the setting changed; the new folder's staging is untouched.
#[cfg(not(windows))]
pub(crate) fn ns6a_8_a_download_is_discarded_from_its_own_folder_after_the_setting_changed_phase() {
    let fx = fixture();
    let old = fx.folder("old");
    seed_manager_ini(&format!("[Node]\nModelsDir = {}\n", old.display()));
    let m = Arc::new(
        base(FakeProbe::answering(true), Log::default()).with_download_child(StoppingChild),
    );
    let job = m
        .start_download(&caller(), request())
        .expect("NS6a 8: a job starts");
    let old_partial = old.join(PARTIALS_DIR).join("ns6a.gguf.partial");
    wait_until("the partial in the old folder", || old_partial.is_file());
    m.cancel_download(&caller(), &job)
        .expect("NS6a 8: the job is cancelled");
    wait_until("the job stopped", || {
        m.downloads(&caller())
            .expect("NS6a 8: the list answers")
            .iter()
            .any(|r| r.job == job && r.state == JobState::Cancelled)
    });
    let new = fx.folder("new");
    let sentinel = new.join(PARTIALS_DIR).join("keep.partial");
    std::fs::create_dir_all(sentinel.parent().expect("parent")).expect("staging");
    std::fs::write(&sentinel, "keep").expect("sentinel");
    let changed = save(&m, &new.display().to_string(), &old.display().to_string());
    assert!(changed.is_ok(), "NS6a 8: the setting changes: {changed:?}");
    m.discard_download(&caller(), &job)
        .expect("NS6a 8: the stopped job is discarded");
    assert!(
        !old_partial.exists(),
        "NS6a 8: the discard drops the partial of the folder the job started in"
    );
    assert!(
        sentinel.is_file(),
        "NS6a 8: the new folder's staging is untouched"
    );
}

// ── The action record ────────────────────────────────────────────────────────

/// 9: every call, done or refused, writes one action line for `node.models-dir`.
pub(crate) fn ns6a_9_every_call_writes_one_action_line_phase() {
    let fx = fixture();
    let log = Log::default();
    let m = base(FakeProbe::answering(true), log.clone());
    let good = fx.folder("logged");
    let other = fx.folder("other");
    let _refused = save(&m, "models/relative", "");
    let _saved = save(&m, &good.display().to_string(), "");
    let _changed = save(&m, &other.display().to_string(), "/a/stale/folder");
    let lines = log.0.lock().expect("log").clone();
    let mine: Vec<&String> = lines
        .iter()
        .filter(|l| l.contains("node.models-dir"))
        .collect();
    assert_eq!(mine.len(), 3, "NS6a 9: one action line per call: {lines:?}");
    assert!(
        mine.iter()
            .all(|l| l.contains("action=\"set_node_setting\"")),
        "NS6a 9: each line is the set_node_setting action: {mine:?}"
    );
}

// ── The order of the checks (the design: empty, checks, busy, probe, expected) ─

/// 13: an empty value with a stale `expected` is `Changed`: `expected` is judged
/// before the line is removed, nothing is written, and no probe runs.
pub(crate) fn ns6a_13_an_empty_value_with_a_stale_expected_is_changed_and_the_file_is_intact_phase()
{
    let fx = fixture();
    let current = fx.folder("current");
    let text = format!("[Node]\nModelsDir = {}\n", current.display());
    seed_manager_ini(&text);
    let probe = FakeProbe::answering(true);
    let m = base(probe.clone(), Log::default());
    let answer = save(&m, "", "/a/stale/folder");
    assert!(
        matches!(answer, Err(ManagerError::Changed)),
        "NS6a 13: an empty value with a stale expected is Changed, got {answer:?}"
    );
    assert_eq!(read_manager_ini(), text, "NS6a 13: the file is intact");
    assert!(probe.asked().is_empty(), "NS6a 13: no probe call");
}

/// 14: a save while a download runs is busy before the probe: the probe is not
/// asked, and nothing is written.
#[cfg(not(windows))]
pub(crate) fn ns6a_14_a_busy_save_is_refused_before_the_probe_is_asked_phase() {
    let fx = fixture();
    let current = fx.folder("current");
    seed_manager_ini(&format!("[Node]\nModelsDir = {}\n", current.display()));
    let before = read_manager_ini();
    let probe = FakeProbe::answering(true);
    let m = Arc::new(base(probe.clone(), Log::default()).with_download_child(StoppingChild));
    let job = m
        .start_download(&caller(), request())
        .expect("NS6a 14: a job starts");
    let asked_before = probe.asked().len();
    let other = fx.folder("other");
    let answer = save(
        &m,
        &other.display().to_string(),
        &current.display().to_string(),
    );
    assert!(
        is_refused_with(&answer, "node-models-dir-busy"),
        "NS6a 14: a running job is node-models-dir-busy, got {answer:?}"
    );
    assert_eq!(
        probe.asked().len(),
        asked_before,
        "NS6a 14: the probe is not asked while a job runs"
    );
    assert_eq!(read_manager_ini(), before, "NS6a 14: nothing written");
    m.cancel_download(&caller(), &job)
        .expect("NS6a 14: the job stops");
}

/// 15: a stale `expected` is judged after the probe (the design's order): the
/// probe is asked the folder once, then the answer is `Changed`.
pub(crate) fn ns6a_15_a_stale_expected_is_judged_after_the_probe_phase() {
    let fx = fixture();
    let current = fx.folder("current");
    let text = format!("[Node]\nModelsDir = {}\n", current.display());
    seed_manager_ini(&text);
    let other = fx.folder("other");
    let probe = FakeProbe::answering(true);
    let m = base(probe.clone(), Log::default());
    let answer = save(&m, &other.display().to_string(), "/a/stale/folder");
    assert!(
        matches!(answer, Err(ManagerError::Changed)),
        "NS6a 15: a stale expected is Changed, got {answer:?}"
    );
    assert_eq!(
        probe.asked(),
        vec![other],
        "NS6a 15: the probe is asked the folder before expected is judged"
    );
    assert_eq!(read_manager_ini(), text, "NS6a 15: nothing written");
}

/// 16: an empty value is allowed while a download runs: the line is removed, and
/// the running job keeps the folder it started in.
#[cfg(not(windows))]
pub(crate) fn ns6a_16_an_empty_value_is_allowed_while_a_download_runs_phase() {
    let fx = fixture();
    let current = fx.folder("current");
    seed_manager_ini(&format!(
        "[Node]\nModelsDir = {}\nEnginePorts = 23700-23710\n",
        current.display()
    ));
    let probe = FakeProbe::answering(false);
    let m = Arc::new(base(probe.clone(), Log::default()).with_download_child(StoppingChild));
    let job = m
        .start_download(&caller(), request())
        .expect("NS6a 16: a job starts");
    let answer = save(&m, "", &current.display().to_string());
    assert!(
        answer.is_ok(),
        "NS6a 16: an empty value is saved while a job runs: {answer:?}"
    );
    let keys = pai_core::ini::section_keys(&read_manager_ini(), "Node");
    assert!(
        !keys.iter().any(|(k, _)| k == "ModelsDir"),
        "NS6a 16: the ModelsDir line is removed: {keys:?}"
    );
    assert!(probe.asked().is_empty(), "NS6a 16: no probe call");
    m.cancel_download(&caller(), &job)
        .expect("NS6a 16: the job stops");
}

// ── NS6w-2: the probe's refusal, and Windows ────────────────────────────────

/// A probe that refuses as the Windows checks do.
struct LinkProbe;

impl LinkProbe {
    fn refusal() -> Refusal {
        Refusal {
            key: "node-models-dir-link",
            values: vec![r"D:\link".into(), r"E:\real".into()],
        }
    }
}

impl ModelsDirProbe for LinkProbe {
    fn probe(&self, _folder: &Path) -> Result<(), Refusal> {
        Err(Self::refusal())
    }
}

/// NS6w-2: whatever the probe refuses with is the save's answer, key and values,
/// and `manager.ini` keeps its bytes.
pub(crate) fn ns6w2_the_probes_refusal_is_the_saves_answer_phase() {
    let fx = fixture();
    let text = "[Node]\n; kept\nEnginePorts = 23700-23710\n";
    seed_manager_ini(text);
    let folder = fx.folder("refused");
    let m = base(FakeProbe::answering(true), Log::default()).with_models_dir_probe(LinkProbe);
    let answer = save(&m, &folder.display().to_string(), "");
    assert!(
        matches!(&answer, Err(ManagerError::Invalid(r)) if *r == LinkProbe::refusal()),
        "NS6w-2: the probe's refusal is the answer, got {answer:?}"
    );
    assert_eq!(read_manager_ini(), text, "NS6w-2: the bytes are kept");
}

/// NS6w-2: on Windows the save asks the probe, writes the line and takes it away
/// again. Run by the Windows CI only.
#[cfg(windows)]
pub(crate) fn ns6w2_on_windows_the_save_writes_and_the_blank_value_removes_phase() {
    let fx = fixture();
    let folder = fx.folder("windows");
    let typed = folder.display().to_string();
    let probe = FakeProbe::answering(true);
    let m = base(probe.clone(), Log::default());
    let answer = save(&m, &typed, "");
    assert!(answer.is_ok(), "NS6w-2: saved on Windows: {answer:?}");
    assert_eq!(probe.asked(), vec![folder], "NS6w-2: the probe is asked");
    assert_eq!(m.models_dir(), typed, "NS6w-2: the folder applies at once");
    let answer = save(&m, "", &typed);
    assert!(
        answer.is_ok(),
        "NS6w-2: the blank value is saved: {answer:?}"
    );
    assert_eq!(
        m.models_dir(),
        crate::paths::default_models_dir().display().to_string(),
        "NS6w-2: the default applies again"
    );
}
