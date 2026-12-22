//! CM5 (ARCHITECTURE.md "An instance serves only its own model profiles",
//! decision 7): the one-time adoption of a Hugging Face cache folder of
//! ModelsDir, at the manager's start and before a Start. The fixture (a cache
//! folder with real symlinks into its `blobs/`) is shared with the unit tests
//! of `manager::adopt`. Every phase redirects the data root and runs through
//! `isolated` (the `#[test]`s of `mod.rs`); the unit tests use only the fixture.
#![cfg_attr(windows, allow(dead_code, unused_imports))]

use crate::manager::download::MODEL_ORIGINS_FILE;
use crate::manager::service::fakes::{FakeAuthority, FakeGroup, FakeResolver, FakeService};
use crate::manager::service::{Caller, Manager, Requester, UnitState};
use std::path::{Path, PathBuf};

pub(crate) const REPO: &str = "ggml-org/Qwen4-35B-A3B-GGUF";
pub(crate) const REPO_DIR: &str = "models--ggml-org--Qwen4-35B-A3B-GGUF";
pub(crate) const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
pub(crate) const SHARD1: &str = "Qwen4-35B-A3B-Q8_0-00001-of-00002.gguf";
pub(crate) const SHARD2: &str = "Qwen4-35B-A3B-Q8_0-00002-of-00002.gguf";
pub(crate) const MMPROJ: &str = "mmproj-Qwen4-35B-A3B-Q8_0.gguf";
pub(crate) const DRAFT: &str = "Qwen4-35B-A3B-mtp-Q8_0.gguf";
/// The folder of each placed kind under ModelsDir (`models/`, `mmprojs/`, `mtps/`).
pub(crate) const MODEL_DIR: &str = "models/ggml-org/Qwen4-35B-A3B-GGUF";
pub(crate) const MMPROJ_DIR: &str = "mmprojs/ggml-org/Qwen4-35B-A3B-GGUF";
pub(crate) const DRAFT_DIR: &str = "mtps/ggml-org/Qwen4-35B-A3B-GGUF";

/// The profile the pool names the repository by, and the two instances.
const PROFILE: &str = "0f0a1b2c";
const INSTANCE_PROFILE: &str = "1f2e3d4c";
const SERVER: &str = "2e3d4c5b";
const RUNNING: &str = "0a1b2c3d";
const STOPPED: &str = "5e6f7a8b";
const DESKTOP: &str = ":1.42";

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// A blob's name: 64 hex digits, its index in the last place.
pub(crate) fn blob(n: u8) -> String {
    format!("{n:064x}")
}

/// Builds the cache folder `models/models--ggml-org--Qwen4-35B-A3B-GGUF/` under
/// `models`: `refs/main` names COMMIT, the four files are blobs, and the snapshot
/// holds a relative symlink to each (`snapshots/<commit>/<name>` ->
/// `../../blobs/<hash>`), the lock beside it under `.locks/`. Returns the folder.
#[cfg(unix)]
pub(crate) fn repo_fixture(models: &Path) -> PathBuf {
    let repo = models.join(REPO_DIR);
    std::fs::create_dir_all(repo.join("refs")).expect("refs");
    std::fs::write(repo.join("refs/main"), COMMIT).expect("refs/main");
    let blobs = repo.join("blobs");
    let snapshot = repo.join("snapshots").join(COMMIT);
    std::fs::create_dir_all(&blobs).expect("blobs");
    std::fs::create_dir_all(&snapshot).expect("snapshot");
    let files = [
        (SHARD1, 1u8, "shard one"),
        (SHARD2, 2, "shard two"),
        (MMPROJ, 3, "projector"),
        (DRAFT, 4, "drafter"),
    ];
    for (name, n, body) in files {
        std::fs::write(blobs.join(blob(n)), body).expect("blob");
        let link = snapshot.join(name);
        std::os::unix::fs::symlink(Path::new("../../blobs").join(blob(n)), &link)
            .expect("the snapshot link");
    }
    let lock = models.join(".locks").join(REPO_DIR);
    std::fs::create_dir_all(&lock).expect("lock dir");
    std::fs::write(lock.join(format!("{}.lock", blob(1))), "").expect("lock");
    repo
}

/// The pool's section of the repository's profile: `hf-repo` names it.
const POOL: &str = "[0f0a1b2c]\nhf-repo = ggml-org/Qwen4-35B-A3B-GGUF:Q8_0\ndisplay-name = qwen4\n";

