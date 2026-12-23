//! CM3 (ARCHITECTURE.md "An instance serves only its own model profiles",
//! decisions 2 to 6): the manager's model downloads. One job at a time on the
//! node: [`Manager::start_download`] registers the job and runs its child on a
//! thread, the child fetches the files as the instance account (the hidden
//! `pai-manager download-job` subcommand, DW2's privilege drop) and places them
//! under ModelsDir's four subfolders; on success the manager checks every
//! placed path, creates the model profile that names them and writes the origin
//! row (`model-origins.ini`, decision 5). A cancel keeps the partial (the child
//! is stopped by EOF on its stdin, which llama.cpp resumes from);
//! [`Manager::discard_download`] drops a stopped job's partials.
//!
//! On Windows the four verbs answer the keyed refusal `not-on-this-os`
//! (decision 13): there the job would run as LocalSystem in a folder every
//! instance account can modify, and dropping to an instance's virtual account
//! is not available outside its service.

#[cfg(not(windows))]
use crate::manager::service::Action;
use crate::manager::service::{
    AsRequester, Authority, Manager, ManagerError, Resolver, ServiceControl,
};
use pai_core::hf::HfError;
#[cfg(unix)]
use pai_core::hf::Sidecar;
#[cfg(not(windows))]
use pai_core::hf_download::PARTIALS_DIR;
use pai_core::hf_download::{Downloaded, Progress};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
#[cfg(not(windows))]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
#[cfg(not(windows))]
use std::sync::Mutex;

/// The origin file of decision 5, in the engine's config folder, written by the
/// manager only.
pub const MODEL_ORIGINS_FILE: &str = "model-origins.ini";

/// What a start asks for: the repository, the candidate's file, the sidecar
/// kinds (`mtp`, `dflash`, `dspark`, and `mmproj` for the projector) and the
/// display name of the profile the job creates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRequest {
    pub repo: String,
    pub file: String,
    pub sidecars: Vec<String>,
    pub name: String,
}

/// The origin of a profile's model file (CM6m 4): the repository, the tag and
/// the commit its download fetched, and the sidecar kinds it took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelOrigin {
    pub repo: String,
    pub tag: String,
    pub commit: String,
    pub sidecars: Vec<String>,
}

/// What a finished child reports besides its placed files: the tag the listing
/// matched and the commit it fetched (the origin row's, decision 5).
#[derive(Debug)]
pub struct ChildResult {
    pub downloaded: Downloaded,
    pub tag: String,
    pub commit: String,
}

/// The seam of the download child. The production implementation spawns the
/// hidden `download-job` subcommand as the instance account; a test implements
/// it in-process (as the CM3 tests' fake download child does).
pub trait DownloadChild: Send + Sync {
    fn run(
        &self,
        request: &DownloadRequest,
        models_dir: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(&Progress),
    ) -> Result<ChildResult, HfError>;
}

/// A job's state as the list reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Running,
    Done,
    Failed,
    Cancelled,
}

/// One row of the jobs list: progress in bytes, the profile a done job created,
/// the error of a failed one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRow {
    pub job: String,
    pub state: JobState,
    pub done: u64,
    pub total: u64,
    pub profile: Option<String>,
    pub error: Option<String>,
    /// CM6m 1: the profile name the job asked for.
    pub name: String,
    /// CM6m 1: the repository the job asked for.
    pub repo: String,
    /// S8d3: the engine the job prepares for, `llama.cpp` or `strata`.
    pub engine: String,
    /// S8d3: the last step title a Strata job sent, its own words, shown as data.
    pub phase: Option<String>,
    /// S8d3: the Shadow a Strata job added (`<instance profile>/<model id>`), set with the profile.
    pub shadow: Option<String>,
    /// S8d8a: the llama.cpp model profile a Strata prepare started from; none for a llama.cpp download.
    pub source: Option<String>,
    /// SD107: the name of the Shadow a Strata job added.
    pub shadow_name: Option<String>,
}

#[cfg(not(windows))]
struct JobInner {
    id: String,
    /// CM6m 1: the profile name and the repository the job asked for, held
    /// for the row's whole life.
    name: String,
    repo: String,
    /// S8d3: the engine the job prepares for (`llama.cpp` or `strata`).
    engine: &'static str,
    /// NS6a: the models folder the job started in, read under the jobs lock at
    /// its start and kept for its whole life: the job stages, places and is
    /// discarded against that folder, whatever the setting says by then.
    models_dir: PathBuf,
    cancel: AtomicBool,
    done: AtomicU64,
    total: AtomicU64,
    state: Mutex<JobState>,
    profile: Mutex<Option<String>>,
    error: Mutex<Option<String>>,
    /// S8d3: the last step title a Strata job sent.
    phase: Mutex<Option<String>>,
    /// S8d3: the Shadow a Strata job added.
    shadow: Mutex<Option<String>>,
    shadow_name: Mutex<Option<String>>,
    /// S8d8a: the llama.cpp model profile a Strata prepare started from, set at its registration.
    source: Mutex<Option<String>>,
}

/// One download job of the node: its state and progress behind atomics and
/// mutexes, so the list reads a row while the job's thread writes it. Cheap to
/// clone: every clone shares the one job. The id comes from the counter
/// [`Manager::start_download`] reads and bumps under the jobs lock (CM6n 1),
/// `dl{n:08x}` from 1, so a discarded job's id is never issued again.
#[cfg(not(windows))]
#[derive(Clone)]
pub struct Job {
    inner: Arc<JobInner>,
}

/// The folder remover a discard runs while it holds the jobs lock (CM6n 2):
/// the staging folder, and the jobs lock itself, so a wired remover sees the
/// lock held. Wired on the manager with `with_staging_remover`.
#[cfg(not(windows))]
pub(super) type StagingRemover =
    Box<dyn Fn(&Path, &Mutex<Vec<Job>>) -> std::io::Result<()> + Send + Sync>;

