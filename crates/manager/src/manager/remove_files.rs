//! CM3b (ARCHITECTURE.md "An instance serves only its own model profiles",
//! decision 8): the files a model profile links and the delete that takes them
//! with it. [`Manager::linked_files`] answers each file the section names with
//! its role, size, the other profiles that link it and whether the manager may
//! delete it; [`Manager::delete_model_profile_with_files`] removes the picked
//! files of the asked roles, the folders they leave empty below the four
//! subfolders and their origin rows, after the refusals: an unknown id
//! (`no-model-profile-named`), an instance profile listing it
//! (`model-profile-assigned`) and, unless `even_if_shared`, a file another
//! profile still links (`model-profile-file-shared`). The files go through a
//! child running as the instance account ([`RemoveSpawner`], CM3's privilege
//! drop: root never deletes in a folder others can write), so a failed file is
//! reported and does not bring the section back. A file outside the models
//! folder's four subfolders is kept and named back (`outside`).
//!
//! On Windows the delete runs in the manager's own process, as LocalSystem, in
//! a folder every instance account can modify ([`HandleRemover`],
//! ARCHITECTURE.md CM9w): each file and emptied folder is checked and deleted
//! on one handle, so a swapped junction cannot send the delete elsewhere.

use crate::manager::service::{
    self, Action, AsRequester, Authority, Manager, ManagerError, Requester, Resolver,
    ServiceControl,
};
use pai_core::checks::Refusal;
use pai_core::linked_files::{self as files, Outcome, Role};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// One file a profile's section names, with the verdict of the delete: whether
/// it sits below one of the models folder's four subfolders and may be removed
/// (`deletable`), or is kept wherever it sits.
#[derive(Debug)]
pub struct LinkedRow {
    /// The file as [`files::linked_files`] reports it.
    pub file: files::LinkedFile,
    /// Whether the delete may take it: a file outside the four subfolders is
    /// never removed (decision 8, the rule stricter than `pai`'s).
    pub deletable: bool,
}

/// What one [`Manager::delete_model_profile_with_files`] did.
#[derive(Debug)]
pub struct Deleted {
    /// The child's report: every file it was asked for, removed or failed.
    pub outcome: Outcome,
    /// The names of the files the profile linked outside the four subfolders:
    /// kept on disk, with their origin rows.
    pub outside: Vec<String>,
    /// The paths of the files a Strata model profile names, kept on disk: the
    /// delete never removes them and never refuses for them (S8d8, decision 12).
    pub kept: Vec<String>,
}

/// What a delete takes of a section's files: the paths inside the models folder
/// to remove and the names of the ones outside, kept.
struct Selection {
    remove: Vec<PathBuf>,
    outside: Vec<String>,
}

/// The seam of the removal child. The production implementation spawns the
/// hidden `remove-files` subcommand as the instance account on Linux and is the
/// in-process [`HandleRemover`] on Windows; a test implements it in-process (as CM3 fakes [`super::download::DownloadChild`]).
pub trait RemoveChild: Send + Sync {
    /// Removes every file named, then the folders they left empty below the
    /// subfolders, and answers what it removed, failed on and emptied. The
    /// error is the child's message: a delete past its section answers every
    /// file it asked for failed with it (CM3b review D3).
    fn run(&self, models_dir: &Path, files: &[PathBuf]) -> Result<Outcome, String>;
}

/// The three operations the Windows delete makes on a file or an emptied
/// folder, each on the handle `open` answered (ARCHITECTURE.md CM9w).
pub trait Handles: Send + Sync {
    type Handle;
    /// Opens `path` for deletion, `dir` for an emptied folder.
    fn open(&self, path: &Path, dir: bool) -> std::io::Result<Self::Handle>;
    /// Whether the opened object is of the kind asked and sits at `path`.
    fn is_at(&self, handle: &Self::Handle, path: &Path) -> bool;
    /// Whether the services themselves may delete the opened object (NS6w).
    fn services_may_delete(&self, handle: &Self::Handle) -> std::io::Result<bool>;
    /// Marks the opened object deleted and closes it.
    fn mark_deleted(&self, handle: Self::Handle) -> std::io::Result<()>;
}

/// The removal child that runs in process over [`Handles`]: one open per file
/// or folder, the checks and the delete on that handle. It applies no path
/// filter of its own: the delete's `contained` runs before it.
pub struct HandleRemover<H>(pub H);