struct Harness {
    m: Mgr,
    models: PathBuf,
    sys: PathBuf,
    _dir: tempfile::TempDir,
}

/// A started-up manager over a redirected tree. `running` answers those
/// instances active; the others are stopped.
fn harness(running: &[&str]) -> Harness {
    harness_in(running, UnitState::Inactive)
}

/// [`harness`] with the state every unit not in `running` reports.
fn harness_in(running: &[&str], state: UnitState) -> Harness {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let mut service = FakeService::new();
    service.state = state;
    service.running = running.iter().map(|s| s.to_string()).collect();
    let m = Manager::new(service, FakeAuthority::new(true), FakeResolver::lan())
        .with_group(FakeGroup::new());
    let models = PathBuf::from(m.models_dir());
    std::fs::create_dir_all(&models).expect("models dir");
    Harness {
        m,
        models,
        sys,
        _dir: dir,
    }
}

fn requester() -> Requester {
    Requester {
        caller: Caller(DESKTOP.into()),
        principal: None,
    }
}

/// The pool, the instance profile over it, the server profile, the two instance
/// records and their renders. Only `naming` (an instance id) renders the
/// repository's section; the other render is empty.
fn seed_instances(sys: &Path, naming: &str) {
    std::fs::write(sys.join("models.ini"), POOL).expect("pool");
    std::fs::write(
        sys.join("instance-profiles.ini"),
        format!("[{INSTANCE_PROFILE}]\nServerProfile = {SERVER}\n[{INSTANCE_PROFILE}/{PROFILE}]\nsame-as = {PROFILE}\n"),
    )
    .expect("instance profiles");
    std::fs::write(
        sys.join(format!("server@{SERVER}.ini")),
        "[Server]\nHostname = 127.0.0.1\n",
    )
    .expect("server profile");
    std::fs::write(
        sys.join("instances.ini"),
        format!(
            "[{RUNNING}]\nInstanceProfile = {INSTANCE_PROFILE}\nPort = 8580\n\
             [{STOPPED}]\nInstanceProfile = {INSTANCE_PROFILE}\nPort = 8581\n"
        ),
    )
    .expect("instance records");
    for id in [RUNNING, STOPPED] {
        let render = if id == naming { POOL } else { "" };
        std::fs::write(sys.join(format!("models@{id}.ini")), render).expect("render");
    }
}

/// The pool's section of `id`, as `(key, value)` pairs.
fn keys_of(sys: &Path, file: &str, section: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(sys.join(file)).expect(file);
    pai_core::ini::section_keys(&text, section)
}