#[cfg(not(windows))]
impl Job {
    fn new(
        id: String,
        name: String,
        repo: String,
        models_dir: PathBuf,
        engine: &'static str,
    ) -> Self {
        Self {
            inner: Arc::new(JobInner {
                id,
                name,
                repo,
                engine,
                models_dir,
                cancel: AtomicBool::new(false),
                done: AtomicU64::new(0),
                total: AtomicU64::new(0),
                state: Mutex::new(JobState::Running),
                profile: Mutex::new(None),
                error: Mutex::new(None),
                phase: Mutex::new(None),
                shadow: Mutex::new(None),
                shadow_name: Mutex::new(None),
                source: Mutex::new(None),
            }),
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn id(&self) -> String {
        self.inner.id.clone()
    }

    /// The progress of the job's current label, as the child reports it.
    #[cfg(target_os = "linux")]
    pub(super) fn set_progress(&self, done: u64, total: u64) {
        self.inner.done.store(done, Ordering::SeqCst);
        self.inner.total.store(total, Ordering::SeqCst);
    }

    #[cfg(target_os = "linux")]
    pub(super) fn set_phase(&self, title: &str) {
        *self.inner.phase.lock().unwrap_or_else(|e| e.into_inner()) = Some(title.to_string());
    }

    /// S8d8a: names the llama.cpp model profile a Strata prepare started from, at its registration.
    #[cfg(target_os = "linux")]
    pub(super) fn set_source(&self, profile: &str) {
        *self.inner.source.lock().unwrap_or_else(|e| e.into_inner()) = Some(profile.to_string());
    }

    /// Ends the job done, naming its profile and, when it added one, its Shadow. Both are set
    /// before the state, so a done row always names them.
    #[cfg(target_os = "linux")]
    pub(super) fn succeed(&self, profile: String, shadow: Option<(String, String)>) {
        *self.inner.profile.lock().unwrap_or_else(|e| e.into_inner()) = Some(profile);
        let (section, name) = shadow.unzip();
        *self.inner.shadow.lock().unwrap_or_else(|e| e.into_inner()) = section;
        *self
            .inner
            .shadow_name
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = name;
        self.set_state(JobState::Done);
    }

    fn is_running(&self) -> bool {
        Self::state_of(self) == JobState::Running
    }

    fn state_of(job: &Job) -> JobState {
        *job.inner.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn set_state(&self, state: JobState) {
        *self.inner.state.lock().unwrap_or_else(|e| e.into_inner()) = state;
    }

    fn cancel_now(&self) {
        self.inner.cancel.store(true, Ordering::SeqCst);
    }

    /// S8d4: whether a cancel was asked of this job; a Strata prepare ends `Cancelled` on it.
    #[cfg(target_os = "linux")]
    pub(super) fn is_cancelled(&self) -> bool {
        self.inner.cancel.load(Ordering::SeqCst)
    }

    pub(super) fn fail(&self, text: &str) {
        *self.inner.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(text.to_string());
        self.set_state(JobState::Failed);
    }

    fn row(&self) -> DownloadRow {
        DownloadRow {
            job: self.inner.id.clone(),
            name: self.inner.name.clone(),
            repo: self.inner.repo.clone(),
            engine: self.inner.engine.to_string(),
            phase: self
                .inner
                .phase
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            shadow: self
                .inner
                .shadow
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            source: self
                .inner
                .source
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            shadow_name: self
                .inner
                .shadow_name
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            state: Self::state_of(self),
            done: self.inner.done.load(Ordering::SeqCst),
            total: self.inner.total.load(Ordering::SeqCst),
            profile: self
                .inner
                .profile
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            error: self
                .inner
                .error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        }
    }
}

/// Whether any job runs (NS6a: the models-folder save checks it under the
/// jobs lock it takes after `writing`, the same lock a start reads its folder
/// under).
#[cfg(not(windows))]
pub(super) fn any_job_running(jobs: &[Job]) -> bool {
    jobs.iter().any(Job::is_running)
}

/// Fails its job on the way out when the job is still `Running` (CM3 D3): a
/// panic in the download child or in [`finish_job`] ends the job's thread
/// mid-job, and a job left `Running` would refuse every later start
/// `download-busy`. The text is the one a job that answered nothing carries.
#[cfg(not(windows))]
pub(super) struct JobEndsRunning<'a> {
    pub(super) job: &'a Job,
}

#[cfg(not(windows))]
impl Drop for JobEndsRunning<'_> {
    fn drop(&mut self) {
        if self.job.is_running() {
            self.job.fail(&crate::strings::t("download-job-no-result"));
        }
    }
}

/// The refusal of a start while a job runs: one network and disk heavy job on the node at a time.
#[cfg(not(windows))]
fn busy_refusal() -> ManagerError {
    ManagerError::Invalid(pai_core::checks::Refusal {
        key: "download-busy",
        values: Vec::new(),
    })
}

/// The four subfolders a placed file must sit in (`pai_core::hf_download`'s
/// `Category`, the layout decision 2 places the files in).
pub(super) fn placed_subfolders() -> [&'static str; 4] {
    use pai_core::hf_download::Category;
    [
        Category::Model.subdir(),
        Category::Mmproj.subdir(),
        Category::Mtp.subdir(),
        Category::Dflash.subdir(),
    ]
}

/// The `(key, value)` pairs of the model profile a download creates (decision
/// 4): `model` always, `mmproj` when a projector was fetched, `model-draft` and
/// `spec-type` when a drafter was. No download key (`hf-repo`, `hf-file`,
/// `model-url`, ...) ever rides along: the profile names files, not sources.
pub fn profile_values(downloaded: &Downloaded) -> Vec<(String, String)> {
    let mut out = vec![("model".to_string(), downloaded.model.display().to_string())];
    if let Some(path) = &downloaded.mmproj {
        out.push(("mmproj".to_string(), path.display().to_string()));
    }
    if let Some((kind, path)) = &downloaded.draft {
        out.push(("model-draft".to_string(), path.display().to_string()));
        out.push(("spec-type".to_string(), kind.spec_type().to_string()));
    }
    out
}

/// The refusal of a placed path the job reported that is not one of ModelsDir's
/// four subfolders' regular files: missing, a link or outside (decision 4: the
/// manager checks every path before any profile names it).
fn placed_path_refused(path: &Path) -> ManagerError {
    ManagerError::Invalid(pai_core::checks::Refusal {
        key: "download-placed-path-refused",
        values: vec![path.display().to_string()],
    })
}

/// The refusal of a cancel or discard of a job the manager no longer holds
/// (CM6): the keyed `download-unknown` naming the job, so the bff answers its
/// 404 rather than a transport failure.
#[cfg(not(windows))]
fn unknown_job(job: &str) -> ManagerError {
    ManagerError::Invalid(pai_core::checks::Refusal {
        key: "download-unknown",
        values: vec![job.to_string()],
    })
}

/// Whether every path the child reported is a regular file below one of
/// ModelsDir's four subfolders (decision 4: the manager checks every path
/// before any profile names it): every component of the path under ModelsDir
/// is plain and the first is one of the four subfolders (CM3 D1: a `..` names
/// no placed file even when a file sits where it resolves), and the canonical
/// path, every link followed, is the canonical ModelsDir with the reported
/// relative path (CM3 D1: a symlinked folder resolves elsewhere and its target
/// is never read). The last component is checked with `symlink_metadata`: a
/// link's own metadata is not a file.
pub fn check_placed(downloaded: &Downloaded, models_dir: &Path) -> Result<(), ManagerError> {
    use std::path::Component;
    let subfolders = placed_subfolders();
    let mut paths = vec![downloaded.model.clone()];
    paths.extend(downloaded.mmproj.iter().cloned());
    if let Some((_, path)) = &downloaded.draft {
        paths.push(path.clone());
    }
    // The canonical ModelsDir, so a link above it reads the same on both sides.
    let canonical_models = std::fs::canonicalize(models_dir);
    for path in paths {
        let rel = path
            .strip_prefix(models_dir)
            .map_err(|_| placed_path_refused(&path))?;
        if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(placed_path_refused(&path));
        }
        let placed = rel.components().next().and_then(|c| {
            c.as_os_str()
                .to_str()
                .filter(|name| subfolders.contains(name))
                .map(|_| ())
        });
        if placed.is_none() {
            return Err(placed_path_refused(&path));
        }
        let canonical = std::fs::canonicalize(&path);
        let placed_under = match (&canonical_models, &canonical) {
            (Ok(models), Ok(canonical)) => models.join(rel) == *canonical,
            _ => false,
        };
        if !placed_under {
            return Err(placed_path_refused(&path));
        }
        let meta = std::fs::symlink_metadata(&path).map_err(|_| placed_path_refused(&path))?;
        if !meta.is_file() {
            return Err(placed_path_refused(&path));
        }
    }
    Ok(())
}

