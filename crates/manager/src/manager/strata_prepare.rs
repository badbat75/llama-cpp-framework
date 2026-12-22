//! S8d3 of the Strata engine (ARCHITECTURE.md, "Strata as the second engine", (7) S8d3 and
//! decisions 2, 3, 5, 6, 7 and 9): `StartStrataPrepareAs` starts the prepare of one Strata model
//! build, the second kind of the node's download list. The child is Strata's Terminal python on
//! `setup.py --setup <options>` (decision 5, option (a)), its working folder the Terminal folder,
//! its state in a `prepare-*` job folder of its own (decision 3). Its `step`, `progress` and `done`
//! lines set the row (decision 6); the run config its `done` names ends in a Strata model profile
//! and, for an instance profile named, a Shadow (decision 7). The scan that chooses the build and
//! the job folder are S8d2's, in `strata_scan.rs`.

#[cfg(target_os = "linux")]
use super::download::{failure_text, AccountDrop, Job, JobEndsRunning, JobState};
#[cfg(target_os = "linux")]
use super::service::one_value_refusal;
use super::service::Action;
#[cfg(target_os = "linux")]
use super::service::{
    create_key_text, model_record, profile_rows, profile_shadow_names, read_models_form_of,
    read_models_pool_of, record_mode, shadow_text, strata_pool_text,
};
use super::service::{AsRequester, Authority, Manager, ManagerError, Resolver, ServiceControl};
#[cfg(all(not(windows), not(target_os = "linux")))]
use super::strata_scan::unknown_engine;
#[cfg(target_os = "linux")]
use super::strata_scan::{
    exit_of, failed, installed_backend, spawn_in_session, JobFolder, Running,
};
#[cfg(target_os = "linux")]
use nix::fcntl::{open, OFlag};
#[cfg(target_os = "linux")]
use nix::sys::stat::Mode;
#[cfg(target_os = "linux")]
use pai_core::checks::Refusal;
#[cfg(target_os = "linux")]
use pai_core::engine::Engine;
#[cfg(target_os = "linux")]
use pai_core::strata_prepare::{
    install_argv, parse_line, parse_scan, profile_keys, Event, InstallArgs, LINE_CAP,
    RUN_CONFIG_CAP,
};
#[cfg(target_os = "linux")]
use std::io::{BufRead, Read};
#[cfg(target_os = "linux")]
use std::os::unix::io::AsRawFd;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::{ChildStdout, Command, Stdio};
#[cfg(target_os = "linux")]
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

/// The longest error text a child may send that the row keeps.
#[cfg(target_os = "linux")]
const ERROR_CAP: usize = 200;
/// How long the child's group may take to end after its `done` line, past which it is killed.
#[cfg(target_os = "linux")]
const EXIT_BOUND: Duration = Duration::from_secs(30);
/// The longest the child may print nothing before the job fails (S8d3 decision 6): a child that
/// hangs would otherwise hold the node's one job slot until the manager restarts.
#[cfg(target_os = "linux")]
const PREPARE_IDLE: Duration = Duration::from_secs(30 * 60);
/// How often the stream loop looks at the cancel flag and the silence bound while the child is quiet.
#[cfg(target_os = "linux")]
const TICK: Duration = Duration::from_millis(50);

/// One prepare as the client asks it: the llama.cpp model profile the scan reads, the index of the
/// build in its fresh scan, the Strata instance profile whose Shadow the model gets (none for no
/// Shadow), and the two options of the install. The model gets no name of its own (NB6): it is
/// the profile's, or a new Strata profile is named after it.
pub struct StrataPrepare {
    pub profile: String,
    pub build: u32,
    pub instance_profile: Option<String>,
    pub mtp: bool,
    pub vision: bool,
}

/// What the job thread needs of the start, owned: the program, its working folder, the options,
/// the folder its files may be in, the files the prepare was given and the names it writes.
#[cfg(target_os = "linux")]
struct Plan {
    python: PathBuf,
    setup: PathBuf,
    terminal: PathBuf,
    options: Vec<String>,
    models_dir: PathBuf,
    given: Vec<PathBuf>,
    /// The profile's served name: the new Strata profile's, and its Shadow's.
    name: String,
    /// The source profile's id when the tree has the record: its Strata form joins the same
    /// profile (NB6), else `None`, and a new Strata profile is made.
    shared: Option<String>,
    instance_profile: Option<String>,
}

/// The child's `done` line, read: its exit code, the run config it names and the last error text.
#[cfg(target_os = "linux")]
struct Finished {
    exit_code: i64,
    run_config: Option<String>,
    error: Option<String>,
}

/// One message of the stdout reader: a line, or a line over the cap.
#[cfg(target_os = "linux")]
enum Msg {
    Line(String),
    Over,
}

impl<S: ServiceControl, A: Authority, R: Resolver> Manager<S, A, R> {
    /// The longest a prepare's child may stay silent: decision 6's 30 minutes, or a test's.
    #[cfg(all(test, target_os = "linux"))]
    fn prepare_idle(&self) -> Duration {
        self.prepare_idle_bound.unwrap_or(PREPARE_IDLE)
    }

    #[cfg(all(not(test), target_os = "linux"))]
    fn prepare_idle(&self) -> Duration {
        PREPARE_IDLE
    }

