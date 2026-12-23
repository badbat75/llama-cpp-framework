//! S8d2 of the Strata engine (ARCHITECTURE.md "Strata as the second engine", (7) S8d2 and decision
//! 8): `StrataScanAs(profile)` runs `<install>/<backend>/bin/strata scan <the profile's model file>
//! --output json --verify size` and answers its builds. The child runs as the instance account
//! (`download::account_drop`, the download spawner's privilege drop) in a job folder of its own,
//! with its environment cleared to the five variables decision 3 names, in a session of its own so
//! that a bound stops it and everything it started.

#[cfg(target_os = "linux")]
use crate::manager::service::INSTANCE_GROUP;
use crate::manager::service::{
    one_value_refusal, Action, AsRequester, Authority, Manager, ManagerError, Resolver,
    ServiceControl,
};
#[cfg(target_os = "linux")]
use pai_core::checks::Refusal;
#[cfg(target_os = "linux")]
use pai_core::strata_prepare::parse_scan;
use std::path::Path;
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::process::Child;
#[cfg(any(test, target_os = "linux"))]
use std::time::Duration;

/// The bound of one scan (decision 8): the child's group is killed past it.
#[cfg(target_os = "linux")]
const SCAN_BOUND: Duration = Duration::from_secs(60);
/// The cap of the scan's answer (decision 8): one byte more is refused.
#[cfg(target_os = "linux")]
const SCAN_CAP: usize = 1 << 20;
/// Strata's exit code for "found nothing to list".
#[cfg(target_os = "linux")]
const EXIT_NOTHING: i32 = 5;
/// How many of Strata's problems a refusal carries, and how many characters each may keep.
#[cfg(target_os = "linux")]
const PROBLEMS_MAX: usize = 3;
#[cfg(target_os = "linux")]
const PROBLEM_CAP: usize = 200;
/// How long the reader may still deliver what it holds after the child has ended.
#[cfg(target_os = "linux")]
const DRAIN: Duration = Duration::from_secs(1);

/// The refusal of a scan with no Strata package to run (`unknown-engine`, S4).
pub(super) fn unknown_engine() -> ManagerError {
    one_value_refusal("unknown-engine", "strata")
}

/// The refusal of a scan that gave no usable answer: its values are the reason, a
/// `strata-scan-why-*` key first (and the exit code after `strata-scan-why-exit`), which the client
/// renders.
#[cfg(target_os = "linux")]
pub(super) fn failed(values: &[&str]) -> ManagerError {
    ManagerError::Invalid(Refusal {
        key: "strata-scan-failed",
        values: values.iter().map(|v| v.to_string()).collect(),
    })
}

/// The refusal of a scan that found no build: Strata's problems, sanitized and capped.
#[cfg(target_os = "linux")]
fn nothing(problems: &[String]) -> ManagerError {
    let kept: Vec<String> = problems
        .iter()
        .map(|p| {
            p.chars()
                .filter(|c| !c.is_control())
                .take(PROBLEM_CAP)
                .collect::<String>()
                .trim()
                .to_string()
        })
        .filter(|p| !p.is_empty())
        .take(PROBLEMS_MAX)
        .collect();
    let text = if kept.is_empty() {
        crate::strings::t("strata-scan-nothing-reason")
    } else {
        kept.join("; ")
    };
    ManagerError::Invalid(Refusal {
        key: "strata-scan-nothing",
        values: vec![text],
    })
}

/// The problems a scan's stdout names, read leniently: none when it is not a JSON object.
#[cfg(target_os = "linux")]
fn problems_of(bytes: &[u8]) -> Vec<String> {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .and_then(|value| {
            value
                .get("problems")
                .and_then(|p| p.as_array())
                .map(|list| {
                    list.iter()
                        .filter_map(|p| p.as_str().map(str::to_string))
                        .collect()
                })
        })
        .unwrap_or_default()
}