/// The section of the origin file for the placed file `path` (its path relative
/// to ModelsDir, decision 5): the repository, the tag, the commit the job
/// fetched and the sidecar kinds it took.
pub fn origin_section(
    path: &str,
    repo: &str,
    tag: &str,
    commit: &str,
    sidecars: &[String],
) -> String {
    let eol = "\n";
    format!(
        "[{path}]{eol}repo = {repo}{eol}tag = {tag}{eol}commit = {commit}{eol}sidecars = {}{eol}",
        sidecars.join(",")
    )
}

/// `path` relative to `root`, `/`-separated: the origin row's section name.
pub(super) fn relative_to(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// The failure text a job row carries: a refusal encodes to its key and values
/// (the client decodes it, as `error_reply` does), an I/O failure names the
/// kind that failed, anything else the job simply ended without its result.
#[cfg(not(windows))]
pub(super) fn failure_text(error: &ManagerError) -> String {
    match error {
        ManagerError::Invalid(refusal) => refusal.encode(),
        ManagerError::Io(kind) => crate::strings::fill("client-io-failed", &[&kind.to_string()]),
        _ => crate::strings::t("download-job-no-result"),
    }
}

/// Whether a text of the child's result can go into the files the job writes,
/// the profile's values and the origin row (CM3 D4): no control character (a
/// line break forges the next line of an INI file), no `[` or `]` (the
/// section header's brackets) and no `;` or `#` (the INI readers, ours and
/// llama-server's, cut a value there).
pub(super) fn writable_result_text(text: &str) -> bool {
    !text.contains(['[', ']', ';', '#']) && !text.chars().any(char::is_control)
}

/// The texts of a child result that go into the files the job writes: the
/// repository, the tag and the commit (the origin row's values) and every
/// placed path (the profile's values and the origin row's section name).
#[cfg(not(windows))]
fn result_texts(child: &ChildResult) -> Vec<String> {
    let downloaded = &child.downloaded;
    let mut out = vec![
        downloaded.repo.clone(),
        child.tag.clone(),
        child.commit.clone(),
        downloaded.model.display().to_string(),
    ];
    if let Some(path) = &downloaded.mmproj {
        out.push(path.display().to_string());
    }
    if let Some((_, path)) = &downloaded.draft {
        out.push(path.display().to_string());
    }
    out
}

/// The job's end on its own thread: a cancel keeps the partial and ends the job
/// `Cancelled`; any other child error fails it; a success is checked first
/// (decision 4), then the origin row is written and the profile drawn and
/// written over it, so a job that failed to write its origin names no profile
/// (CM3 D4). The profile and the origin are set only once both hold, so a done
/// job always names its profile.
#[cfg(not(windows))]
fn finish_job<S: ServiceControl, A: Authority, R: Resolver>(
    this: &Arc<Manager<S, A, R>>,
    job: &Job,
    models_dir: &Path,
    request: &DownloadRequest,
    result: Result<ChildResult, HfError>,
) {
    let child = match result {
        Ok(child) => child,
        Err(HfError::Cancelled) => {
            job.set_state(JobState::Cancelled);
            return;
        }
        Err(e) => {
            job.fail(&e.to_string());
            return;
        }
    };
    // CM3 D4: a result the files cannot hold fails the job before anything is
    // written: no profile, no origin row, the pool untouched.
    if result_texts(&child)
        .iter()
        .any(|text| !writable_result_text(text))
    {
        job.fail(&crate::strings::t("download-job-no-result"));
        return;
    }
    if let Err(e) = check_placed(&child.downloaded, models_dir) {
        job.fail(&failure_text(&e));
        return;
    }
    let answer = (|| -> Result<String, ManagerError> {
        let rel = relative_to(&child.downloaded.model, models_dir);
        let section = origin_section(
            &rel,
            &child.downloaded.repo,
            &child.tag,
            &child.commit,
            &request.sidecars,
        );
        let origins = crate::paths::engine_config_dir().join(MODEL_ORIGINS_FILE);
        pai_core::ini::replace_section(&origins, &rel, &section)
            .map_err(|e| ManagerError::Io(e.kind()))?;
        this.write_downloaded_profile(&request.name, &profile_values(&child.downloaded))
    })();
    match answer {
        Ok(id) => {
            *job.inner.profile.lock().unwrap_or_else(|e| e.into_inner()) = Some(id);
            job.set_state(JobState::Done);
        }
        Err(e) => job.fail(&failure_text(&e)),
    }
}

#[cfg(windows)]
fn not_on_this_os() -> ManagerError {
    ManagerError::Invalid(pai_core::checks::Refusal {
        key: "not-on-this-os",
        values: Vec::new(),
    })
}

impl<S: ServiceControl, A: Authority, R: Resolver> Manager<S, A, R> {
    /// This manager running its download jobs with `child`, in place of the
    /// none it starts with. The daemon wires [`DownloadSpawner`]; a test wires
    /// its fake. On Windows there is no job (the verbs answer
    /// `not-on-this-os`), so the child is dropped.
    #[cfg(not(windows))]
    pub fn with_download_child(mut self, child: impl DownloadChild + 'static) -> Self {
        self.download_child = Some(Arc::new(child));
        self
    }

    /// On Windows the four verbs answer `not-on-this-os` before anything else,
    /// so a wired child is refused there too (CM3 9).
    #[cfg(windows)]
    pub fn with_download_child(self, _child: impl DownloadChild + 'static) -> Self {
        self
    }

    /// `StartDownloadAs` (CM3): starts one download job and answers its id. One
    /// job at a time on the node: a second start while one runs is refused
    /// `download-busy`. The job runs on its own thread; the answer comes from
    /// [`Manager::downloads`]. On Windows the verb answers `not-on-this-os`
    /// (decision 13).
    pub fn start_download<W: AsRequester>(
        self: &Arc<Self>,
        who: &W,
        request: DownloadRequest,
    ) -> Result<String, ManagerError>
    where
        // The job's thread carries the manager and its child.
        S: Send + Sync + 'static,
        A: Send + Sync + 'static,
        R: Send + Sync + 'static,
    {
        #[cfg(windows)]
        {
            let _ = (who, request);
            Err(not_on_this_os())
        }
        #[cfg(not(windows))]
        {
            self.begin_download(who, request)
        }
    }

    /// The body of [`Manager::start_download`] off Windows: the gate, the name
    /// rule (judged before the download runs, so a bad name costs no transfer),
    /// the busy check and the registration in one step (the job is `Running`
    /// before the verb answers, so a racing second start sees it), then the
    /// child on its own thread.
    #[cfg(not(windows))]
    fn begin_download<W: AsRequester>(
        self: &Arc<Self>,
        who: &W,
        request: DownloadRequest,
    ) -> Result<String, ManagerError>
    where
        S: Send + Sync + 'static,
        A: Send + Sync + 'static,
        R: Send + Sync + 'static,
    {
        let who = who.as_requester();
        self.authorize_as(&who, Action::Configure)?;
        pai_core::profile_ids::check_name(pai_core::profile_ids::Kind::Model, &request.name)
            .map_err(ManagerError::Invalid)?;
        // CM3 14: the request's texts join the files the job writes (the origin
        // row's values), so they are held to the rule a child result is, and a
        // text that fails it is refused at start: no job registered, nothing
        // written.
        let names = [&request.repo, &request.file]
            .into_iter()
            .map(|text| ("download-name-unwritable", text));
        let sidecars = request
            .sidecars
            .iter()
            .map(|text| ("download-placed-path-refused", text));
        for (key, text) in names.chain(sidecars) {
            if !writable_result_text(text) {
                return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                    key,
                    values: vec![text.to_string()],
                }));
            }
        }
        // CM6m 2: a name another model profile already holds is refused before
        // the child runs, so a taken name costs no transfer: no job registered,
        // nothing fetched.
        let pool =
            super::service::read_models_pool_of(&self.dirs(), pai_core::engine::Engine::LlamaCpp)?;
        let taken = pai_core::ini::parse_sections(&pool).iter().any(|section| {
            let name = pai_core::profile_ids::display_name(
                &pai_core::ini::section_keys(&pool, &section.id),
                pai_core::profile_ids::Kind::Model,
                &section.id,
            );
            name.eq_ignore_ascii_case(&request.name)
        });
        if taken {
            return Err(super::service::one_value_refusal(
                "model-profile-name-taken",
                &request.name,
            ));
        }
        // The child is looked up before the job is registered (CM3 D2): a
        // refused start leaves no job Running, so a second start is refused the
        // same way and not `download-busy`.
        // A start while a job runs is `download-busy` whatever the wiring says (S8d3: a prepare is
        // a job too, and a node with no child wired still refuses a second job as busy).
        self.refuse_while_busy()?;
        let child = self.download_child.clone().ok_or_else(|| {
            ManagerError::Invalid(pai_core::checks::Refusal {
                key: "download-child-not-wired",
                values: Vec::new(),
            })
        })?;
        let (job, models_dir) = self.register_job(&request.name, &request.repo, "llama.cpp")?;
        let this = Arc::clone(self);
        let id = job.inner.id.clone();
        std::thread::spawn(move || {
            // CM3 D3: a panic in the child or in `finish_job` ends the thread
            // mid-job; the guard fails a job still `Running` on the way out, so
            // it never refuses the next start `download-busy`.
            let _end = JobEndsRunning { job: &job };
            let result = child.run(&request, &models_dir, &job.inner.cancel, &mut |progress| {
                job.inner.done.store(progress.done, Ordering::SeqCst);
                job.inner.total.store(progress.total, Ordering::SeqCst);
            });
            finish_job(&this, &job, &models_dir, &request, result);
        });
        Ok(id)
    }

    /// `download-busy` while any job runs (the answer of [`Self::register_job`], asked first).
    #[cfg(not(windows))]
    pub(super) fn refuse_while_busy(&self) -> Result<(), ManagerError> {
        let jobs = self.download_jobs.lock().unwrap_or_else(|e| e.into_inner());
        if jobs.iter().any(Job::is_running) {
            return Err(busy_refusal());
        }
        Ok(())
    }

    /// The one-job rule and the registration of a new job (CM3, S8d3), under the jobs lock: a job
    /// running refuses `download-busy`, else the id is drawn, the job is registered `Running` and
    /// answered with the models folder it keeps. Both kinds of job start here, so no two run at once.
    #[cfg(not(windows))]
    pub(super) fn register_job(
        &self,
        name: &str,
        repo: &str,
        engine: &'static str,
    ) -> Result<(Job, PathBuf), ManagerError> {
        let mut jobs = self.download_jobs.lock().unwrap_or_else(|e| e.into_inner());
        if jobs.iter().any(Job::is_running) {
            return Err(busy_refusal());
        }
        // NS6a: the folder is read under this same lock, so a save that changes it (under
        // `writing`, then this lock) either ran before (the job is running: the save is refused
        // busy) or runs after (the job reads the new folder). The job keeps it for its whole life.
        let models_dir = PathBuf::from(self.models_dir());
        // CM6n 1: the id comes from the counter read and bumped under this same lock, so a
        // discarded job's id is never issued again.
        let draw = self.next_job.fetch_add(1, Ordering::SeqCst);
        let id = format!("dl{draw:08x}");
        let job = Job::new(
            id,
            name.to_string(),
            repo.to_string(),
            models_dir.clone(),
            engine,
        );
        jobs.push(job.clone());
        Ok((job, models_dir))
    }

    /// `ModelOrigin` (CM6m 4): the origin row of profile `profile`'s model file,
    /// `None` when the file has no row. An id the pool does not name is refused
    /// `no-model-profile-named`, never read as `None`. On Windows the verb
    /// answers `not-on-this-os`.
    pub fn model_origin<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
    ) -> Result<Option<ModelOrigin>, ManagerError> {
        #[cfg(windows)]
        {
            let _ = (who, profile);
            Err(not_on_this_os())
        }
        #[cfg(not(windows))]
        {
            let who = who.as_requester();
            self.authorize_as(&who, Action::Configure)?;
            let dir = crate::paths::engine_config_dir();
            let sections = pai_core::ini::read_all(&dir.join("models.ini"));
            let Some(target) = sections.iter().find(|s| s.id.eq_ignore_ascii_case(profile)) else {
                return Err(super::service::one_value_refusal(
                    "no-model-profile-named",
                    profile,
                ));
            };
            let Some(model) = target.keys.get("model") else {
                return Ok(None);
            };
            let rel = relative_to(Path::new(model), &PathBuf::from(self.models_dir()));
            let row = pai_core::ini::read_section(&dir.join(MODEL_ORIGINS_FILE), &rel);
            if row.is_empty() {
                return Ok(None);
            }
            let list = |key: &str| {
                row.get(key)
                    .map(|value| {
                        value
                            .split(',')
                            .map(str::trim)
                            .filter(|part| !part.is_empty())
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default()
            };
            Ok(Some(ModelOrigin {
                repo: row.get("repo").cloned().unwrap_or_default(),
                tag: row.get("tag").cloned().unwrap_or_default(),
                commit: row.get("commit").cloned().unwrap_or_default(),
                sidecars: list("sidecars"),
            }))
        }
    }

    /// `DownloadsAs` (CM3): the node's download jobs with their progress, in
    /// start order. On Windows the verb answers `not-on-this-os`.
    pub fn downloads<W: AsRequester>(&self, who: &W) -> Result<Vec<DownloadRow>, ManagerError> {
        #[cfg(windows)]
        {
            let _ = who;
            Err(not_on_this_os())
        }
        #[cfg(not(windows))]
        {
            let who = who.as_requester();
            self.authorize_as(&who, Action::Configure)?;
            Ok(self
                .download_jobs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .map(Job::row)
                .collect())
        }
    }

    /// `CancelDownloadAs` (CM3): stops a running job; the partial is kept, so a
    /// retry resumes from it. An unknown job is refused `download-unknown`
    /// naming it (CM6); a stopped job answers nothing. On Windows the verb
    /// answers `not-on-this-os`.
    pub fn cancel_download<W: AsRequester>(&self, who: &W, job: &str) -> Result<(), ManagerError> {
        #[cfg(windows)]
        {
            let _ = (who, job);
            Err(not_on_this_os())
        }
        #[cfg(not(windows))]
        {
            let who = who.as_requester();
            self.authorize_as(&who, Action::Configure)?;
            let jobs = self.download_jobs.lock().unwrap_or_else(|e| e.into_inner());
            let found = jobs
                .iter()
                .find(|j| j.inner.id == job)
                .ok_or_else(|| unknown_job(job))?;
            if found.is_running() {
                found.cancel_now();
            }
            Ok(())
        }
    }

    /// `DiscardDownloadAs` (CM3): drops a stopped job's partials (the staging
    /// folder under the folder the job started in, NS6a, decision 2: a profile
    /// exists only after its job succeeded and the job removed its staging
    /// then, so what is left belongs to the failed or cancelled jobs). While
    /// any job runs the verb refuses `download-running` (the staging folder is
    /// shared, so it is removed only while no job runs); an unknown job is
    /// refused `download-unknown` naming it (CM6). On Windows the verb answers
    /// `not-on-this-os`.
    pub fn discard_download<W: AsRequester>(&self, who: &W, job: &str) -> Result<(), ManagerError> {
        #[cfg(windows)]
        {
            let _ = (who, job);
            Err(not_on_this_os())
        }
        #[cfg(not(windows))]
        {
            let who = who.as_requester();
            self.authorize_as(&who, Action::Configure)?;
            // CM6n 2: ONE guard of the jobs lock for the running check, the
            // removal and the retain, so a concurrent start never sees the
            // staging half removed.
            let mut jobs = self.download_jobs.lock().unwrap_or_else(|e| e.into_inner());
            // NS6a: the staging is the folder the job started in, kept on the
            // job: a discard after a models-folder change drops the old
            // folder's partial, never the new folder's.
            let (models_dir, engine) = {
                let found = jobs
                    .iter()
                    .find(|j| j.inner.id == job)
                    .ok_or_else(|| unknown_job(job))?;
                // The staging folder is shared: removing it while any job runs
                // would delete that job's partial, so any running job refuses.
                if jobs.iter().any(|j| j.is_running()) {
                    return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                        key: "download-running",
                        values: Vec::new(),
                    }));
                }
                (found.inner.models_dir.clone(), found.inner.engine)
            };
            // S8d4 (decision 6): a Strata row removes its own partials and job folders; a
            // llama.cpp row drops the staging folder as before.
            if engine == "strata" {
                super::strata_prepare::discard_strata_leftovers(&models_dir)?;
            } else {
                match (self.staging_remover)(&models_dir.join(PARTIALS_DIR), &self.download_jobs) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(ManagerError::Io(e.kind())),
                }
            }
            // CM6m 3: every stopped job that is not done leaves the list with
            // its partials; a done job stays listed, naming the profile it
            // created, and a running job is never dropped here (the check above
            // refuses while any job runs, so none is listed at this point).
            jobs.retain(|held| matches!(Job::state_of(held), JobState::Done | JobState::Running));
            Ok(())
        }
    }
}