impl<H: Handles> HandleRemover<H> {
    /// Deletes the object at `path` on the handle it checked; the error is the
    /// message reported for the path.
    fn remove(&self, path: &Path, dir: bool) -> Result<(), String> {
        let handle = self.0.open(path, dir).map_err(|e| e.to_string())?;
        if !self.0.is_at(&handle, path) {
            return Err(crate::strings::fill(
                "remove-job-failed",
                &[&path.display().to_string()],
            ));
        }
        // Rights that cannot be computed are a no.
        if !matches!(self.0.services_may_delete(&handle), Ok(true)) {
            return Err(crate::strings::fill(
                "remove-not-services-delete",
                &[&path.display().to_string()],
            ));
        }
        self.0.mark_deleted(handle).map_err(|e| e.to_string())
    }
}

impl<H: Handles> RemoveChild for HandleRemover<H> {
    fn run(&self, models_dir: &Path, files: &[PathBuf]) -> Result<Outcome, String> {
        let mut out = Outcome::default();
        for file in files {
            // Only reported: the delete itself never goes by the path again.
            let size = std::fs::symlink_metadata(file).map_or(0, |m| m.len());
            match self.remove(file, false) {
                Ok(()) => out.removed.push((file.clone(), size)),
                Err(message) => out.failed.push((file.clone(), message)),
            }
        }
        // After every file, as the Linux child: shards share one folder.
        let models_dir = models_dir.display().to_string();
        for (file, _) in &out.removed {
            for dir in files::folders_to_prune(file, &models_dir) {
                if !files::is_plain_empty_dir(&dir) || self.remove(&dir, true).is_err() {
                    break;
                }
                out.dirs_removed.push(dir);
            }
        }
        Ok(out)
    }
}

/// Whether the final path of an opened handle (`GetFinalPathNameByHandleW`, DOS
/// name) is the path asked, whole, from the drive letter: ASCII case, `/` or `\`
/// and the `\\?\` prefix aside. Anything but a drive path, a `..` or a `:` past
/// the drive letter (a stream) is refused.
pub fn same_final(asked: &str, final_path: &str) -> bool {
    let asked = asked.replace('/', "\\");
    let final_path = final_path.strip_prefix(r"\\?\").unwrap_or(final_path);
    let drive = asked
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphabetic)
        && asked.get(1..3) == Some(":\\");
    drive
        && !asked[2..].contains(':')
        && !asked.split('\\').any(|part| part == "..")
        && asked.eq_ignore_ascii_case(final_path)
}

impl<S: ServiceControl, A: Authority, R: Resolver> Manager<S, A, R> {
    /// This manager running its file removals with `child`, in place of the
    /// none it starts with. The daemon wires [`RemoveSpawner`] on Linux and
    /// [`HandleRemover`] on Windows; a test wires its fake.
    pub fn with_remove_child(mut self, child: impl RemoveChild + 'static) -> Self {
        self.remove_child = Some(Arc::new(child));
        self
    }

