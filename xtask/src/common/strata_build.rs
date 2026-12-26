//! What the Strata builds of every OS share (ARCHITECTURE.md section (12), "S10f: our MSI", point 4):
//! the source checkout with its patches, the llama.cpp clone Strata pins, the logged run, the runner
//! of the steps in `strata_steps.rs` and the text of build-info.sh. Linux's hip engine steps are
//! still its own (`linux/build_strata.rs`).

use crate::common::llama::{can_apply, patch_files, patch_name};
use crate::common::strata::{
    engine_version, llama_commit_pin, newest_release_tag, StrataLayout, LLAMA_CPP_REPO, STRATA_REPO,
};
#[cfg(any(windows, target_os = "linux", test))]
use crate::common::strata_steps::Step;
use crate::common::ui;
use crate::common::util::{self, cmd, run as run_cmd};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(any(windows, target_os = "linux", test))]
use std::time::Instant;

/// What one Strata build of a backend produced, as build-info.sh records it.
pub struct Engine {
    pub engine_dir: PathBuf,
    pub kpack: Option<PathBuf>,
    pub shapes: Option<PathBuf>,
    pub targets: String,
    pub dist: String,
}

/// The Strata side of a build: its release tag and commit, the engine version, llama.cpp's pin.
pub struct Source {
    pub tag: String,
    pub commit: String,
    pub version: String,
    pub llama_commit: String,
}

fn git(dir: &Path) -> Command {
    let mut c = cmd("git");
    c.arg("-C").arg(dir);
    c
}

/// The git blob ids of upstream's scripts that our build mirrors, from the repo root.
const UPSTREAM_SCRIPTS: &str = "xtask/strata/upstream-scripts.toml";

/// What [`UPSTREAM_SCRIPTS`] holds.
#[derive(Deserialize)]
struct Pins {
    release: String,
    scripts: BTreeMap<String, String>,
}

/// Stops when a script `list` pins differs or is gone at `tag` of `clone`.
pub fn check_upstream_scripts(clone: &Path, tag: &str, list: &Path) -> Result<()> {
    let reading = || format!("reading {}", list.display());
    let text = fs::read_to_string(list).with_context(reading)?;
    let pins: Pins = toml::from_str(&text).with_context(reading)?;
    if pins.scripts.is_empty() {
        bail!("{} lists no script", list.display());
    }
    let changed: Vec<String> = pins
        .scripts
        .iter()
        .filter_map(|(path, old)| {
            let object = format!("{tag}:{path}");
            match util::output(git(clone).args(["rev-parse", "--verify", "--quiet", &object])) {
                Some(new) if new == *old => None,
                Some(new) => Some(format!("  {path}: git diff {old} {new}")),
                None => Some(format!("  {path}: gone")),
            }
        })
        .collect();
    if !changed.is_empty() {
        bail!(
            "Strata {tag} changes scripts our build mirrors (pinned at {}):\n{}\nRead each change in {}, \
             carry what matters into our build, then write the new ids and `release` in {}",
            pins.release,
            changed.join("\n"),
            clone.display(),
            list.display()
        );
    }
    Ok(())
}

/// The Strata clone at its newest release tag (never main) with `patches` applied, and the commit and
/// versions of that tag.
pub fn source(layout: &StrataLayout, patches: &Path) -> Result<Source> {
    source_pinned(layout, patches, &util::repo_root().join(UPSTREAM_SCRIPTS))
}

/// [`source`], with the list of pinned scripts named.
fn source_pinned(layout: &StrataLayout, patches: &Path, scripts: &Path) -> Result<Source> {
    let clone = &layout.clone;
    if !clone.join(".git").is_dir() {
        ui::warn(format!(
            "Strata not found at {}, cloning...",
            clone.display()
        ));
        if let Some(parent) = clone.parent() {
            fs::create_dir_all(parent)?;
        }
        // Git for Windows checks out CRLF by default, and the patches are LF; elsewhere false is
        // git's own default.
        run_cmd(
            cmd("git")
                .args(["clone", "--quiet", "--config", "core.autocrlf=false"])
                .arg(STRATA_REPO)
                .arg(clone),
        )?;
    } else {
        ui::head("Fetching Strata (branches + tags)...");
        run_cmd(git(clone).args(["fetch", "--quiet", "origin", "--tags"]))?;
    }

    let tags = util::output(git(clone).args(["tag", "--list", "v[0-9]*"])).unwrap_or_default();
    let names: Vec<&str> = tags.lines().map(str::trim).collect();
    let tag = newest_release_tag(&names).with_context(|| {
        format!(
            "no Strata release tag (vX.Y.Z or vX.Y.Z.W) in {}",
            clone.display()
        )
    })?;
    check_upstream_scripts(clone, &tag, scripts)?;
    patched_checkout(clone, &tag, patches)?;
    let commit = util::output(git(clone).args(["rev-parse", "HEAD"]))
        .context("the Strata clone names no commit")?;

    let cmake = clone.join("engine/CMakeLists.txt");
    let text =
        fs::read_to_string(&cmake).with_context(|| format!("reading {}", cmake.display()))?;
    let version = engine_version(&text).with_context(|| {
        format!(
            "could not read the project version from {}",
            cmake.display()
        )
    })?;
    let setup = clone.join("terminal/setup.py");
    let text =
        fs::read_to_string(&setup).with_context(|| format!("reading {}", setup.display()))?;
    let llama_commit = llama_commit_pin(&text)
        .with_context(|| format!("LLAMA_CPP_COMMIT not found in {}", setup.display()))?;
    ui::dim(format!("Strata {tag} ({commit}), engine {version}"));
    Ok(Source {
        tag,
        commit,
        version,
        llama_commit,
    })
}

