//! The download a model profile's files come from: the llama-server router
//! child that fetches them, the staging tree they land in, the move into the
//! ModelsDir subfolders and the resume a partial allows. Moved here from
//! `pai-app`'s `hf.rs` by CM2 (ARCHITECTURE.md "An instance serves only its own
//! model profiles", decision 2), so the manager can run the same job as the
//! instance account; `pai-app` re-exports these names and `pai model-profile
//! download` keeps working unchanged. What stays in `pai-app`: the search, the
//! progress lines and the model profile a download becomes
//! (`derive_model_profile`).
//!
//! ## The transfer: llama-server's router download child
//!
//! The bytes are fetched by `llama-server` itself, started the way its own
//! router starts a model download (`tools/server/server-models.cpp`): the env
//! var `LLAMA_SERVER_ROUTER_PORT` (its presence alone makes the process a
//! child, `server_child::is_child`), `LLAMA_SERVER_CHILD_ROLE=download`,
//! `LLAMA_ARG_HF_REPO` and `LLAMA_ARG_HF_FILE`. No model is loaded and no port
//! is opened in that mode (`server.cpp` returns from `child.run_download`).
//! Why not `llama download`: it draws progress only on a TTY, so a piped child
//! is silent for gigabytes, and its only cancel is a kill. The router protocol
//! gives both:
//!
//! - STDOUT carries only protocol lines (the child dups its stdout aside and
//!   points fd 1 at stderr, `server_reserve_stdout`), each
//!   `cmd_child_to_router:state:` + `{"state":"<state>","payload":{...}}`: the
//!   engine reports `loading` (its stages) before the download, and a state
//!   this module does not know is read past as progress; `downloading` carries
//!   `{"url","downloaded","total"}` per file in flight (files of one plan run in
//!   parallel threads, so progress is tracked per url, at most every 100 ms),
//!   then `{"result":"download_finished"|"download_failed"}` (the reason is on
//!   stderr).
//! - The child then WAITS for `cmd_router_to_child:exit` on stdin, and this
//!   module sends it only AFTER the result line. During the transfer the same
//!   line would be the router's cooperative cancel, and that is exactly what a
//!   cancel here must NOT use: once `is_cancelled()` turns true, upstream's
//!   `common_download_file_single_online` DELETES the `.downloadInProgress`
//!   partial (`common/download.cpp`, after `on_done`), so a cancelled 15 GB
//!   transfer would restart from zero. A cancel closes the child's stdin
//!   instead: EOF makes its monitor thread `exit(1)` on the spot, with no
//!   cleanup, and the partial survives for a range-request resume (`cancel_stop`,
//!   pinned by a test). A kill follows if the child is still alive 10 s later.
//!
//! It is the router's INTERNAL protocol, pinned by two string constants in
//! `server-models.cpp` (`CMD_CHILD_TO_ROUTER_STATE`, `CMD_ROUTER_TO_CHILD_EXIT`,
//! mirrored as `CHILD_STATE_PREFIX` / `CHILD_EXIT_CMD`): re-check both on every
//! llama.cpp bump. A change must fail loudly, never as a silent success: a
//! prefixed line that does not parse, an unknown download result, and a child
//! that exits without a result line are all `HfError::Protocol` carrying the
//! child's stderr tail. And `download_finished` is not trusted on its own:
//! `run_download` only catches EXCEPTIONS, while a 401/404 during the plan is
//! logged and swallowed into an EMPTY plan, which then "finishes" having fetched
//! nothing. So every expected file must be found on disk afterwards, or the
//! stderr tail is classified into an error.
//!
//! ## Where the files go: staged, then moved into the existing subfolders
//!
//! The ModelsDir layout does not change: the model (and its shards) lands in
//! `models\`, the mmproj in `mmprojs\`, an MTP head in `mtps\`, a DFlash or
//! DSpark drafter in `dflashs\` (`Category::subdir`), each under
//! `<org>\<repo>` (`models\unsloth\Qwen3-8B-GGUF\Qwen3-8B-Q4_K_M.gguf`). The
//! org is part of it on purpose: `Qwen/` and `unsloth/` both publish a
//! `Qwen3-8B-GGUF` with a `Qwen3-8B-Q4_K_M.gguf`, and with the repo name alone
//! one org's file (at an equal size) would be taken as the other's, already
//! downloaded. The per-repo directory also keeps two repos' projectors apart;
//! the scans are recursive, so the pickers see the files unchanged.
//!
//! The model and its drafters keep their Hugging Face file names. The mmproj
//! does not: on Hugging Face it is usually generic (`mmproj-F16.gguf`, which
//! Unsloth names every projector; `mmproj-model-f16.gguf`), and the mmproj
//! picker shows file names, so it would say nothing about which model it
//! serves. It is named after the model instead (`mmproj_target_name`): the
//! model's first shard's name without `.gguf`, its shard suffix and its quant
//! tag (`UD-` included), then `-mmproj`, then the projector's own quant tag
//! when its HF name carries one: `Qwen3-VL-8B-Instruct-Q4_K_M.gguf` +
//! `mmproj-F16.gguf` lands as `Qwen3-VL-8B-Instruct-mmproj-F16.gguf`. With the
//! quant cut off, every quant of one repo maps a shared projector to the SAME
//! name, so the second quant's download finds it in place (the same-size rule
//! below) instead of storing a copy per quant. Drafters (MTP, DFlash, DSpark)
//! are left alone: they are models in their own right, published under names
//! of their own that the drafter picker shows as they are. Everything
//! downstream (the model profile's `mmproj` key, the status line, the delete
//! rules' linked files, the skip/conflict rule) reads the placement's
//! target, so it sees the new name.
//!
//! llama.cpp's downloader needs its own cache layout to download and resume
//! (`models--<org>--<repo>\blobs\<oid>` + `.downloadInProgress`, a
//! `snapshots\<commit>\<path>` entry made by `hf_cache::finalize_file`), so the
//! child's `LLAMA_CACHE` is a STAGING directory, `<ModelsDir>\.hf-staging`
//! (`STAGING_DIR`; `pai`'s folder, a job of another caller stages under its own,
//! ARCHITECTURE.md decision 2): inside ModelsDir so the final move is a rename
//! on the same volume, not a multi-GB copy, and dot-prefixed outside the scanned
//! subfolders, so a half-finished download is invisible to the pickers. Once a
//! group's child reports success, each file's REAL data is moved: the snapshot
//! entry is a symlink into `blobs\` when the OS allowed one (Linux; Windows with
//! developer mode), and moving the link would leave a dangling pointer once the
//! staging is removed, so a link is resolved to its blob and the blob is moved;
//! without symlinks `finalize_file` already moved the blob into the snapshot,
//! and that file is moved. A rename that fails (ModelsDir's subfolder being a
//! junction onto another volume) falls back to a copy into `<target>.partial`,
//! renamed into place once complete and removed on failure, so no truncated
//! file is ever left at a target (a retry would refuse it as a conflict). When every file
//! is in place the repo's staging tree is removed, and the staging directory
//! too once empty. A failed or cancelled download KEEPS its staging tree: the
//! `.downloadInProgress` partial is exactly what llama.cpp resumes from with a
//! range request on the next attempt (for a cancel, only because it stops the
//! child by EOF, see above; a transfer that failed on its own after its
//! retries also keeps its partial, since upstream deletes it only when
//! cancelled). `has_partial` answers "is there something to resume" for ONE
//! job: a `.downloadInProgress` blob of one of its own files (by oid), not the
//! mere presence of the repo folder, which the child creates (`refs\main`) the
//! moment it starts. A partial of a DIFFERENT quant of the same repo does not
//! count: the button would promise a resume of bytes this job never reads.
//!
//! Path length (Windows): the downloader opens its partial with a plain
//! `std::ofstream`, which is held to MAX_PATH (260), and the staging path is
//! long by construction (`.hf-staging\models--<org>--<repo>\blobs\` + a
//! 64-hex oid + `.downloadInProgress`, ~150 characters before ModelsDir). A
//! ModelsDir deeper than about 100 characters fails there with "error opening
//! local file for writing", reported as such (`classify_failure`), not as the
//! network error its `status code: -1` resembles.
//!
//! A file already at its target is never overwritten: with the size the HF
//! listing reports it is taken as already downloaded (no transfer, the file is
//! used as is: a repeat of the same download, or the same projector shared by
//! two quants of one repo), with any other size the download is refused before
//! anything starts (`HfError::TargetConflict`), naming the file.
//!
//! ## Secrets
//!
//! The token reaches curl through core's stdin config and the download child
//! through `HF_TOKEN` in its environment, never an argv, and every stderr line
//! kept for an error message passes through `redact` first. Nothing here
//! writes it to a model profile or a log.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::hf::{
    redact, safe_repo_path, split_info, valid_repo_id, Candidate, HfError, Listing, RepoFile,
    Sidecar, Token,
};
use crate::strings;

