//! NS6a (ARCHITECTURE.md "NS6 as designed on what NS4, NS5 and CM built"): the
//! access probe of a `node.models-dir` save. The save asks the seam whether the
//! instance account can list and write the folder, before the one line is
//! written; the production impl runs the hidden `pai-manager probe-models-dir`
//! child as that account, which runs [`probe_folder`].

use pai_core::checks::Refusal;
use std::path::{Path, PathBuf};

/// The seam of the probe a models-folder save runs before it writes: asked the
/// folder, it answers whether the instance account can list and write it.
pub trait ModelsDirProbe: Send + Sync {
    fn probe(&self, folder: &Path) -> Result<(), Refusal>;
}

/// The in-process check the probe child runs (NS6a rule 4): list the folder,
/// create `.pai-probe-<16 hex>` with `O_CREAT|O_EXCL|O_NOFOLLOW`, then remove
/// it. Any failure, the random bytes included, is `false`.
#[cfg(unix)]
pub fn probe_folder(folder: &Path) -> bool {
    use nix::fcntl::OFlag;
    use std::os::unix::fs::OpenOptionsExt;

    // The folder lists.
    if std::fs::read_dir(folder).is_err() {
        return false;
    }
    // The probe file's name: a random 16 hex digits, so a planted name is not
    // met. `create_new` is `O_CREAT|O_EXCL`: an existing path, a link included,
    // fails the open; `O_NOFOLLOW` on top of it.
    let mut bytes = [0u8; 8];
    if getrandom::fill(&mut bytes).is_err() {
        return false;
    }
    let name: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let path = folder.join(format!(".pai-probe-{name}"));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    opts.custom_flags(OFlag::O_NOFOLLOW.bits());
    match opts.open(&path) {
        Ok(file) => {
            drop(file);
            std::fs::remove_file(&path).is_ok()
        }
        Err(_) => false,
    }
}

/// The bound of the probe child (NS6a rule 4): past it the child is killed
/// rather than waited on forever (a hung network mount), which keeps the save
/// inside the bff's 15 s write bound.
#[cfg(target_os = "linux")]
const PROBE_BOUND: std::time::Duration = std::time::Duration::from_secs(5);

/// The production probe: `exe probe-models-dir <folder>` run as the instance
/// account with the privilege drop CM's downloads use, the environment cleared.
/// The child answers its exit code: 0 when [`probe_folder`] passes. A spawn or
/// a drop that fails, a non-zero exit or the bound is `false`, which the save
/// refuses `node-models-dir-no-access`. The privilege drop (the group list of
/// the account) is a Linux feature: nix has no `getgrouplist` or `setgroups`
/// off Linux, so the spawner exists there only as the stand-in below.
#[cfg(target_os = "linux")]
pub struct ModelsDirProbeSpawner {
    exe: PathBuf,
    account: String,
}

#[cfg(target_os = "linux")]
impl ModelsDirProbeSpawner {
    /// A spawner that runs `exe` as `account`.
    pub fn new(exe: impl Into<PathBuf>, account: &str) -> Self {
        Self {
            exe: exe.into(),
            account: account.to_string(),
        }
    }
}

#[cfg(target_os = "linux")]
impl ModelsDirProbe for ModelsDirProbeSpawner {
    fn probe(&self, folder: &Path) -> Result<(), Refusal> {
        if self.passes(folder) {
            return Ok(());
        }
        Err(Refusal {
            key: "node-models-dir-no-access",
            values: vec![folder.display().to_string(), self.account.clone()],
        })
    }
}

#[cfg(target_os = "linux")]
impl ModelsDirProbeSpawner {
    /// Whether the child run as the account passes [`probe_folder`].
    fn passes(&self, folder: &Path) -> bool {
        use nix::unistd::{getgrouplist, setgid, setgroups, setuid, Gid, Group, User};
        use std::ffi::CString;
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};

        // Everything the child needs is resolved here, before the spawn: the
        // closure below makes system calls only. A root account is never run
        // (DW2 review S1): the probe must not judge the folder as root.
        let user = User::from_name(&self.account)
            .ok()
            .flatten()
            .filter(|user| user.uid.as_raw() != 0);
        let name = CString::new(self.account.as_str()).ok();
        let Some(user) = user else {
            return false;
        };
        let Some(name) = name else {
            return false;
        };
        let account_groups = match getgrouplist(&name, user.gid) {
            Ok(groups) => groups,
            Err(_) => return false,
        };
        let account_groups: Vec<u32> = account_groups.into_iter().map(|gid| gid.as_raw()).collect();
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
        let (uid, gid) = (user.uid, user.gid);

        let mut cmd = Command::new(&self.exe);
        cmd.arg("probe-models-dir")
            .arg(folder)
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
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
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(_) => return false,
        };

        // The child answers and then exits on its own; past the bound it is
        // killed rather than waited on forever.
        let started = std::time::Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) if started.elapsed() < PROBE_BOUND => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                _ => {
                    let _ = child.kill();
                    // Reap only with a bound: a child stuck in
                    // uninterruptible sleep on a hung mount must not hold
                    // the writing and jobs locks, so past 1 s it is
                    // dropped without a reap.
                    let reap_bound = std::time::Instant::now() + std::time::Duration::from_secs(1);
                    while std::time::Instant::now() < reap_bound {
                        match child.try_wait() {
                            Ok(Some(_)) | Err(_) => break,
                            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
                        }
                    }
                    return false;
                }
            }
        }
    }
}

/// The production spawner off Linux (Windows, macOS): the save answers
/// `not-on-this-os` before any probe runs on Windows (NS6a, the design's
/// Windows decision), and the probe's privilege drop is a Linux feature, so
/// the spawner exists only for the manager's default field, and its probe
/// answers `false`, as for an account it cannot resolve, should anything ever
/// reach it.
#[cfg(not(target_os = "linux"))]
pub struct ModelsDirProbeSpawner;

#[cfg(not(target_os = "linux"))]
impl ModelsDirProbeSpawner {
    /// The spawner off Linux ignores its arguments.
    pub fn new(_exe: impl Into<PathBuf>, _account: &str) -> Self {
        Self
    }
}

/// No child on Windows: the folder is read on one handle and the services'
/// rights computed from it.
#[cfg(windows)]
impl ModelsDirProbe for ModelsDirProbeSpawner {
    fn probe(&self, folder: &Path) -> Result<(), Refusal> {
        super::windows::judge_models_folder(
            folder.to_str().unwrap_or_default(),
            &super::windows::models_folder::NtfsFolder,
        )
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
impl ModelsDirProbe for ModelsDirProbeSpawner {
    fn probe(&self, _folder: &Path) -> Result<(), Refusal> {
        Err(Refusal {
            key: "not-on-this-os",
            values: Vec::new(),
        })
    }
}