// ── The job child: `pai-manager download-job` ────────────────────────────────
//
// The child runs as the instance account (decision 2) and speaks a JSON-line
// protocol on its stdout: one `{"progress": {...}}` line per reported position,
// then ONE final line, `{"result": {...}}` with the placed files and exit 0, or
// `{"error": "..."}` with exit 1. The parent cancels by CLOSING the child's
// stdin: EOF makes the child stop its download (llama.cpp keeps the partial for
// a range-request resume) and answer the error line. The token rides `HF_TOKEN`
// in the environment, never an argv (M5g).

/// The sidecar kinds the job takes beside `mmproj`, as the request lists them
/// (one comma-separated argv): the projector wish and the first parseable
/// drafter kind.
#[cfg(unix)]
fn wanted_sidecars(sidecars: &str) -> (bool, Option<Sidecar>) {
    let kinds: Vec<&str> = sidecars
        .split(',')
        .map(str::trim)
        .filter(|kind| !kind.is_empty())
        .collect();
    let mmproj = kinds.iter().any(|kind| kind.eq_ignore_ascii_case("mmproj"));
    let sidecar = kinds
        .iter()
        .filter(|kind| !kind.eq_ignore_ascii_case("mmproj"))
        .find_map(|kind| Sidecar::parse(kind));
    (mmproj, sidecar)
}