    /// Only for a test: the child's silence bound is `bound`, not the 30 minutes.
    #[cfg(test)]
    pub fn with_prepare_idle_bound(mut self, bound: std::time::Duration) -> Self {
        self.prepare_idle_bound = Some(bound);
        self
    }

    /// The longest a cancelled child's leader may take to end after SIGTERM: decision 6's
    /// `EXIT_BOUND`, or a test's.
    #[cfg(all(test, target_os = "linux"))]
    fn prepare_exit_bound(&self) -> Duration {
        self.prepare_exit_bound.unwrap_or(EXIT_BOUND)
    }

    #[cfg(all(not(test), target_os = "linux"))]
    fn prepare_exit_bound(&self) -> Duration {
        EXIT_BOUND
    }

    /// Only for a test: the cancelled child's leader is given `bound` to end, not 30 s.
    #[cfg(test)]
    pub fn with_prepare_exit_bound(mut self, bound: std::time::Duration) -> Self {
        self.prepare_exit_bound = Some(bound);
        self
    }

    /// `StartStrataPrepareAs` (S8d3, configure): starts the prepare of build `request.build` of the
    /// fresh scan of `request.profile`, and answers the job's id. Every refusal is answered before
    /// a job is registered: the principal, the instance profile (`strata-instance-profile-unknown`), the scan's refusals, the
    /// build (`strata-build-unknown`), the Terminal's files and the one-job rule (`download-busy`).
    /// On Windows the verb answers `not-on-this-os`.
    pub fn start_strata_prepare<W: AsRequester>(
        self: &Arc<Self>,
        who: &W,
        request: StrataPrepare,
    ) -> Result<String, ManagerError>
    where
        // The job's thread carries the manager.
        S: Send + Sync + 'static,
        A: Send + Sync + 'static,
        R: Send + Sync + 'static,
    {
        // The right is judged first on every OS, before any other refusal or the Windows arm.
        self.authorize_as(&who.as_requester(), Action::Configure)?;
        #[cfg(windows)]
        {
            let _ = (
                request.profile,
                request.build,
                request.instance_profile,
                request.mtp,
                request.vision,
            );
            Err(ManagerError::Invalid(pai_core::checks::Refusal {
                key: "not-on-this-os",
                values: Vec::new(),
            }))
        }
        #[cfg(not(windows))]
        {
            self.begin_prepare(who, request)
        }
    }

    /// The start off Windows. Off Linux there is no Strata package, so the verb stops at the
    /// install's lookup: `unknown-engine`, as the scan answers.
    #[cfg(all(not(windows), not(target_os = "linux")))]
    fn begin_prepare<W: AsRequester>(
        &self,
        who: &W,
        request: StrataPrepare,
    ) -> Result<String, ManagerError> {
        let _ = (
            who,
            request.profile,
            request.build,
            request.instance_profile,
            request.mtp,
            request.vision,
        );
        Err(unknown_engine())
    }