/// The ModelsDir subfolder each file kind lives in: the same four names
/// `pai-app`'s `model_scan::Category` holds for the folder scans (core reads
/// no folders, so it keeps its own copy). The download puts its files there
/// (`placements`) and the delete rules prune below there (`linked_files`).
#[derive(Copy, Clone, Debug)]
pub enum Category {
    Model,
    Mmproj,
    /// Draft / Multi-Token Prediction head GGUFs (scanned from `mtps\`).
    Mtp,
    /// DFlash block-diffusion drafter GGUFs (scanned from `dflashs\`).
    Dflash,
}

impl Category {
    pub fn subdir(self) -> &'static str {
        match self {
            Category::Model => "models",
            Category::Mmproj => "mmprojs",
            Category::Mtp => "mtps",
            Category::Dflash => "dflashs",
        }
    }
}

/// The ModelsDir subfolder a sidecar lands in: DSpark shares `dflashs` with
/// DFlash, as the Assets picker expects.
fn sidecar_subdir(sidecar: Sidecar) -> &'static str {
    match sidecar {
        Sidecar::Mtp => Category::Mtp.subdir(),
        Sidecar::Dflash | Sidecar::Dspark => Category::Dflash.subdir(),
    }
}

/// `CMD_CHILD_TO_ROUTER_STATE` in llama.cpp's `tools/server/server-models.cpp`:
/// the prefix of every protocol line a router child prints. Re-check on a bump.
pub const CHILD_STATE_PREFIX: &str = "cmd_child_to_router:state:";
/// `CMD_ROUTER_TO_CHILD_EXIT` in the same file: the line that ends a child,
/// and cancels a download in flight. Re-check on a bump.
pub const CHILD_EXIT_CMD: &str = "cmd_router_to_child:exit";
/// The staging cache under ModelsDir (see the module header).
pub const STAGING_DIR: &str = ".hf-staging";
/// The staging folder of a job the manager runs, beside pai's
/// [`STAGING_DIR`]: inside ModelsDir like it, so the move is a rename, and its
/// own folder, so the manager drops a failed or cancelled job's partials
/// without touching pai's staging (the manager names it `PARTIALS_DIR`).
pub const PARTIALS_DIR: &str = ".pai-downloads";