/// The job folder of one scan or prepare (S8d2 review 1 to 3 and the tester's 20): a random name
/// `<kind>-<32 hex digits>`, created alone (an existing name, a link included, is an error), mode
/// 0700, under a parent the account cannot write. The account owns it, and its home and state, by
/// `fchown` on a descriptor opened with `O_NOFOLLOW`. Removed when the value drops, on every path.
#[cfg(target_os = "linux")]
pub(super) struct JobFolder {
    pub(super) path: PathBuf,
}

#[cfg(target_os = "linux")]
impl JobFolder {
    /// A job folder named `kind-<random>` under `parent` (`scan` or `prepare`, decision 3).
    pub(super) fn make(
        kind: &str,
        parent: &Path,
        owner: Option<&super::download::AccountDrop>,
    ) -> Result<JobFolder, ManagerError> {
        use nix::fcntl::{open, OFlag};
        use nix::sys::stat::Mode;
        use std::os::unix::fs::DirBuilderExt;
        let start_failed = || failed(&["strata-scan-why-start"]);
        ensure_parent(parent, owner.is_some())?;
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|_| start_failed())?;
        let name: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let path = parent.join(format!("{kind}-{name}"));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(|_| start_failed())?;
        let folder = JobFolder { path: path.clone() };
        let home = path.join("home");
        let state = path.join("state");
        for dir in [&home, &state] {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(dir)
                .map_err(|_| start_failed())?;
        }
        if let Some(owner) = owner {
            for dir in [&home, &state, &path] {
                let flags = OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
                let fd = open(dir.as_path(), flags, Mode::empty())
                    .map_err(|_| failed(&["strata-scan-why-unsafe"]))?;
                let opened = std::fs::File::from(fd);
                nix::unistd::fchown(&opened, Some(owner.uid), Some(owner.gid))
                    .map_err(|_| start_failed())?;
            }
        }
        Ok(folder)
    }
}

