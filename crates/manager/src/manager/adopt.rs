//! CM5 (ARCHITECTURE.md "An instance serves only its own model profiles",
//! decision 7): the one-time adoption of the Hugging Face cache folders of
//! ModelsDir. Each `models--<org>--<repo>` folder is planned (its `refs/main`,
//! its snapshot links, each resolved into its own `blobs/`), renamed into the
//! layout (`models/`, `mmprojs/`, `mtps/`), its folder and lock removed, and
//! each pool section naming the repository rewritten to paths.
//!
//! The run as the instance account is CM5c's: the hidden `adopt-cache`
//! subcommand ([`AdoptSpawner`], CM3's privilege drop) plans and executes one
//! repository and prints its placed files; a manager with no child wired plans
//! and executes in-process (the tests). The manager itself (root) then
//! rewrites the pool and writes the origin rows.

#[cfg(not(windows))]
use crate::manager::service::{Authority, Manager, Resolver, ServiceControl};
#[cfg(not(windows))]
use pai_core::hf::DrafterKind;
use pai_core::hf::{drafter_kind, split_info};
#[cfg(not(windows))]
use pai_core::hf_download::Category;
use pai_core::ini;
use pai_core::ini::text::{remove_key, set_key};
#[cfg(not(windows))]
use std::path::Component;
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::sync::Arc;

/// Why a repository is left whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdoptRefusal {
    /// A partial (`.downloadInProgress`) in the repository's `blobs/`.
    Partial(String),
    /// A target of another size already holds the file.
    SizeConflict(String),
    /// A snapshot link that resolves outside the repository's `blobs/`.
    LinkOutsideBlobs(String),
    /// The folder cannot be read as a cache repository.
    Unreadable(String),
    /// A path the adoption could not use: a blob that is not a regular file,
    /// or a target whose parent could not be made or that could not be
    /// renamed into place.
    PathRefused(String),
    /// Windows: the adoption is not answered there (decision 13).
    NotOnThisOs,
}

/// What a placed file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Model,
    Mmproj,
    Draft,
}

/// One file of a repository and the path it ends at under ModelsDir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub role: Role,
    pub name: String,
    pub target: PathBuf,
}

/// One rename: a blob of the repository to its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub from: PathBuf,
    pub to: PathBuf,
    pub size: u64,
}

/// The plan of one repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoPlan {
    /// `org/repo`.
    pub repo: String,
    pub commit: String,
    pub repo_dir: PathBuf,
    pub lock_dir: PathBuf,
    pub moves: Vec<Move>,
    pub placed: Vec<Placed>,
}