/// The file name a downloaded mmproj gets (pure), from the model's first
/// shard's file name and the mmproj's Hugging Face file name: the model's
/// `split_info` prefix (no `.gguf`, no `-NNNNN-of-NNNNN`) with its quant tag
/// cut off (the `-`/`.` before it included, and an Unsloth `-UD` left before
/// it), then `-mmproj`, then `-<TAG>` when the mmproj's own `split_info` tag
/// is a quant, then `.gguf`. `tinygemma3-Q8_0.gguf` + `mmproj-tinygemma3.gguf`
/// is `tinygemma3-mmproj.gguf`; `Qwen3-VL-8B-Instruct-Q4_K_M.gguf` +
/// `mmproj-F16.gguf` is `Qwen3-VL-8B-Instruct-mmproj-F16.gguf`. Every quant of
/// one repo maps a shared projector to ONE name, so a second quant's download
/// finds it in place and skips it (module header). A model name whose tag
/// cut leaves nothing keeps the mmproj's own name.
fn mmproj_target_name(model_file: &str, mmproj_file: &str) -> String {
    let model = split_info(model_file);
    let mut base = model.prefix.as_str();
    if is_quant_tag(&model.tag) {
        // The tag is the prefix's tail, upper-cased: cut by length.
        let cut = base.len() - model.tag.len();
        base = base[..cut].strip_suffix(['-', '.']).unwrap_or(&base[..cut]);
        if let Some(b) = base
            .strip_suffix("-UD")
            .or_else(|| base.strip_suffix("-ud"))
        {
            base = b;
        }
    }
    if base.is_empty() {
        return mmproj_file.to_string();
    }
    let tag = split_info(mmproj_file).tag;
    if is_quant_tag(&tag) {
        format!("{base}-mmproj-{tag}.gguf")
    } else {
        format!("{base}-mmproj.gguf")
    }
}

/// Whether a `split_info` tag names a quantization (`Q4_K_M`, `IQ2_XXS`,
/// `TQ1_0`, `F16`, `BF16`, `MXFP4`, `NVFP4`, `Q4_K_XL`) rather than whatever
/// else ends a file name (`8B`, `A3B`, `TINYGEMMA3`, `INSTRUCT`): a type
/// prefix followed by a digit.
fn is_quant_tag(tag: &str) -> bool {
    ["MXFP", "NVFP", "BF", "IQ", "TQ", "Q", "F"]
        .iter()
        .find_map(|p| tag.strip_prefix(p))
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

// ── The job, its placements, progress ─────────────────────────────────────

/// What a placed file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Model,
    Mmproj,
    Draft(Sidecar),
}

/// One file of a job and the path it ends at.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub role: Role,
    pub file: RepoFile,
    pub target: PathBuf,
}

/// Everything one download needs. Build it with `DownloadJob::new`.
#[derive(Debug, Clone)]
pub struct DownloadJob {
    pub repo: String,
    /// The commit the listing saw; the staging snapshot is looked up under it
    /// when llama.cpp's own ref names no other.
    pub commit: String,
    pub project_url: String,
    pub candidate: Candidate,
    /// Fetch the candidate's mmproj (when it has one).
    pub mmproj: bool,
    pub sidecar: Option<Sidecar>,
    /// The ModelsDir the server reads (`server_cfg::models_dir`).
    pub models_dir: PathBuf,
    /// Where the job stages its partials (the module header): pai's
    /// [`STAGING_DIR`] for a job built with [`DownloadJob::new`], the manager's
    /// [`PARTIALS_DIR`] for one built with [`DownloadJob::for_server`], so the
    /// manager's discard drops a stopped job's partials and never pai's
    /// (decision 2).
    pub staging: PathBuf,
    pub token: Option<Token>,
    pub server_exe: PathBuf,
}