    /// `LinkedFilesAs` (CM3b): every file `profile`'s section links, with its
    /// role, size, the other profiles that link it and whether the delete may
    /// take it. An id the pool does not name is refused `no-model-profile-named`.
    pub fn linked_files<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
    ) -> Result<Vec<LinkedRow>, ManagerError> {
        let who = who.as_requester();
        self.authorize_as(&who, Action::Configure)?;
        self.linked_rows(profile)
    }

    /// The body of [`Manager::linked_files`].
    fn linked_rows(&self, profile: &str) -> Result<Vec<LinkedRow>, ManagerError> {
        // A Strata profile's files are the prepare job's: no llama.cpp section links them (S7m4).
        if pai_core::engine::model_profile_engine(profile)
            .map_err(|e| ManagerError::Io(e.kind()))?
            == pai_core::engine::Engine::Strata
        {
            return Ok(Vec::new());
        }
        let dir = crate::paths::engine_config_dir();
        let sections =
            named_sections(&std::fs::read_to_string(dir.join("models.ini")).unwrap_or_default());
        let Some(target) = sections.iter().find(|s| s.id.eq_ignore_ascii_case(profile)) else {
            return Err(service::one_value_refusal(
                "no-model-profile-named",
                profile,
            ));
        };
        let models_dir = PathBuf::from(self.models_dir());
        Ok(files::linked_files(target, &sections)
            .into_iter()
            .map(|file| {
                // CM3b review D1: every shard of the entry must be contained,
                // not only the path the profile names.
                let deletable = file.files.iter().all(|shard| contained(shard, &models_dir));
                LinkedRow { file, deletable }
            })
            .collect())
    }

    /// `DeleteModelProfileWithFilesAs` (CM3b): the delete of a model profile
    /// with its files. The refusals come first and remove nothing: an unknown
    /// id (`no-model-profile-named`), an instance profile listing it
    /// (`model-profile-assigned`), then, unless `even_if_shared`, a file of an
    /// asked role another profile still links (`model-profile-file-shared`, the
    /// file's name; the whole delete refuses). Past them the section goes out
    /// through [`Manager::delete_model_profile`] and its lock, then the child
    /// removes the files inside the models folder as the instance account and
    /// the empty folders behind them, and each removed file's origin row goes
    /// with it. A file the child could not remove is reported back and does not
    /// restore the section; a file outside the folder is kept and named in
    /// [`Deleted::outside`]. On Windows the child is [`HandleRemover`], running
    /// as the manager.
    pub fn delete_model_profile_with_files<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        roles: &[Role],
        even_if_shared: bool,
    ) -> Result<Deleted, ManagerError> {
        let who = who.as_requester();
        self.authorize_as(&who, Action::Configure)?;
        let answer = self.delete_with_files(&who, profile, roles, even_if_shared);
        self.record_action(
            "delete_model_profile_with_files",
            profile,
            Some(&who),
            &answer,
        );
        answer
    }

    /// The body of [`Manager::delete_model_profile_with_files`].
    fn delete_with_files(
        &self,
        who: &Requester,
        profile: &str,
        roles: &[Role],
        even_if_shared: bool,
    ) -> Result<Deleted, ManagerError> {
        // A Strata profile's files are the prepare job's, shared by its profiles: they are not
        // removed with one (ARCHITECTURE.md, "Strata as the second engine", (8) decision 5).
        if pai_core::engine::model_profile_engine(profile)
            .map_err(|e| ManagerError::Io(e.kind()))?
            == pai_core::engine::Engine::Strata
        {
            return Err(ManagerError::Invalid(Refusal {
                key: "strata-delete-files",
                values: vec![profile.to_string()],
            }));
        }
        let dir = crate::paths::engine_config_dir();
        // The pool's text is what every refusal judges, so it is read first:
        // one that cannot be read (a directory in its place) fails the delete
        // before anything runs. A file the install has none of reads as none,
        // as the plain delete reads it.
        let text = match std::fs::read_to_string(dir.join("models.ini")) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(ManagerError::Io(e.kind())),
        };
        if pai_core::ini::text::section_text(&text, profile).is_none() {
            return Err(service::one_value_refusal(
                "no-model-profile-named",
                profile,
            ));
        }
        let pool = self.pool_text()?;
        let holders = service::shadow_holders(&pool, profile);
        if !holders.is_empty() {
            return Err(ManagerError::Invalid(Refusal {
                key: "model-profile-assigned",
                values: vec![
                    service::model_label(
                        &service::models_view(pai_core::engine::Engine::LlamaCpp, &text),
                        profile,
                    ),
                    holders.join(", "),
                ],
            }));
        }
        let sections = named_sections(&text);
        let Some(target) = sections.iter().find(|s| s.id.eq_ignore_ascii_case(profile)) else {
            return Err(service::one_value_refusal(
                "no-model-profile-named",
                profile,
            ));
        };
        let linked = files::linked_files(target, &sections);
        if !even_if_shared {
            if let Some(name) = shared_file(&linked, roles) {
                return Err(ManagerError::Invalid(Refusal {
                    key: "model-profile-file-shared",
                    values: shared_refusal_values(name, shared_others(&linked, roles)),
                }));
            }
        }
        // S8d8: the Strata pool is read before anything goes, so an unreadable pool refuses here.
        let strata = strata_named()?;
        let models_dir = PathBuf::from(self.models_dir());
        let mut picked = select(&linked, roles, &models_dir);
        // S8d8 (decision 12): judged shard by shard; a shard a Strata profile names is kept, and an
        // entry all of whose shards are named is no outside file either.
        let mut kept = Vec::new();
        for lf in linked.iter().filter(|lf| roles.contains(&lf.role)) {
            let named: Vec<&PathBuf> = lf
                .files
                .iter()
                .filter(|file| strata.contains(&canonical(file)))
                .collect();
            if named.is_empty() {
                continue;
            }
            kept.extend(named.iter().map(|file| file.display().to_string()));
            picked.remove.retain(|file| !named.contains(&file));
            if named.len() == lf.files.len() && !contained(&lf.path, &models_dir) {
                picked.outside.retain(|name| *name != lf.name());
            }
        }
        if !picked.remove.is_empty() {
            // The child is looked up before the section goes (CM3 D2): a
            // refused delete leaves the profile where it was.
            let child = self.remove_child.clone().ok_or_else(|| {
                ManagerError::Invalid(Refusal {
                    key: "remove-child-not-wired",
                    values: Vec::new(),
                })
            })?;
            // The section goes out through the existing delete path and its
            // lock, then the files go with it: a file the child fails is
            // reported back and does not bring the section back.
            self.delete_model_profile(who, profile)?;
            // CM3b review D3: the section is gone by now, so a child that
            // fails as a whole is no refusal: every file the delete asked for
            // is reported failed with the child's message.
            let outcome = match child.run(&models_dir, &picked.remove) {
                Ok(outcome) => outcome,
                Err(message) => Outcome {
                    failed: picked
                        .remove
                        .iter()
                        .map(|file| (file.clone(), message.clone()))
                        .collect(),
                    ..Outcome::default()
                },
            };
            for (file, _) in &outcome.removed {
                // CM3b review S1: only a file the delete asked for loses its
                // origin row; a reported removal of any other path keeps its
                // row.
                if picked.remove.contains(file) {
                    drop_origin_row(&dir, &models_dir, file);
                }
            }
            return Ok(Deleted {
                outcome,
                outside: picked.outside,
                kept,
            });
        }
        // No file of an asked role to remove: the section goes and every file
        // stays.
        self.delete_model_profile(who, profile)?;
        Ok(Deleted {
            outcome: Outcome::default(),
            outside: picked.outside,
            kept,
        })
    }
}