/// The child's body (`pai-manager download-job <repo> <file> <sidecars>
/// <models_dir>`): lists the repository, takes the candidate the listing picks
/// (the spec's file narrows it), runs the download through `pai_core::hf_download`
/// and prints the result. Answers the exit code: 0 after a result line, 1 after
/// an error line.
#[cfg(unix)]
pub fn run_download_job(repo: &str, file: &str, sidecars: &str, models_dir: &Path) -> i32 {
    match download_job(repo, file, sidecars, models_dir) {
        Ok(result) => {
            println!(
                "{}",
                serde_json::to_string(&result_value(&result)).unwrap_or_default()
            );
            0
        }
        Err(e) => {
            println!(
                "{}",
                serde_json::to_string(&serde_json::json!({ "error": e.to_string() }))
                    .unwrap_or_default()
            );
            1
        }
    }
}

/// The child's whole job: the listing, the candidate, the download.
#[cfg(unix)]
fn download_job(
    repo: &str,
    file: &str,
    sidecars: &str,
    models_dir: &Path,
) -> Result<ChildResult, HfError> {
    let spec = pai_core::hf::RepoSpec {
        repo: repo.to_string(),
        tag: None,
        file: Some(file.to_string()),
    };
    // The parent passes the node's token through the environment, never an argv.
    let token = std::env::var("HF_TOKEN")
        .ok()
        .and_then(|raw| pai_core::hf::Token::new(&raw).ok());
    let listing = pai_core::hf::list_repo(&spec, token.as_ref())?;
    let (mmproj, sidecar) = wanted_sidecars(sidecars);
    // The job stages in `PARTIALS_DIR`, the folder the manager drops on a
    // discard (CM3 D5): `for_server` sets it, where `new` would set pai's own
    // `.hf-staging`.
    let server_exe = pai_core::paths::llama_server_exe()
        .ok_or_else(|| HfError::MissingTool(crate::strings::t("server-not-found-for-download")))?;
    let job = pai_core::hf_download::DownloadJob::for_server(
        &listing,
        listing.default,
        mmproj,
        sidecar,
        models_dir.to_path_buf(),
        token,
        server_exe,
    )?;
    // The parent cancels by closing our stdin: EOF stops the download, and the
    // partial stays for a resume (`run_download`'s own rule).
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let flag = Arc::clone(&cancel);
        std::thread::spawn(move || {
            use std::io::Read;
            let mut byte = [0u8; 1];
            let _ = std::io::stdin().read(&mut byte);
            flag.store(true, Ordering::SeqCst);
        });
    }
    let downloaded = pai_core::hf_download::run_download(&job, &cancel, &mut |progress| {
        println!(
            "{}",
            serde_json::to_string(&progress_value(progress)).unwrap_or_default()
        );
    })?;
    Ok(ChildResult {
        downloaded,
        tag: listing.candidates[listing.default].tag.clone(),
        commit: listing.commit.clone(),
    })
}