/// Refuse a ModelsDir the user cannot write (under the Windows manager, the
/// instance's folder for a user who is not elevated) before any child starts:
/// the folder is created when missing, then a probe file is created and
/// removed.
fn check_writable(dir: &Path, key: &str) -> Result<(), HfError> {
    let refused = || HfError::Io(strings::fill(key, &[&dir.display()]));
    std::fs::create_dir_all(dir).map_err(|_| refused())?;
    let probe = dir.join(format!(".pai-write-probe-{}", std::process::id()));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map_err(|_| refused())?;
    drop(file);
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

impl DownloadJob {
    /// A job for `listing.candidates[index]`. `mmproj` is a wish (ignored when
    /// the candidate has none, as llama.cpp ignores it); a `sidecar` the
    /// candidate lacks is an error, since the user picked it. The child is the
    /// llama-server `paths::llama_server_exe` finds.
    pub fn new(
        listing: &Listing,
        index: usize,
        mmproj: bool,
        sidecar: Option<Sidecar>,
        models_dir: PathBuf,
        token: Option<Token>,
    ) -> Result<DownloadJob, HfError> {
        let server_exe = crate::paths::llama_server_exe()
            .ok_or_else(|| HfError::MissingTool(strings::t("server-not-found-for-download")))?;
        let mut job = DownloadJob::for_server(
            listing,
            index,
            mmproj,
            sidecar,
            models_dir.clone(),
            token,
            server_exe,
        )?;
        // pai stages under its own folder; `for_server`'s jobs stage where the
        // manager discards (CM3 D5).
        job.staging = models_dir.join(STAGING_DIR);
        Ok(job)
    }

    /// `new` with the child's executable given: a caller that found it
    /// elsewhere passes that, and the tests pass a stand-in, since no test
    /// starts a child. The job stages in [`PARTIALS_DIR`], where the manager
    /// drops a stopped job's partials (CM3 D5); `new` sets pai's own folder
    /// over it.
    pub fn for_server(
        listing: &Listing,
        index: usize,
        mmproj: bool,
        sidecar: Option<Sidecar>,
        models_dir: PathBuf,
        token: Option<Token>,
        server_exe: PathBuf,
    ) -> Result<DownloadJob, HfError> {
        let candidate = listing
            .candidates
            .get(index)
            .cloned()
            .ok_or_else(|| HfError::NoMatch {
                repo: listing.repo.clone(),
                wanted: strings::fill("candidate-numbered", &[&index]),
            })?;
        if let Some(s) = sidecar {
            if candidate.sidecar(s).is_none() {
                return Err(HfError::SidecarMissing { what: s.label() });
            }
        }
        check_writable(&models_dir, "download-folder-not-writable")?;
        Ok(DownloadJob {
            repo: listing.repo.clone(),
            commit: listing.commit.clone(),
            project_url: listing.project_url.clone(),
            mmproj: mmproj && candidate.mmproj.is_some(),
            candidate,
            sidecar,
            staging: models_dir.join(PARTIALS_DIR),
            models_dir,
            token,
            server_exe,
        })
    }

    /// Where each file of the job lands (pure): `<ModelsDir>\<subfolder>\<org>\
    /// <repo>\<file name>`, the subfolder by role. The org is kept so two orgs'
    /// same-named repos never share a folder (module header). The file name is
    /// the Hugging Face one, except the mmproj's, which is named after the
    /// model (`mmproj_target_name`).
    ///
    /// The repo id and every file path are the remote's data, so they are
    /// held to `valid_repo_id` / `safe_repo_path` again here (whoever built
    /// the job), and each joined target must stay under its subfolder
    /// (`lexically_under`): `HfError::InvalidSpec` otherwise, before any file
    /// is touched.
    pub fn placements(&self) -> Result<Vec<Placement>, HfError> {
        if !valid_repo_id(&self.repo) {
            return Err(HfError::InvalidSpec(strings::fill(
                "not-a-repo-id",
                &[&self.repo],
            )));
        }
        let (org, name) = self.repo.split_once('/').unwrap_or(("", &self.repo));
        let place = |role: Role, file: &RepoFile| -> Result<Placement, HfError> {
            let sub = match role {
                Role::Model => Category::Model.subdir(),
                Role::Mmproj => Category::Mmproj.subdir(),
                Role::Draft(s) => sidecar_subdir(s),
            };
            let refused = || {
                HfError::InvalidSpec(strings::fill(
                    "refused-repo-path",
                    &[&format!("{:?}", file.path)],
                ))
            };
            if !safe_repo_path(&file.path) {
                return Err(refused());
            }
            let file_name = match role {
                Role::Mmproj => match self.candidate.shards.first() {
                    Some(model) => mmproj_target_name(model.name(), file.name()),
                    None => file.name().to_string(),
                },
                _ => file.name().to_string(),
            };
            // Derived from two checked paths, held to the same rule anyway:
            // one plain segment.
            if !safe_repo_path(&file_name) || file_name.contains('/') {
                return Err(refused());
            }
            let root = self.models_dir.join(sub);
            let target = root.join(org).join(name).join(&file_name);
            if !lexically_under(&target, &root) || target == root {
                return Err(refused());
            }
            Ok(Placement {
                role,
                target,
                file: file.clone(),
            })
        };
        let mut out: Vec<Placement> = self
            .candidate
            .shards
            .iter()
            .map(|f| place(Role::Model, f))
            .collect::<Result<_, _>>()?;
        if self.mmproj {
            if let Some(m) = &self.candidate.mmproj {
                out.push(place(Role::Mmproj, m)?);
            }
        }
        if let Some(s) = self.sidecar {
            if let Some(f) = self.candidate.sidecar(s) {
                out.push(place(Role::Draft(s), f)?);
            }
        }
        Ok(out)
    }

    /// Where the job stages its partials (its `staging` field): the folder a
    /// resume reads and, for the manager's jobs, the one it drops.
    pub fn staging_dir(&self) -> PathBuf {
        self.staging.clone()
    }

    fn staging(&self) -> PathBuf {
        self.staging.clone()
    }
}

/// A download's position, for a progress bar and a status line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// Bytes on disk so far, files already in place included.
    pub done: u64,
    /// Bytes of the whole job.
    pub total: u64,
    /// The file being fetched (its HF path), empty before the first byte.
    pub file: String,
    /// Bytes of `file` on disk so far, and its size (both 0 while `file` is
    /// empty): the per-file half of a download's progress readout.
    pub file_done: u64,
    pub file_total: u64,
    pub files_done: usize,
    pub files_total: usize,
}

/// The files of a finished download, at their final paths.
#[derive(Debug, Clone, PartialEq)]
pub struct Downloaded {
    pub repo: String,
    pub project_url: String,
    /// The model's first shard: what a model profile's `model` names.
    pub model: PathBuf,
    pub mmproj: Option<PathBuf>,
    pub draft: Option<(Sidecar, PathBuf)>,
}

/// Per-file byte counts across the children of one job (pure).
struct Tracker {
    files: Vec<(String, u64, u64)>, // (repo path, size, bytes done)
    current: String,
}

impl Tracker {
    /// `present` = the files already at their target: counted as done.
    fn new(placements: &[Placement], present: &[bool]) -> Tracker {
        Tracker {
            files: placements
                .iter()
                .zip(present)
                .map(|(p, &here)| {
                    (
                        p.file.path.clone(),
                        p.file.size,
                        if here { p.file.size } else { 0 },
                    )
                })
                .collect(),
            current: String::new(),
        }
    }

    /// Apply one child progress line. The url is llama.cpp's
    /// `<endpoint><repo>/resolve/<commit>/<path>`, so it is matched by its
    /// `/<path>` suffix, the longest path winning. Returns false for a url
    /// matching no file of the job (nothing changes).
    fn update(&mut self, url: &str, downloaded: u64, total: u64) -> bool {
        let Some(i) = self
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| url.ends_with(&format!("/{}", f.0)))
            .max_by_key(|(_, f)| f.0.len())
            .map(|(i, _)| i)
        else {
            return false;
        };
        let f = &mut self.files[i];
        if f.1 == 0 {
            f.1 = total;
        }
        f.2 = downloaded;
        self.current = f.0.clone();
        true
    }

    /// Mark one file complete (it is in place).
    fn complete(&mut self, path: &str) {
        if let Some(f) = self.files.iter_mut().find(|f| f.0 == path) {
            f.2 = f.1;
        }
    }

    fn progress(&self) -> Progress {
        let current = self
            .files
            .iter()
            .find(|f| !self.current.is_empty() && f.0 == self.current);
        Progress {
            done: self.files.iter().map(|f| f.2.min(f.1)).sum(),
            total: self.files.iter().map(|f| f.1).sum(),
            file: self.current.clone(),
            file_done: current.map_or(0, |f| f.2.min(f.1)),
            file_total: current.map_or(0, |f| f.1),
            files_done: self.files.iter().filter(|f| f.1 > 0 && f.2 >= f.1).count(),
            files_total: self.files.len(),
        }
    }
}

// ── The router child protocol ─────────────────────────────────────────────