fn value(keys: &[(String, String)], key: &str) -> Option<String> {
    keys.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

/// Every file name under `root`, as paths relative to it, sorted.
fn tree(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.push(
                    path.strip_prefix(root)
                        .unwrap_or(&path)
                        .display()
                        .to_string(),
                );
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// E2E phase: CM5 1. A start adopts the cache: the four files land in the
/// layout, the repository folder and its lock go, the section's download key
/// becomes the placed paths, and the origin row names the repository.
#[cfg(unix)]
pub(crate) fn cm5_1_start_adopts_the_cache() {
    let h = harness(&[]);
    seed_instances(&h.sys, "");
    repo_fixture(&h.models);
    h.m.start_up();

    assert!(
        !h.models.join(REPO_DIR).exists(),
        "CM5 1: the repository folder goes"
    );
    assert!(
        !h.models.join(".locks").join(REPO_DIR).exists(),
        "CM5 1: its lock goes"
    );
    let model = h.models.join(MODEL_DIR).join(SHARD1);
    assert!(model.is_file(), "CM5 1: the first shard is in {MODEL_DIR}");
    assert!(h.models.join(MODEL_DIR).join(SHARD2).is_file());
    assert!(h.models.join(MMPROJ_DIR).join(MMPROJ).is_file());
    assert!(h.models.join(DRAFT_DIR).join(DRAFT).is_file());

    let keys = keys_of(&h.sys, "models.ini", PROFILE);
    assert_eq!(
        value(&keys, "model"),
        Some(model.display().to_string()),
        "CM5 1: the section names the first shard by path"
    );
    assert!(value(&keys, "mmproj").is_some(), "CM5 1: and its projector");
    assert_eq!(
        value(&keys, "hf-repo"),
        None,
        "CM5 1: the download key goes"
    );

    let origin = format!("{MODEL_DIR}/{SHARD1}");
    let row = keys_of(&h.sys, MODEL_ORIGINS_FILE, &origin);
    assert_eq!(
        value(&row, "repo").as_deref(),
        Some(REPO),
        "CM5 1: origin repo"
    );
    assert_eq!(
        value(&row, "tag").as_deref(),
        Some("Q8_0"),
        "CM5 1: origin tag"
    );
    assert_eq!(
        value(&row, "commit").as_deref(),
        Some(COMMIT),
        "CM5 1: origin commit"
    );
}

/// E2E phase: CM5 2. A second start after the adoption changes nothing: the
/// pool, the origin rows and the files stay as the first start left them.
#[cfg(unix)]
pub(crate) fn cm5_2_a_second_start_changes_nothing() {
    let h = harness(&[]);
    seed_instances(&h.sys, "");
    repo_fixture(&h.models);
    h.m.start_up();
    assert!(
        h.models.join(MODEL_DIR).join(SHARD1).is_file(),
        "CM5 2: the first start adopted, so the second has an adoption to leave alone"
    );
    let pool = std::fs::read_to_string(h.sys.join("models.ini")).expect("pool");
    let before = tree(&h.models);
    h.m.start_up();
    assert_eq!(
        std::fs::read_to_string(h.sys.join("models.ini")).expect("pool"),
        pool,
        "CM5 2: the second start leaves the pool as it is"
    );
    assert_eq!(tree(&h.models), before, "CM5 2: and the folder's files");
}

/// E2E phase: CM5 3. A repository a running instance's render names is left
/// whole at the start: its folder, its section and no moved file.
#[cfg(unix)]
pub(crate) fn cm5_3_a_running_instance_keeps_its_repository_whole() {
    let h = harness(&[RUNNING]);
    seed_instances(&h.sys, RUNNING);
    repo_fixture(&h.models);
    h.m.start_up();
    assert!(
        h.models.join(REPO_DIR).join("refs/main").is_file(),
        "CM5 3: the folder of a repository a running instance names stays"
    );
    assert!(
        !h.models.join(MODEL_DIR).join(SHARD1).exists(),
        "CM5 3: no file of it moves"
    );
    let keys = keys_of(&h.sys, "models.ini", PROFILE);
    assert_eq!(
        value(&keys, "hf-repo").as_deref(),
        Some("ggml-org/Qwen4-35B-A3B-GGUF:Q8_0"),
        "CM5 3: its section keeps the download key"
    );
}

/// E2E phase: CM5 4. A Start of a stopped instance adopts the cache before the
/// service manager is asked: the folder is adopted when the Start answers.
#[cfg(unix)]
pub(crate) fn cm5_4_a_start_adopts_the_cache_before_the_service_starts() {
    let h = harness(&[RUNNING]);
    seed_instances(&h.sys, STOPPED);
    repo_fixture(&h.models);
    h.m.start(&requester(), STOPPED)
        .expect("CM5 4: the stopped instance starts");
    assert!(
        !h.models.join(REPO_DIR).exists(),
        "CM5 4: the Start adopted the repository first"
    );
    assert!(h.models.join(MODEL_DIR).join(SHARD1).is_file());
}

/// E2E phase: CM5 5. A partial in the repository (a `.downloadInProgress` in its
/// `blobs/`) leaves the whole repository, its section and its origin row absent:
/// the manager starts and the partial stays for the download to finish.
#[cfg(unix)]
pub(crate) fn cm5_5_a_partial_leaves_the_repository_and_its_section_whole() {
    let h = harness(&[]);
    seed_instances(&h.sys, "");
    let repo = repo_fixture(&h.models);
    std::fs::write(
        repo.join("blobs")
            .join(format!("{}.downloadInProgress", blob(5))),
        "",
    )
    .expect("the partial");
    h.m.start_up();
    assert!(
        repo.join("refs/main").is_file(),
        "CM5 5: the repository with a partial stays"
    );
    assert!(
        !h.models.join(MODEL_DIR).join(SHARD1).exists(),
        "CM5 5: no file of it moves, the complete ones included"
    );
    let keys = keys_of(&h.sys, "models.ini", PROFILE);
    assert_eq!(
        value(&keys, "hf-repo").as_deref(),
        Some("ggml-org/Qwen4-35B-A3B-GGUF:Q8_0"),
        "CM5 5: the section keeps its download key"
    );
    assert!(
        !h.sys.join(MODEL_ORIGINS_FILE).exists(),
        "CM5 5: no origin row is written"
    );
}

/// The pool of the repository with a tag the folder does not hold (only Q8_0
/// files exist): the section cannot resolve.
const POOL_Q4: &str =
    "[0f0a1b2c]\nhf-repo = ggml-org/Qwen4-35B-A3B-GGUF:Q4_K_M\ndisplay-name = qwen4\n";

/// E2E phase: CM5 6 (CM5 review S2). An instance in Activating names the
/// repository in its render: the repository is left whole at the start.
#[cfg(unix)]
pub(crate) fn cm5_6_an_activating_instance_keeps_its_repository_whole() {
    busy_instance_keeps_its_repository_whole(UnitState::Activating, "6");
}

/// E2E phase: CM5 7 (CM5 review S2). An instance in Deactivating names the
/// repository in its render: the repository is left whole at the start.
#[cfg(unix)]
pub(crate) fn cm5_7_a_deactivating_instance_keeps_its_repository_whole() {
    busy_instance_keeps_its_repository_whole(UnitState::Deactivating, "7");
}

/// The start of a manager whose instance `RUNNING` renders the repository while
/// its unit is in `state`: the repository's folder, its files and its section
/// stay as they were.
#[cfg(unix)]
fn busy_instance_keeps_its_repository_whole(state: UnitState, phase: &str) {
    let h = harness_in(&[], state);
    seed_instances(&h.sys, RUNNING);
    repo_fixture(&h.models);
    h.m.start_up();
    assert!(
        h.models.join(REPO_DIR).join("refs/main").is_file(),
        "CM5 {phase}: the folder of a repository an instance in that state names stays"
    );
    assert!(
        !h.models.join(MODEL_DIR).join(SHARD1).exists(),
        "CM5 {phase}: no file of it moves"
    );
    let keys = keys_of(&h.sys, "models.ini", PROFILE);
    assert_eq!(
        value(&keys, "hf-repo").as_deref(),
        Some("ggml-org/Qwen4-35B-A3B-GGUF:Q8_0"),
        "CM5 {phase}: its section keeps the download key"
    );
}

/// A cache child that counts its runs and plans and executes in-process, as the
/// manager does with no child wired (CM5 review D4a).
#[cfg(unix)]
struct CountingChild(std::sync::Arc<std::sync::atomic::AtomicUsize>);

#[cfg(unix)]
impl crate::manager::adopt::AdoptChild for CountingChild {
    fn run(
        &self,
        models_dir: &Path,
        repo_dir: &Path,
    ) -> Result<crate::manager::adopt::RepoPlan, crate::manager::adopt::AdoptRefusal> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let plan = crate::manager::adopt::plan_repo(models_dir, repo_dir)?;
        crate::manager::adopt::execute(&plan)?;
        Ok(plan)
    }
}

/// E2E phase: CM5 8 (CM5 review D4a). A section whose tag the folder cannot
/// resolve (`:Q4_K_M` over Q8_0 files) refuses the repository whole before the
/// child is run: no file moves and the pool stays as it was.
#[cfg(unix)]
pub(crate) fn cm5_8_an_unresolvable_tag_refuses_the_repository_before_the_child_runs() {
    let h = harness(&[]);
    seed_instances(&h.sys, "");
    std::fs::write(h.sys.join("models.ini"), POOL_Q4).expect("the pool with Q4_K_M");
    let repo = repo_fixture(&h.models);
    let runs = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let Harness {
        m,
        models,
        sys,
        _dir,
    } = h;
    let h = Harness {
        m: m.with_adopt_child(CountingChild(runs.clone())),
        models,
        sys,
        _dir,
    };
    h.m.start_up();
    assert_eq!(
        runs.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "CM5 8: the child is not run for a repository a section cannot resolve"
    );
    assert!(
        repo.join("blobs").join(blob(1)).is_file(),
        "CM5 8: the blobs stay in the repository"
    );
    assert!(
        !h.models.join(MODEL_DIR).join(SHARD1).exists(),
        "CM5 8: no file is placed"
    );
    // The key, not the bytes: the start moves the profile's name to the record.
    let pool = std::fs::read_to_string(h.sys.join("models.ini")).expect("the pool");
    let mut keys = pai_core::ini::section_keys(&pool, "0f0a1b2c");
    keys.retain(|(key, _)| key != "display-name");
    assert_eq!(
        keys,
        [(
            "hf-repo".to_string(),
            "ggml-org/Qwen4-35B-A3B-GGUF:Q4_K_M".to_string()
        )],
        "CM5 8: the pool keeps its download key"
    );
}