/// The `{"progress": {...}}` line of one reported position.
#[cfg(unix)]
fn progress_value(progress: &Progress) -> serde_json::Value {
    serde_json::json!({
        "progress": {
            "done": progress.done,
            "total": progress.total,
            "file": progress.file,
            "file_done": progress.file_done,
            "file_total": progress.file_total,
            "files_done": progress.files_done,
            "files_total": progress.files_total,
        }
    })
}

/// The `{"result": {...}}` line of a finished job.
#[cfg(unix)]
fn result_value(result: &ChildResult) -> serde_json::Value {
    let downloaded = &result.downloaded;
    serde_json::json!({
        "result": {
            "repo": downloaded.repo,
            "project_url": downloaded.project_url,
            "model": downloaded.model.display().to_string(),
            "mmproj": downloaded.mmproj.as_ref().map(|p| p.display().to_string()),
            "draft": downloaded.draft.as_ref().map(|(kind, path)| serde_json::json!({
                "kind": kind.label(),
                "path": path.display().to_string(),
            })),
            "tag": result.tag,
            "commit": result.commit,
        }
    })
}

// ── The spawner: the child as the instance account (unix) ────────────────────

/// The bound of the child's exit once it has answered: past it the child is
/// killed rather than waited on forever.
#[cfg(target_os = "linux")]
pub(super) const JOB_EXIT_BOUND: std::time::Duration = std::time::Duration::from_secs(30);