    /// The start on Linux: the checks, the scan, the job registered and its thread started.
    #[cfg(target_os = "linux")]
    fn begin_prepare<W: AsRequester>(
        self: &Arc<Self>,
        who: &W,
        request: StrataPrepare,
    ) -> Result<String, ManagerError>
    where
        S: Send + Sync + 'static,
        A: Send + Sync + 'static,
        R: Send + Sync + 'static,
    {
        use pai_core::profile_ids::{check_name, display_name, Kind};
        let who = who.as_requester();
        if let Some(ip) = &request.instance_profile {
            let instances = strata_pool_text(&self.dirs())?;
            if !profile_rows(&instances).iter().any(|row| row.id == *ip) {
                return Err(one_value_refusal("strata-instance-profile-unknown", ip));
            }
        }
        // The fresh scan of the llama.cpp model profile's file: the builds it finds now.
        let (source, text) = self.strata_scan_of(&who, &request.profile)?;
        // The profile's served name: the new Strata profile's, and its Shadow's (NB6).
        let served = display_name(
            &pai_core::ini::section_keys(
                &read_models_pool_of(&self.dirs(), Engine::LlamaCpp)?,
                &source,
            ),
            Kind::Model,
            &source,
        );
        let shared = if record_mode() {
            self.check_shared_form(&source, &served)?;
            Some(source.clone())
        } else {
            check_name(Kind::Model, &served).map_err(ManagerError::Invalid)?;
            // A taken name costs no job: Strata's pool is judged as a create judges it.
            let models = read_models_pool_of(&self.dirs(), Engine::Strata)?;
            let taken = pai_core::ini::parse_sections(&models)
                .iter()
                .any(|section| {
                    display_name(
                        &pai_core::ini::section_keys(&models, &section.id),
                        Kind::Model,
                        &section.id,
                    )
                    .eq_ignore_ascii_case(&served)
                });
            if taken {
                return Err(one_value_refusal("model-profile-name-taken", &served));
            }
            None
        };
        let answer = parse_scan(&text).map_err(ManagerError::Invalid)?;
        let unknown = || one_value_refusal("strata-build-unknown", &request.build.to_string());
        let build = answer
            .builds
            .get(request.build as usize)
            .ok_or_else(unknown)?;
        // A required file the scan lists as missing refuses the start, whatever `can_start` says.
        if !build.missing.is_empty() {
            return Err(files_missing());
        }
        let file = |role: &str| build.files.iter().find(|f| f.role == role);
        let shard1 = file("shard1").ok_or_else(files_missing)?;
        let shard2 = file("shard2").ok_or_else(files_missing)?;
        let gguf_dir = Path::new(&shard1.path)
            .parent()
            .ok_or_else(unknown)?
            .to_path_buf();
        let mut given: Vec<(&str, PathBuf)> = vec![
            ("shard1", PathBuf::from(&shard1.path)),
            ("shard2", PathBuf::from(&shard2.path)),
        ];
        if request.vision {
            if let Some(vision) = file("vision") {
                given.push(("mmproj", PathBuf::from(&vision.path)));
            }
        }
        // The Terminal's python and setup.py, both regular files under the installed backend.
        let (install, backend) = installed_backend()?;
        let terminal = install.join(&backend).join("terminal").join("current");
        let python = terminal.join("python").join("bin").join("python3");
        let setup = terminal.join("setup.py");
        let canonical_install =
            std::fs::canonicalize(&install).map_err(|_| failed(&["strata-scan-why-start"]))?;
        for path in [&python, &setup] {
            let real =
                std::fs::canonicalize(path).map_err(|_| failed(&["strata-scan-why-start"]))?;
            if !real.is_file() || !real.starts_with(&canonical_install) {
                return Err(failed(&["strata-scan-why-start"]));
            }
        }
        let drop = self.scan_drop()?;
        // Registered last: no refusal above leaves a job behind, and the one-job rule is judged
        // under the lock the job is registered under.
        let (job, models_dir) = self.register_job(&served, "", "strata")?;
        job.set_source(&source);
        let data_dir = models_dir.join("strata");
        let argv = install_argv(&InstallArgs {
            family: &build.family,
            model: &build.model,
            gguf_dir: &gguf_dir,
            gguf_files: &given,
            data_dir: &data_dir,
            mtp: request.mtp,
            vision: request.vision,
            custom_label: build.custom.then_some(build.title.as_str()),
        });
        // The options are the install's own: setup.py reads them after `--setup`, so the install's
        // head (`install --`) is not passed.
        let options: Vec<String> = argv.into_iter().skip(2).collect();
        let plan = Plan {
            python,
            setup,
            terminal,
            options,
            models_dir,
            given: given.into_iter().map(|(_, path)| path).collect(),
            name: served,
            shared,
            instance_profile: request.instance_profile,
        };
        let id = job.id();
        let this = Arc::clone(self);
        std::thread::spawn(move || {
            // A panic in the child or the writes ends the job failed, never running (CM3 D3).
            let _ends = JobEndsRunning { job: &job };
            match run_prepare(&this, &job, plan, drop) {
                Ok((profile, shadow)) => job.succeed(profile, shadow),
                Err(_) if job.is_cancelled() => job.set_state(JobState::Cancelled),
                Err(text) => job.fail(&text),
            }
        });
        Ok(id)
    }
}

/// The job's run on its thread: the child, its lines, its end and the writes of a done run. The
/// job folder and the child's group are gone when this returns, so the row ends after them.
/// `Err` is the row's error text.
#[cfg(target_os = "linux")]
fn run_prepare<S: ServiceControl, A: Authority, R: Resolver>(
    this: &Manager<S, A, R>,
    job: &Job,
    plan: Plan,
    drop: Option<AccountDrop>,
) -> Result<(String, Option<(String, String)>), String> {
    let folder = JobFolder::make(
        "prepare",
        &crate::paths::strata_scan_parent(),
        drop.as_ref(),
    )
    .map_err(|e| failure_text(&e))?;
    let mut running = spawn_child(&folder, &plan, drop).map_err(|e| failure_text(&e))?;
    let finished = stream(
        job,
        &mut running,
        this.prepare_idle(),
        this.prepare_exit_bound(),
    )
    .map_err(|e| failure_text(&e))?;
    if finished.is_some() {
        wait_for_exit(&running, this.prepare_exit_bound(), Some(job));
    }
    running.stop();
    let finished = finished.ok_or_else(no_result)?;
    if finished.exit_code != 0 {
        return Err(child_text(finished.error));
    }
    let run_config = finished.run_config.ok_or_else(no_result)?;
    let keys = read_run_config(&folder, &run_config, &plan).map_err(|e| failure_text(&e))?;
    match &plan.shared {
        Some(source) => finish_shared(
            this,
            job,
            source,
            &plan.name,
            plan.instance_profile.as_deref(),
            &keys,
        ),
        None => finish_done(
            this,
            job,
            &plan.name,
            plan.instance_profile.as_deref(),
            &keys,
        ),
    }
}

/// [`finish_done`] on a tree with the record (NB6): the Strata form `[source]` joins the profile
/// the prepare started from, and the record is left alone.
#[cfg(target_os = "linux")]
fn finish_shared<S: ServiceControl, A: Authority, R: Resolver>(
    this: &Manager<S, A, R>,
    job: &Job,
    source: &str,
    name: &str,
    instance_profile: Option<&str>,
    keys: &[(String, String)],
) -> Result<(String, Option<(String, String)>), String> {
    if job.is_cancelled() {
        return Err(no_result());
    }
    write_shared_form(this, source, name, instance_profile, keys).map_err(|e| failure_text(&e))
}