#[derive(Debug, PartialEq)]
enum ChildEvent {
    Progress {
        url: String,
        downloaded: u64,
        total: u64,
    },
    Finished,
    Failed,
}

/// One stdout line of the download child. `Ok(None)` for a line without the
/// protocol prefix (not ours to read, kept as noise); `Err` for a prefixed line
/// this build cannot read, which is a protocol change and must stop the job.
fn parse_child_line(line: &str) -> Result<Option<ChildEvent>, String> {
    let Some(json) = line.trim_end().strip_prefix(CHILD_STATE_PREFIX) else {
        return Ok(None);
    };
    let v: Value = serde_json::from_str(json)
        .map_err(|e| strings::fill("unreadable-state-line", &[&e, &line]))?;
    let state = v.get("state").and_then(Value::as_str).unwrap_or("");
    if state != "downloading" {
        // The engine reports `loading` (its stages) before the download, and a
        // state this build does not know is progress: the job keeps reading
        // until `downloading` (or the result line).
        return Ok(None);
    }
    let payload = v.get("payload").cloned().unwrap_or(Value::Null);
    if let Some(r) = payload.get("result").and_then(Value::as_str) {
        return match r {
            "download_finished" => Ok(Some(ChildEvent::Finished)),
            "download_failed" => Ok(Some(ChildEvent::Failed)),
            other => Err(strings::fill("unknown-download-result", &[&other])),
        };
    }
    match payload.get("url").and_then(Value::as_str) {
        Some(url) if !url.is_empty() => Ok(Some(ChildEvent::Progress {
            url: url.to_string(),
            downloaded: payload
                .get("downloaded")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            total: payload.get("total").and_then(Value::as_u64).unwrap_or(0),
        })),
        _ => Err(strings::fill("state-line-no-url", &[&line])),
    }
}

/// The inherited `LLAMA_ARG_*` variables a child must NOT see, because each
/// changes what it plans to fetch (names from `set_env(...)` in llama.cpp's
/// `common/arg.cpp`; RE-CHECK them on every llama.cpp bump, a renamed one
/// silently stops being cleared):
/// - another model source: `LLAMA_ARG_MODEL`, `_MODEL_URL`, `_DOCKER_REPO`,
///   `_MODELS_PRESET`, `_MODELS_DIR`;
/// - the mmproj: `LLAMA_ARG_MMPROJ`, `_MMPROJ_URL`, `_MMPROJ_AUTO` (the last
///   could undo the `--no-mmproj` every child runs with);
/// - a drafter: `LLAMA_ARG_SPEC_TYPE` (a `draft-*` type makes the plan fetch the
///   matching sidecar, `common/arg.cpp` `common_models_handler_init`),
///   `LLAMA_ARG_SPEC_DRAFT_HF_REPO` (a whole draft repo) and
///   `LLAMA_ARG_SPEC_DRAFT_MODEL`;
/// - `LLAMA_ARG_OFFLINE`, which would turn every fetch into a cache lookup.
const CHILD_ENV_CLEARED: [&str; 12] = [
    "LLAMA_ARG_MODEL",
    "LLAMA_ARG_MODEL_URL",
    "LLAMA_ARG_DOCKER_REPO",
    "LLAMA_ARG_MODELS_PRESET",
    "LLAMA_ARG_MODELS_DIR",
    "LLAMA_ARG_MMPROJ",
    "LLAMA_ARG_MMPROJ_URL",
    "LLAMA_ARG_MMPROJ_AUTO",
    "LLAMA_ARG_SPEC_TYPE",
    "LLAMA_ARG_SPEC_DRAFT_HF_REPO",
    "LLAMA_ARG_SPEC_DRAFT_MODEL",
    "LLAMA_ARG_OFFLINE",
];

/// The child's environment, minus `CHILD_ENV_CLEARED` (an `LLAMA_ARG_MODEL`
/// from the user's shell would make it a local-model child). The token rides
/// `HF_TOKEN`, never an argv.
fn child_env(
    job: &DownloadJob,
    hf_file: &str,
) -> (Vec<(&'static str, String)>, [&'static str; 12]) {
    let mut set = vec![
        // Its presence alone makes the process a router child; no port is
        // opened in download mode, so the number is never used.
        ("LLAMA_SERVER_ROUTER_PORT", "0".to_string()),
        ("LLAMA_SERVER_CHILD_ROLE", "download".to_string()),
        ("LLAMA_ARG_HF_REPO", job.repo.clone()),
        ("LLAMA_ARG_HF_FILE", hf_file.to_string()),
        ("LLAMA_CACHE", job.staging().to_string_lossy().into_owned()),
    ];
    if let Some(t) = &job.token {
        set.push(("HF_TOKEN", t.secret().to_string()));
    }
    (set, CHILD_ENV_CLEARED)
}

/// The child's arguments: `--no-mmproj` always, because every child fetches
/// exactly ONE named file group (`LLAMA_ARG_HF_FILE`); the mmproj and the
/// drafter are groups of their own, and no `--spec-type` is passed, so no
/// sidecar is resolved behind the job's back.
const CHILD_ARGS: [&str; 1] = ["--no-mmproj"];

/// Why a child failed, read off its stderr tail (llama.cpp's own log lines:
/// `GET failed (<status>)` from the API, `failed with status code: <n>` from a
/// transfer, `error writing to file` when a write fails).
fn classify_failure(lines: &[String], had_token: bool, repo: &str) -> HfError {
    let all = lines.join("\n").to_ascii_lowercase();
    let status =
        |n: &str| all.contains(&format!("({n})")) || all.contains(&format!("status code: {n}"));
    let repo = repo.to_string();
    if status("401") {
        return if had_token {
            HfError::TokenRejected { repo }
        } else {
            HfError::NotFoundOrPrivate { repo }
        };
    }
    if status("403") {
        return HfError::Gated { repo, had_token };
    }
    if status("404") {
        return HfError::NotFoundOrPrivate { repo };
    }
    let tail = tail_text(lines);
    if all.contains("error opening local file for writing") {
        return HfError::Io(strings::fill("cannot-create-download-file", &[&tail]));
    }
    if [
        "error writing to file",
        "no space left",
        "not enough space",
        "disk full",
    ]
    .iter()
    .any(|m| all.contains(m))
    {
        return HfError::DiskFull(tail);
    }
    if [
        "httplib failed",
        "download failed:",
        "could not establish connection",
        "status code: -1",
        "connection",
    ]
    .iter()
    .any(|m| all.contains(m))
    {
        return HfError::Network(tail);
    }
    HfError::Download(tail)
}

