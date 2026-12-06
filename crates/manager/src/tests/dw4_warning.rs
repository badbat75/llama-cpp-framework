//! DW4 (ARCHITECTURE.md "A download the instance cannot write", slice 4): an
//! instance whose render holds a download source carries a derived `warning`
//! while the write probe refuses the folders that download writes (or cannot
//! answer). The warning is computed at the start render, after each write and
//! in `Start`/`Restart`; `Start` is not refused by it.
//!
//! Every phase runs through `isolated` (the `#[test]`s of `mod.rs`), each in a
//! child of its own over a data root of its own. The transports are pinned
//! beside: the pipe's row in `manager/pipe_tests.rs`, the bus's in
//! `tests/dbus_client.rs`, the pai-core parse in `core/client/pipe_tests.rs`.

use crate::manager::service::fakes::{FakeAuthority, FakeGroup, FakeResolver, FakeService};
use crate::manager::service::{Caller, Manager, INSTANCES_FILE};
use crate::manager::write_probe::WriteProbe;
use pai_core::client::NotConverged;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const POOL: &str = "models.ini";
const PROFILES: &str = "instance-profiles.ini";
const SERVER: &str = "server@5d2e3f40.ini";
/// The instance account the probe runs as on Linux (`accounts.rs`).
const ACCOUNT: &str = "private-ai";
/// The instance profile `lab` runs: its entry lists the model `b2c3d4e5`.
const A1: &str = "[a1b2c3d4]\nServerProfile = 5d2e3f40\n\n[a1b2c3d4/b2c3d4e5]\n";
/// A download source: a repository the engine fills on its first load.
const HF: &str = "hf-repo = a/b:Q4_K_M";

/// What the probe answers, shared so a phase can change it between writes.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Answer {
    Pass,
    /// Refuses, naming the node folder.
    Refuse,
    /// Cannot answer at all (spawn error, timeout, missing account).
    Unknown,
}

/// A probe whose answer a phase moves, counting its calls.
pub(crate) struct Flip {
    answer: Arc<Mutex<Answer>>,
    folder: PathBuf,
    calls: Arc<AtomicUsize>,
}

impl WriteProbe for Flip {
    fn check(&self, _dirs: &[PathBuf]) -> Result<(), Option<PathBuf>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match *self.answer.lock().unwrap_or_else(|e| e.into_inner()) {
            Answer::Pass => Ok(()),
            Answer::Refuse => Err(Some(self.folder.clone())),
            Answer::Unknown => Err(None),
        }
    }
}

/// The handles a phase keeps: the manager, the probe's answer and its calls.
type Booted = (
    Manager<FakeService, FakeAuthority, FakeResolver>,
    Arc<Mutex<Answer>>,
    Arc<AtomicUsize>,
);

/// A redirected tree with the node's model file, the record's one instance
/// `lab` and its server profile. `_dir` keeps the temp dir alive.
pub(crate) struct Tree {
    _dir: tempfile::TempDir,
    pub(crate) sys: PathBuf,
    pub(crate) alpha: String,
}

/// The tree over the pool `pool_text`: the instance `lab` runs `a1b2c3d4`.
pub(crate) fn tree(pool_text: &str) -> Tree {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let alpha = dir.path().join("alpha.gguf");
    std::fs::write(&alpha, "gguf").expect("model file");
    write(&sys, POOL, pool_text);
    write(&sys, PROFILES, A1);
    write(
        &sys,
        INSTANCES_FILE,
        "[lab]\nInstanceProfile = a1b2c3d4\nPort = 8681\n",
    );
    write(
        &sys,
        SERVER,
        "[Server]\nHostname = 127.0.0.1\nPort = 8681\nDevices = CUDA0\n",
    );
    Tree {
        _dir: dir,
        sys,
        alpha: alpha.to_string_lossy().into_owned(),
    }
}

pub(crate) fn write(sys: &Path, name: &str, text: &str) {
    std::fs::write(sys.join(name), text).expect(name);
}