/// Plans the repository folder `repo_dir` under `models_dir`: the snapshot of
/// `refs/main` is read, a partial in `blobs/`, a link leaving `blobs/` or a
/// target of another size refuses the repository whole, and every `.gguf` of
/// the snapshot is classified by its name into its layout folder under
/// `models_dir`. A target that already holds the file at the same size counts
/// as moved (no `Move`, still placed).
#[cfg(not(windows))]
pub fn plan_repo(models_dir: &Path, repo_dir: &Path) -> Result<RepoPlan, AdoptRefusal> {
    let unreadable = || AdoptRefusal::Unreadable(repo_dir.display().to_string());
    let folder = repo_dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let (org, repo_name) = folder
        .strip_prefix("models--")
        .and_then(|rest| rest.split_once("--"))
        .ok_or_else(unreadable)?;
    // CM5 review S1: the org and the repo name are path components of every
    // target, so each must be exactly one normal component: no `.`, `..`,
    // empty part or separator.
    let one_component = |part: &str| {
        let mut comps = Path::new(part).components();
        matches!(comps.next(), Some(Component::Normal(name)) if name.to_str() == Some(part))
            && comps.next().is_none()
    };
    if !one_component(org) || !one_component(repo_name) {
        return Err(unreadable());
    }

    let commit = std::fs::read_to_string(repo_dir.join("refs").join("main"))
        .map_err(|_| unreadable())?
        .trim()
        .to_string();

    let blobs = repo_dir.join("blobs");
    let partial = std::fs::read_dir(&blobs)
        .map_err(|_| unreadable())?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .find(|name| name.ends_with(".downloadInProgress"));
    if let Some(name) = partial {
        return Err(AdoptRefusal::Partial(name));
    }

    let snapshot = repo_dir.join("snapshots").join(&commit);
    let mut names: Vec<String> = std::fs::read_dir(&snapshot)
        .map_err(|_| unreadable())?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();

    let mut moves = Vec::new();
    let mut placed = Vec::new();
    for name in names {
        let link = snapshot.join(&name);
        let target = std::fs::read_link(&link).map_err(|_| unreadable())?;
        let blob = normalize(&snapshot.join(target));
        if !blob.starts_with(&blobs) {
            return Err(AdoptRefusal::LinkOutsideBlobs(name));
        }
        // CM5 review D4b: a blob that is a symlink is refused before any move:
        // the rename would move the link itself, planting a pointer to a file
        // outside the repository.
        if std::fs::symlink_metadata(&blob).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(AdoptRefusal::PathRefused(blob.display().to_string()));
        }
        let Some((role, category)) = classify(&name) else {
            continue;
        };
        let target = models_dir
            .join(category.subdir())
            .join(org)
            .join(repo_name)
            .join(&name);
        let size = std::fs::metadata(&blob).map_err(|_| unreadable())?.len();
        match std::fs::metadata(&target) {
            Ok(held) if held.len() != size => {
                return Err(AdoptRefusal::SizeConflict(target.display().to_string()));
            }
            // A target of the same size already holds the file: no Move. Its
            // form is checked before anything moves (CM5 review D4b): a placed
            // symlink or a file that is not a regular one refuses the repo.
            Ok(_) => {
                if !placed_form_ok(&target, models_dir) {
                    return Err(AdoptRefusal::PathRefused(target.display().to_string()));
                }
            }
            Err(_) => moves.push(Move {
                from: blob,
                to: target.clone(),
                size,
            }),
        }
        placed.push(Placed { role, name, target });
    }

    Ok(RepoPlan {
        repo: format!("{org}/{repo_name}"),
        commit,
        repo_dir: repo_dir.to_path_buf(),
        lock_dir: models_dir
            .join(".locks")
            .join(repo_dir.file_name().map(PathBuf::from).unwrap_or_default()),
        moves,
        placed,
    })
}

/// Windows: the adoption is not answered there (decision 13).
#[cfg(windows)]
pub fn plan_repo(_models_dir: &Path, _repo_dir: &Path) -> Result<RepoPlan, AdoptRefusal> {
    Err(AdoptRefusal::NotOnThisOs)
}

/// Whether a target that already holds the file passes the placement check
/// ([`super::download::check_placed`], decision 4's check): a regular file
/// under one of ModelsDir's subfolders, no link out of it.
#[cfg(not(windows))]
fn placed_form_ok(target: &Path, models_dir: &Path) -> bool {
    use pai_core::hf_download::Downloaded;
    let one = Downloaded {
        repo: String::new(),
        project_url: String::new(),
        model: target.to_path_buf(),
        mmproj: None,
        draft: None,
    };
    super::download::check_placed(&one, models_dir).is_ok()
}

/// The role a cache file takes by its name: the projector when the name
/// carries `mmproj`, a drafter by the keyword it carries anywhere (as
/// `hf::drafter_kind` matches), the model itself for any other `.gguf`.
/// `None` for a file that is not a `.gguf`, which the adoption leaves.
#[cfg(not(windows))]
fn classify(name: &str) -> Option<(Role, Category)> {
    if name.contains("mmproj") {
        Some((Role::Mmproj, Category::Mmproj))
    } else if let Some(kind) = drafter_kind(name) {
        let category = match kind {
            DrafterKind::Dflash | DrafterKind::Dspark => Category::Dflash,
            DrafterKind::Mtp | DrafterKind::Eagle3 => Category::Mtp,
        };
        Some((Role::Draft, category))
    } else if name.ends_with(".gguf") {
        Some((Role::Model, Category::Model))
    } else {
        None
    }
}

