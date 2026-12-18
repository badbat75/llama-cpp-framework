//! CM3 (ARCHITECTURE.md "An instance serves only its own model profiles", slice
//! CM3): the manager's download verbs, against a fake download child (the
//! `DownloadChild` seam, faked in-process). Every phase redirects the
//! data root and runs through `isolated` (the `#[test]`s of `mod.rs`).
//!
//! On Windows only CM3 9 runs here (the rest are `cfg(not(windows))` in `mod.rs`), so
//! the fixtures it does not use are dead there.
#![cfg_attr(windows, allow(dead_code))]

#[cfg(not(windows))]
use crate::manager::download::Job;
use crate::manager::download::{
    origin_section, ChildResult, DownloadChild, DownloadRequest, DownloadRow, JobState,
    ModelOrigin, MODEL_ORIGINS_FILE,
};
use crate::manager::service::fakes::{FakeAuthority, FakeGroup, FakeResolver, FakeService};
use crate::manager::service::{Caller, Manager, ManagerError};
use pai_core::hf::{HfError, Sidecar};
use pai_core::hf_download::{Downloaded, Progress};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const REPO: &str = "ggml-org/Qwen4-35B-A3B-GGUF";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const MODEL_REL: &str = "models/ggml-org/Qwen4-35B-A3B-GGUF/Qwen4-35B-A3B-Q8_0.gguf";
const MMPROJ_REL: &str = "mmprojs/ggml-org/Qwen4-35B-A3B-GGUF/mmproj-Qwen4-35B-A3B-Q8_0.gguf";
const DRAFT_REL: &str = "mtps/ggml-org/Qwen4-35B-A3B-GGUF/drafter-Q8_0.gguf";
/// Where the child keeps a partial: under ModelsDir, dotted so no scan lists it.
const PARTIAL_REL: &str = ".pai-downloads/Qwen4-35B-A3B-Q8_0.gguf.partial";
/// The bound of every wait in these phases.
const BOUND: Duration = Duration::from_secs(20);

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// What the fake child does in one phase.
#[derive(Clone, Default)]
struct Plan {
    /// Places a projector and a drafter with the model.
    mmproj: bool,
    draft: Option<Sidecar>,
    /// Progress reported first, as (done, total) bytes.
    steps: Vec<(u64, u64)>,
    /// Waits for the harness to release it after its progress.
    gated: bool,
    /// Writes a partial under `.pai-downloads/`, then runs until cancelled.
    partial: bool,
    /// Places the model at ModelsDir's root, outside the four subfolders.
    outside: bool,
    /// Replaces one field of the result (or the placed file's name) with this text.
    poison: Option<(Field, &'static str)>,
    /// Panics on its first call, before any progress.
    panic_once: bool,
}

/// The fields of a child's result a poison replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Repo,
    Tag,
    Commit,
    Placed,
}

/// The fake child: places its files as the real child would, and counts calls.
struct Fake {
    plan: Plan,
    gate: Mutex<mpsc::Receiver<()>>,
    calls: Arc<AtomicUsize>,
}

impl DownloadChild for Fake {
    fn run(
        &self,
        request: &DownloadRequest,
        models_dir: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(&Progress),
    ) -> Result<ChildResult, HfError> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if self.plan.panic_once && call == 1 {
            panic!("the fake child panics");
        }
        assert_eq!(request.repo, REPO, "the child is asked for the repository");
        let poisoned = |field: Field, value: &str| match self.plan.poison {
            Some((f, text)) if f == field => text.to_string(),
            _ => value.to_string(),
        };
        for (done, total) in &self.plan.steps {
            progress(&Progress {
                done: *done,
                total: *total,
                file: "Qwen4-35B-A3B-Q8_0.gguf".into(),
                file_done: *done,
                file_total: *total,
                files_done: 0,
                files_total: 1,
            });
        }
        if self.plan.gated {
            let rx = self.gate.lock().unwrap_or_else(|e| e.into_inner());
            let _ = rx.recv_timeout(BOUND);
        }
        if self.plan.partial {
            let partial = models_dir.join(PARTIAL_REL);
            std::fs::create_dir_all(partial.parent().expect("parent")).expect("mkdir");
            std::fs::write(&partial, "abc").expect("partial");
            let started = Instant::now();
            while !cancel.load(Ordering::SeqCst) && started.elapsed() < BOUND {
                std::thread::sleep(Duration::from_millis(5));
            }
            return Err(HfError::Cancelled);
        }
        let place = |rel: &str| {
            let path = models_dir.join(rel);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            std::fs::write(&path, "gguf").expect("place");
            path
        };
        let model = match self.plan.poison {
            _ if self.plan.outside => place("Qwen4-35B-A3B-Q8_0.gguf"),
            Some((Field::Placed, name)) => {
                place(&format!("models/ggml-org/Qwen4-35B-A3B-GGUF/{name}"))
            }
            _ => place(MODEL_REL),
        };
        let mmproj = self.plan.mmproj.then(|| place(MMPROJ_REL));
        let draft = self.plan.draft.map(|s| (s, place(DRAFT_REL)));
        Ok(ChildResult {
            downloaded: Downloaded {
                repo: poisoned(Field::Repo, REPO),
                project_url: String::new(),
                model,
                mmproj,
                draft,
            },
            tag: poisoned(Field::Tag, "Q8_0"),
            commit: poisoned(Field::Commit, COMMIT),
        })
    }
}