/// The bound of the child's stdout, in bytes (CM3b review S1): one line of the
/// download job's progress-and-answer stream, and, for the removal child
/// (`remove_files.rs`), its one report line read whole. A child that prints a
/// line that never ends cannot fill the manager's memory; a line past the
/// bound fails to parse and the job ends without its result.
#[cfg(target_os = "linux")]
pub(super) const REPORT_CAP: u64 = 1 << 20;

/// The node's Hugging Face token for the job child's environment (M5g): the
/// `AccessToken` of the `hf-token` file, `None` when the node has none.
#[cfg(target_os = "linux")]
fn node_hf_token() -> Option<String> {
    let path = crate::paths::system_config_dir().join("hf-token");
    pai_core::ini::read_section(&path, "Hf")
        .get("AccessToken")
        .filter(|token| !token.is_empty())
        .cloned()
}

/// The account a child runs as (DW2): its uid, its primary group and the groups the probe
/// grants, resolved before the spawn so that [`drop_privileges`]'s `pre_exec` makes system calls
/// only.
#[cfg(target_os = "linux")]
pub(super) struct AccountDrop {
    pub(super) uid: nix::unistd::Uid,
    pub(super) gid: nix::unistd::Gid,
    groups: Vec<nix::unistd::Gid>,
}

/// The drop to `account` (DW2), `None` when the account is unknown, a root account, or its name
/// or group list cannot be read. A root account is never run (DW2 review S1): the job must not
/// write into the models folder as root, or a planted link turns its rename into a write anywhere.
#[cfg(target_os = "linux")]
pub(super) fn account_drop(account: &str) -> Option<AccountDrop> {
    use nix::unistd::{getgrouplist, Gid, Group, User};
    use std::ffi::CString;

    let user = User::from_name(account)
        .ok()
        .flatten()
        .filter(|user| user.uid.as_raw() != 0)?;
    let name = CString::new(account).ok()?;
    let account_groups: Vec<u32> = getgrouplist(&name, user.gid)
        .ok()?
        .into_iter()
        .map(|gid| gid.as_raw())
        .collect();
    let group_of = |group: &str| {
        Group::from_name(group)
            .ok()
            .flatten()
            .map(|g| g.gid.as_raw())
    };
    let groups: Vec<Gid> = super::group_list::probe_group_list(
        user.gid.as_raw(),
        &account_groups,
        group_of("render"),
        group_of("video"),
    )
    .into_iter()
    .map(Gid::from_raw)
    .collect();
    Some(AccountDrop {
        uid: user.uid,
        gid: user.gid,
        groups,
    })
}

/// Makes `cmd` run as the account `drop` names: the groups, then the gid, then the uid, in
/// `pre_exec`, so the child never keeps a right the switch takes away.
#[cfg(target_os = "linux")]
pub(super) fn drop_privileges(cmd: &mut std::process::Command, drop: AccountDrop) {
    use nix::unistd::{setgid, setgroups, setuid};
    use std::os::unix::process::CommandExt;

    let AccountDrop { uid, gid, groups } = drop;
    // SAFETY: the closure runs in the forked child before exec and makes
    // only setgroups, setgid and setuid on values prepared above, each
    // checked; it allocates nothing. The groups go first: setuid would
    // drop the right to set them.
    unsafe {
        cmd.pre_exec(move || {
            setgroups(&groups).map_err(std::io::Error::from)?;
            setgid(gid).map_err(std::io::Error::from)?;
            setuid(uid).map_err(std::io::Error::from)
        });
    }
}

/// The production child: `exe download-job <repo> <file> <sidecars>
/// <models_dir>` run as the instance account with DW2's privilege drop, the
/// environment cleared plus `HF_TOKEN` when the node has one. Progress and the
/// result are read from the child's stdout; a cancel closes its stdin (EOF,
/// which keeps the partial for a resume).
#[cfg(target_os = "linux")]
pub struct DownloadSpawner {
    exe: PathBuf,
    account: String,
}

#[cfg(target_os = "linux")]
impl DownloadSpawner {
    /// A spawner that runs `exe` as `account`.
    pub fn new(exe: impl Into<PathBuf>, account: &str) -> Self {
        Self {
            exe: exe.into(),
            account: account.to_string(),
        }
    }
}