/// The canonical paths of every file Strata's model pool names under a file key (S8d8). A pool
/// that cannot be read is the read's error: the delete refuses before anything goes, since the
/// manager cannot tell which files Strata names (fail closed). A pool the install has none of
/// names nothing.
fn strata_named() -> Result<Vec<PathBuf>, ManagerError> {
    let pool =
        crate::paths::engine_config_dir_of(pai_core::engine::Engine::Strata).join("models.ini");
    let text = match std::fs::read_to_string(&pool) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(ManagerError::Io(e.kind())),
    };
    Ok(pai_core::ini::parse_sections(&text)
        .iter()
        .flat_map(|section| {
            pai_core::strata_cfg::FILE_KEYS
                .iter()
                .filter_map(move |key| section.keys.get(*key))
        })
        .map(|value| canonical(Path::new(value)))
        .collect())
}

/// `path` resolved as far as the disk knows it, so a spelling with `..` or a link names the same
/// file; a path not on disk is compared as written.
fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The first file of an asked role another profile still links, its name for
/// the refusal's value; `None` when none is shared.
fn shared_file(listed: &[files::LinkedFile], roles: &[Role]) -> Option<String> {
    listed
        .iter()
        .find(|lf| roles.contains(&lf.role) && lf.in_use())
        .map(files::LinkedFile::name)
}

/// The refusal's values: the file, then one value per other profile, never joined
/// (a profile name may hold `", "`).
fn shared_refusal_values(name: String, others: Vec<String>) -> Vec<String> {
    std::iter::once(name).chain(others).collect()
}

/// The sections of llama.cpp's pool `form` as the readers see them, so the other users of a
/// file carry the names the record holds.
fn named_sections(form: &str) -> Vec<pai_core::ini::Section> {
    pai_core::ini::parse_sections(&service::models_view(
        pai_core::engine::Engine::LlamaCpp,
        form,
    ))
}

/// The other profiles linking the file [`shared_file`] names, by their display
/// names (`used_by`), sorted: the refusal's second value. Empty when none is shared.
fn shared_others(listed: &[files::LinkedFile], roles: &[Role]) -> Vec<String> {
    let mut others = listed
        .iter()
        .find(|lf| roles.contains(&lf.role) && lf.in_use())
        .map(|lf| lf.used_by.clone())
        .unwrap_or_default();
    others.sort_unstable();
    others
}