/// A started manager over a redirected tree, with the fake child wired in.
/// `_dir` keeps the temp tree alive for the whole phase.
struct Harness {
    mgr: Arc<Mgr>,
    release: mpsc::Sender<()>,
    calls: Arc<AtomicUsize>,
    models: PathBuf,
    sys: PathBuf,
    _dir: tempfile::TempDir,
}

fn harness(plan: Plan) -> Harness {
    harness_built(plan, |m| m)
}

/// The harness, with `wire` applied to the manager before it starts (CM6n 2 wires
/// its staging remover in; the Windows build never does).
fn harness_built(
    plan: Plan,
    wire: impl FnOnce(
        Manager<FakeService, FakeAuthority, FakeResolver>,
    ) -> Manager<FakeService, FakeAuthority, FakeResolver>,
) -> Harness {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join("models.ini"), "").expect("pool");
    let (release, gate) = mpsc::channel();
    let calls = Arc::new(AtomicUsize::new(0));
    let child = Fake {
        plan,
        gate: Mutex::new(gate),
        calls: calls.clone(),
    };
    let m = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_download_child(child);
    let m = wire(m);
    m.start_up();
    let models = PathBuf::from(m.models_dir());
    std::fs::create_dir_all(&models).expect("models dir");
    Harness {
        mgr: Arc::new(m),
        release,
        calls,
        models,
        sys,
        _dir: dir,
    }
}

fn alice() -> Caller {
    Caller(":1.42".into())
}

fn request(sidecars: &[&str]) -> DownloadRequest {
    DownloadRequest {
        repo: REPO.into(),
        file: "Qwen4-35B-A3B-Q8_0.gguf".into(),
        sidecars: sidecars.iter().map(|s| s.to_string()).collect(),
        name: "qwen4".into(),
    }
}