/// The last lines of a child's stderr, for an error message.
fn tail_text(lines: &[String]) -> String {
    let start = lines.len().saturating_sub(8);
    let t = lines[start..].join(" | ");
    if t.is_empty() {
        strings::t("no-output-from-server")
    } else {
        t
    }
}

/// How a cancel stops a child in the middle of a transfer: by CLOSING its
/// stdin, never by writing `CHILD_EXIT_CMD`. The exit line flips the
/// downloader's `is_cancelled()`, and upstream then deletes the
/// `.downloadInProgress` partial; EOF makes the child's stdin monitor
/// `exit(1)` at once, which leaves the partial for a resume (module header).
fn cancel_stop<W: Write>(stdin: &mut Option<W>) {
    drop(stdin.take());
}

/// Feed `sink` every `\n`-terminated line of `r`, decoded LOSSILY: llama.cpp
/// on Windows logs OS messages in the ANSI code page, and a strict UTF-8
/// `lines()` would stop at the first such byte, leaving the pipe undrained
/// until the child blocks on it. Stops at EOF, on a read error, or when `sink`
/// returns false.
fn read_lines_lossy<R: std::io::Read>(r: R, mut sink: impl FnMut(String) -> bool) {
    let mut reader = BufReader::new(r);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf);
                if !sink(line.trim_end_matches(['\n', '\r']).to_string()) {
                    break;
                }
            }
        }
    }
}

/// Run one download child for the file group headed by `hf_file`, feeding
/// `tracker` and `on_progress`. `cancel` stops it by EOF (`cancel_stop`), a
/// kill following if it is still alive 10 s later. On a reported success,
/// returns the child's (redacted) stderr for `place_group`.
fn run_child(
    job: &DownloadJob,
    hf_file: &str,
    cancel: &AtomicBool,
    tracker: &mut Tracker,
    on_progress: &mut dyn FnMut(&Progress),
) -> Result<Vec<String>, HfError> {
    let (set, clear) = child_env(job, hf_file);
    let mut cmd = Command::new(&job.server_exe);
    cmd.args(CHILD_ARGS)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for k in clear {
        cmd.env_remove(k);
    }
    for (k, v) in set {
        cmd.env(k, v);
    }
    crate::proc::hide_console(&mut cmd);
    crate::proc::prepend_rocm_path(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| {
        HfError::MissingTool(strings::fill(
            "server-not-started",
            &[&job.server_exe.display(), &e],
        ))
    })?;
    let mut stdin = child.stdin.take();

    // stderr: the log, kept (redacted) for the error message.
    let log: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::new()));
    let err_thread = child.stderr.take().map(|err| {
        let log = Arc::clone(&log);
        let token = job.token.clone();
        std::thread::spawn(move || {
            read_lines_lossy(err, |line| {
                let mut l = log.lock().expect("log lock");
                if l.len() == 200 {
                    l.pop_front();
                }
                l.push_back(redact(line.trim_end(), token.as_ref()));
                true
            });
        })
    });
    // stdout: the protocol, through a channel so the cancel flag is polled
    // while the pipe is quiet.
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || read_lines_lossy(out, |line| tx.send(line).is_ok()));
    }

    let mut result: Option<ChildEvent> = None;
    let mut protocol_error: Option<String> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(line) => match parse_child_line(&line) {
                Ok(Some(ChildEvent::Progress {
                    url,
                    downloaded,
                    total,
                })) => {
                    if tracker.update(&url, downloaded, total) {
                        on_progress(&tracker.progress());
                    }
                }
                Ok(Some(end)) => {
                    result = Some(end);
                    // The result is in: the exit line now ends a child that
                    // has nothing left to clean up.
                    if let Some(s) = stdin.as_mut() {
                        let _ = s.write_all(format!("{CHILD_EXIT_CMD}\n").as_bytes());
                        let _ = s.flush();
                    }
                    break;
                }
                Ok(None) => {}
                Err(e) => {
                    protocol_error = Some(e);
                    break;
                }
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if cancel.load(Ordering::SeqCst) {
            // NOT the exit line: see `cancel_stop`.
            cancel_stop(&mut stdin);
            break;
        }
    }

    // Give the child a moment to exit on its own (the exit line or EOF was
    // sent), then stop it: closing stdin is its own hard-stop path, a kill the
    // last.
    let deadline = Instant::now() + Duration::from_secs(10);
    let exit = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                drop(stdin.take());
                let _ = child.kill();
                break child.wait().ok();
            }
        }
    };
    drop(stdin);
    if let Some(t) = err_thread {
        let _ = t.join();
    }
    let lines: Vec<String> = log.lock().expect("log lock").iter().cloned().collect();
    let cancelled = cancel.load(Ordering::SeqCst);

    if let Some(e) = protocol_error {
        return Err(HfError::Protocol(strings::fill(
            "protocol-server-said",
            &[&e, &tail_text(&lines)],
        )));
    }
    match result {
        Some(ChildEvent::Finished) => Ok(lines),
        _ if cancelled => Err(HfError::Cancelled),
        Some(_) => Err(classify_failure(&lines, job.token.is_some(), &job.repo)),
        None => Err(HfError::Protocol(strings::fill(
            "server-ended-no-result",
            &[
                &exit.map_or_else(|| strings::t("server-killed"), |s| s.to_string()),
                &tail_text(&lines),
            ],
        ))),
    }
}

// ── Staging → subfolders ──────────────────────────────────────────────────

