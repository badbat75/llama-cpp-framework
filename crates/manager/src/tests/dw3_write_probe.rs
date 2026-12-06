//! DW3 (ARCHITECTURE.md "A download the instance cannot write", slice 3): a
//! write that ADDS a download source to an instance's render is refused
//! `models-dir-not-writable` when the write probe refuses the folders that
//! download writes, and nothing is written. The writes are a model profile save
//! (`models.ini`), an instance profile's entry add and an instance's profile
//! switch. A write that adds no source never asks the probe.
//!
//! Every phase runs through `isolated` (the `#[test]`s of `mod.rs`), each in a
//! child of its own over a data root of its own.

use crate::manager::service::fakes::{FakeAuthority, FakeGroup, FakeResolver, FakeService};
use crate::manager::service::{Caller, Manager, ManagerError, INSTANCES_FILE};
use crate::manager::write_probe::WriteProbe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const POOL: &str = "models.ini";
const OFF_POOL: &str = "models.ini.disabled";
const PROFILES: &str = "instance-profiles.ini";
const RENDER: &str = "models@lab.ini";
const SERVER: &str = "server@5d2e3f40.ini";
/// The files a refused write must leave byte for byte.
const WATCHED: [&str; 6] = [POOL, OFF_POOL, PROFILES, INSTANCES_FILE, RENDER, SERVER];
/// The account the probe runs as on Linux: the instance account (`accounts.rs`).
const ACCOUNT: &str = "private-ai";
/// The instance profile `lab` runs: its entry lists the model `b2c3d4e5`.
const A1: &str = "[a1b2c3d4]\nServerProfile = 5d2e3f40\n\n[a1b2c3d4/b2c3d4e5]\n";
/// A download source: a repository the engine fills on its first load.
const HF: &str = "hf-repo = a/b:Q4_K_M";

/// What the fake probe answers.
#[derive(Clone, Copy)]
enum Answer {
    Pass,
    /// Refuses, naming the node folder.
    Refuse,
    /// Cannot answer at all (spawn error, timeout, missing account).
    Unknown,
}

/// A probe that counts its calls and answers `answer`.
struct FakeProbe {
    answer: Answer,
    folder: PathBuf,
    calls: Arc<AtomicUsize>,
}

impl WriteProbe for FakeProbe {
    fn check(&self, _dirs: &[PathBuf]) -> Result<(), Option<PathBuf>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match self.answer {
            Answer::Pass => Ok(()),
            Answer::Refuse => Err(Some(self.folder.clone())),
            Answer::Unknown => Err(None),
        }
    }
}

/// A redirected tree with the node's model file, the record's one instance
/// `lab` and its server profile. `_dir` keeps the temp dir alive.
struct Tree {
    _dir: tempfile::TempDir,
    sys: PathBuf,
    alpha: String,
}