/// The end of a done run, once its run config is read (S8d4): a cancel that came after the `done`
/// line ends the job with nothing written; otherwise the Strata model profile `name` and, for an
/// instance profile named, its Shadow are written from `keys`. It takes no child, so a test calls
/// it with the values directly.
#[cfg(target_os = "linux")]
pub(crate) fn finish_done<S: ServiceControl, A: Authority, R: Resolver>(
    this: &Manager<S, A, R>,
    job: &Job,
    name: &str,
    instance_profile: Option<&str>,
    keys: &[(String, String)],
) -> Result<(String, Option<(String, String)>), String> {
    if job.is_cancelled() {
        return Err(no_result());
    }
    write_profile(this, name, instance_profile, keys).map_err(|e| failure_text(&e))
}

/// The child: Strata's Terminal python on `setup.py --setup <options>`, cwd the Terminal folder,
/// the environment of decision 3 with `STRATA_INSTALL_DIR` the job folder.
#[cfg(target_os = "linux")]
fn spawn_child(
    folder: &JobFolder,
    plan: &Plan,
    drop: Option<AccountDrop>,
) -> Result<Running, ManagerError> {
    let mut cmd = Command::new(&plan.python);
    cmd.arg(&plan.setup)
        .arg("--setup")
        .args(&plan.options)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", folder.path.join("home"))
        .env("XDG_STATE_HOME", folder.path.join("state"))
        .env("STRATA_CONTROL_INSTALL", "1")
        .env("STRATA_INSTALL_DIR", &folder.path)
        .env("PYTHONNOUSERSITE", "1")
        .current_dir(&plan.terminal)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    spawn_in_session(cmd, drop)
}

/// Reads the child's lines until its `done` (or its end) and applies each: a step sets the phase,
/// a progress the position, an error its text. `Ok(None)` when the child ends without a `done`.
/// A line over the cap or one the job cannot read fails the job, and so does a child silent for
/// `idle` (`strata-scan-why-bound`).
#[cfg(target_os = "linux")]
fn stream(
    job: &Job,
    running: &mut Running,
    idle: Duration,
    exit_bound: Duration,
) -> Result<Option<Finished>, ManagerError> {
    let (tx, rx) = channel::<Msg>();
    if let Some(stdout) = running.child.stdout.take() {
        std::thread::spawn(move || read_lines(stdout, tx));
    }
    let mut error = None;
    let mut quiet_since = Instant::now();
    loop {
        if job.is_cancelled() {
            // Decision 6: SIGTERM to the group now; the caller kills the group once the leader is gone.
            terminate_group(running.pid);
            wait_for_exit(running, exit_bound, None);
            return Ok(None);
        }
        let msg = match rx.recv_timeout(TICK) {
            Ok(msg) => {
                quiet_since = Instant::now();
                msg
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                if quiet_since.elapsed() >= idle {
                    return Err(failed(&["strata-scan-why-bound"]));
                }
                continue;
            }
        };
        let line = match msg {
            Msg::Line(line) => line,
            Msg::Over => {
                return Err(ManagerError::Invalid(Refusal {
                    key: "strata-line-over-cap",
                    values: Vec::new(),
                }))
            }
        };
        match parse_line(&line).map_err(ManagerError::Invalid)? {
            None => {}
            Some(Event::Step { title, .. }) => job.set_phase(&title),
            Some(Event::Progress {
                done_bytes,
                total_bytes,
                ..
            }) => job.set_progress(done_bytes, total_bytes),
            Some(Event::Error { message }) => error = Some(message),
            Some(Event::Done {
                exit_code,
                run_config,
            }) => {
                return Ok(Some(Finished {
                    exit_code,
                    run_config,
                    error,
                }))
            }
        }
    }
    Ok(None)
}

/// Sends SIGTERM to the child's process group: the first step of a cancel (decision 6).
#[cfg(target_os = "linux")]
fn terminate_group(pid: i32) {
    use nix::sys::signal::{killpg, Signal};
    use nix::unistd::Pid;
    let _ = killpg(Pid::from_raw(pid), Signal::SIGTERM);
}

/// The stdout reader: each line up to the cap, and `Over` for a line past it. It is never joined:
/// a grandchild holding the pipe cannot hold the job.
#[cfg(target_os = "linux")]
fn read_lines(stdout: ChildStdout, tx: Sender<Msg>) {
    let mut reader = std::io::BufReader::new(stdout);
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut reader)
            .take(LINE_CAP as u64 + 1)
            .read_until(b'\n', &mut line)
        {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if line.len() > LINE_CAP && line.last() != Some(&b'\n') {
            let _ = tx.send(Msg::Over);
            return;
        }
        let text = String::from_utf8_lossy(&line).trim_end().to_string();
        if tx.send(Msg::Line(text)).is_err() {
            return;
        }
    }
}