/// Whether `target` already holds the file: `Ok(true)` with the expected size
/// (or any size when the listing gave none), `Ok(false)` when absent, `Err`
/// for a different file in the way.
fn target_present(target: &Path, expected: u64) -> Result<bool, HfError> {
    match std::fs::metadata(target) {
        Ok(m) if m.is_file() && (expected == 0 || m.len() == expected) => Ok(true),
        Ok(m) => Err(HfError::TargetConflict {
            path: target.to_path_buf(),
            found: m.len(),
            expected,
        }),
        Err(_) => Ok(false),
    }
}

/// `models--<org>--<repo>`, llama.cpp's cache folder for a repo
/// (`repo_to_folder_name`).
fn repo_folder(repo: &str) -> String {
    format!("models--{}", repo.replace('/', "--"))
}

/// Whether an earlier download into `models_dir` stopped part way through one
/// of `candidate`'s OWN files (its shards, mmproj or drafters) and left a
/// `.downloadInProgress` partial a new download of it resumes from: the CLI
/// then says "Resume download". Looked up where llama.cpp
/// writes it: `blobs\<oid>.downloadInProgress`, or beside the snapshot entry
/// for a file the listing gave no oid. The staging folder alone proves nothing
/// (the child writes `refs\main` before its first byte), and another quant's
/// partial is not this candidate's to resume (module header).
pub fn has_partial(models_dir: &Path, repo: &str, candidate: &Candidate) -> bool {
    let repo_dir = models_dir.join(STAGING_DIR).join(repo_folder(repo));
    if !repo_dir.is_dir() {
        return false;
    }
    let snapshots: Vec<PathBuf> = std::fs::read_dir(repo_dir.join("snapshots"))
        .map(|rd| rd.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    let files = candidate
        .shards
        .iter()
        .chain(candidate.mmproj.iter())
        .chain(candidate.mtp.iter())
        .chain(candidate.dflash.iter())
        .chain(candidate.dspark.iter());
    files.into_iter().any(|f| {
        let in_blobs = !f.oid.is_empty()
            && repo_dir
                .join("blobs")
                .join(format!("{}.downloadInProgress", f.oid))
                .is_file();
        in_blobs
            || snapshots.iter().any(|s| {
                let entry = f.path.split('/').fold(s.clone(), |p, seg| p.join(seg));
                let mut name = entry.into_os_string();
                name.push(".downloadInProgress");
                Path::new(&name).is_file()
            })
    })
}

/// The commit a cache's `refs\` names, `main` first (`get_cached_ref`).
fn cached_commit(repo_dir: &Path) -> Option<String> {
    let mut first = None;
    for e in std::fs::read_dir(repo_dir.join("refs")).ok()?.flatten() {
        let Ok(text) = std::fs::read_to_string(e.path()) else {
            continue;
        };
        let commit = text.lines().next().unwrap_or("").trim().to_string();
        if commit.len() != 40 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        if e.file_name() == "main" {
            return Some(commit);
        }
        first.get_or_insert(commit);
    }
    first
}

/// The snapshot entry of `repo_path` in the staging repo: under the commit
/// llama.cpp's ref names, else the listing's, else any snapshot holding it.
fn find_staged(repo_dir: &Path, listing_commit: &str, repo_path: &str) -> Option<PathBuf> {
    let snaps = repo_dir.join("snapshots");
    let rel = |c: &str| {
        repo_path
            .split('/')
            .fold(snaps.join(c), |p, seg| p.join(seg))
    };
    let mut commits: Vec<String> = cached_commit(repo_dir).into_iter().collect();
    commits.push(listing_commit.to_string());
    if let Ok(rd) = std::fs::read_dir(&snaps) {
        commits.extend(
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned()),
        );
    }
    commits
        .iter()
        .map(|c| rel(c))
        .find(|p| std::fs::symlink_metadata(p).is_ok())
}