/// The pool `models.ini`: `b2c3d4e5` with the section text `b2`, `d4e5f6a7`
/// with `d4`.
pub(crate) fn pool(b2: &str, d4: &str) -> String {
    format!("[*]\ntop-p = 0.9\n\n[b2c3d4e5]\n{b2}\n[d4e5f6a7]\n{d4}\n")
}

/// The node's folder, the one `Manager::models_dir` names without a `[Node]`.
pub(crate) fn node_folder() -> String {
    crate::paths::default_models_dir().display().to_string()
}

/// The caller of every phase's writes and starts.
pub(crate) fn alice() -> Caller {
    Caller(":1.42".into())
}

/// The manager over the tree, started, with the probe answering `answer`. The
/// counter is reset after the start, so a call counted is a call of the phase's
/// own write or start.
pub(crate) fn boot(answer: Answer) -> Booted {
    let (m, answer, calls) = fresh(answer);
    m.start_up();
    assert!(
        m.render_failures().is_empty(),
        "DW4: the seeded install renders"
    );
    calls.store(0, Ordering::SeqCst);
    (m, answer, calls)
}

/// The manager over the tree, not started, with the probe answering `answer`.
pub(crate) fn fresh(answer: Answer) -> Booted {
    let answer = Arc::new(Mutex::new(answer));
    let calls = Arc::new(AtomicUsize::new(0));
    let probe = Flip {
        answer: answer.clone(),
        folder: PathBuf::from(node_folder()),
        calls: calls.clone(),
    };
    let m = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_write_probe(probe);
    (m, answer, calls)
}

/// The warning of instance `lab`, as its row of `instances()` reads it.
pub(crate) fn warning_of(
    m: &Manager<FakeService, FakeAuthority, FakeResolver>,
) -> Option<NotConverged> {
    m.instances()
        .into_iter()
        .find(|row| row.id == "lab")
        .expect("DW4: the row of lab")
        .warning
}

/// The warning the probe refusing `folder` gives `lab`'s model profile
/// `b2c3d4e5`: `{models-dir-not-writable, [profile, instance, folder, account]}`.
pub(crate) fn expected(folder: &str) -> Option<NotConverged> {
    Some(NotConverged {
        key: "models-dir-not-writable".into(),
        args: vec![
            "b2c3d4e5".into(),
            "lab".into(),
            folder.into(),
            ACCOUNT.into(),
        ],
    })
}

/// The pool `b2c3d4e5` of which `HF` is the download source, `d4e5f6a7` none.
fn hf_pool(temp: &str) -> String {
    pool(&format!("{HF}\ntemp = {temp}"), "temp = 0.5")
}

/// E2E phase: DW4 1 (failure path first). An instance whose render holds
/// `hf-repo`, with the probe refusing the node folder, reads the warning after
/// the start render: the key, the profile, the instance, the folder, the account.
pub(crate) fn dw4_1_refused_download_source_reads_the_warning() {
    let _tree = tree(&hf_pool("0.7"));
    let (m, _answer, _calls) = boot(Answer::Refuse);
    assert_eq!(
        warning_of(&m),
        expected(&node_folder()),
        "DW4 1: a refused download source is the instance's warning"
    );
}

/// E2E phase: DW4 2. A probe that cannot answer at all reads the same warning,
/// on the node's folder (fail closed, as the write's refusal does).
pub(crate) fn dw4_2_unanswerable_probe_reads_the_warning_on_node_folder() {
    let _tree = tree(&hf_pool("0.7"));
    let (m, _answer, _calls) = boot(Answer::Unknown);
    assert_eq!(
        warning_of(&m),
        expected(&node_folder()),
        "DW4 2: a probe that cannot answer warns, on the node folder"
    );
}