/// Polls `cond` until it holds, failing at the bound.
fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let started = Instant::now();
    while !cond() {
        assert!(
            started.elapsed() < BOUND,
            "CM3: timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The job's row in the list.
fn row(h: &Harness, job: &str) -> DownloadRow {
    h.mgr
        .downloads(&alice())
        .expect("CM3: the list answers the bff's caller")
        .into_iter()
        .find(|r| r.job == job)
        .unwrap_or_else(|| panic!("CM3: the list names job {job}"))
}

/// The pool's text as the manager wrote it.
fn pool(h: &Harness) -> String {
    std::fs::read_to_string(h.sys.join("models.ini")).expect("models.ini")
}

/// The keys of profile `id`'s section in the pool.
fn profile_keys(h: &Harness, id: &str) -> Vec<(String, String)> {
    pai_core::ini::section_keys(&pool(h), id)
}

fn value(keys: &[(String, String)], key: &str) -> Option<String> {
    keys.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

/// A plan that places the model only and reports no progress.
fn model_only() -> Plan {
    Plan::default()
}

// ── Progress and the one-job rule ────────────────────────────────────────────

/// E2E phase: CM3 1. A running job reports its progress in bytes until it is
/// done.
pub(crate) fn cm3_1_progress_is_reported_while_the_job_runs() {
    let h = harness(Plan {
        steps: vec![(0, 100), (40, 100)],
        gated: true,
        ..model_only()
    });
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM3 1: a job starts");
    wait_for("40 of 100 bytes reported while running", || {
        let r = row(&h, &job);
        r.state == JobState::Running && r.done == 40 && r.total == 100
    });
    h.release.send(()).expect("release the child");
    wait_for("the job done", || row(&h, &job).state == JobState::Done);
}

/// E2E phase: CM3 2. A second job is refused while one runs, and the child is
/// asked once.
pub(crate) fn cm3_2_a_second_job_is_refused_while_one_runs() {
    let h = harness(Plan {
        gated: true,
        ..model_only()
    });
    let first = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM3 2: the first job starts");
    wait_for("the first job running", || {
        row(&h, &first).state == JobState::Running
    });
    let second = h.mgr.start_download(&alice(), request(&[]));
    assert!(
        matches!(&second, Err(ManagerError::Invalid(r)) if r.key == "download-busy"),
        "CM3 2: a second job is refused download-busy while one runs: {second:?}"
    );
    wait_for("the child asked", || h.calls.load(Ordering::SeqCst) == 1);
    h.release.send(()).expect("release the child");
    wait_for("the first job done", || {
        row(&h, &first).state == JobState::Done
    });
    assert_eq!(
        h.calls.load(Ordering::SeqCst),
        1,
        "CM3 2: the refused start never reached the child"
    );
}

// ── The placement, the profile, the origin row ───────────────────────────────

/// E2E phase: CM3 3. A job that succeeds leaves its model in the layout and
/// creates the profile that names it.
pub(crate) fn cm3_3_success_places_the_files_and_the_profile_names_them() {
    let h = harness(Plan {
        mmproj: true,
        ..model_only()
    });
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM3 3: a job starts");
    wait_for("the job done", || row(&h, &job).state == JobState::Done);
    let id = row(&h, &job)
        .profile
        .expect("CM3 3: a done job names the profile it created");
    let model = h.models.join(MODEL_REL);
    assert!(
        model.is_file(),
        "CM3 3: the model is placed under models/<org>/<repo>: {model:?}"
    );
    assert_eq!(
        value(&profile_keys(&h, &id), "model"),
        Some(model.display().to_string()),
        "CM3 3: the created profile's `model` is the placed file"
    );
}

/// E2E phase: CM3 4. The created profile names its projector and its drafter,
/// with the spec type, and no download key.
pub(crate) fn cm3_4_the_created_profile_has_mmproj_draft_and_spec_type() {
    let h = harness(Plan {
        mmproj: true,
        draft: Some(Sidecar::Mtp),
        ..model_only()
    });
    let job = h
        .mgr
        .start_download(&alice(), request(&["mtp"]))
        .expect("CM3 4: a job starts");
    wait_for("the job done", || row(&h, &job).state == JobState::Done);
    let id = row(&h, &job).profile.expect("CM3 4: a profile is created");
    let keys = profile_keys(&h, &id);
    assert_eq!(
        value(&keys, "mmproj"),
        Some(h.models.join(MMPROJ_REL).display().to_string()),
        "CM3 4: `mmproj` names the placed projector"
    );
    assert_eq!(
        value(&keys, "model-draft"),
        Some(h.models.join(DRAFT_REL).display().to_string()),
        "CM3 4: `model-draft` names the placed drafter"
    );
    assert_eq!(
        value(&keys, "spec-type").as_deref(),
        Some("draft-mtp"),
        "CM3 4: `spec-type` is the drafter's kind"
    );
    for banned in ["hf-repo", "hf-file", "hf-repo-draft"] {
        assert!(
            value(&keys, banned).is_none(),
            "CM3 4: the profile names no download key `{banned}`"
        );
    }
}

/// E2E phase: CM3 5. A success writes the origin row keyed by the placed model
/// file: repository, tag and commit.
pub(crate) fn cm3_5_success_writes_the_origin_row_keyed_by_the_placed_file() {
    let h = harness(model_only());
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM3 5: a job starts");
    wait_for("the job done", || row(&h, &job).state == JobState::Done);
    let origins = h.sys.join(MODEL_ORIGINS_FILE);
    let row_of = pai_core::ini::read_section(&origins, MODEL_REL);
    assert_eq!(
        row_of.get("repo").map(String::as_str),
        Some(REPO),
        "CM3 5: the origin row names the repository"
    );
    assert_eq!(
        row_of.get("tag").map(String::as_str),
        Some("Q8_0"),
        "CM3 5: the origin row names the tag"
    );
    assert_eq!(
        row_of.get("commit").map(String::as_str),
        Some(COMMIT),
        "CM3 5: the origin row names the commit the job fetched"
    );
}

// ── Refusals: a path outside the subfolders, a cancel, a discard ─────────────

/// E2E phase: CM3 6. A placed path outside the four subfolders fails the job,
/// and no profile and no origin row are written.
pub(crate) fn cm3_6_a_path_outside_the_subfolders_creates_nothing() {
    let h = harness(Plan {
        outside: true,
        ..model_only()
    });
    let pool_before = pool(&h);
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM3 6: a job starts");
    wait_for("the job ends", || row(&h, &job).state != JobState::Running);
    let r = row(&h, &job);
    assert_eq!(
        r.state,
        JobState::Failed,
        "CM3 6: a path outside the subfolders fails the job"
    );
    assert!(r.profile.is_none(), "CM3 6: no profile is created");
    assert_eq!(pool(&h), pool_before, "CM3 6: the pool is unchanged");
    assert!(
        !h.sys.join(MODEL_ORIGINS_FILE).exists(),
        "CM3 6: no origin row is written"
    );
}

/// E2E phase: CM3 7. A cancel stops the job and keeps the partial on disk.
pub(crate) fn cm3_7_a_cancel_keeps_the_partial() {
    let h = harness(Plan {
        partial: true,
        ..model_only()
    });
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM3 7: a job starts");
    let partial = h.models.join(PARTIAL_REL);
    wait_for("the partial on disk", || partial.is_file());
    h.mgr
        .cancel_download(&alice(), &job)
        .expect("CM3 7: a running job can be cancelled");
    wait_for("the job cancelled", || {
        row(&h, &job).state == JobState::Cancelled
    });
    assert_eq!(
        std::fs::read_to_string(&partial).ok().as_deref(),
        Some("abc"),
        "CM3 7: the cancel keeps the partial, so a retry resumes from it"
    );
    assert!(
        row(&h, &job).profile.is_none(),
        "CM3 7: a cancelled job creates no profile"
    );
}

/// E2E phase: CM3 8. Discarding a stopped job drops its partials.
pub(crate) fn cm3_8_a_discard_drops_a_stopped_jobs_partials() {
    let h = harness(Plan {
        partial: true,
        ..model_only()
    });
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM3 8: a job starts");
    let partial = h.models.join(PARTIAL_REL);
    wait_for("the partial on disk", || partial.is_file());
    h.mgr
        .cancel_download(&alice(), &job)
        .expect("CM3 8: the cancel");
    wait_for("the job cancelled", || {
        row(&h, &job).state == JobState::Cancelled
    });
    h.mgr
        .discard_download(&alice(), &job)
        .expect("CM3 8: a stopped job can be discarded");
    assert!(
        !partial.exists(),
        "CM3 8: the discard drops the stopped job's partial"
    );
}

/// E2E phase: CM3 9. On Windows the four verbs answer `not-on-this-os` (user,
/// 2026-12-06). Type-checked only on Linux.
#[cfg(windows)]
pub(crate) fn cm3_9_on_windows_the_verbs_answer_not_on_this_os() {
    let h = harness(model_only());
    let not_on_this_os = |r: &Result<(), ManagerError>| matches!(r, Err(ManagerError::Invalid(k)) if k.key == "not-on-this-os");
    let start = h.mgr.start_download(&alice(), request(&[]));
    assert!(
        matches!(&start, Err(ManagerError::Invalid(k)) if k.key == "not-on-this-os"),
        "CM3 9: StartDownloadAs answers not-on-this-os on Windows: {start:?}"
    );
    let list = h.mgr.downloads(&alice()).map(|_| ());
    assert!(
        not_on_this_os(&list),
        "CM3 9: DownloadsAs answers not-on-this-os on Windows"
    );
    let cancel = h.mgr.cancel_download(&alice(), "x");
    assert!(
        not_on_this_os(&cancel),
        "CM3 9: CancelDownloadAs answers not-on-this-os on Windows"
    );
    let discard = h.mgr.discard_download(&alice(), "x");
    assert!(
        not_on_this_os(&discard),
        "CM3 9: DiscardDownloadAs answers not-on-this-os on Windows"
    );
}

// ── CM3 review: refusals and the job's end ───────────────────────────────────

/// E2E phase: CM3 10 (review D4). A child result whose repository, tag, commit
/// or placed path holds a newline or `]` fails the job: nothing is written to
/// the origin file and no profile is created.
pub(crate) fn cm3_10_a_result_with_a_newline_or_bracket_creates_nothing() {
    let cases = [
        (Field::Repo, "ggml-org/Qwen4\n[evil]"),
        (Field::Repo, "ggml-org/Qwen4]"),
        (Field::Tag, "Q8_0\n[evil]"),
        (Field::Tag, "Q8_0]"),
        (Field::Commit, "0123\n[evil]"),
        (Field::Placed, "Qwen4]x.gguf"),
        (Field::Placed, "Qwen4\n4.gguf"),
    ];
    for (field, text) in cases {
        let h = harness(Plan {
            poison: Some((field, text)),
            ..model_only()
        });
        let pool_before = pool(&h);
        let job = h
            .mgr
            .start_download(&alice(), request(&[]))
            .expect("CM3 10: a job starts");
        wait_for("the job ends", || row(&h, &job).state != JobState::Running);
        let r = row(&h, &job);
        assert_eq!(
            r.state,
            JobState::Failed,
            "CM3 10: a result with {text:?} in its {field:?} fails the job"
        );
        assert!(r.profile.is_none(), "CM3 10: no profile for {text:?}");
        assert_eq!(pool(&h), pool_before, "CM3 10: the pool is unchanged");
        assert!(
            !h.sys.join(MODEL_ORIGINS_FILE).exists(),
            "CM3 10: no origin row is written for {text:?}"
        );
    }
}

/// E2E phase: CM3 11 (review D4). When the origin row cannot be written, no
/// profile exists: the origin is written before the profile names the file.
/// The origin file's path is held by a folder, so its write fails.
pub(crate) fn cm3_11_a_failed_origin_write_creates_no_profile() {
    let h = harness(model_only());
    std::fs::create_dir_all(h.sys.join(MODEL_ORIGINS_FILE)).expect("a folder at the origin path");
    let pool_before = pool(&h);
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM3 11: a job starts");
    wait_for("the job ends", || row(&h, &job).state != JobState::Running);
    let r = row(&h, &job);
    assert_eq!(
        r.state,
        JobState::Failed,
        "CM3 11: an origin row that cannot be written fails the job"
    );
    assert!(r.profile.is_none(), "CM3 11: no profile names the file");
    assert_eq!(
        pool(&h),
        pool_before,
        "CM3 11: the pool holds no profile after a failed origin write"
    );
}

/// E2E phase: CM3 12 (review D2). A start with no child wired is refused
/// `download-child-not-wired` and leaves no job Running, so a second start is
/// refused the same way, not `download-busy`.
pub(crate) fn cm3_12_a_start_with_no_child_wired_leaves_no_running_job() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join("models.ini"), "").expect("pool");
    let m = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new()),
    );
    m.start_up();
    let refused = |r: &Result<String, ManagerError>| matches!(r, Err(ManagerError::Invalid(k)) if k.key == "download-child-not-wired");
    let first = m.start_download(&alice(), request(&[]));
    assert!(
        refused(&first),
        "CM3 12: a start with no child is refused download-child-not-wired: {first:?}"
    );
    let rows = m.downloads(&alice()).expect("CM3 12: the list answers");
    assert!(
        rows.iter().all(|r| r.state != JobState::Running),
        "CM3 12: the refused start leaves no job Running: {rows:?}"
    );
    let second = m.start_download(&alice(), request(&[]));
    assert!(
        refused(&second),
        "CM3 12: a second start is refused the same way, not download-busy: {second:?}"
    );
}