#[cfg(target_os = "linux")]
impl DownloadChild for DownloadSpawner {
    fn run(
        &self,
        request: &DownloadRequest,
        models_dir: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(&Progress),
    ) -> Result<ChildResult, HfError> {
        use std::process::{Command, Stdio};

        // Everything the child needs is resolved here, before the spawn: the
        // closure in `drop_privileges` makes system calls only. A root account
        // is never run (`account_drop`).
        let unusable = || HfError::Io(crate::strings::t("download-account-unusable"));
        let identity = account_drop(&self.account).ok_or_else(unusable)?;

        let mut cmd = Command::new(&self.exe);
        cmd.arg("download-job")
            .arg(&request.repo)
            .arg(&request.file)
            .arg(request.sidecars.join(","))
            .arg(models_dir)
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(token) = node_hf_token() {
            cmd.env("HF_TOKEN", token);
        }
        drop_privileges(&mut cmd, identity);
        let mut child = cmd.spawn().map_err(|e| {
            HfError::MissingTool(crate::strings::fill(
                "download-job-not-started",
                &[&e.to_string()],
            ))
        })?;
        // The stdin stays open while the job runs; dropping it is the cancel.
        let mut stdin = child.stdin.take();

        // stdout: the job's lines, through a channel so the cancel flag is
        // polled while the pipe is quiet.
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        if let Some(out) = child.stdout.take() {
            std::thread::spawn(move || {
                use std::io::{BufRead, BufReader, Read};
                let mut reader = BufReader::new(out);
                let mut line = String::new();
                loop {
                    line.clear();
                    // CM3b review S1: one line is read with a bound, so a
                    // line that never ends cannot fill the memory; the
                    // fragments it then leaves fail to parse and are read
                    // past as progress is.
                    let mut limited = reader.by_ref().take(REPORT_CAP);
                    match limited.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            if tx.send(line.trim_end().to_string()).is_err() {
                                break;
                            }
                        }
                    }
                }
            });
        }

        let mut answer: Option<Result<ChildResult, String>> = None;
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(250)) {
                Ok(line) => match parse_job_line(&line) {
                    Some(JobLine::Progress(position)) => progress(&position),
                    Some(JobLine::Answer(outcome)) => {
                        answer = Some(outcome);
                        break;
                    }
                    None => {}
                },
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if cancel.load(Ordering::SeqCst) {
                // EOF, never the exit line: the partial survives for a resume.
                drop(stdin.take());
            }
        }
        drop(stdin);

        // The child answers and then exits on its own; past the bound it is
        // killed rather than waited on forever.
        let started = std::time::Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if started.elapsed() < JOB_EXIT_BOUND => {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }

        match answer {
            Some(Ok(result)) => Ok(result),
            // A cancel the job answered with its error line is still a cancel.
            _ if cancel.load(Ordering::SeqCst) => Err(HfError::Cancelled),
            Some(Err(message)) => Err(HfError::Download(message)),
            None => Err(HfError::Protocol(crate::strings::t(
                "download-job-no-result",
            ))),
        }
    }
}

/// The production spawner on Windows: the four verbs answer `not-on-this-os`
/// before any job starts (decision 13), so the spawner exists only for the
/// daemon to wire, and its run answers the same refusal should anything ever
/// reach it.
#[cfg(not(unix))]
pub struct DownloadSpawner;

#[cfg(not(unix))]
impl DownloadSpawner {
    /// The spawner on Windows ignores its arguments.
    pub fn new(_exe: impl Into<PathBuf>, _account: &str) -> Self {
        Self
    }
}

#[cfg(not(unix))]
impl DownloadChild for DownloadSpawner {
    fn run(
        &self,
        _request: &DownloadRequest,
        _models_dir: &Path,
        _cancel: &AtomicBool,
        _progress: &mut dyn FnMut(&Progress),
    ) -> Result<ChildResult, HfError> {
        Err(HfError::Io(crate::strings::t("not-on-this-os")))
    }
}

/// One line of the child's stdout this build reads.
#[cfg(target_os = "linux")]
enum JobLine {
    Progress(Progress),
    /// The final line: the placed files, or the error message.
    Answer(Result<ChildResult, String>),
}

/// `line` as one [`JobLine`], `None` for anything else (a line without the
/// protocol's shape is noise the child should not print, and never stops the
/// job).
#[cfg(target_os = "linux")]
fn parse_job_line(line: &str) -> Option<JobLine> {
    use serde_json::Value;
    let value: Value = serde_json::from_str(line).ok()?;
    if let Some(position) = value.get("progress") {
        let number = |key: &str| position.get(key).and_then(Value::as_u64).unwrap_or(0);
        return Some(JobLine::Progress(Progress {
            done: number("done"),
            total: number("total"),
            file: position
                .get("file")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            file_done: number("file_done"),
            file_total: number("file_total"),
            files_done: number("files_done") as usize,
            files_total: number("files_total") as usize,
        }));
    }
    if let Some(result) = value.get("result") {
        return Some(JobLine::Answer(result_of(result)));
    }
    if let Some(error) = value.get("error").and_then(Value::as_str) {
        return Some(JobLine::Answer(Err(error.to_string())));
    }
    None
}

/// The `{"result": {...}}` payload back into a [`ChildResult`].
#[cfg(target_os = "linux")]
fn result_of(result: &serde_json::Value) -> Result<ChildResult, String> {
    use serde_json::Value;
    let text_in = |object: &Value, key: &str| {
        object
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("the job's answer has no {key}"))
    };
    let text = |key: &str| text_in(result, key);
    let path = |key: &str| -> Result<std::path::PathBuf, String> {
        Ok(std::path::PathBuf::from(text(key)?))
    };
    let draft = match result.get("draft") {
        None | Some(Value::Null) => None,
        Some(draft) => {
            let kind = draft
                .get("kind")
                .and_then(Value::as_str)
                .and_then(Sidecar::parse)
                .ok_or_else(|| "the job's answer names an unknown sidecar".to_string())?;
            Some((kind, std::path::PathBuf::from(text_in(draft, "path")?)))
        }
    };
    Ok(ChildResult {
        downloaded: Downloaded {
            repo: text("repo")?,
            project_url: result
                .get("project_url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            model: path("model")?,
            mmproj: result
                .get("mmproj")
                .and_then(Value::as_str)
                .map(std::path::PathBuf::from),
            draft,
        },
        tag: text("tag")?,
        commit: text("commit")?,
    })
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;