/// Waits, bounded, for the leader to end after its `done` line, so the group is killed once it
/// has finished its own writes. A cancel that lands while `cut_short` is given ends the wait at
/// once (S8d4: a cancel after the `done` line does not wait out the bound).
#[cfg(target_os = "linux")]
fn wait_for_exit(running: &Running, bound: Duration, cut_short: Option<&Job>) {
    let started = Instant::now();
    while exit_of(running.pid).is_none() && started.elapsed() < bound {
        if cut_short.is_some_and(|job| job.is_cancelled()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The run config the `done` line names: inside the job folder, at most the cap, JSON. Any other
/// value is refused as `strata-run-config-bad`, and nothing is written.
#[cfg(target_os = "linux")]
fn read_run_config(
    folder: &JobFolder,
    run_config: &str,
    plan: &Plan,
) -> Result<Vec<(String, String)>, ManagerError> {
    let refused = || {
        ManagerError::Invalid(Refusal {
            key: "strata-run-config-bad",
            values: Vec::new(),
        })
    };
    let job_dir = std::fs::canonicalize(&folder.path).map_err(|_| refused())?;
    let path = std::fs::canonicalize(run_config).map_err(|_| refused())?;
    if path == job_dir || !path.starts_with(&job_dir) {
        return Err(refused());
    }
    // Opened without following a link (the last component is swapped for one after the
    // canonicalize, the open refuses), then the descriptor is judged: a regular file, and the
    // file its descriptor names under the job folder still (`/proc/self/fd`).
    let fd = open(
        &path,
        OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| refused())?;
    let file = std::fs::File::from(fd);
    if !file.metadata().map_err(|_| refused())?.is_file() {
        return Err(refused());
    }
    let named =
        std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).map_err(|_| refused())?;
    if named == job_dir || !named.starts_with(&job_dir) {
        return Err(refused());
    }
    let mut bytes = Vec::new();
    file.take(RUN_CONFIG_CAP as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| refused())?;
    if bytes.len() > RUN_CONFIG_CAP {
        return Err(refused());
    }
    let text = String::from_utf8(bytes).map_err(|_| refused())?;
    let keys = profile_keys(&text, &plan.models_dir.join("strata"), &plan.given)
        .map_err(ManagerError::Invalid)?;
    Ok(keys.into_iter().collect())
}

/// Every neutral value of `source`'s record section, in Strata's spelling, is one Strata takes.
#[cfg(target_os = "linux")]
fn check_record_values(source: &str) -> Result<(), ManagerError> {
    let record = model_record();
    let values = pai_core::ini::section_keys(&record, source);
    for neutral in pai_core::model_pool::NEUTRAL_KEYS {
        let (Some(value), Some(own)) = (
            values
                .iter()
                .find(|(key, _)| key == neutral)
                .map(|(_, v)| v),
            pai_core::model_pool::engine_key(Engine::Strata, neutral),
        ) else {
            continue;
        };
        pai_core::strata_cfg::check_model_value(own, value).map_err(ManagerError::Invalid)?;
    }
    Ok(())
}

/// The writes of a done run on a tree with the record (NB6), under `writing`: the Strata form
/// `[source]` joins the profile the prepare started from, judged as a create judges a Strata form,
/// and, for an instance profile named, its Shadow of `source`. The record is not written. Nothing
/// is written when a check refuses.
#[cfg(target_os = "linux")]
fn write_shared_form<S: ServiceControl, A: Authority, R: Resolver>(
    this: &Manager<S, A, R>,
    source: &str,
    name: &str,
    instance_profile: Option<&str>,
    keys: &[(String, String)],
) -> Result<(String, Option<(String, String)>), ManagerError> {
    // A poisoned lock is taken over: it guards no data of its own.
    let _writing = this.writing.lock().unwrap_or_else(|e| e.into_inner());
    // The profile may have gone, or its record changed, while the child ran.
    let llama = read_models_form_of(&this.dirs(), Engine::LlamaCpp)?;
    if pai_core::ini::text::section_text(&model_record(), source).is_none()
        && pai_core::ini::text::section_text(&llama, source).is_none()
    {
        return Err(one_value_refusal("no-model-profile-named", source));
    }
    check_record_values(source)?;
    for (key, value) in keys {
        create_key_text(key).map_err(ManagerError::Invalid)?;
        pai_core::checks::model_value_text(key, value).map_err(ManagerError::Invalid)?;
        pai_core::strata_cfg::check_model_key(key).map_err(ManagerError::Invalid)?;
        pai_core::strata_cfg::check_model_value(key, value).map_err(ManagerError::Invalid)?;
    }
    let profile: std::collections::BTreeMap<String, String> = keys.iter().cloned().collect();
    pai_core::strata_cfg::check_model_profile(&profile).map_err(ManagerError::Invalid)?;
    let form = read_models_form_of(&this.dirs(), Engine::Strata)?;
    if pai_core::ini::text::section_text(&form, source).is_some() {
        return Err(one_value_refusal("strata-form-exists", name));
    }
    let before = match instance_profile {
        Some(_) => strata_pool_text(&this.dirs())?,
        None => String::new(),
    };
    let shadow = match instance_profile {
        Some(ip) => {
            if !profile_rows(&before).iter().any(|row| row.id == *ip) {
                return Err(one_value_refusal("strata-instance-profile-unknown", ip));
            }
            let shadow_id = this.draw_model_profile_id_also(|_| false)?;
            let taken = profile_shadow_names(&before, ip, None);
            let shadow_name = pai_core::instance_profiles::shadow_name_candidates(name)
                .find(|candidate| {
                    pai_core::profile_ids::check_names_unique(candidate, &taken).is_ok()
                })
                .unwrap_or_else(|| shadow_id.clone());
            Some((
                format!("{ip}/{shadow_id}"),
                shadow_text(
                    &before,
                    ip,
                    &shadow_id,
                    source,
                    &shadow_name,
                    Engine::Strata,
                ),
                shadow_name,
            ))
        }
        None => None,
    };
    let eol = pai_core::ini::detect_eol(&form);
    let mut after = form.clone();
    if !after.is_empty() && !after.ends_with('\n') {
        after.push_str(eol);
    }
    after.push_str(&format!("[{source}]{eol}"));
    let mut sorted: Vec<&(String, String)> = keys.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    for (key, value) in sorted {
        after.push_str(&format!("{key} = {value}{eol}"));
    }
    if let Err(e) = pai_core::ini::strict_sections(&after) {
        return Err(ManagerError::Invalid(Refusal {
            key: "strata-pool-line",
            values: vec![e.section.to_string(), e.key.to_string()],
        }));
    }
    pai_core::model_pool::check_form(Engine::Strata, &after).map_err(ManagerError::Invalid)?;
    // The form goes first, as the profile does in [`write_profile`]: a failed Shadow write puts
    // Strata's form back, a form that cannot be put back fails the job as a rollback failure.
    this.write_strata_pool(&after)?;
    let rolled_back = |e: ManagerError| match this.write_strata_pool(&form) {
        Ok(()) => e,
        Err(_) => failed(&["strata-scan-why-rollback"]),
    };
    if let Some((_, next, _)) = &shadow {
        if let Err(e) = this.write_pool_in(Engine::Strata, &before, next) {
            return Err(rolled_back(e));
        }
    }
    Ok((
        source.to_string(),
        shadow.map(|(section, _, shadow_name)| (section, shadow_name)),
    ))
}

impl<S: ServiceControl, A: Authority, R: Resolver> Manager<S, A, R> {
    /// The checks of a prepare on a tree with the record (NB6), before any job: the profile has
    /// no Strata form yet (`strata-form-exists`), and no neutral value of its record is one
    /// Strata refuses (refused with Strata's own key).
    #[cfg(target_os = "linux")]
    fn check_shared_form(&self, source: &str, name: &str) -> Result<(), ManagerError> {
        let form = read_models_form_of(&self.dirs(), Engine::Strata)?;
        if pai_core::ini::text::section_text(&form, source).is_some() {
            return Err(one_value_refusal("strata-form-exists", name));
        }
        check_record_values(source)?;
        Ok(())
    }
}

/// The writes of a done run, under `writing`: the Strata model profile drawn and written with
/// S5's checks, and, for an instance profile named, its Shadow by the add's rule. Nothing is
/// written when a check refuses; the Shadow's text is built before the profile is written.
#[cfg(target_os = "linux")]
fn write_profile<S: ServiceControl, A: Authority, R: Resolver>(
    this: &Manager<S, A, R>,
    name: &str,
    instance_profile: Option<&str>,
    keys: &[(String, String)],
) -> Result<(String, Option<(String, String)>), ManagerError> {
    // A poisoned lock is taken over: it guards no data of its own.
    let _writing = this.writing.lock().unwrap_or_else(|e| e.into_inner());
    let all = this.judge_strata_model_profile(name, keys)?;
    let before = match instance_profile {
        Some(_) => strata_pool_text(&this.dirs())?,
        None => String::new(),
    };
    if let Some(ip) = instance_profile {
        if !profile_rows(&before).iter().any(|row| row.id == *ip) {
            return Err(one_value_refusal("strata-instance-profile-unknown", ip));
        }
    }
    let id = this.draw_model_profile_id_also(|_| false)?;
    // The Shadow draws its own id, apart from every model profile and Shadow id of both engines
    // and the new profile's; its section is `<profile>/<shadow id>` and its `same-as` the model.
    // Its name is the job's `name`, else the first free `<name>_cp01` to `_cp99` among the
    // profile's Shadow names (judged under this `writing` hold), else the Shadow's own drawn id: the job never
    // fails on a name (SD107).
    let shadow = match instance_profile {
        Some(ip) => {
            let shadow_id = this.draw_model_profile_id_also(|taken| taken == id)?;
            let taken = profile_shadow_names(&before, ip, None);
            let shadow_name = pai_core::instance_profiles::shadow_name_candidates(name)
                .find(|candidate| {
                    pai_core::profile_ids::check_names_unique(candidate, &taken).is_ok()
                })
                .unwrap_or_else(|| shadow_id.clone());
            Some((
                format!("{ip}/{shadow_id}"),
                shadow_text(&before, ip, &shadow_id, &id, &shadow_name, Engine::Strata),
                shadow_name,
            ))
        }
        None => None,
    };
    // The profile goes first, so a crash between the writes leaves at most an orphan profile, never
    // a Shadow naming a missing one. A write that fails puts Strata's models pool back to its text
    // before the job; a pool that cannot be put back fails the job as a rollback failure, its error
    // naming the rollback rather than the write.
    let models_before = read_models_form_of(&this.dirs(), Engine::Strata)?;
    let rolled_back = |e: ManagerError| match this.write_strata_pool(&models_before) {
        Ok(()) => e,
        Err(_) => failed(&["strata-scan-why-rollback"]),
    };
    if let Err(e) = this.write_strata_model_profile(&id, "", &all) {
        return Err(rolled_back(e));
    }
    if let Some((_, next, _)) = &shadow {
        if let Err(e) = this.write_pool_in(Engine::Strata, &before, next) {
            return Err(rolled_back(e));
        }
    }
    Ok((
        id,
        shadow.map(|(section, _, shadow_name)| (section, shadow_name)),
    ))
}

/// The refusal of a build whose required file the scan does not find (`strata-files-missing`).
#[cfg(target_os = "linux")]
fn files_missing() -> ManagerError {
    ManagerError::Invalid(Refusal {
        key: "strata-files-missing",
        values: Vec::new(),
    })
}

/// The row's text of a child that ended without a usable result.
#[cfg(target_os = "linux")]
fn no_result() -> String {
    crate::strings::t("download-job-no-result")
}

/// The row's text of a failed child: its last error, its control characters and the cap dropped,
/// else the no-result text.
#[cfg(target_os = "linux")]
fn child_text(message: Option<String>) -> String {
    let text: String = message
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(ERROR_CAP)
        .collect();
    if text.trim().is_empty() {
        no_result()
    } else {
        text
    }
}

/// The deepest folder the discard walks under `<models_dir>/strata` (the folder itself is level 0):
/// a folder deeper than this is refused, so the walk keeps a bounded number of descriptors open.
#[cfg(not(windows))]
const DISCARD_DEPTH: usize = 32;

/// Why a walk stopped: a refusal (`strata-discard-unsafe`) or an OS failure, with its errno.
#[cfg(not(windows))]
enum Walk {
    Unsafe,
    Os(nix::errno::Errno),
}

#[cfg(not(windows))]
impl From<nix::errno::Errno> for Walk {
    fn from(e: nix::errno::Errno) -> Self {
        Walk::Os(e)
    }
}

/// The keyed refusal of a discard that will not walk a Strata folder (S8d4 review 2).
#[cfg(not(windows))]
fn unsafe_refusal() -> ManagerError {
    ManagerError::Invalid(pai_core::checks::Refusal {
        key: "strata-discard-unsafe",
        values: Vec::new(),
    })
}

/// An OS failure of the discard, as its I/O kind.
#[cfg(not(windows))]
fn io_failure(e: nix::errno::Errno) -> ManagerError {
    ManagerError::Io(std::io::Error::from_raw_os_error(e as i32).kind())
}

/// The discard of a Strata row (S8d4, decision 6): every `*.part` and `*.part.chunks` entry under
/// `<models_dir>/strata` goes (a link named so is removed itself, never followed; a whole file and
/// a folder stay), and every `prepare-*` folder a manager left under the scan's parent. A linked
/// `strata` folder, or a tree nested past `DISCARD_DEPTH`, is refused before anything is removed:
/// the first pass reads the whole tree, and only the second pass removes.
#[cfg(not(windows))]
pub(super) fn discard_strata_leftovers(models_dir: &std::path::Path) -> Result<(), ManagerError> {
    let top = models_dir.join("strata");
    for remove in [false, true] {
        let Some(folder) = open_strata_top(&top)? else {
            break;
        };
        walk_partials(folder, remove).map_err(|walk| match walk {
            Walk::Unsafe => unsafe_refusal(),
            Walk::Os(e) => io_failure(e),
        })?;
    }
    remove_prepare_folders(&crate::paths::strata_scan_parent())
        .map_err(|e| ManagerError::Io(e.kind()))
}

/// The descriptor of `<models_dir>/strata`, or `None` when there is nothing to walk. A link is
/// refused: on Linux `O_DIRECTORY | O_NOFOLLOW` answers ENOTDIR for it, so the link is also looked
/// for by its own metadata, before and after the open.
#[cfg(not(windows))]
fn open_strata_top(top: &std::path::Path) -> Result<Option<std::os::fd::OwnedFd>, ManagerError> {
    use nix::errno::Errno;
    use nix::fcntl::{open, OFlag};
    use nix::sys::stat::Mode;
    let is_link = || std::fs::symlink_metadata(top).is_ok_and(|meta| meta.file_type().is_symlink());
    if is_link() {
        return Err(unsafe_refusal());
    }
    let flags = OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
    match open(top, flags, Mode::empty()) {
        Ok(folder) => Ok(Some(folder)),
        Err(Errno::ENOENT | Errno::ENOTDIR) if is_link() => Err(unsafe_refusal()),
        Err(Errno::ENOENT | Errno::ENOTDIR) => Ok(None),
        Err(Errno::ELOOP) => Err(unsafe_refusal()),
        Err(e) => Err(io_failure(e)),
    }
}

/// One folder of the walk: its descriptor, the names still to visit (names only, no descriptors)
/// and its level under `<models_dir>/strata`.
#[cfg(not(windows))]
struct Frame {
    dir: nix::dir::Dir,
    names: std::vec::IntoIter<std::ffi::CString>,
    depth: usize,
}

/// What one entry asks of the walk: nothing more, or a folder to open and visit next.
#[cfg(not(windows))]
enum Step {
    Done,
    Descend(std::os::fd::OwnedFd),
}

/// The partials under the folder `top`, walked with an explicit stack. Each folder keeps one
/// descriptor while it is being visited; a subfolder is opened only when its turn comes, so the
/// descriptors open at once are bounded by `DISCARD_DEPTH`. With `remove` false the walk only
/// reads and judges (the first pass). A child is judged by `fstatat` without following a link; an
/// entry that vanishes meanwhile is skipped and the walk goes on.
#[cfg(not(windows))]
fn walk_partials(top: std::os::fd::OwnedFd, remove: bool) -> Result<(), Walk> {
    use nix::dir::Dir;
    let mut dir = Dir::from_fd(top)?;
    let names = list(&mut dir)?;
    let mut stack = vec![Frame {
        dir,
        names: names.into_iter(),
        depth: 0,
    }];
    while let Some(frame) = stack.last_mut() {
        let Some(name) = frame.names.next() else {
            stack.pop();
            continue;
        };
        let depth = frame.depth;
        if let Step::Descend(child) = step(&frame.dir, depth, name.as_c_str(), remove)? {
            let mut dir = Dir::from_fd(child)?;
            let names = list(&mut dir)?;
            stack.push(Frame {
                dir,
                names: names.into_iter(),
                depth: depth + 1,
            });
        }
    }
    Ok(())
}

/// The names of a folder, without `.` and `..`.
#[cfg(not(windows))]
fn list(dir: &mut nix::dir::Dir) -> Result<Vec<std::ffi::CString>, nix::errno::Errno> {
    let mut names = Vec::new();
    for entry in dir.iter() {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_bytes() != b"." && name.to_bytes() != b".." {
            names.push(name.to_owned());
        }
    }
    Ok(names)
}

/// One entry of a folder: a subfolder to descend into (opened here, at its turn), or a partial to
/// unlink when `remove` is set. A partial-named link is unlinked itself, never followed.
#[cfg(not(windows))]
fn step(
    dir: &nix::dir::Dir,
    depth: usize,
    name: &std::ffi::CStr,
    remove: bool,
) -> Result<Step, Walk> {
    use nix::errno::Errno;
    use nix::fcntl::{openat, AtFlags, OFlag};
    use nix::sys::stat::{fstatat, Mode, SFlag};
    let kind_of = |mode: nix::libc::mode_t| SFlag::from_bits_truncate(mode) & SFlag::S_IFMT;
    let stat = match fstatat(dir, name, AtFlags::AT_SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(Errno::ENOENT) => return Ok(Step::Done),
        Err(e) => return Err(e.into()),
    };
    let kind = kind_of(stat.st_mode);
    let lossy = name.to_string_lossy();
    let partial = lossy.ends_with(".part") || lossy.ends_with(".part.chunks");
    if kind == SFlag::S_IFDIR {
        if depth + 1 > DISCARD_DEPTH {
            return Err(Walk::Unsafe);
        }
        let flags = OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
        return match openat(dir, name, flags, Mode::empty()) {
            Ok(child) => Ok(Step::Descend(child)),
            // A folder swapped for a link is never followed.
            Err(Errno::ENOENT | Errno::ELOOP) => Ok(Step::Done),
            // Swapped for a file between the two calls: judged once more, and removed only if it
            // is now a regular partial file.
            Err(Errno::ENOTDIR) if partial && remove => {
                if let Ok(now) = fstatat(dir, name, AtFlags::AT_SYMLINK_NOFOLLOW) {
                    if kind_of(now.st_mode) == SFlag::S_IFREG {
                        unlink_partial(dir, name)?;
                    }
                }
                Ok(Step::Done)
            }
            Err(Errno::ENOTDIR) => Ok(Step::Done),
            Err(e) => Err(e.into()),
        };
    }
    if remove && partial && (kind == SFlag::S_IFREG || kind == SFlag::S_IFLNK) {
        unlink_partial(dir, name)?;
    }
    Ok(Step::Done)
}

/// Unlinks one partial from its folder's descriptor; an entry already gone is no failure.
#[cfg(not(windows))]
fn unlink_partial(dir: &nix::dir::Dir, name: &std::ffi::CStr) -> Result<(), Walk> {
    use nix::errno::Errno;
    use nix::unistd::{unlinkat, UnlinkatFlags};
    match unlinkat(dir, name, UnlinkatFlags::NoRemoveDir) {
        Ok(()) | Err(Errno::ENOENT) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// The `prepare-*` folders a manager left under `parent` (its job folders, removed on every path
/// of a job; this takes the ones a dead manager did not). A link is never followed.
#[cfg(not(windows))]
fn remove_prepare_folders(parent: &std::path::Path) -> std::io::Result<()> {
    let parent_meta = match std::fs::symlink_metadata(parent) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !parent_meta.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(parent)? {
        let path = entry?.path();
        let meta = std::fs::symlink_metadata(&path)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if meta.is_dir() && name.starts_with("prepare-") {
            std::fs::remove_dir_all(&path)?;
        }
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
#[path = "strata_prepare_tests.rs"]
mod tests;