/// E2E phase: CM3 13 (review D3). A child whose run panics ends its job (not
/// Running), and a second start is accepted, not refused `download-busy`.
pub(crate) fn cm3_13_a_panicking_child_ends_its_job_and_frees_the_node() {
    let h = harness(Plan {
        panic_once: true,
        ..model_only()
    });
    let first = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM3 13: the first job starts");
    wait_for("the panicked job is not running", || {
        row(&h, &first).state != JobState::Running
    });
    let second = h.mgr.start_download(&alice(), request(&[]));
    let second = second.expect("CM3 13: a second start after a panic is accepted");
    wait_for("the second job done", || {
        row(&h, &second).state == JobState::Done
    });
}

/// E2E phase: CM3 14 (review D4 remainder). A start whose sidecars, repository
/// or file holds a newline or `[`/`]` is refused at the start, with a keyed
/// refusal: no job is registered and the origin file is not written. The
/// sidecar refusal pins `download-placed-path-refused`; the request-field ones
/// accept any keyed refusal.
pub(crate) fn cm3_14_a_request_with_a_newline_or_bracket_is_refused_at_start() {
    let h = harness(model_only());
    let bad_sidecars = [["mmproj\n[x]"].as_slice(), ["draft]"].as_slice()];
    for sidecars in bad_sidecars {
        let start = h.mgr.start_download(&alice(), request(sidecars));
        assert!(
            matches!(&start, Err(ManagerError::Invalid(k)) if k.key == "download-placed-path-refused"),
            "CM3 14: sidecars {sidecars:?} are refused at start with download-placed-path-refused: {start:?}"
        );
    }
    let mut bad_fields = [request(&[]), request(&[]), request(&[])];
    bad_fields[0].repo = "ggml-org/Qwen4\n[evil]".into();
    bad_fields[1].repo = "ggml-org/Qwen4]".into();
    bad_fields[2].file = "Qwen4\n4.gguf".into();
    for req in bad_fields {
        let label = format!("repo {:?} file {:?}", req.repo, req.file);
        let start = h.mgr.start_download(&alice(), req);
        assert!(
            matches!(&start, Err(ManagerError::Invalid(k)) if !k.key.is_empty()),
            "CM3 14: {label} is refused at start with a keyed refusal: {start:?}"
        );
    }
    let jobs = h.mgr.downloads(&alice()).expect("CM3 14: the list answers");
    assert!(jobs.is_empty(), "CM3 14: no job is registered: {jobs:?}");
    assert!(
        !h.sys.join(MODEL_ORIGINS_FILE).exists(),
        "CM3 14: model-origins.ini is not written"
    );
}