/// What the delete takes of a section's files: every shard of an asked entry
/// that sits below one of the four subfolders, and the names of the asked ones
/// outside them, kept (decision 8).
fn select(listed: &[files::LinkedFile], roles: &[Role], models_dir: &Path) -> Selection {
    let mut out = Selection {
        remove: Vec::new(),
        outside: Vec::new(),
    };
    for lf in listed.iter().filter(|lf| roles.contains(&lf.role)) {
        if contained(&lf.path, models_dir) {
            out.remove.extend(lf.files.iter().cloned());
        } else {
            out.outside.push(lf.name());
        }
    }
    out
}

/// Whether `path` sits below one of the models folder's four subfolders: a
/// relative path of plain components, at least two deep, under `models`,
/// `mmprojs`, `mtps` or `dflashs` (the subfolder itself is no file of a
/// profile); every folder above the file is a real directory of the models
/// folder, so a file reached through a linked parent is not contained (CM3b
/// review D1); and, when it exists on disk, a real file (a link is never
/// removed, whatever it points to). A path not on disk yet passes the lexical
/// half: the child only removes what it finds there.
fn contained(path: &Path, models_dir: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(models_dir) else {
        return false;
    };
    let mut comps = rel.components();
    let Some(Component::Normal(sub)) = comps.next() else {
        return false;
    };
    let name = sub.to_string_lossy().into_owned();
    if !super::download::placed_subfolders()
        .iter()
        .any(|s| *s == name)
    {
        return false;
    }
    let rest: Vec<_> = comps.collect();
    if rest.is_empty() {
        return false;
    }
    let mut walked = models_dir.to_path_buf();
    walked.push(sub);
    for (i, comp) in rest.iter().enumerate() {
        // A `..` anywhere, a link component or an empty one refuses: the walk
        // below the subfolder is lexical and component by component.
        if !matches!(comp, Component::Normal(_)) {
            return false;
        }
        walked.push(comp.as_os_str());
        if i + 1 == rest.len() {
            break; // the file itself: checked below with its own metadata
        }
        // CM3b review D1: a folder above the file is a real directory of the
        // models folder; a parent that is a link, or anything else but a
        // directory, refuses however the file below it looks. A folder not on
        // disk yet passes: the child only removes what it finds there.
        match std::fs::symlink_metadata(&walked) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return false,
            // Gone from disk: the lexical verdict stands. Any other failure of
            // the check is no containment.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return false,
        }
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) => meta.is_file(),
        // Gone from disk: the lexical verdict stands. Any other failure of
        // the check is no containment.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(_) => false,
    }
}

/// The origin row of a removed file goes with it: the section keyed by the
/// path relative to the models folder (`/`-separated) in `model-origins.ini`.
/// A name that cannot go into an INI is no row's name: nothing is touched. The
/// row is best effort: the file is gone either way, and a failure here does not
/// un-remove it.
fn drop_origin_row(config_dir: &Path, models_dir: &Path, file: &Path) {
    let name = super::download::relative_to(file, models_dir);
    if !super::download::writable_result_text(&name) {
        return;
    }
    let _ =
        pai_core::ini::delete_section(&config_dir.join(super::download::MODEL_ORIGINS_FILE), &name);
}

// ── The removal child: `pai-manager remove-files` (unix) ─────────────────────

/// The bound of the child's exit once it has answered: past it the child is
/// killed rather than waited on forever, as the download job's is.
#[cfg(target_os = "linux")]
const JOB_EXIT_BOUND: std::time::Duration = std::time::Duration::from_secs(30);

/// The production child: `exe remove-files <models_dir> <file>...` run as the
/// instance account with CM3's privilege drop, the environment cleared. One
/// report line comes back on its stdout.
#[cfg(target_os = "linux")]
pub struct RemoveSpawner {
    exe: PathBuf,
    account: String,
}

#[cfg(target_os = "linux")]
impl RemoveSpawner {
    /// A spawner that runs `exe` as `account`.
    pub fn new(exe: impl Into<PathBuf>, account: &str) -> Self {
        Self {
            exe: exe.into(),
            account: account.to_string(),
        }
    }
}

#[cfg(target_os = "linux")]
impl RemoveChild for RemoveSpawner {
    fn run(&self, models_dir: &Path, files: &[PathBuf]) -> Result<Outcome, String> {
        use nix::unistd::{getgrouplist, setgid, setgroups, setuid, Gid, Group, User};
        use std::ffi::CString;
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};