/// E2E phase: DW4 3. An instance whose render holds no download source reads no
/// warning, and the probe is never asked about it, even one that refuses every
/// folder.
pub(crate) fn dw4_3_instance_without_download_source_reads_none() {
    let t = tree(&pool("temp = 0.7", "temp = 0.5"));
    write(
        &t.sys,
        POOL,
        &pool(&format!("model = {}\ntemp = 0.7", t.alpha), "temp = 0.5"),
    );
    let (m, _answer, calls) = boot(Answer::Refuse);
    assert_eq!(
        warning_of(&m),
        None,
        "DW4 3: an instance with no download source has no warning"
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "DW4 3: no probe was asked about a render with no download source"
    );
}

/// E2E phase: DW4 4. A write that touches no download source, made after the
/// probe has started to pass, recomputes the warning: the probe that passes
/// clears it. (The probe is asked by the write that adds a source only; a
/// recompute after any write is what this pins.)
pub(crate) fn dw4_4_write_after_probe_passes_clears_the_warning() {
    let _tree = tree(&hf_pool("0.7"));
    let (m, answer, _calls) = boot(Answer::Refuse);
    assert_eq!(
        warning_of(&m),
        expected(&node_folder()),
        "DW4 4: the warning stands while the probe refuses"
    );
    *answer.lock().unwrap_or_else(|e| e.into_inner()) = Answer::Pass;
    let saved = m.write_file(&alice(), POOL, &hf_pool("0.8"), false);
    assert!(saved.is_ok(), "DW4 4: the save lands: {saved:?}");
    assert_eq!(
        warning_of(&m),
        None,
        "DW4 4: the write after the probe passes recomputes the warning away"
    );
}

/// E2E phase: DW4 5. `Start` is not refused while the warning stands: the start
/// reaches the service control.
pub(crate) fn dw4_5_start_is_not_refused_by_the_warning() {
    let _tree = tree(&hf_pool("0.7"));
    let (m, _answer, _calls) = boot(Answer::Refuse);
    let started = m.start(&alice(), "lab");
    assert!(
        started.is_ok(),
        "DW4 5: a start is not refused by a standing warning: {started:?}"
    );
    assert!(
        m.service()
            .calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|call| matches!(call, crate::manager::service::fakes::Call::Start(id) if id == "lab")),
        "DW4 5: the start reached the service control"
    );
}

/// E2E phase: DW4 6. `Start` recomputes the warning: a probe that passes by the
/// start clears it.
pub(crate) fn dw4_6_start_after_probe_passes_clears_the_warning() {
    let _tree = tree(&hf_pool("0.7"));
    let (m, answer, _calls) = boot(Answer::Refuse);
    assert_eq!(
        warning_of(&m),
        expected(&node_folder()),
        "DW4 6: the warning stands while the probe refuses"
    );
    *answer.lock().unwrap_or_else(|e| e.into_inner()) = Answer::Pass;
    let started = m.start(&alice(), "lab");
    assert!(started.is_ok(), "DW4 6: the start lands: {started:?}");
    assert_eq!(
        warning_of(&m),
        None,
        "DW4 6: the start recomputes the warning away once the probe passes"
    );
}

/// E2E phase: DW4b 1 (failure path first). `Restart` is not refused by a
/// standing warning: the restart reaches the service control, with the probe
/// still refusing.
pub(crate) fn dw4b_1_restart_is_not_refused_by_the_warning() {
    let _tree = tree(&hf_pool("0.7"));
    let (m, _answer, _calls) = boot(Answer::Refuse);
    assert_eq!(
        warning_of(&m),
        expected(&node_folder()),
        "DW4b 1: the warning stands while the probe refuses"
    );
    let restarted = m.restart(&alice(), "lab");
    assert!(
        restarted.is_ok(),
        "DW4b 1: a restart is not refused by a standing warning: {restarted:?}"
    );
    assert!(
        m.service()
            .calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|call| matches!(call, crate::manager::service::fakes::Call::Restart(id) if id == "lab")),
        "DW4b 1: the restart reached the service control"
    );
}