// ── CM6m: the four manager changes brief 48 needs (fe/briefs/48, section 4) ──

/// The profile the origin phases seed.
const ORIGIN_PROFILE: &str = "1ffa699d";

/// E2E phase: CM6m 1. Each Downloads row names the profile the job asked for and the
/// repository it asked.
pub(crate) fn cm6m_1_a_row_carries_the_name_and_the_repository_asked() {
    let h = harness(Plan {
        gated: true,
        ..model_only()
    });
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM6m 1: the job starts");
    wait_for("the job running", || {
        row(&h, &job).state == JobState::Running
    });
    let listed = row(&h, &job);
    assert_eq!(
        listed.name, "qwen4",
        "CM6m 1: the row names the profile asked for"
    );
    assert_eq!(
        listed.repo, REPO,
        "CM6m 1: the row names the repository asked for"
    );
    h.release.send(()).expect("release the child");
    wait_for("the job done", || row(&h, &job).state == JobState::Done);
}

/// E2E phase: S8d8a.5. A llama.cpp download's row names no source profile: the source is the
/// profile a Strata prepare started from, and a download starts from none.
pub(crate) fn s8d8a_5_a_llama_row_carries_no_source() {
    let h = harness(Plan {
        gated: true,
        ..model_only()
    });
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("S8d8a.5: the job starts");
    wait_for("the job running", || {
        row(&h, &job).state == JobState::Running
    });
    assert_eq!(
        row(&h, &job).source,
        None,
        "S8d8a.5: a llama.cpp row carries no source"
    );
    h.release.send(()).expect("release the child");
    wait_for("the job done", || row(&h, &job).state == JobState::Done);
}