/// `path` with its `.` and `..` components folded away, by text alone (no
/// filesystem access, so no link is followed). `None` when a `..` would climb
/// above the start.
fn lexical_normal(path: &Path) -> Option<PathBuf> {
    use std::path::Component;
    let mut out = PathBuf::new();
    let mut depth = 0usize;
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if depth == 0 {
                    return None;
                }
                out.pop();
                depth -= 1;
            }
            Component::Normal(n) => {
                out.push(n);
                depth += 1;
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

/// Whether `path` stays under `root` once both are folded (`lexical_normal`):
/// the guard between a remote-supplied name and the place a file is moved
/// from or to.
fn lexically_under(path: &Path, root: &Path) -> bool {
    match (lexical_normal(path), lexical_normal(root)) {
        (Some(p), Some(r)) => p.starts_with(&r),
        _ => false,
    }
}

/// Move a staged snapshot entry's DATA to `dst`: a symlink is resolved to its
/// blob and the blob moved (the link would dangle once staging is removed); a
/// plain file is moved as is. Rename first; across volumes, a copy to a
/// temporary name BESIDE `dst` (`<name>.partial`) renamed into place only once
/// complete, so a failed copy never leaves a truncated file at the target
/// (where the next attempt would refuse it as a `TargetConflict`). The source
/// is removed after the target exists.
///
/// The entry and the data it resolves to must both stay under `staging`
/// (`lexically_under`), or nothing is moved: a link pointing out of the
/// staging tree would otherwise move (and then delete) a file of the user's.
fn move_real_data(src: &Path, dst: &Path, staging: &Path) -> std::io::Result<()> {
    let outside = |p: &Path| {
        std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            strings::fill("outside-staging", &[&p.display(), &staging.display()]),
        )
    };
    if !lexically_under(src, staging) {
        return Err(outside(src));
    }
    let data = if std::fs::symlink_metadata(src)?.file_type().is_symlink() {
        let link = std::fs::read_link(src)?;
        if link.is_absolute() {
            link
        } else {
            src.parent().unwrap_or(Path::new("")).join(link)
        }
    } else {
        src.to_path_buf()
    };
    if !lexically_under(&data, staging) {
        return Err(outside(&data));
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::rename(&data, dst).is_ok() {
        return Ok(());
    }
    copy_into_place(&data, dst)?;
    std::fs::remove_file(&data)
}

/// `src` copied to `dst` through `<dst>.partial`, which is removed on any
/// failure.
fn copy_into_place(src: &Path, dst: &Path) -> std::io::Result<()> {
    let mut tmp = dst.as_os_str().to_owned();
    tmp.push(".partial");
    let tmp = PathBuf::from(tmp);
    let r = std::fs::copy(src, &tmp).and_then(|_| std::fs::rename(&tmp, dst));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// Move one finished group out of staging. A file the child reported but that
/// is not there is the empty-plan trap (module header): the stderr is
/// classified, so a swallowed 401 still reads as one.
fn place_group(
    job: &DownloadJob,
    group: &[&Placement],
    child_log: &[String],
    tracker: &mut Tracker,
) -> Result<(), HfError> {
    let repo_dir = job.staging().join(repo_folder(&job.repo));
    for p in group {
        if target_present(&p.target, p.file.size)? {
            tracker.complete(&p.file.path);
            continue;
        }
        let Some(src) = find_staged(&repo_dir, &job.commit, &p.file.path) else {
            return Err(
                match classify_failure(child_log, job.token.is_some(), &job.repo) {
                    HfError::Download(tail) => HfError::Download(strings::fill(
                        "success-but-missing",
                        &[&p.file.path, &repo_dir.display(), &tail],
                    )),
                    e => e,
                },
            );
        };
        move_real_data(&src, &p.target, &repo_dir).map_err(|e| {
            HfError::Io(strings::fill(
                "moving-failed",
                &[&p.file.path, &p.target.display(), &e],
            ))
        })?;
        let got = std::fs::metadata(&p.target).map(|m| m.len()).unwrap_or(0);
        if p.file.size > 0 && got != p.file.size {
            // A wrong-sized file left at the target would be refused as a
            // TargetConflict by every retry: it goes, and the retry fetches
            // it again.
            let _ = std::fs::remove_file(&p.target);
            return Err(HfError::Io(strings::fill(
                "size-mismatch-removed",
                &[&p.file.path, &got, &p.file.size],
            )));
        }
        tracker.complete(&p.file.path);
    }
    Ok(())
}

/// The file groups one child each: the model with its shards, the mmproj, the
/// drafter. Pure.
fn groups(placements: &[Placement]) -> Vec<Vec<&Placement>> {
    let mut out: Vec<Vec<&Placement>> = Vec::new();
    for p in placements {
        match out.iter_mut().find(|g| g[0].role == p.role) {
            Some(g) => g.push(p),
            None => out.push(vec![p]),
        }
    }
    out
}

/// Run a whole job on the calling thread (blocking for as long as the
/// transfer takes): refuse a conflicting target, skip the groups already in
/// place, run one router child per remaining group, move its files into the
/// subfolders, and remove the repo's staging tree at the end. `cancel` is
/// polled throughout; `on_progress` is called from this thread.
pub fn run_download(
    job: &DownloadJob,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(&Progress),
) -> Result<Downloaded, HfError> {
    let placements = job.placements()?;
    let present = placements
        .iter()
        .map(|p| target_present(&p.target, p.file.size))
        .collect::<Result<Vec<bool>, HfError>>()?;
    let mut tracker = Tracker::new(&placements, &present);
    on_progress(&tracker.progress());
    if !present.iter().all(|p| *p) {
        check_writable(&job.staging(), "download-staging-not-writable")?;
    }

    let mut fetched_any = false;
    for group in groups(&placements) {
        let missing = group.iter().any(|p| {
            let i = placements.iter().position(|x| x == *p).unwrap_or(0);
            !present[i]
        });
        if !missing {
            continue;
        }
        if cancel.load(Ordering::SeqCst) {
            return Err(HfError::Cancelled);
        }
        let log = run_child(job, &group[0].file.path, cancel, &mut tracker, on_progress)?;
        place_group(job, &group, &log, &mut tracker)?;
        fetched_any = true;
        on_progress(&tracker.progress());
    }
    if fetched_any {
        // Everything is in place: the staging tree is dead weight. Best
        // effort, a leftover only costs disk until the next download.
        let _ = std::fs::remove_dir_all(job.staging().join(repo_folder(&job.repo)));
        let _ = std::fs::remove_dir(job.staging());
    }

    let target = |role: Role| {
        placements
            .iter()
            .find(|p| p.role == role)
            .map(|p| p.target.clone())
    };
    Ok(Downloaded {
        repo: job.repo.clone(),
        project_url: job.project_url.clone(),
        model: target(Role::Model).unwrap_or_default(),
        mmproj: target(Role::Mmproj),
        draft: job
            .sidecar
            .and_then(|s| target(Role::Draft(s)).map(|t| (s, t))),
    })
}

/// Cancels the download `spawn_download` started. Cheap to clone; cancelling
/// twice, or after the end, is harmless.
#[derive(Debug, Clone)]
pub struct DownloadHandle {
    cancel: Arc<AtomicBool>,
}

impl DownloadHandle {
    /// Stop the download: the child's stdin is closed (EOF, never the exit
    /// line, which would make llama.cpp delete its partial: `cancel_stop`), a
    /// kill following 10 s later if it is still alive. The job then ends with
    /// `HfError::Cancelled`; the bytes fetched so far stay in the staging tree
    /// and the next download of the same files resumes from them.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

/// `run_download` on a new thread. `on_progress` and `on_done` run on THAT
/// thread, so a caller that shows progress marshals the posts itself and may
/// coalesce them, which arrive up to ten times a second per file.
pub fn spawn_download<P, D>(job: DownloadJob, mut on_progress: P, on_done: D) -> DownloadHandle
where
    P: FnMut(Progress) + Send + 'static,
    D: FnOnce(Result<Downloaded, HfError>) + Send + 'static,
{
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    std::thread::spawn(move || {
        let r = run_download(&job, &flag, &mut |p| on_progress(p.clone()));
        on_done(r);
    });
    DownloadHandle { cancel }
}

#[cfg(test)]
#[path = "hf_download_tests.rs"]
mod tests;