fn tree() -> Tree {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let alpha = dir.path().join("alpha.gguf");
    std::fs::write(&alpha, "gguf").expect("model file");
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

fn write(sys: &Path, name: &str, text: &str) {
    std::fs::write(sys.join(name), text).expect(name);
}

fn read(sys: &Path, name: &str) -> String {
    std::fs::read_to_string(sys.join(name)).expect(name)
}

/// The pool `models.ini`: `b2c3d4e5` with the section text `b2`, `d4e5f6a7`
/// with `d4`.
fn pool(b2: &str, d4: &str) -> String {
    format!("[*]\ntop-p = 0.9\n\n[b2c3d4e5]\n{b2}\n[d4e5f6a7]\n{d4}\n")
}

/// The node's folder, the one `Manager::models_dir` names without a `[Node]`.
fn node_folder() -> String {
    crate::paths::default_models_dir().display().to_string()
}

/// The manager over `t`, started, with the probe answering `answer`. The
/// counter is reset after the start, so a call counted is a call of the write
/// the phase makes.
fn boot(
    answer: Answer,
) -> (
    Manager<FakeService, FakeAuthority, FakeResolver>,
    Arc<AtomicUsize>,
) {
    let calls = Arc::new(AtomicUsize::new(0));
    let probe = FakeProbe {
        answer,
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
    m.start_up();
    assert!(
        m.render_failures().is_empty(),
        "DW3: the seeded install renders"
    );
    assert_eq!(m.models_dir(), node_folder(), "DW3: the node folder");
    calls.store(0, Ordering::SeqCst);
    (m, calls)
}

/// The refusal `models-dir-not-writable` with its four values in the strings
/// file's order: the model profile, the instance, the folder, the account.
fn refused<T>(
    answer: &Result<T, ManagerError>,
    profile: &str,
    instance: &str,
    folder: &str,
) -> bool {
    matches!(
        answer,
        Err(ManagerError::Invalid(r))
            if r.key == "models-dir-not-writable"
                && r.values == [profile, instance, folder, ACCOUNT]
    )
}

/// The bytes of every watched file, and the folder's own listing.
#[allow(clippy::type_complexity)]
fn snapshot(sys: &Path) -> (Vec<(String, Option<Vec<u8>>)>, Vec<String>) {
    let files = WATCHED
        .iter()
        .map(|name| (name.to_string(), std::fs::read(sys.join(name)).ok()))
        .collect();
    (files, listing(sys))
}

fn listing(sys: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(sys)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// A refused write left every watched file and the listing as they were.
#[allow(clippy::type_complexity)]
fn kept(sys: &Path, before: &(Vec<(String, Option<Vec<u8>>)>, Vec<String>)) {
    for (name, bytes) in &before.0 {
        let now = std::fs::read(sys.join(name)).ok();
        assert!(&now == bytes, "DW3: the refusal wrote nothing: {name}");
    }
    assert_eq!(listing(sys), before.1, "DW3: the refusal created no file");
}

/// The caller of every phase's writes.
fn alice() -> Caller {
    Caller(":1.42".into())
}

/// E2E phase: DW3 1. A model profile save that adds `hf-repo` to a profile
/// `lab` renders is refused with the four values, and nothing is written. The
/// probe is asked once.
pub(crate) fn dw3_1_save_adding_hf_repo_refused_nothing_written() {
    let t = tree();
    write(
        &t.sys,
        POOL,
        &pool(&format!("model = {}\ntemp = 0.7", t.alpha), "temp = 0.5"),
    );
    write(&t.sys, PROFILES, A1);
    let (m, calls) = boot(Answer::Refuse);
    let before = snapshot(&t.sys);

    let answer = m.write_file(
        &alice(),
        POOL,
        &pool(&format!("{HF}\ntemp = 0.7"), "temp = 0.5"),
        false,
    );
    assert!(
        refused(&answer, "b2c3d4e5", "lab", &node_folder()),
        "DW3 1: a save adding hf-repo is refused models-dir-not-writable with \
         [profile, instance, folder, account]: {answer:?}"
    );
    assert!(
        calls.load(Ordering::SeqCst) >= 1,
        "DW3 1: the probe was asked about the source the save adds"
    );
    kept(&t.sys, &before);
}

/// E2E phase: DW3 2. A save of another profile while the source of `b2c3d4e5`
/// already stands lands: the refusal is for a source the write adds only.
pub(crate) fn dw3_2_save_of_other_profile_with_source_standing_lands() {
    let t = tree();
    let other = |temp: &str| format!("model = {}\ntemp = {temp}", t.alpha);
    write(
        &t.sys,
        POOL,
        &pool(&format!("{HF}\ntemp = 0.7"), &other("0.5")),
    );
    write(&t.sys, PROFILES, A1);
    let (m, _calls) = boot(Answer::Refuse);

    let answer = m.write_file(
        &alice(),
        POOL,
        &pool(&format!("{HF}\ntemp = 0.7"), &other("0.6")),
        false,
    );
    assert!(
        answer.is_ok(),
        "DW3 2: a save of another profile lands while its source stands: {answer:?}"
    );
    assert!(
        read(&t.sys, POOL).contains("temp = 0.6"),
        "DW3 2: the save of the other profile is on disk"
    );
}

/// E2E phase: DW3 3. The save of DW3 1 lands when the probe passes.
pub(crate) fn dw3_3_save_adding_hf_repo_lands_when_probe_passes() {
    let t = tree();
    write(
        &t.sys,
        POOL,
        &pool(&format!("model = {}\ntemp = 0.7", t.alpha), "temp = 0.5"),
    );
    write(&t.sys, PROFILES, A1);
    let (m, _calls) = boot(Answer::Pass);

    let answer = m.write_file(
        &alice(),
        POOL,
        &pool(&format!("{HF}\ntemp = 0.7"), "temp = 0.5"),
        false,
    );
    assert!(answer.is_ok(), "DW3 3: the save lands: {answer:?}");
    assert!(
        read(&t.sys, POOL).contains(HF),
        "DW3 3: the source is on disk"
    );
}

/// E2E phase: DW3 4. A write that adds no download source never asks the
/// probe, even one that refuses every folder: a save that changes a number of
/// a profile with no source, and a save that swaps a standing source for a
/// model file (which removes a source and adds none).
pub(crate) fn dw3_4_write_adding_no_source_never_calls_probe() {
    let t = tree();
    let other = |temp: &str| format!("model = {}\ntemp = {temp}", t.alpha);
    write(
        &t.sys,
        POOL,
        &pool(&format!("{HF}\ntemp = 0.7"), &other("0.5")),
    );
    write(&t.sys, PROFILES, A1);
    let (m, calls) = boot(Answer::Refuse);

    let temp = m.write_file(
        &alice(),
        POOL,
        &pool(&format!("{HF}\ntemp = 0.7"), &other("0.6")),
        false,
    );
    assert!(
        temp.is_ok(),
        "DW3 4: a save adding no source lands: {temp:?}"
    );
    let swap = m.write_file(
        &alice(),
        POOL,
        &pool(&format!("model = {}\ntemp = 0.7", t.alpha), &other("0.6")),
        false,
    );
    assert!(
        swap.is_ok(),
        "DW3 4: a save removing a source lands: {swap:?}"
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "DW3 4: no write that adds no source asked the probe"
    );
}

/// E2E phase: DW3 5 (failure path). A probe that cannot answer at all (spawn
/// error, timeout, missing account) refuses the save that adds a source, the
/// folder named being the node folder, and writes nothing.
pub(crate) fn dw3_5_probe_unable_to_answer_refuses_on_node_folder() {
    let t = tree();
    write(
        &t.sys,
        POOL,
        &pool(&format!("model = {}\ntemp = 0.7", t.alpha), "temp = 0.5"),
    );
    write(&t.sys, PROFILES, A1);
    let (m, _calls) = boot(Answer::Unknown);
    let before = snapshot(&t.sys);

    let answer = m.write_file(
        &alice(),
        POOL,
        &pool(&format!("{HF}\ntemp = 0.7"), "temp = 0.5"),
        false,
    );
    assert!(
        refused(&answer, "b2c3d4e5", "lab", &node_folder()),
        "DW3 5: a probe that cannot answer refuses, on the node folder: {answer:?}"
    );
    kept(&t.sys, &before);
}

/// E2E phase: DW3 6. An instance profile's entry add that brings in a model
/// profile with `hf-repo` is refused the same way, and the pool is kept.
pub(crate) fn dw3_6_entry_add_bringing_hf_repo_refused() {
    let t = tree();
    write(
        &t.sys,
        POOL,
        &pool(
            &format!("model = {}\ntemp = 0.7", t.alpha),
            &format!("{HF}\ntemp = 0.5"),
        ),
    );
    write(&t.sys, PROFILES, A1);
    let (m, _calls) = boot(Answer::Refuse);
    let before = snapshot(&t.sys);

    let answer = m.add_instance_profile_model(&alice(), "a1b2c3d4", "d4e5f6a7");
    assert!(
        refused(&answer, "d4e5f6a7", "lab", &node_folder()),
        "DW3 6: an entry add bringing in hf-repo is refused: {answer:?}"
    );
    kept(&t.sys, &before);
}

/// E2E phase: DW3 7. An instance's profile switch to a profile whose entries
/// bring in a model profile with `hf-repo` is refused the same way, and the
/// record is kept.
pub(crate) fn dw3_7_profile_switch_bringing_hf_repo_refused() {
    let t = tree();
    write(
        &t.sys,
        POOL,
        &pool(
            &format!("model = {}\ntemp = 0.7", t.alpha),
            &format!("{HF}\ntemp = 0.5"),
        ),
    );
    write(
        &t.sys,
        PROFILES,
        &format!("{A1}[e5f6a7b8]\nServerProfile = 5d2e3f40\n\n[e5f6a7b8/d4e5f6a7]\n"),
    );
    let (m, _calls) = boot(Answer::Refuse);
    let before = snapshot(&t.sys);
    let revision = read(&t.sys, PROFILES);

    let answer = m.set_instance_profile(&alice(), "lab", "e5f6a7b8", &revision);
    assert!(
        refused(&answer, "d4e5f6a7", "lab", &node_folder()),
        "DW3 7: a switch bringing in hf-repo is refused: {answer:?}"
    );
    kept(&t.sys, &before);
}