/// E2E phase: CM6m 2. A start naming a profile the pool already holds is refused
/// `model-profile-name-taken [name]` before the child runs: no job, no transfer.
pub(crate) fn cm6m_2_a_start_refuses_a_taken_name_before_the_child_runs() {
    let h = harness(model_only());
    std::fs::write(
        h.sys.join("models.ini"),
        format!(
            "[{ORIGIN_PROFILE}]\n{} = qwen4\nmodel = /models/other.gguf\n",
            pai_core::profile_ids::MODEL_NAME_KEY
        ),
    )
    .expect("pool");
    let started = h.mgr.start_download(&alice(), request(&[]));
    assert!(
        matches!(&started, Err(ManagerError::Invalid(r))
            if r.key == "model-profile-name-taken" && r.values == vec!["qwen4".to_string()]),
        "CM6m 2: a start with a name another profile holds is refused model-profile-name-taken [qwen4]: {started:?}"
    );
    assert_eq!(
        h.calls.load(Ordering::SeqCst),
        0,
        "CM6m 2: the refused start runs no child"
    );
    assert!(
        h.mgr
            .downloads(&alice())
            .expect("the list answers")
            .is_empty(),
        "CM6m 2: the refused start registers no job"
    );
}

/// E2E phase: CM6m 3a. Discarding a cancelled job takes it off the list, its partial too.
pub(crate) fn cm6m_3a_discard_drops_a_cancelled_job_from_the_list() {
    let h = harness(Plan {
        partial: true,
        ..model_only()
    });
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM6m 3a: a job starts");
    let partial = h.models.join(PARTIAL_REL);
    wait_for("the partial on disk", || partial.is_file());
    h.mgr
        .cancel_download(&alice(), &job)
        .expect("CM6m 3a: the cancel");
    wait_for("the job cancelled", || {
        row(&h, &job).state == JobState::Cancelled
    });
    h.mgr
        .discard_download(&alice(), &job)
        .expect("CM6m 3a: a stopped job can be discarded");
    assert!(
        h.mgr
            .downloads(&alice())
            .expect("the list answers")
            .iter()
            .all(|r| r.job != job),
        "CM6m 3a: a discarded cancelled job leaves the list"
    );
}