/// E2E phase: DW4b 2. `Restart` clears a standing warning once the probe
/// passes: the restart recomputes the instance's warning.
pub(crate) fn dw4b_2_restart_clears_the_warning_once_the_probe_passes() {
    let _tree = tree(&hf_pool("0.7"));
    let (m, answer, _calls) = boot(Answer::Refuse);
    assert_eq!(
        warning_of(&m),
        expected(&node_folder()),
        "DW4b 2: the warning stands while the probe refuses"
    );
    *answer.lock().unwrap_or_else(|e| e.into_inner()) = Answer::Pass;
    let restarted = m.restart(&alice(), "lab");
    assert!(
        restarted.is_ok(),
        "DW4b 2: the restart lands: {restarted:?}"
    );
    assert_eq!(
        warning_of(&m),
        None,
        "DW4b 2: the restart recomputes the warning away once the probe passes"
    );
}

/// E2E phase: DW4b 3. A write that leaves the instance's pair standing (its
/// render does not change) keeps the warning and asks the probe nothing.
pub(crate) fn dw4b_3_write_leaving_the_pair_standing_asks_no_probe() {
    let _tree = tree(&hf_pool("0.7"));
    let (m, _answer, calls) = boot(Answer::Refuse);
    let before = calls.load(Ordering::SeqCst);
    // Only the section of `d4e5f6a7`, which lab does not run, changes.
    let d4 = format!("model = {}\ntemp = 0.6", _tree.alpha);
    let saved = m.write_file(
        &alice(),
        POOL,
        &pool(&format!("{HF}\ntemp = 0.7"), &d4),
        false,
    );
    assert!(saved.is_ok(), "DW4b 3: the save lands: {saved:?}");
    assert_eq!(
        calls.load(Ordering::SeqCst),
        before,
        "DW4b 3: a write that leaves lab's pair standing asks the probe nothing"
    );
    assert_eq!(
        warning_of(&m),
        expected(&node_folder()),
        "DW4b 3: the warning of lab stands through that write"
    );
}

/// E2E phase: DW4b 4. A write that removes the download source from the
/// profile (drops `hf-repo`) drops the warning.
pub(crate) fn dw4b_4_removing_the_download_source_drops_the_warning() {
    let _tree = tree(&hf_pool("0.7"));
    let (m, _answer, _calls) = boot(Answer::Refuse);
    assert_eq!(
        warning_of(&m),
        expected(&node_folder()),
        "DW4b 4: the warning stands while the source is in the render"
    );
    let saved = m.write_file(
        &alice(),
        POOL,
        &pool(
            &format!("model = {}\ntemp = 0.7", _tree.alpha),
            &format!("model = {}\ntemp = 0.5", _tree.alpha),
        ),
        false,
    );
    assert!(saved.is_ok(), "DW4b 4: the save lands: {saved:?}");
    assert_eq!(
        warning_of(&m),
        None,
        "DW4b 4: a render with no download source has no warning"
    );
}

/// E2E phase: DW4b 5. The manager's start does not ask the probe: `start_up`
/// returns with the warnings unfilled, the probe asked nothing.
pub(crate) fn dw4b_5_start_up_asks_the_probe_nothing() {
    let _tree = tree(&hf_pool("0.7"));
    let (m, _answer, calls) = fresh(Answer::Refuse);
    m.start_up();
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "DW4b 5: start_up does not ask the probe (the warnings are filled after the name is owned)"
    );
    assert_eq!(
        warning_of(&m),
        None,
        "DW4b 5: start_up leaves the warnings unfilled"
    );
}

/// E2E phase: DW4b 6. The step that runs after the name is owned fills the
/// warnings of the instances whose render holds a download source.
pub(crate) fn dw4b_6_warning_step_fills_the_warnings_after_start() {
    let _tree = tree(&hf_pool("0.7"));
    let (m, _answer, _calls) = fresh(Answer::Refuse);
    m.start_up();
    m.refresh_warnings();
    assert_eq!(
        warning_of(&m),
        expected(&node_folder()),
        "DW4b 6: the step after the start fills lab's warning"
    );
}