/// Makes `parent` and its missing components, one `create` at a time. Refused (the reason
/// `strata-scan-why-unsafe`): a component that is a link or not a directory, and, in production
/// (`root_owned`), a component not owned by root, since the account could rename within it.
#[cfg(target_os = "linux")]
pub(crate) fn ensure_parent(parent: &Path, root_owned: bool) -> Result<(), ManagerError> {
    use std::io::ErrorKind;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let refused = || failed(&["strata-scan-why-unsafe"]);
    let mut built = PathBuf::new();
    for part in parent.components() {
        built.push(part);
        if matches!(std::fs::symlink_metadata(&built), Err(ref e) if e.kind() == ErrorKind::NotFound)
        {
            // Another scan may make the same folder meanwhile: AlreadyExists is no failure, the
            // check below judges what is there.
            match std::fs::DirBuilder::new().mode(0o755).create(&built) {
                Ok(()) => {}
                Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
                Err(_) => return Err(refused()),
            }
        }
        let meta = std::fs::symlink_metadata(&built).map_err(|_| refused())?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(refused());
        }
        // A group- or world-writable component lets another account rename within it, unless its
        // sticky bit keeps each entry to its owner (`/tmp`).
        let writable_by_others = meta.mode() & 0o022 != 0 && meta.mode() & 0o1000 == 0;
        if writable_by_others || (root_owned && meta.uid() != 0) {
            return Err(refused());
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
impl Drop for JobFolder {
    fn drop(&mut self) {
        // Symlink-safe: `remove_dir_all` removes entries relative to open directories.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

impl<S: ServiceControl, A: Authority, R: Resolver> Manager<S, A, R> {
    /// This manager's scan of Strata's model profile `profile` (S8d2, configure): the text of
    /// Strata's answer, checked to be the JSON form the node reads. Refusals: `no-model-profile-
    /// named` (the pool holds no such profile), `strata-profile-no-model` (it names no model file),
    /// `strata-model-path-bad` (the model file is not an absolute path; no child runs),
    /// `unknown-engine` (no Strata package installed), `strata-backend-ambiguous` (more than one),
    /// `strata-scan-nothing` (exit 5, or no build; Strata's problems as its argument) and
    /// `strata-scan-failed` (any other exit, an answer that is not the JSON form, one over 1 MiB,
    /// or a child that did not finish within the bound; the reason as its argument).
    pub fn strata_scan<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
    ) -> Result<String, ManagerError> {
        self.strata_scan_of(who, profile).map(|(_, text)| text)
    }

    /// The scan of [`Self::strata_scan`] with the section id the request matched (S8d8a): the
    /// pool's own spelling of the profile, which a prepare's row names as its source.
    pub(super) fn strata_scan_of<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
    ) -> Result<(String, String), ManagerError> {
        let who = who.as_requester();
        self.authorize_as(&who, Action::Configure)?;
        // The id is judged before the pool is read: `*` is llama.cpp's defaults section, and an
        // id the id rule refuses names no model profile.
        if profile.is_empty()
            || profile == "*"
            || !pai_core::checks::valid_model_profile_id(profile)
        {
            return Err(one_value_refusal("no-model-profile-named", profile));
        }
        // S8d2b: the profile is a llama.cpp model profile (its `model` names the file); a Strata
        // model profile holds no `model` key.
        let pool = crate::paths::engine_config_dir().join("models.ini");
        let section = pai_core::ini::read_all(&pool)
            .into_iter()
            .find(|s| s.id.eq_ignore_ascii_case(profile));
        let Some(section) = section else {
            return Err(one_value_refusal("no-model-profile-named", profile));
        };
        let Some(model) = section.keys.get("model") else {
            return Err(one_value_refusal("strata-profile-no-model", profile));
        };
        if !Path::new(model).is_absolute() {
            return Err(one_value_refusal("strata-model-path-bad", model));
        }
        let (install, backend) = installed_backend()?;
        let text = self.run_scan(&install, &backend, model)?;
        Ok((section.id.clone(), text))
    }

    /// The child's identity (decision 3): the instance account, or in a test the test process.
    #[cfg(target_os = "linux")]
    pub(super) fn scan_drop(&self) -> Result<Option<super::download::AccountDrop>, ManagerError> {
        #[cfg(test)]
        if self.scan_as_self {
            return Ok(None);
        }
        let account = super::download::account_drop(INSTANCE_GROUP);
        match account {
            Some(drop) => Ok(Some(drop)),
            None => Err(failed(&["strata-scan-why-start"])),
        }
    }

    /// The bound of one scan: decision 8's, or a test's short one.
    #[cfg(all(test, target_os = "linux"))]
    fn bound(&self) -> Duration {
        self.scan_bound.unwrap_or(SCAN_BOUND)
    }

    #[cfg(all(not(test), target_os = "linux"))]
    fn bound(&self) -> Duration {
        SCAN_BOUND
    }

    /// The scan's child, run and read as decision 8 says (Linux only).
    #[cfg(target_os = "linux")]
    fn run_scan(&self, install: &Path, backend: &str, model: &str) -> Result<String, ManagerError> {
        use std::io::Read;
        use std::process::{Command, Stdio};
        use std::time::Instant;

        let drop = self.scan_drop()?;
        let parent = crate::paths::strata_scan_parent();
        let job = JobFolder::make("scan", &parent, drop.as_ref())?;
        let home = job.path.join("home");
        let state = job.path.join("state");

        let bin = install.join(backend).join("bin").join("strata");
        let mut cmd = Command::new(&bin);
        cmd.arg("scan")
            .arg(model)
            .args(["--output", "json", "--verify", "size"])
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &home)
            .env("XDG_STATE_HOME", &state)
            .env("STRATA_INSTALL_DIR", install.join(backend))
            .env("STRATA_CONTROL_INSTALL", "1")
            .current_dir(&job.path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // From here on the group is killed and reaped on every path (`Running`'s Drop), before the
        // job folder above is removed: `running` is declared after `job`, so it drops first.
        let mut running = spawn_in_session(cmd, drop)?;
        let pid = running.pid;

        // The answer comes from a reader thread in chunks; a chunk past the cap ends the read.
        // The thread is never joined: a grandchild that holds the pipe cannot hold the scan.
        let stdout = running.child.stdout.take();
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let Some(mut out) = stdout else {
                return;
            };
            let mut chunk = [0u8; 8192];
            loop {
                match out.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send(chunk[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        });

        let bound = self.bound();
        let started = Instant::now();
        let mut bytes: Vec<u8> = Vec::new();
        let mut over = false;
        let code = loop {
            take(&rx, &mut bytes, &mut over);
            if over {
                running.stop();
                return Err(failed(&["strata-scan-why-cap"]));
            }
            // WNOWAIT: the leader stays unreaped until the group is killed, so its pid cannot be
            // reused as a group id meanwhile.
            match exit_of(pid) {
                Some(code) => break code,
                None if started.elapsed() < bound => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                None => {
                    running.stop();
                    return Err(failed(&["strata-scan-why-bound"]));
                }
            }
        };
        // The child has ended: its group goes too (a grandchild still holding the pipe), then the
        // reader delivers what it holds, for at most `DRAIN`.
        running.stop();
        drain(&rx, DRAIN, &mut bytes, &mut over);
        if over {
            return Err(failed(&["strata-scan-why-cap"]));
        }
        let Some(code) = code else {
            return Err(failed(&["strata-scan-why-signal"]));
        };
        if code == EXIT_NOTHING {
            return Err(nothing(&problems_of(&bytes)));
        }
        if code != 0 {
            return Err(failed(&["strata-scan-why-exit", &code.to_string()]));
        }
        let not_json = || failed(&["strata-scan-why-answer"]);
        let text = String::from_utf8(bytes).map_err(|_| not_json())?;
        let answer = parse_scan(&text).map_err(|_| not_json())?;
        if answer.builds.is_empty() {
            return Err(nothing(&answer.problems));
        }
        Ok(text)
    }

    /// Off Linux no scan runs: Strata may be installed (Windows), so it is not `unknown-engine`.
    #[cfg(not(target_os = "linux"))]
    fn run_scan(
        &self,
        _install: &Path,
        _backend: &str,
        _model: &str,
    ) -> Result<String, ManagerError> {
        Err(ManagerError::Invalid(pai_core::checks::Refusal {
            key: "not-on-this-os",
            values: Vec::new(),
        }))
    }

    /// Only for a test: the scan runs as the test process, with no privilege drop (the daemon
    /// never calls it, and nothing outside a test build can reach it).
    #[cfg(test)]
    pub fn with_scan_as_self(mut self) -> Self {
        self.scan_as_self = true;
        self
    }

    /// Only for a test: the scan's bound is `bound`, not the one decision 8 names.
    #[cfg(test)]
    pub fn with_scan_bound(mut self, bound: Duration) -> Self {
        self.scan_bound = Some(bound);
        self
    }
}

/// The install folder and its one backend (decision 3 of S8d): none installed is `unknown-engine`
/// (`strata`), more than one `strata-backend-ambiguous` (the backends as its argument). Shared by
/// the scan and the prepare.
pub(super) fn installed_backend() -> Result<(PathBuf, String), ManagerError> {
    let install = crate::paths::strata_install_dir().ok_or_else(unknown_engine)?;
    let backends = crate::manager::strata_installed_backends(&install);
    let [backend] = backends.as_slice() else {
        if backends.is_empty() {
            return Err(unknown_engine());
        }
        return Err(one_value_refusal(
            "strata-backend-ambiguous",
            &backends.join(", "),
        ));
    };
    Ok((install, backend.clone()))
}

/// Starts `cmd` in a session and a process group of its own (decision 3: a bound stops it and
/// everything it started), as `drop`'s account when one is given. A child that cannot start is
/// `strata-scan-why-start`. The caller owns the returned group and kills it on every path.
#[cfg(target_os = "linux")]
pub(super) fn spawn_in_session(
    mut cmd: std::process::Command,
    drop: Option<super::download::AccountDrop>,
) -> Result<Running, ManagerError> {
    use std::os::unix::process::CommandExt;
    // SAFETY: the closure runs in the forked child before exec and makes one system call,
    // setsid, which allocates nothing; the child then leads a session and a group of its own.
    unsafe {
        cmd.pre_exec(|| {
            nix::unistd::setsid()
                .map(|_| ())
                .map_err(std::io::Error::from)
        });
    }
    if let Some(drop) = drop {
        super::download::drop_privileges(&mut cmd, drop);
    }
    let child = cmd
        .spawn()
        .map_err(|_| failed(&["strata-scan-why-start"]))?;
    let pid = child.id() as i32;
    Ok(Running {
        child,
        pid,
        reaped: false,
    })
}

/// Takes what the reader has delivered so far, without waiting; past the cap, `over` is set.
#[cfg(target_os = "linux")]
fn take(rx: &std::sync::mpsc::Receiver<Vec<u8>>, bytes: &mut Vec<u8>, over: &mut bool) {
    while let Ok(chunk) = rx.try_recv() {
        if !*over {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > SCAN_CAP {
                *over = true;
            }
        }
    }
}

/// Takes what the reader delivers until it ends or `wait` has passed.
#[cfg(target_os = "linux")]
fn drain(
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    wait: Duration,
    bytes: &mut Vec<u8>,
    over: &mut bool,
) {
    let deadline = std::time::Instant::now() + wait;
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(chunk) => {
                if !*over {
                    bytes.extend_from_slice(&chunk);
                    if bytes.len() > SCAN_CAP {
                        *over = true;
                    }
                }
            }
            Err(_) => break,
        }
    }
}

/// The child's exit without reaping it: `Some(code)` once it has ended (`None` inside for a
/// signal), `None` while it runs.
#[cfg(target_os = "linux")]
pub(super) fn exit_of(pid: i32) -> Option<Option<i32>> {
    use nix::sys::wait::{waitid, Id, WaitPidFlag, WaitStatus};
    use nix::unistd::Pid;
    let flags = WaitPidFlag::WEXITED | WaitPidFlag::WNOHANG | WaitPidFlag::WNOWAIT;
    match waitid(Id::Pid(Pid::from_raw(pid)), flags) {
        Ok(WaitStatus::Exited(_, code)) => Some(Some(code)),
        Ok(WaitStatus::StillAlive) => None,
        // A signal, or a status the wait did not expect: the child ended without a code.
        _ => Some(None),
    }
}

/// The scan's child and its group (the group id is the child's pid, a session leader's). `stop`
/// kills the group and reaps the child; `Drop` does the same when nothing did (a panic, an early
/// return), so Strata never runs on without the bound. The group is killed while its leader is
/// still unreaped, so its id is not reused.
#[cfg(target_os = "linux")]
pub(super) struct Running {
    pub(super) child: Child,
    pub(super) pid: i32,
    pub(super) reaped: bool,
}

#[cfg(target_os = "linux")]
impl Running {
    /// Kills the group and reaps the child (once).
    pub(super) fn stop(&mut self) {
        if self.reaped {
            return;
        }
        use nix::sys::signal::{killpg, Signal};
        use nix::unistd::Pid;
        let _ = killpg(Pid::from_raw(self.pid), Signal::SIGKILL);
        let _ = self.child.wait();
        self.reaped = true;
    }
}

#[cfg(target_os = "linux")]
impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

// S8d2 review: the parent check's unit pins (`ensure_parent`), a child module of this one.
#[cfg(all(test, target_os = "linux"))]
#[path = "strata_scan_tests.rs"]
mod tests;