/// E2E phase: CM6m 3b (day-one guard). Discarding a done job keeps it listed.
pub(crate) fn cm6m_3b_discard_keeps_a_done_job_listed() {
    let h = harness(model_only());
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM6m 3b: a job starts");
    wait_for("the job done", || row(&h, &job).state == JobState::Done);
    h.mgr
        .discard_download(&alice(), &job)
        .expect("CM6m 3b: a done job can be discarded");
    assert!(
        h.mgr
            .downloads(&alice())
            .expect("the list answers")
            .iter()
            .any(|r| r.job == job && r.state == JobState::Done),
        "CM6m 3b: a done job stays listed after a discard"
    );
}

/// E2E phase: CM6m 3c. Discarding a failed job takes it off the list.
pub(crate) fn cm6m_3c_discard_drops_a_failed_job_from_the_list() {
    let h = harness(Plan {
        panic_once: true,
        ..model_only()
    });
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM6m 3c: a job starts");
    wait_for("the job failed", || row(&h, &job).state == JobState::Failed);
    h.mgr
        .discard_download(&alice(), &job)
        .expect("CM6m 3c: a failed job can be discarded");
    assert!(
        h.mgr
            .downloads(&alice())
            .expect("the list answers")
            .iter()
            .all(|r| r.job != job),
        "CM6m 3c: a discarded failed job leaves the list"
    );
}

/// E2E phase: CM6n 1. A discarded job's id is never issued again: the next start
/// after a discard gets an id that no earlier job had.
pub(crate) fn cm6n_1_a_discarded_jobs_id_is_never_issued_again() {
    let h = harness(Plan {
        panic_once: true,
        ..model_only()
    });
    let first = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM6n 1: a job starts");
    wait_for("the first job failed", || {
        row(&h, &first).state == JobState::Failed
    });
    h.mgr
        .discard_download(&alice(), &first)
        .expect("CM6n 1: a failed job can be discarded");
    let second = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM6n 1: a start after the discard");
    assert_ne!(
        second, first,
        "CM6n 1: the id of a discarded job is not drawn again"
    );
}

/// E2E phase: CM6n 2. A discard removes the staging folder while the jobs lock is
/// held, so a concurrent start cannot see it half removed. The remover records
/// whether `try_lock` on the jobs fails (the lock held elsewhere) at the moment it
/// runs; no sleep, the discard is the only caller.
#[cfg(not(windows))]
pub(crate) fn cm6n_2_a_discard_removes_the_staging_under_the_jobs_lock() {
    use std::sync::TryLockError;
    let seen: Arc<Mutex<Vec<(PathBuf, bool)>>> = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let remover = Box::new(move |path: &Path, jobs: &Mutex<Vec<Job>>| {
        let held = matches!(jobs.try_lock(), Err(TryLockError::WouldBlock));
        log.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((path.to_path_buf(), held));
        std::fs::remove_dir_all(path)
    });
    let h = harness_built(
        Plan {
            partial: true,
            ..model_only()
        },
        move |m| m.with_staging_remover(remover),
    );
    let job = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM6n 2: a job starts");
    let partial = h.models.join(PARTIAL_REL);
    wait_for("the partial on disk", || partial.is_file());
    h.mgr
        .cancel_download(&alice(), &job)
        .expect("CM6n 2: the cancel");
    wait_for("the job cancelled", || {
        row(&h, &job).state == JobState::Cancelled
    });
    h.mgr
        .discard_download(&alice(), &job)
        .expect("CM6n 2: a stopped job can be discarded");
    let calls = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert_eq!(
        calls.len(),
        1,
        "CM6n 2: the discard removes the staging folder once"
    );
    assert_eq!(
        calls[0].0,
        h.models.join(".pai-downloads"),
        "CM6n 2: the folder removed is the staging folder"
    );
    assert!(
        calls[0].1,
        "CM6n 2: the jobs lock is held while the staging folder is removed"
    );
}

