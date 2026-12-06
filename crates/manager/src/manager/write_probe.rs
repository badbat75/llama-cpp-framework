//! DW2 (`ARCHITECTURE.md`, "A download the instance cannot write"): the probe
//! that asks whether the instance account can create a file in each folder a
//! download writes. The child is `pai-manager probe-write <dir>...`; the
//! spawner runs it as the instance account with that account's groups.

use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

/// The production bound of the probe child (ARCHITECTURE.md "A download the
/// instance cannot write"): a child still running after it is killed and
/// reads not writable.
pub const PROBE_BOUND: Duration = Duration::from_secs(5);

/// How often a bounded run asks its child whether it has exited.
#[cfg(unix)]
const PROBE_POLL: Duration = Duration::from_millis(10);

/// The names a probe tries in one folder before it gives up on finding a free
/// one (a name left by an earlier run with the same pid).
#[cfg(unix)]
const PROBE_NAME_TRIES: u32 = 16;

/// The child's body: for each folder in order, create and remove one probe
/// file as the process's own account. `Err` carries the first folder that
/// refused it (a missing folder refuses too).
pub fn probe_dirs(dirs: &[PathBuf]) -> Result<(), PathBuf> {
    match dirs.iter().find(|dir| !probe_dir(dir)) {
        Some(refused) => Err(refused.clone()),
        None => Ok(()),
    }
}

/// Whether the process can create and remove a file in `dir`: an exclusive,
/// no-follow create, so a link planted at the name is never followed.
#[cfg(unix)]
fn probe_dir(dir: &Path) -> bool {
    use std::os::unix::fs::OpenOptionsExt;
    let pid = std::process::id();
    for n in 0..PROBE_NAME_TRIES {
        let path = dir.join(format!(".pai-write-probe-{pid}-{n}"));
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(&path);
        match made {
            Ok(_) => return std::fs::remove_file(&path).is_ok(),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return false,
        }
    }
    false
}

/// Windows has no probe: the folder answers writable (ARCHITECTURE.md, "A
/// download the instance cannot write", Windows).
#[cfg(not(unix))]
fn probe_dir(_dir: &Path) -> bool {
    true
}

/// The groups the probe child runs with: the account's primary gid, its
/// `getgrouplist` result, and the gids of `render` and `video` when they exist.
/// De-duplicated, first occurrence kept.
pub fn probe_group_list(
    primary: u32,
    account_groups: &[u32],
    render: Option<u32>,
    video: Option<u32>,
) -> Vec<u32> {
    let mut list: Vec<u32> = Vec::new();
    for gid in std::iter::once(primary)
        .chain(account_groups.iter().copied())
        .chain(render)
        .chain(video)
    {
        if !list.contains(&gid) {
            list.push(gid);
        }
    }
    list
}

/// Whether the spawner refuses an account by its uid before any spawn (DW2
/// review S1: a root account is never run).
#[cfg(unix)]
fn refuses_account_uid(uid: u32) -> bool {
    uid == 0
}

/// The seam DW3 writes against. `Ok` when the account can write every folder;
/// `Err` otherwise, with the first refused folder when the child named one
/// (`None` when the probe itself could not answer: spawn error, timeout,
/// missing account).
pub trait WriteProbe {
    fn check(&self, dirs: &[PathBuf]) -> Result<(), Option<PathBuf>>;
}

/// The production probe: `exe probe-write <dir>...` run as the instance
/// account, bounded by `timeout`.
#[cfg(unix)]
pub struct ProbeSpawner {
    exe: PathBuf,
    account: String,
    timeout: Duration,
}

#[cfg(unix)]
impl ProbeSpawner {
    /// A probe that runs `exe` as `account`, killed after `timeout`.
    pub fn new(exe: impl Into<PathBuf>, account: &str, timeout: Duration) -> Self {
        Self {
            exe: exe.into(),
            account: account.to_string(),
            timeout,
        }
    }
}

#[cfg(unix)]
impl WriteProbe for ProbeSpawner {
    fn check(&self, dirs: &[PathBuf]) -> Result<(), Option<PathBuf>> {
        use nix::unistd::{getgrouplist, setgid, setgroups, setuid, Gid, Group, User};
        use std::ffi::CString;
        use std::os::unix::process::CommandExt;

        // Everything the child needs is resolved here, before the spawn: the
        // closure below makes system calls only.
        let user = User::from_name(&self.account).ok().flatten().ok_or(None)?;
        if refuses_account_uid(user.uid.as_raw()) {
            return Err(None);
        }
        let name = CString::new(self.account.as_str()).map_err(|_| None)?;
        let account_groups: Vec<u32> = getgrouplist(&name, user.gid)
            .map_err(|_| None)?
            .into_iter()
            .map(|gid| gid.as_raw())
            .collect();
        let group_of = |group: &str| {
            Group::from_name(group)
                .ok()
                .flatten()
                .map(|g| g.gid.as_raw())
        };
        let groups: Vec<Gid> = probe_group_list(
            user.gid.as_raw(),
            &account_groups,
            group_of("render"),
            group_of("video"),
        )
        .into_iter()
        .map(Gid::from_raw)
        .collect();
        let (uid, gid) = (user.uid, user.gid);

        let mut cmd = Command::new(&self.exe);
        cmd.arg("probe-write")
            .args(dirs)
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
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

        match run_bounded_output(&mut cmd, self.timeout) {
            Some((status, _)) if status.code() == Some(0) => Ok(()),
            Some((status, stderr)) if status.code() == Some(1) => {
                Err(Some(named_folder(&stderr, dirs)))
            }
            _ => Err(None),
        }
    }
}

/// The folder the child named on its first stderr line, else the first one
/// asked about.
#[cfg(unix)]
fn named_folder(stderr: &str, dirs: &[PathBuf]) -> PathBuf {
    let line = stderr.lines().next().unwrap_or("");
    dirs.iter()
        .find(|dir| dir.display().to_string() == line)
        .or_else(|| dirs.first())
        .cloned()
        .unwrap_or_default()
}

/// The production probe on Windows: the folder answers writable.
#[cfg(not(unix))]
pub struct ProbeSpawner;

#[cfg(not(unix))]
impl ProbeSpawner {
    /// The probe on Windows ignores its arguments.
    pub fn new(_exe: impl Into<PathBuf>, _account: &str, _timeout: Duration) -> Self {
        Self
    }
}

#[cfg(not(unix))]
impl WriteProbe for ProbeSpawner {
    fn check(&self, _dirs: &[PathBuf]) -> Result<(), Option<PathBuf>> {
        Ok(())
    }
}

/// Runs `cmd` and waits for it at most `timeout`, killing it past that. `None`
/// when the command cannot be spawned or was killed; otherwise its status.
#[cfg(unix)]
pub fn run_bounded(cmd: &mut Command, timeout: Duration) -> Option<ExitStatus> {
    run_bounded_output(cmd, timeout).map(|(status, _)| status)
}

/// `run_bounded`, also returning what the child wrote to stderr when it was
/// piped (empty otherwise). The child is read only after it has exited, so it
/// must write little: the probe writes one line.
#[cfg(unix)]
fn run_bounded_output(cmd: &mut Command, timeout: Duration) -> Option<(ExitStatus, String)> {
    use std::io::Read;
    let mut child = cmd.spawn().ok()?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut bytes = Vec::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = stderr.read_to_end(&mut bytes);
                }
                return Some((status, String::from_utf8_lossy(&bytes).into_owned()));
            }
            Ok(None) if started.elapsed() < timeout => std::thread::sleep(PROBE_POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
#[path = "write_probe_tests.rs"]
mod tests;