/// `path` with `.` and `..` resolved lexically, so a link target can be
/// checked against the repository's `blobs/` without touching the disk.
#[cfg(not(windows))]
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Renames every planned blob to its target, creating the target's parent
/// folders, then removes the repository folder and its lock. Two snapshot
/// names can link to one blob: it is renamed once, by the first move naming
/// it. Every target's parent is made before any rename (CM5 review D2), so a
/// parent that cannot be made leaves the repository whole with no rename done;
/// a rename that fails rolls the done ones back to their blobs and answers
/// Err. After every rename succeeded, a failure removing the repository
/// folder (`remove_dir_all`, which removes the links inside it, never follows
/// them out) or the lock is logged, not answered: the files are placed.
pub fn execute(plan: &RepoPlan) -> Result<(), AdoptRefusal> {
    let refused = |path: &Path| AdoptRefusal::PathRefused(path.display().to_string());
    // Two names on one blob: the blob is renamed once, by the first move.
    let mut seen: Vec<&Path> = Vec::new();
    let mut moves: Vec<&Move> = Vec::new();
    for m in &plan.moves {
        if !seen.contains(&m.from.as_path()) {
            seen.push(m.from.as_path());
            moves.push(m);
        }
    }
    // Pre-flight: every target's parent exists before any rename.
    for m in &moves {
        if let Some(parent) = m.to.parent() {
            std::fs::create_dir_all(parent).map_err(|_| refused(parent))?;
        }
    }
    // The renames: a failure rolls the done ones back to their blobs, and the
    // repository stays whole.
    let mut done: Vec<&Move> = Vec::new();
    for m in &moves {
        if std::fs::rename(&m.from, &m.to).is_err() {
            for placed in done {
                let _ = std::fs::rename(&placed.to, &placed.from);
            }
            return Err(refused(&m.to));
        }
        done.push(m);
    }
    // Every rename succeeded: the cleanup's failure is logged, not answered.
    let cleanup_failed = |path: &Path| {
        let text = path.display().to_string();
        eprintln!(
            "{}",
            crate::strings::fill("adopt-cache-cleanup-failed", &[&text])
        );
    };
    match std::fs::remove_dir_all(&plan.repo_dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => cleanup_failed(&plan.repo_dir),
    }
    match std::fs::remove_dir_all(&plan.lock_dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => cleanup_failed(&plan.lock_dir),
    }
    Ok(())
}

/// The download keys a rewritten section loses: from here on the section names
/// placed paths, not the repository to fetch.
const DOWNLOAD_KEYS: [&str; 4] = ["hf-repo", "hf-file", "hf-repo-draft", "hf-file-draft"];