/// Checks out `tag` and applies the patches in name order. The clone's `.git/xtask-patches` keeps a
/// copy of what was applied and the diff it left: while both and HEAD still match, no file is written,
/// so nothing is compiled again. Otherwise the recorded patches are reverted (a changed or removed one
/// leaves no trace), what is left of local changes is stashed, never discarded, and the tree is
/// patched afresh.
fn patched_checkout(clone: &Path, tag: &str, patches: &Path) -> Result<()> {
    let record = clone.join(".git/xtask-patches");
    let diff_file = record.join("diff");
    let rev = |name: &str| util::output(git(clone).args(["rev-parse", name]));
    let diff = || util::output(git(clone).args(["diff", "HEAD"])).unwrap_or_default();
    let texts = |files: &[PathBuf]| -> Result<Vec<_>> {
        files
            .iter()
            .map(|p| Ok((patch_name(p), fs::read(p)?)))
            .collect()
    };
    let wanted = patch_files(patches);
    let applied = patch_files(&record);
    if rev("HEAD") == rev(&format!("{tag}^{{commit}}"))
        && texts(&wanted)? == texts(&applied)?
        && diff() == fs::read_to_string(&diff_file).unwrap_or_default()
    {
        return Ok(());
    }

    for p in applied.iter().rev() {
        if can_apply(clone, true, p) {
            run_cmd(git(clone).args(["apply", "--reverse", "--"]).arg(p))?;
        }
    }
    if util::output(git(clone).args(["status", "--porcelain", "--untracked-files=no"]))
        .is_some_and(|s| !s.is_empty())
    {
        run_cmd(
            git(clone)
                .args(["stash", "push", "--quiet", "--message"])
                .arg(format!(
                    "xtask build strata: local changes before checking out {tag}"
                )),
        )?;
        ui::warn(format!(
            "Stashed local changes in the Strata clone (git -C {} stash list)",
            clone.display()
        ));
    }
    if record.exists() {
        fs::remove_dir_all(&record)?;
    }
    ui::head(format!("Checking out Strata release tag: {tag}"));
    run_cmd(git(clone).args(["checkout", "--quiet", "--detach", tag]))?;

    fs::create_dir_all(&record)?;
    for p in &wanted {
        let name = patch_name(p);
        run_cmd(git(clone).args(["apply", "--"]).arg(p)).with_context(|| {
            format!("patches/strata/{name} does not apply to {tag}: refresh or delete it; a file git names as already existing in the clone is to be moved away")
        })?;
        // Recorded one by one: a later patch that fails leaves this one to be reverted.
        fs::copy(p, record.join(&name))?;
        ui::head(format!("Applied patch: patches/strata/{name}"));
    }
    fs::write(&diff_file, diff())?;
    Ok(())
}

/// llama.cpp at the commit Strata pins, in its own checkout (never the framework's clone). Linux
/// alone gives it to upstream's scripts: Strata's release engine compiles nothing of it.
#[cfg_attr(windows, allow(dead_code))]
pub fn llama_checkout(layout: &StrataLayout, pin: &str) -> Result<()> {
    let dir = &layout.llama_clone;
    if !dir.join(".git").is_dir() {
        fs::create_dir_all(dir)?;
        run_cmd(git(dir).arg("init").arg("--quiet"))?;
        // LF, as in the Strata clone.
        run_cmd(git(dir).args(["config", "core.autocrlf", "false"]))?;
        run_cmd(git(dir).args(["remote", "add", "origin", LLAMA_CPP_REPO]))?;
    }
    if util::output(git(dir).args(["rev-parse", "--verify", "--quiet", "HEAD"])).as_deref()
        != Some(pin)
    {
        ui::head(format!("Fetching llama.cpp {pin} (Strata's pin)..."));
        run_cmd(git(dir).args(["fetch", "--quiet", "--depth", "1", "origin", pin]))?;
        run_cmd(git(dir).args(["checkout", "--quiet", "--force", "--detach", "FETCH_HEAD"]))?;
    }
    Ok(())
}

/// Runs a command with stdout and stderr in `log` (appended when `append`, else replaced); a failure
/// names the log, where the output is.
pub fn run_log(c: &mut Command, log: &Path, append: bool) -> Result<()> {
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .open(log)
        .with_context(|| format!("opening {}", log.display()))?;
    let err = file.try_clone()?;
    let program = c.get_program().to_string_lossy().into_owned();
    let status = c
        .stdout(file)
        .stderr(err)
        .status()
        .with_context(|| format!("cannot run {program}"))?;
    if !status.success() {
        bail!("{program} failed ({status}): see {}", log.display());
    }
    Ok(())
}

