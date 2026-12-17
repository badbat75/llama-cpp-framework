//! S8d3 of the Strata engine (ARCHITECTURE.md, "Strata as the second engine", (7) S8d3 and
//! decisions 2, 3, 5, 6, 7 and 9): `StartStrataPrepareAs` starts the prepare of one Strata model
//! build, the second kind of the node's download list. The child is Strata's Terminal python on
//! `setup.py --setup <options>` (decision 5, option (a)), its working folder the Terminal folder,
//! its state in a `prepare-*` job folder of its own (decision 3). Its `step`, `progress` and `done`
//! lines set the row (decision 6); the run config its `done` names ends in a Strata model profile
//! and, for an instance profile named, a Shadow (decision 7). The scan that chooses the build and
//! the job folder are S8d2's, in `strata_scan.rs`.

#[cfg(target_os = "linux")]
use super::download::{failure_text, AccountDrop, Job, JobEndsRunning};
#[cfg(target_os = "linux")]
use super::service::one_value_refusal;
use super::service::Action;
#[cfg(target_os = "linux")]
use super::service::{profile_rows, read_models_pool_of, shadow_text, strata_pool_text};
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

/// One prepare as the client asks it: the llama.cpp model profile the scan reads, the index of the
/// build in its fresh scan, the Strata model profile's name, the Strata instance profile whose
/// Shadow the model gets (none for no Shadow), and the two options of the install.
pub struct StrataPrepare {
    pub profile: String,
    pub build: u32,
    pub name: String,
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
    name: String,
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

    /// `StartStrataPrepareAs` (S8d3, configure): starts the prepare of build `request.build` of the
    /// fresh scan of `request.profile`, and answers the job's id. Every refusal is answered before
    /// a job is registered: the principal, the name (`model-profile-name-taken` against Strata's
    /// pool), the instance profile (`strata-instance-profile-unknown`), the scan's refusals, the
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
                request.name,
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
            request.name,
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
        check_name(Kind::Model, &request.name).map_err(ManagerError::Invalid)?;
        // The name is judged against Strata's pool: a taken name costs no scan and no job.
        let models = read_models_pool_of(Engine::Strata)?;
        let taken = pai_core::ini::parse_sections(&models)
            .iter()
            .any(|section| {
                display_name(
                    &pai_core::ini::section_keys(&models, &section.id),
                    Kind::Model,
                    &section.id,
                )
                .eq_ignore_ascii_case(&request.name)
            });
        if taken {
            return Err(one_value_refusal("model-profile-name-taken", &request.name));
        }
        if let Some(ip) = &request.instance_profile {
            let instances = strata_pool_text()?;
            if !profile_rows(&instances).iter().any(|row| row.id == *ip) {
                return Err(one_value_refusal("strata-instance-profile-unknown", ip));
            }
        }
        // The fresh scan of the llama.cpp model profile's file: the builds it finds now.
        let text = self.strata_scan(&who, &request.profile)?;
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
        let (job, models_dir) = self.register_job(&request.name, "", "strata")?;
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
            name: request.name,
            instance_profile: request.instance_profile,
        };
        let id = job.id();
        let this = Arc::clone(self);
        std::thread::spawn(move || {
            // A panic in the child or the writes ends the job failed, never running (CM3 D3).
            let _ends = JobEndsRunning { job: &job };
            match run_prepare(&this, &job, plan, drop) {
                Ok((profile, shadow)) => job.succeed(profile, shadow),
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
) -> Result<(String, Option<String>), String> {
    let folder = JobFolder::make(
        "prepare",
        &crate::paths::strata_scan_parent(),
        drop.as_ref(),
    )
    .map_err(|e| failure_text(&e))?;
    let mut running = spawn_child(&folder, &plan, drop).map_err(|e| failure_text(&e))?;
    let finished = stream(job, &mut running, this.prepare_idle()).map_err(|e| failure_text(&e))?;
    if finished.is_some() {
        wait_for_exit(&running);
    }
    running.stop();
    let finished = finished.ok_or_else(no_result)?;
    if finished.exit_code != 0 {
        return Err(child_text(finished.error));
    }
    let run_config = finished.run_config.ok_or_else(no_result)?;
    let keys = read_run_config(&folder, &run_config, &plan).map_err(|e| failure_text(&e))?;
    write_profile(this, &plan, &keys).map_err(|e| failure_text(&e))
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
) -> Result<Option<Finished>, ManagerError> {
    let (tx, rx) = channel::<Msg>();
    if let Some(stdout) = running.child.stdout.take() {
        std::thread::spawn(move || read_lines(stdout, tx));
    }
    let mut error = None;
    loop {
        let msg = match rx.recv_timeout(idle) {
            Ok(msg) => msg,
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => return Err(failed(&["strata-scan-why-bound"])),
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
/// has finished its own writes.
#[cfg(target_os = "linux")]
fn wait_for_exit(running: &Running) {
    let started = Instant::now();
    while exit_of(running.pid).is_none() && started.elapsed() < EXIT_BOUND {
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

/// The writes of a done run, under `writing`: the Strata model profile drawn and written with
/// S5's checks, and, for an instance profile named, its Shadow by the add's rule. Nothing is
/// written when a check refuses; the Shadow's text is built before the profile is written.
#[cfg(target_os = "linux")]
fn write_profile<S: ServiceControl, A: Authority, R: Resolver>(
    this: &Manager<S, A, R>,
    plan: &Plan,
    keys: &[(String, String)],
) -> Result<(String, Option<String>), ManagerError> {
    use pai_core::ini::text::section_text;
    // A poisoned lock is taken over: it guards no data of its own.
    let _writing = this.writing.lock().unwrap_or_else(|e| e.into_inner());
    let all = this.judge_strata_model_profile(&plan.name, keys)?;
    let before = match &plan.instance_profile {
        Some(_) => strata_pool_text()?,
        None => String::new(),
    };
    if let Some(ip) = &plan.instance_profile {
        if !profile_rows(&before).iter().any(|row| row.id == *ip) {
            return Err(one_value_refusal("strata-instance-profile-unknown", ip));
        }
    }
    let taken_shadow = |id: &str| {
        plan.instance_profile
            .as_deref()
            .is_some_and(|ip| section_text(&before, &format!("{ip}/{id}")).is_some())
    };
    let id = this.draw_model_profile_id_also(taken_shadow)?;
    // The Shadow is named by the model's own id: its section is `<profile>/<id>` and its
    // `same-as` the model (the id is a name no other Shadow of the profile holds).
    let shadow = plan.instance_profile.as_ref().map(|ip| {
        (
            format!("{ip}/{id}"),
            shadow_text(&before, ip, &id, &id, &id, Engine::Strata),
        )
    });
    // The profile goes first, so a crash between the writes leaves at most an orphan profile, never
    // a Shadow naming a missing one. A write that fails puts Strata's models pool back to its text
    // before the job; a pool that cannot be put back fails the job as a rollback failure, its error
    // naming the rollback rather than the write.
    let models_before = read_models_pool_of(Engine::Strata)?;
    let rolled_back = |e: ManagerError| match this.write_strata_pool(&models_before) {
        Ok(()) => e,
        Err(_) => failed(&["strata-scan-why-rollback"]),
    };
    if let Err(e) = this.write_strata_model_profile(&id, "", &all) {
        return Err(rolled_back(e));
    }
    if let Some((_, next)) = &shadow {
        if let Err(e) = this.write_pool_in(Engine::Strata, &before, next) {
            return Err(rolled_back(e));
        }
    }
    Ok((id, shadow.map(|(section, _)| section)))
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