/// E2E phase: CM6n 3 (review). A discard of a stopped job refuses `download-running`
/// while another job runs, and the running job's partial stays in the shared
/// staging folder.
#[cfg(not(windows))]
pub(crate) fn cm6n_3_a_discard_refuses_while_another_job_runs() {
    let h = harness(Plan {
        partial: true,
        ..model_only()
    });
    let stopped = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM6n 3: a job starts");
    let partial = h.models.join(PARTIAL_REL);
    wait_for("the stopped job's partial on disk", || partial.is_file());
    h.mgr
        .cancel_download(&alice(), &stopped)
        .expect("CM6n 3: the cancel");
    wait_for("the stopped job cancelled", || {
        row(&h, &stopped).state == JobState::Cancelled
    });
    std::fs::remove_file(&partial).expect("CM6n 3: the stopped job's partial goes");
    let running = h
        .mgr
        .start_download(&alice(), request(&[]))
        .expect("CM6n 3: a second job starts");
    wait_for("the running job's partial on disk", || partial.is_file());
    let refused = h.mgr.discard_download(&alice(), &stopped);
    assert!(
        matches!(&refused, Err(ManagerError::Invalid(r)) if r.key == "download-running"),
        "CM6n 3: a discard is refused download-running while another job runs: {refused:?}"
    );
    assert!(
        partial.is_file(),
        "CM6n 3: the running job's partial survives the refused discard"
    );
    h.mgr
        .cancel_download(&alice(), &running)
        .expect("CM6n 3: the running job is cancelled to end the phase");
}

/// Seeds one model profile whose `model` is the placed file, and its origin row when
/// `with_row` holds.
fn seed_origin(h: &Harness, with_row: bool) {
    let model = h.models.join(MODEL_REL);
    std::fs::write(
        h.sys.join("models.ini"),
        format!("[{ORIGIN_PROFILE}]\nmodel = {}\n", model.display()),
    )
    .expect("pool");
    if with_row {
        let section = origin_section(MODEL_REL, REPO, "Q8_0", COMMIT, &["mmproj".to_string()]);
        std::fs::write(h.sys.join(MODEL_ORIGINS_FILE), section).expect("origins");
    }
}

/// E2E phase: CM6m 4a. A read of a profile's origin answers the row of its model file
/// in `model-origins.ini`: repository, tag, commit and sidecars.
pub(crate) fn cm6m_4a_model_origin_reads_the_row_of_the_profiles_model_file() {
    let h = harness(model_only());
    seed_origin(&h, true);
    let origin = h
        .mgr
        .model_origin(&alice(), ORIGIN_PROFILE)
        .expect("CM6m 4a: the origin read answers");
    assert_eq!(
        origin,
        Some(ModelOrigin {
            repo: REPO.into(),
            tag: "Q8_0".into(),
            commit: COMMIT.into(),
            sidecars: vec!["mmproj".into()],
        }),
        "CM6m 4a: the origin is the row keyed by the profile's model file"
    );
}

/// E2E phase: CM6m 4b. A profile whose model file has no origin row reads `None`.
pub(crate) fn cm6m_4b_a_profile_without_an_origin_row_reads_none() {
    let h = harness(model_only());
    seed_origin(&h, false);
    assert_eq!(
        h.mgr
            .model_origin(&alice(), ORIGIN_PROFILE)
            .expect("CM6m 4b: the origin read answers"),
        None,
        "CM6m 4b: a file with no origin row has no origin"
    );
}

/// E2E phase: CM6m 4c. A profile the pool does not hold is refused, never read as `None`.
pub(crate) fn cm6m_4c_an_unknown_profile_is_refused_not_read_as_none() {
    let h = harness(model_only());
    seed_origin(&h, true);
    let read = h.mgr.model_origin(&alice(), "deadbeef");
    assert!(
        matches!(&read, Err(ManagerError::Invalid(r))
            if r.key == "no-model-profile-named" && r.values == vec!["deadbeef".to_string()]),
        "CM6m 4c: an unknown profile is refused no-model-profile-named [deadbeef]: {read:?}"
    );
}

/// NB3 D2: a start naming a profile the RECORD holds, with no name in the pool's form, is refused
/// `model-profile-name-taken [name]` before the child runs.
pub(crate) fn nb3_d2_a_start_refuses_a_name_held_only_by_the_record() {
    let h = harness(model_only());
    std::fs::write(
        h.sys.join("models.ini"),
        format!("[{ORIGIN_PROFILE}]\nmodel = /models/other.gguf\n"),
    )
    .expect("pool");
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    std::fs::write(
        crate::paths::model_profiles_ini(),
        format!("[{ORIGIN_PROFILE}]\ndisplay-name = qwen4\n"),
    )
    .expect("the record");
    let started = h.mgr.start_download(&alice(), request(&[]));
    assert!(
        matches!(&started, Err(ManagerError::Invalid(r))
            if r.key == "model-profile-name-taken" && r.values == vec!["qwen4".to_string()]),
        "a start with the record's name is refused: {started:?}"
    );
    assert_eq!(h.calls.load(Ordering::SeqCst), 0, "no child runs");
}