/// What a tree was configured with, kept in it.
#[cfg(any(windows, target_os = "linux", test))]
const CONFIGURED: &str = "xtask-configure.txt";

/// Configures and builds one tree, with cmake's output in a log beside it. `tools` names the
/// toolchain, which the arguments do not (on Windows Visual Studio's version); `run` is [`run_log`].
#[cfg(any(windows, target_os = "linux", test))]
pub fn build_tree(
    step: &Step,
    tools: &str,
    mut run: impl FnMut(&mut Command, &Path, bool) -> Result<()>,
) -> Result<()> {
    let log = step.tree.with_extension("log");
    let programs: Vec<String> = step
        .products
        .iter()
        .filter_map(|p| Some(p.built.file_name()?.to_string_lossy().into_owned()))
        .collect();
    ui::head(format!("{} (log: {})", programs.join(", "), log.display()));

    // A cache keeps a removed define, and some variables (CUDAFLAGS) count only at a tree's first
    // configure: a tree configured any other way, or not to the end, starts again.
    let wanted = format!("{:?}\n{:?}\n{tools}\n", step.configure, step.env);
    let record = step.tree.join(CONFIGURED);
    if fs::read_to_string(&record).ok().as_deref() != Some(&wanted) {
        util::remove_all(&step.tree)?;
    }
    let started = Instant::now();
    let env = || step.env.iter().map(|(k, v)| (k, v));
    run(cmd("cmake").args(&step.configure).envs(env()), &log, false)?;
    let said = fs::read(&log).with_context(|| format!("reading {}", log.display()))?;
    let said = String::from_utf8_lossy(&said);
    let unused = unused_strata_variables(&said);
    if !unused.is_empty() {
        bail!(
            "Strata no longer uses {}: see {}",
            unused.join(", "),
            log.display()
        );
    }
    fs::write(&record, wanted)?;
    run(cmd("cmake").args(&step.build).envs(env()), &log, true)?;
    step.check()
        .with_context(|| format!("see {}", log.display()))?;
    ui::dim(format!(
        "  {:.1} min",
        started.elapsed().as_secs_f64() / 60.0
    ));
    Ok(())
}

/// The variables of Strata's (`STRATA_`, `NC_`) that cmake's configure output lists as given and not
/// used: upstream has renamed or dropped them.
#[cfg(any(windows, target_os = "linux", test))]
fn unused_strata_variables(said: &str) -> Vec<&str> {
    said.lines()
        .skip_while(|l| !l.contains("Manually-specified variables were not used"))
        .skip(1)
        .skip_while(|l| l.trim().is_empty())
        .take_while(|l| !l.trim().is_empty())
        .map(str::trim)
        .filter(|n| n.starts_with("STRATA_") || n.starts_with("NC_"))
        .collect()
}

/// Copies every program the steps left to its places in the staged tree.
#[cfg(any(windows, target_os = "linux", test))]
pub fn stage_products(steps: &[Step]) -> Result<()> {
    for product in steps.iter().flat_map(|s| &s.products) {
        for place in &product.staged {
            fs::create_dir_all(place.parent().unwrap_or(place))?;
            fs::copy(&product.built, place)
                .with_context(|| format!("copying {}", product.built.display()))?;
        }
    }
    Ok(())
}

/// The build-info.sh the package phase reads: what the last build of the backend is.
pub fn build_info_text(backend: &str, src: &Source, engine: &Engine, archive: &Path) -> String {
    let dir = |d: &Option<PathBuf>| {
        d.as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    };
    format!(
        "# Written by xtask build strata --backend {backend}: what the last build of it is.\n\
         BUILD_BACKEND='{backend}'\n\
         BUILD_STRATA_TAG='{}'\n\
         BUILD_STRATA_COMMIT='{}'\n\
         BUILD_ENGINE_VERSION='{}'\n\
         BUILD_LLAMA_COMMIT='{}'\n\
         BUILD_TARGETS='{}'\n\
         BUILD_DIST='{}'\n\
         BUILD_ENGINE_DIR='{}'\n\
         BUILD_SHAPES_DIR='{}'\n\
         BUILD_KPACK_DIR='{}'\n\
         BUILD_TERMINAL_ARCHIVE='{}'\n",
        src.tag,
        src.commit,
        src.version,
        src.llama_commit,
        engine.targets,
        engine.dist,
        engine.engine_dir.display(),
        dir(&engine.shapes),
        dir(&engine.kpack),
        archive.display(),
    )
}

#[cfg(test)]
#[path = "strata_build_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "strata_build_patch_tests.rs"]
mod patch_tests;

#[cfg(test)]
#[path = "strata_runner_tests.rs"]
mod runner_tests;

#[cfg(test)]
#[path = "strata_pin_tests.rs"]
mod pin_tests;