/// Rewrites every pool section whose `hf-repo` names `repo` (`org/repo`, with
/// or without `:tag`) to the placed paths: `model` is the first shard the tag
/// selects, `mmproj` the paired projector, and a section whose `hf-repo-draft`
/// names the repository also takes `model-draft` and the drafter's `spec-type`,
/// its other entries kept. The download keys go; every other byte of the file
/// stays. A section the placed files cannot resolve is left as it is and its id
/// is answered, for the log.
pub fn rewrite_sections(pool: &str, repo: &str, placed: &[Placed]) -> (String, Vec<String>) {
    let mut text = pool.to_string();
    let mut logged = Vec::new();
    for section in ini::parse_sections(pool) {
        let Some(hf_repo) = section.keys.get("hf-repo") else {
            continue;
        };
        let (named, tag) = hf_repo.split_once(':').unwrap_or((hf_repo, ""));
        if named != repo {
            continue;
        }
        let Some(model) = placed.iter().find(|p| {
            p.role == Role::Model
                && (tag.is_empty() || split_info(&p.name).tag.eq_ignore_ascii_case(tag))
        }) else {
            logged.push(section.id.clone());
            continue;
        };
        text = set_key(
            &text,
            &section.id,
            "model",
            &model.target.display().to_string(),
        );
        if let Some(mmproj) = placed.iter().find(|p| p.role == Role::Mmproj) {
            text = set_key(
                &text,
                &section.id,
                "mmproj",
                &mmproj.target.display().to_string(),
            );
        }
        let draft_names = section
            .keys
            .get("hf-repo-draft")
            .is_some_and(|value| value.split_once(':').unwrap_or((value, "")).0 == repo);
        if draft_names {
            if let Some(drafter) = placed.iter().find(|p| p.role == Role::Draft) {
                text = set_key(
                    &text,
                    &section.id,
                    "model-draft",
                    &drafter.target.display().to_string(),
                );
                if let Some(kind) = drafter_kind(&drafter.name) {
                    // CM5 review D1: a spec-type that already names the
                    // drafter keeps its value byte for byte; one the section
                    // has without it gets the drafter's type appended; with no
                    // spec-type at all the drafter's type is the value.
                    let spec = kind.spec_type();
                    let held = section
                        .keys
                        .get("spec-type")
                        .map(String::as_str)
                        .unwrap_or("");
                    if held.is_empty() {
                        text = set_key(&text, &section.id, "spec-type", spec);
                    } else if !held.split(',').any(|part| part.trim() == spec) {
                        text = set_key(&text, &section.id, "spec-type", &format!("{held},{spec}"));
                    }
                }
            }
        }
        for key in DOWNLOAD_KEYS {
            text = remove_key(&text, &section.id, key);
        }
    }
    (text, logged)
}

/// The seam of the adoption child. The production implementation spawns the
/// hidden `adopt-cache` subcommand as the instance account; a manager with no
/// child wired plans and executes in-process (the tests), and a test implements
/// it in-process like CM3 fakes [`super::download::DownloadChild`].
pub trait AdoptChild: Send + Sync {
    /// Plans the repository folder `repo_dir` under `models_dir` and executes
    /// the plan (the renames, the repository folder and its lock removed),
    /// answering the plan's repo, commit and placed files. The error is the
    /// refusal that left the repository whole.
    fn run(&self, models_dir: &Path, repo_dir: &Path) -> Result<RepoPlan, AdoptRefusal>;
}

#[cfg(not(windows))]
impl<S: ServiceControl, A: Authority, R: Resolver> Manager<S, A, R> {
    /// This manager running its cache adoptions with `child`, in place of the
    /// in-process plan and execute it runs with no child. The daemon wires
    /// [`AdoptSpawner`]; a test wires its fake.
    #[cfg(not(windows))]
    pub fn with_adopt_child(mut self, child: impl AdoptChild + 'static) -> Self {
        self.adopt_child = Some(Arc::new(child));
        self
    }
}

/// The line the manager logs for a repository the adoption left whole: the
/// refusal's own reason behind the repository.
#[cfg(not(windows))]
pub fn refusal_note(repo: &str, refusal: &AdoptRefusal) -> String {
    use crate::strings;
    let reason = match refusal {
        AdoptRefusal::Partial(name) => strings::fill("adopt-cache-refused-partial", &[name]),
        AdoptRefusal::SizeConflict(path) => strings::fill("adopt-cache-refused-size", &[path]),
        AdoptRefusal::LinkOutsideBlobs(name) => strings::fill("adopt-cache-refused-link", &[name]),
        AdoptRefusal::PathRefused(path) => strings::fill("adopt-cache-refused-path", &[path]),
        AdoptRefusal::Unreadable(detail) => {
            strings::fill("adopt-cache-refused-unreadable", &[detail])
        }
        AdoptRefusal::NotOnThisOs => return strings::t("not-on-this-os"),
    };
    let repo = repo.to_string();
    strings::fill("adopt-cache-refused", &[&repo, &reason])
}

/// The line the manager logs for a repository adopted but whose pool sections
/// the placed files could not resolve.
#[cfg(not(windows))]
pub fn unresolved_note(repo: &str, sections: &[String]) -> String {
    let repo = repo.to_string();
    let ids = sections.join(", ");
    crate::strings::fill("adopt-cache-unresolved", &[&repo, &ids])
}