        // Everything the child needs is resolved here, before the spawn: the
        // closure below makes system calls only. A root account is never run
        // (DW2 review S1): the delete must not remove in a folder others can
        // write as root, or a planted link turns its unlink into one anywhere.
        let unusable = || crate::strings::t("remove-account-unusable");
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
        cmd.arg("remove-files")
            .arg(models_dir)
            .args(files)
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
        let mut child = cmd
            .spawn()
            .map_err(|e| crate::strings::fill("remove-job-not-started", &[&e.to_string()]))?;

        // The report line, through a channel so the bound below is polled
        // while the pipe is quiet.
        let (tx, rx) = std::sync::mpsc::channel();
        if let Some(out) = child.stdout.take() {
            std::thread::spawn(move || {
                use std::io::Read;
                // CM3b review S1: the reply is read with a bound, so a child
                // that never ends its line cannot fill the memory; the
                // truncated text then fails to parse and the job ends
                // without its result.
                let mut limited = out.take(super::download::REPORT_CAP);
                let mut text = String::new();
                let _ = limited.read_to_string(&mut text);
                let _ = tx.send(text);
            });
        }
        let line = match rx.recv_timeout(JOB_EXIT_BOUND) {
            Ok(line) => line,
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(crate::strings::t("remove-job-no-result"));
            }
        };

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

        parse_report(&line).ok_or_else(|| crate::strings::t("remove-job-no-result"))
    }
}

/// The child's one report line as an [`Outcome`]: `None` for anything else (an
/// empty line, a line that is not the report's JSON).
#[cfg(target_os = "linux")]
fn parse_report(line: &str) -> Option<Outcome> {
    use serde_json::Value;
    let value: Value = serde_json::from_str(line.trim()).ok()?;
    let obj = value.as_object()?;
    let rows = |key: &str| {
        obj.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut out = Outcome::default();
    for row in rows("removed") {
        let path = row.get(0).and_then(Value::as_str)?;
        let size = row.get(1).and_then(Value::as_u64).unwrap_or(0);
        out.removed.push((PathBuf::from(path), size));
    }
    for row in rows("failed") {
        let path = row.get(0).and_then(Value::as_str)?;
        let error = row.get(1).and_then(Value::as_str).unwrap_or_default();
        out.failed.push((PathBuf::from(path), error.to_string()));
    }
    for dir in rows("dirs_removed") {
        if let Some(dir) = dir.as_str() {
            out.dirs_removed.push(PathBuf::from(dir));
        }
    }
    Some(out)
}

/// The child's body (`pai-manager remove-files <models_dir> <file>...`,
/// hidden): removes every file named, then the folders they left empty below
/// the subfolders (`pai_core::linked_files::remove_empty_dirs`), and prints one
/// JSON report line on stdout. Runs as the instance account, so a file it may
/// not touch fails here and is reported, never silently kept. Answers the exit
/// code: 0 after the report line.
#[cfg(unix)]
pub fn run_remove_files(models_dir: &Path, files: &[PathBuf]) -> i32 {
    let mut removed = Vec::new();
    let mut failed = Vec::new();
    for file in files {
        // CM3b review D2: the child re-checks every path against the models
        // folder before removing it: a file outside the four subfolders, or
        // reached through a linked parent, is reported failed, never removed.
        if !contained(file, models_dir) {
            failed.push((
                file.clone(),
                crate::strings::fill("remove-job-failed", &[&file.display().to_string()]),
            ));
            continue;
        }
        let size = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
        match std::fs::remove_file(file) {
            Ok(()) => removed.push((file.clone(), size)),
            Err(e) => failed.push((file.clone(), e.to_string())),
        }
    }
    // After every file: two shards share one folder, and the folder is empty
    // only once both are gone.
    let mut dirs_removed = Vec::new();
    for (file, _) in &removed {
        for dir in files::remove_empty_dirs(file, &models_dir.display().to_string()) {
            if !dirs_removed.contains(&dir) {
                dirs_removed.push(dir);
            }
        }
    }
    let report = serde_json::json!({
        "removed": removed.iter().map(|(file, size)| {
            serde_json::json!([file.display().to_string(), size])
        }).collect::<Vec<_>>(),
        "failed": failed.iter().map(|(file, error)| {
            serde_json::json!([file.display().to_string(), error])
        }).collect::<Vec<_>>(),
        "dirs_removed": dirs_removed.iter().map(|dir| dir.display().to_string()).collect::<Vec<_>>(),
    });
    println!("{}", serde_json::to_string(&report).unwrap_or_default());
    0
}

#[cfg(test)]
#[path = "remove_files_tests.rs"]
mod tests;