/// The line the manager logs for a repository whose placement the files cannot
/// hold: its sections keep their download keys.
#[cfg(not(windows))]
pub fn placed_refused_note(repo: &str) -> String {
    crate::strings::fill("adopt-cache-placed-refused", &[&repo.to_string()])
}

/// Whether every placed file of the plan can go into the files the manager
/// writes: a regular file below one of ModelsDir's four subfolders
/// ([`super::download::check_placed`], decision 4's check over the adoption),
/// and no text the pool or the origin row would carry (the repo, the commit,
/// every placed name and target) holds a control character or a bracket
/// ([`super::download::writable_result_text`]).
#[cfg(not(windows))]
pub fn plan_writable(plan: &RepoPlan, models_dir: &Path) -> bool {
    use pai_core::hf_download::Downloaded;
    let mut texts = vec![plan.repo.clone(), plan.commit.clone()];
    for placed in &plan.placed {
        texts.push(placed.name.clone());
        texts.push(placed.target.display().to_string());
        // The check reads one path per call: every placed file of the plan is
        // checked on its own.
        let one = Downloaded {
            repo: String::new(),
            project_url: String::new(),
            model: placed.target.clone(),
            mmproj: None,
            draft: None,
        };
        if super::download::check_placed(&one, models_dir).is_err() {
            return false;
        }
    }
    texts
        .iter()
        .all(|text| super::download::writable_result_text(text))
}

// ── The adoption child: `pai-manager adopt-cache` (unix) ───────────────────

/// The bound of the child's exit once it has answered, as the removal child's
/// is: past it the child is killed rather than waited on forever.
#[cfg(target_os = "linux")]
const ADOPT_EXIT_BOUND: std::time::Duration = std::time::Duration::from_secs(30);

/// The production child: `exe adopt-cache <models_dir> <repo_dir>` run as the
/// instance account with CM3's privilege drop, the environment cleared. One
/// report line of the placed files comes back on its stdout.
#[cfg(target_os = "linux")]
pub struct AdoptSpawner {
    exe: PathBuf,
    account: String,
}

#[cfg(target_os = "linux")]
impl AdoptSpawner {
    /// A spawner that runs `exe` as `account`.
    pub fn new(exe: impl Into<PathBuf>, account: &str) -> Self {
        Self {
            exe: exe.into(),
            account: account.to_string(),
        }
    }
}

#[cfg(target_os = "linux")]
impl AdoptChild for AdoptSpawner {
    fn run(&self, models_dir: &Path, repo_dir: &Path) -> Result<RepoPlan, AdoptRefusal> {
        use nix::unistd::{getgrouplist, setgid, setgroups, setuid, Gid, Group, User};
        use std::ffi::CString;
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};

        // Everything the child needs is resolved here, before the spawn: the
        // closure below makes system calls only. A root account is never run
        // (as the removal child): the rename must not run as root in a folder
        // others can write, or a planted link turns its rename into one
        // anywhere.
        let unusable = || AdoptRefusal::Unreadable(crate::strings::t("adopt-account-unusable"));
        let user = User::from_name(&self.account)
            .ok()
            .flatten()
            .filter(|user| user.uid.as_raw() != 0)
            .ok_or_else(unusable)?;
        let name = CString::new(self.account.as_str()).map_err(|_| unusable())?;
        let account_groups: Vec<u32> = getgrouplist(&name, user.gid)
            .map_err(|_| unusable())?
            .into_iter()
            .map(|gid| gid.as_raw())
            .collect();
        let group_of = |group: &str| {
            Group::from_name(group)
                .ok()
                .flatten()
                .map(|g| g.gid.as_raw())
        };
        let groups: Vec<Gid> = super::write_probe::probe_group_list(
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
        cmd.arg("adopt-cache")
            .arg(models_dir)
            .arg(repo_dir)
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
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
        let mut child = cmd.spawn().map_err(|e| {
            AdoptRefusal::Unreadable(crate::strings::fill(
                "adopt-job-not-started",
                &[&e.to_string()],
            ))
        })?;

        // The report line, through a channel so the bound below is polled
        // while the pipe is quiet, read under the report's cap.
        let (tx, rx) = std::sync::mpsc::channel();
        if let Some(out) = child.stdout.take() {
            std::thread::spawn(move || {
                use std::io::Read;
                let mut limited = out.take(super::download::REPORT_CAP);
                let mut text = String::new();
                let _ = limited.read_to_string(&mut text);
                let _ = tx.send(text);
            });
        }
        let line = match rx.recv_timeout(ADOPT_EXIT_BOUND) {
            Ok(line) => line,
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AdoptRefusal::Unreadable(crate::strings::t(
                    "adopt-job-no-result",
                )));
            }
        };

        // The child answers and then exits on its own; past the bound it is
        // killed rather than waited on forever.
        let started = std::time::Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if started.elapsed() < ADOPT_EXIT_BOUND => {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }

        let (repo, commit, placed) = parse_report(&line)
            .ok_or_else(|| AdoptRefusal::Unreadable(crate::strings::t("adopt-job-no-result")))?;
        let folder = repo_dir.file_name().map(PathBuf::from).unwrap_or_default();
        Ok(RepoPlan {
            repo,
            commit,
            repo_dir: repo_dir.to_path_buf(),
            lock_dir: models_dir.join(".locks").join(folder),
            moves: Vec::new(),
            placed,
        })
    }
}

/// The child's one report line as the plan's repo, commit and placed files:
/// `None` for anything else (an empty line, a line that is not the report's
/// JSON).
#[cfg(target_os = "linux")]
fn parse_report(line: &str) -> Option<(String, String, Vec<Placed>)> {
    use serde_json::Value;
    let value: Value = serde_json::from_str(line.trim()).ok()?;
    let obj = value.as_object()?;
    let repo = obj.get("repo")?.as_str()?.to_string();
    let commit = obj.get("commit")?.as_str()?.to_string();
    let mut placed = Vec::new();
    for row in obj.get("placed")?.as_array()? {
        let mut cells = row.as_array()?.iter();
        let role = match cells.next()?.as_str()? {
            "model" => Role::Model,
            "mmproj" => Role::Mmproj,
            "draft" => Role::Draft,
            _ => return None,
        };
        let name = cells.next()?.as_str()?.to_string();
        let target = PathBuf::from(cells.next()?.as_str()?);
        placed.push(Placed { role, name, target });
    }
    Some((repo, commit, placed))
}

/// The role's name in the child's report line, as [`parse_report`] reads it.
#[cfg(unix)]
fn role_name(role: Role) -> &'static str {
    match role {
        Role::Model => "model",
        Role::Mmproj => "mmproj",
        Role::Draft => "draft",
    }
}

/// The child's body (`pai-manager adopt-cache <models_dir> <repo_dir>`,
/// hidden): plans the repository folder and executes the plan as the instance
/// account, then prints the repo, its commit and the placed files as one JSON
/// line on stdout. Answers the exit code: 0 after the report line, 1 after a
/// refusal (the line carries nothing then).
#[cfg(unix)]
pub fn run_adopt_cache(models_dir: &Path, repo_dir: &Path) -> i32 {
    let plan = match plan_repo(models_dir, repo_dir) {
        Ok(plan) => plan,
        Err(_) => return 1,
    };
    if execute(&plan).is_err() {
        return 1;
    }
    let report = serde_json::json!({
        "repo": plan.repo,
        "commit": plan.commit,
        "placed": plan.placed.iter().map(|p| {
            serde_json::json!([role_name(p.role), p.name, p.target.display().to_string()])
        }).collect::<Vec<_>>(),
    });
    println!("{}", serde_json::to_string(&report).unwrap_or_default());
    0
}

#[cfg(test)]
#[path = "adopt_tests.rs"]
mod tests;
