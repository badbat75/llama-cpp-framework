//! `build strata --backend hip|cuda` on Linux (ARCHITECTURE.md "Strata as the second engine", S2): the
//! steps of strata-framework's 02-build.sh, in the build root's strata/ tree. The commands and the pure
//! parts are in common/strata.rs; this file runs them, logs them and checks what they leave.

use super::config;
use crate::common::dists::dist_version;
use crate::common::llama::{can_apply, patch_files, patch_name, SccacheDaemon};
use crate::common::strata::{
    check_section, collect_libs_command, cuda_engine_command, engine_ok, engine_version,
    hip_engine_command, hip_rocm_flags, hip_variant, layout, llama_commit_pin, lto_flags,
    nemochonk_build_command, nemochonk_hip_configure_command, nemochonk_package_command,
    nemochonk_package_dir, newest_release_tag, offload_flags, q4_lite_command,
    q4_lite_package_dirs, rccl_collect_scratch, rccl_kpack_names, rccl_libs_to_copy, rccl_licences,
    shape_package_command, shapes_build_command, split_engine_command, split_toolchain,
    terminal_command, EngineBuild, StrataLayout, StrataSection, LLAMA_CPP_REPO, STRATA_REPO,
};
use crate::common::ui;
use crate::common::util::{self, cmd, run as run_cmd};
use crate::Backend;
use anyhow::{bail, ensure, Context, Result};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The framework's copies of strata-framework's packaging helpers, in the repo.
const HIP_LTO: &str = "xtask/strata/hip-lto.cmake";
const HIP_OFFLOAD: &str = "xtask/strata/hip-offload.cmake";
const VERIFY_WRAP: &str = "xtask/strata/verify_pkg_wrap.py";

pub fn run(backend: Backend) -> Result<()> {
    let cfg = config::load()?;
    let section = cfg.strata.context(
        "no [strata] part in build/linux/config-build.toml: run cargo run -p xtask -- configure first",
    )?;
    check_section(&section, backend)?;
    check_tools(backend)?;
    check_dist(backend, &section)?;

    let build_root = util::build_root();
    let layout = layout(&build_root, backend);
    fs::create_dir_all(layout.engine_out())?;
    fs::create_dir_all(layout.terminal())?;

    ui::say("");
    ui::warn("  === Strata ===");
    let src = source(&layout, &util::repo_root().join("patches/strata"))?;
    llama_checkout(&layout, &src.llama_commit)?;

    let inputs = Inputs {
        strata: layout.clone.clone(),
        llama: layout.llama_clone.clone(),
        layout: layout.clone(),
        hip: PathBuf::from(&section.hip_path),
        archs: section.gpu_targets.clone(),
        version: src.version.clone(),
        commit: src.commit.clone(),
        jobs: section.build_jobs,
    };
    let engine = match backend {
        Backend::Hip => hip_engine(&inputs, &section)?,
        Backend::Cuda => cuda_engine(&inputs, &section)?,
    };

    ui::say("");
    ui::warn("  === Terminal ===");
    let archive = terminal(&layout, &src.commit, &build_root)?;
    fs::write(
        layout.build_info(),
        build_info_text(backend_name(backend), &src, &engine, &archive),
    )?;

    ui::say("");
    ui::ok(format!(
        "Build complete: Strata {}, {}. The build does not package: run the package phase.",
        src.tag, engine.targets
    ));
    ui::say("");
    Ok(())
}

/// What one Strata build of a backend produced, as build-info.sh records it.
struct Engine {
    engine_dir: PathBuf,
    kpack: Option<PathBuf>,
    shapes: Option<PathBuf>,
    targets: String,
    dist: String,
}

/// The Strata side of a build: its release tag and commit, the engine version, llama.cpp's pin.
struct Source {
    tag: String,
    commit: String,
    version: String,
    llama_commit: String,
}

/// The paths and the numbers every engine build of one backend is given.
struct Inputs {
    strata: PathBuf,
    llama: PathBuf,
    layout: StrataLayout,
    hip: PathBuf,
    archs: String,
    version: String,
    commit: String,
    jobs: u32,
}

impl Inputs {
    fn build<'a>(&'a self, extra: &'a str) -> EngineBuild<'a> {
        EngineBuild {
            strata: &self.strata,
            llama: &self.llama,
            layout: &self.layout,
            hip: &self.hip,
            archs: &self.archs,
            version: &self.version,
            commit: &self.commit,
            jobs: self.jobs,
            extra,
        }
    }
}

fn backend_name(backend: Backend) -> &'static str {
    match backend {
        Backend::Hip => "hip",
        Backend::Cuda => "cuda",
    }
}

/// The tools the steps of 02-build.sh call (01-configure.sh checks the same ones).
fn check_tools(backend: Backend) -> Result<()> {
    let tools: &[&str] = match backend {
        Backend::Hip => &["git", "cmake", "ninja", "g++", "python3", "patchelf"],
        Backend::Cuda => &["git", "cmake", "ninja", "g++", "python3"],
    };
    for tool in tools {
        ensure!(
            util::which(tool).is_some(),
            "{tool} is not on PATH, and the Strata build needs it"
        );
    }
    Ok(())
}

/// The dist the backend builds against, as the configure phase recorded it.
fn check_dist(backend: Backend, section: &StrataSection) -> Result<()> {
    match backend {
        Backend::Hip => ensure!(
            PathBuf::from(&section.hip_path).is_dir(),
            "no ROCm dist recorded for strata ({:?}): install one and run cargo run -p xtask -- configure again",
            section.hip_path
        ),
        Backend::Cuda => ensure!(
            util::is_executable(&PathBuf::from(&section.cuda_path).join("bin/nvcc")),
            "no CUDA dist recorded for strata ({:?}): install one and run cargo run -p xtask -- configure again",
            section.cuda_path
        ),
    }
    Ok(())
}

fn git(dir: &Path) -> Command {
    let mut c = cmd("git");
    c.arg("-C").arg(dir);
    c
}

/// The Strata clone at its newest release tag (never main) with `patches` applied, and the commit and
/// versions of that tag.
fn source(layout: &StrataLayout, patches: &Path) -> Result<Source> {
    let clone = &layout.clone;
    if !clone.join(".git").is_dir() {
        ui::warn(format!(
            "Strata not found at {}, cloning...",
            clone.display()
        ));
        if let Some(parent) = clone.parent() {
            fs::create_dir_all(parent)?;
        }
        run_cmd(
            cmd("git")
                .args(["clone", "--quiet", STRATA_REPO])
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

/// llama.cpp at the commit Strata pins, in its own checkout (never the framework's clone).
fn llama_checkout(layout: &StrataLayout, pin: &str) -> Result<()> {
    let dir = &layout.llama_clone;
    if !dir.join(".git").is_dir() {
        fs::create_dir_all(dir)?;
        run_cmd(git(dir).arg("init").arg("--quiet"))?;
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

/// The sccache daemon of a build whose cmake arguments carry sccache (the build's own, on its port).
/// A daemon that will not start leaves the build compiling without a cache, as 02-build.sh does.
fn sccache_daemon(extra: &str) -> Option<SccacheDaemon> {
    if !extra.contains("sccache") {
        return None;
    }
    let sc = util::which("sccache")?;
    match SccacheDaemon::start(&sc) {
        Ok(daemon) => Some(daemon),
        Err(e) => {
            ui::warn(format!(
                "sccache: {e:#}, the build compiles without caching"
            ));
            None
        }
    }
}

fn push_arg(args: &mut String, arg: &str) {
    if !args.is_empty() {
        args.push(' ');
    }
    args.push_str(arg);
}

/// The cmake extra of the NemoChonk build: the backend's whole cmake extra with the dist's HIP
/// compiler and ROCm root appended (build.py's configure line names neither).
pub fn nemochonk_extra(extra: &str, hip: &Path) -> String {
    let mut out = extra.to_string();
    push_arg(&mut out, &hip_rocm_flags(hip));
    out
}

/// Runs a command with stdout and stderr in `log` (appended when `append`, else replaced); a failure
/// names the log, where the output is.
fn run_log(c: &mut Command, log: &Path, append: bool) -> Result<()> {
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

/// Runs an engine build with its output on the console. The exit code is recorded and logged, but the
/// decision is build.status's STAGE-DONE (engine_ok); the binary must then be there.
fn run_engine(c: &mut Command, engine: &Path, exe: &Path) -> Result<()> {
    let program = c.get_program().to_string_lossy().into_owned();
    let status = c
        .status()
        .with_context(|| format!("cannot run {program}"))?;
    let status_file = engine.join("build.status");
    let text = fs::read_to_string(&status_file).unwrap_or_default();
    ensure!(
        engine_ok(status.success(), &text),
        "engine build failed ({status}): see {} and the *.log beside it",
        status_file.display()
    );
    if !status.success() {
        ui::warn(format!(
            "{program} exited {status}, but {} reached STAGE-DONE: the build is used",
            status_file.display()
        ));
    }
    ensure!(
        util::is_executable(exe),
        "no {} after the build",
        exe.display()
    );
    Ok(())
}

fn patchelf(file: &Path) -> Result<()> {
    // `$ORIGIN` goes to patchelf literally, no shell.
    run_cmd(cmd("patchelf").args(["--set-rpath", "$ORIGIN"]).arg(file))
        .with_context(|| format!("patchelf failed for {}", file.display()))
}

/// The regular files of `dir` whose names start with `prefix`, sorted.
fn names_in(dir: &Path, prefix: &str) -> Result<Vec<String>> {
    let mut names: Vec<String> = fs::read_dir(dir)?
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(prefix))
        .collect();
    names.sort();
    Ok(names)
}

/// RCCL into the hip stage (common.sh's stage_rccl): librccl and the libraries it needs that the stage
/// lacks, their licence texts, and the kpack archives of the configured archs.
fn stage_rccl(strata: &Path, hip: &Path, stage: &Path, kpack: &Path, archs: &str) -> Result<()> {
    let scratch = rccl_collect_scratch(stage);
    util::remove_all(&scratch)?;
    fs::create_dir_all(&scratch)?;
    let log = PathBuf::from(format!("{}.log", scratch.display()));
    let lib = hip.join("lib");
    let sysdeps = hip.join("lib/rocm_sysdeps/lib");
    run_log(
        &mut collect_libs_command(
            strata,
            &lib.join("librccl.so.1"),
            &[lib.as_path(), sysdeps.as_path()],
            "librccl.so.1",
            &scratch,
            hip,
            archs,
        ),
        &log,
        false,
    )
    .context("collect_libs.py failed for librccl.so.1")?;
    ensure!(
        scratch.join("librccl.so.1").is_file(),
        "collect_libs.py collected no librccl.so.1: see {}",
        log.display()
    );

    let collected = names_in(&scratch, "lib")?;
    let staged = names_in(stage, "")?;
    let collected: Vec<&str> = collected.iter().map(String::as_str).collect();
    let staged: Vec<&str> = staged.iter().map(String::as_str).collect();
    for name in rccl_libs_to_copy(&collected, &staged) {
        fs::copy(scratch.join(&name), stage.join(&name))?;
        patchelf(&stage.join(&name))?;
    }

    let licenses = stage.join("licenses");
    fs::create_dir_all(&licenses)?;
    let repo = util::repo_root();
    for (name, src) in rccl_licences() {
        let from = if src.starts_with("installer/licenses/") {
            repo.join(src)
        } else {
            hip.join(src)
        };
        ensure!(from.is_file(), "licence text missing: {}", from.display());
        fs::copy(&from, licenses.join(name))?;
    }

    util::remove_all(kpack)?;
    fs::create_dir_all(kpack)?;
    for name in rccl_kpack_names(archs) {
        let from = hip.join(".kpack").join(&name);
        if from.is_file() {
            fs::copy(&from, kpack.join(&name))?;
        } else {
            ui::warn(format!(
                "no {name} in {}/.kpack: RCCL on that arch will fail",
                hip.display()
            ));
        }
    }
    ui::ok(format!(
        "RCCL staged: {} (kpack archives in {})",
        stage.display(),
        kpack.display()
    ));
    Ok(())
}

/// The HIP engine (02-build.sh, hip): the split engines, the engine, RCCL, the shape engines hy4 and
/// inkling2, the q4_lite shape, and the NemoChonk engine.
fn hip_engine(i: &Inputs, section: &StrataSection) -> Result<Engine> {
    let hip = i.hip.as_path();
    let layout = &i.layout;
    let engine_out = layout.engine_out();
    let variant = hip_variant(&section.gpu_targets);
    let repo = util::repo_root();

    ui::warn("  === Engine (HIP) ===");
    ui::head(format!(
        "Building for {} (variant {variant}, {} jobs), ROCm {}",
        section.gpu_targets,
        section.build_jobs,
        dist_version(hip)
    ));
    let mut extra = section.cmake_extra.clone();
    if section.lto {
        for t in ["clang", "clang++", "llvm-ar", "llvm-ranlib"] {
            let p = hip.join("llvm/bin").join(t);
            ensure!(
                util::is_executable(&p),
                "lto needs {}, the LLVM of the TheRock dist",
                p.display()
            );
        }
        push_arg(&mut extra, &lto_flags(hip, &repo.join(HIP_LTO)));
        ui::dim("LTO: ThinLTO, one LLVM toolchain (the dist clang, llvm-ar, lld)");
    }
    push_arg(
        &mut extra,
        &offload_flags(section.offload_jobs, &repo.join(HIP_OFFLOAD)),
    );
    ui::dim(format!(
        "offload: {} device image(s) at a time per HIP unit (hip-offload.cmake)",
        section.offload_jobs
    ));
    let _sccache = sccache_daemon(&extra);

    // The split engines first: their cmake arguments reach them as a toolchain file.
    let toolchain = engine_out.join("split-toolchain.cmake");
    fs::write(&toolchain, split_toolchain(&extra)?)?;
    let split_log = engine_out.join("split.log");
    ui::dim(format!("split engines: {}", split_log.display()));
    run_log(
        &mut split_engine_command(&i.build(&extra), &toolchain),
        &split_log,
        false,
    )?;
    let last = fs::read_to_string(&split_log)?
        .lines()
        .last()
        .unwrap_or_default()
        .to_string();
    let split_dir = Path::new(&last)
        .parent()
        .with_context(|| {
            format!(
                "the split engine build named no folder: see {}",
                split_log.display()
            )
        })?
        .to_path_buf();

    // The main engine: the shape hy4 is on in it, not in the q4_lite call below.
    let engine_extra = extra.clone();
    let mut hy4_extra = extra.clone();
    push_arg(&mut hy4_extra, "-DSTRATA_BUILD_HY4=ON");
    let stage = layout.stage();
    run_engine(
        &mut hip_engine_command(&i.build(&hy4_extra), variant, &split_dir),
        &engine_out,
        &stage.join("strata"),
    )?;
    stage_rccl(
        &i.strata,
        hip,
        &stage,
        &layout.kpack(),
        &section.gpu_targets,
    )?;

    // The shape engines hy4 and inkling2, each a package of its own.
    let shapes_log = engine_out.join("build-shapes.log");
    run_log(
        &mut shapes_build_command(&i.build(&hy4_extra)),
        &shapes_log,
        false,
    )?;
    util::remove_all(&layout.shapes())?;
    util::remove_all(&engine_out.join("shape-src"))?;
    for shape in ["hy4", "inkling2"] {
        let exe = layout.shape_exe(shape);
        let name = exe
            .file_name()
            .with_context(|| format!("no program name in {}", exe.display()))?
            .to_owned();
        let src = layout.shape_src(shape);
        fs::create_dir_all(&src)?;
        fs::create_dir_all(layout.shape_engine(shape))?;
        fs::copy(&exe, src.join(&name))
            .with_context(|| format!("no shape program {}", exe.display()))?;
        run_log(
            &mut collect_libs_command(
                &i.strata,
                &src.join(&name),
                &[stage.as_path()],
                "libamd_comgr.so*",
                &src,
                hip,
                &i.archs,
            ),
            &shapes_log,
            true,
        )
        .with_context(|| format!("collect_libs.py failed for {shape}"))?;
        patchelf(&src.join(&name))?;
        run_log(
            &mut shape_package_command(&i.build(&hy4_extra), shape),
            &shapes_log,
            true,
        )
        .with_context(|| format!("package_engine.py failed for {shape}"))?;
    }

    // The q4_lite shape (Qwen4-35B-A3B): the same script at its own geometry, its whole stage packaged.
    let q4 = layout.q4_lite_out();
    run_engine(
        &mut q4_lite_command(&i.build(&engine_extra)),
        &q4,
        &q4.join("stage/strata"),
    )?;
    // No standalone `strata-q4-lite` in the stage: the script's SHAPE=q4_lite comment.
    for exe in ["strata", "strata-vision", "strata-vision-hip"] {
        patchelf(&q4.join("stage").join(exe))?;
    }
    for dir in q4_lite_package_dirs(layout) {
        fs::create_dir_all(dir)?;
    }
    run_log(
        &mut shape_package_command(&i.build(&engine_extra), "q4_lite"),
        &shapes_log,
        true,
    )
    .context("package_engine.py failed for q4_lite")?;
    ui::say(format!("Shape engines: {}", layout.shapes().display()));

    // The NemoChonk engine: the engine's standalone HIP tree (engine/src/nemochonk/hip), configured
    // and built on its own (at v0.2.35 build.py's hip branch configured the root tree, which links
    // CUDA; upstream ef0557c5a (v0.2.36) added engine_source(), routing the hip branch to this
    // tree, and xtask drives it either way), then staged, packaged and verified as the shape
    // `nemochonk` of the shapes folder. It runs after the shapes folder's wipe above, which would
    // delete a package written before it. The build folder is wiped first: a CMake cache keeps an
    // old flag across reconfigures (docs/build-compiling.md, "Build findings").
    util::remove_all(&layout.nemochonk_out())?;
    let nemochonk_log = engine_out.join("nemochonk.log");
    ui::dim(format!("NemoChonk engine: {}", nemochonk_log.display()));
    let nemochonk_cmake = nemochonk_extra(&extra, hip);
    run_log(
        &mut nemochonk_hip_configure_command(&i.build(&nemochonk_cmake)),
        &nemochonk_log,
        false,
    )?;
    run_log(
        &mut nemochonk_build_command(&i.build(&nemochonk_cmake)),
        &nemochonk_log,
        true,
    )?;
    let built = layout.nemochonk_out().join("b").join("strata-nemochonk");
    ensure!(
        built.is_file(),
        "no strata-nemochonk built into {}: see {}",
        built.display(),
        nemochonk_log.display()
    );
    let src = layout.shape_src("nemochonk");
    util::remove_all(&src)?;
    fs::create_dir_all(src.join("licenses"))?;
    fs::copy(&built, src.join("strata-nemochonk"))
        .with_context(|| format!("copying {}", built.display()))?;
    fs::copy(
        repo.join("LICENSE"),
        src.join("licenses/LICENSE-strata.txt"),
    )
    .context("copying the repo LICENSE into the NemoChonk stage")?;
    let notice = i
        .strata
        .join("tools/packaging/nemochonk/NOTICE-nemochonk.txt");
    ensure!(
        notice.is_file(),
        "licence notice missing: {}",
        notice.display()
    );
    fs::copy(&notice, src.join("licenses/NOTICE-nemochonk.txt"))
        .with_context(|| format!("copying {}", notice.display()))?;
    run_log(
        &mut collect_libs_command(
            &i.strata,
            &src.join("strata-nemochonk"),
            &[hip.join("lib").as_path()],
            "",
            &src,
            hip,
            &i.archs,
        ),
        &nemochonk_log,
        true,
    )
    .context("collect_libs.py failed for nemochonk")?;
    // The elf check refuses a RUNPATH naming the build machine's dirs; build.py's hip branch answers
    // it with $ORIGIN on the staged program and every staged library.
    let mut staged = vec![src.join("strata-nemochonk")];
    for entry in fs::read_dir(&src)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().is_ok_and(|t| t.is_file())
            && (name.ends_with(".so") || name.contains(".so."))
        {
            staged.push(entry.path());
        }
    }
    for file in &staged {
        run_log(
            cmd("patchelf").args(["--set-rpath", "$ORIGIN"]).arg(file),
            &nemochonk_log,
            true,
        )
        .with_context(|| format!("patchelf failed for {}", file.display()))?;
    }
    run_log(
        &mut nemochonk_package_command(&i.build(&extra)),
        &nemochonk_log,
        true,
    )
    .context("package_engine.py failed for nemochonk")?;
    let pkg = nemochonk_package_dir(&i.layout, &i.version);
    // The licence-notice rule for libomp.so, as at packaging time: verify_pkg.py's licence check
    // calls lib_notices.missing, which refuses a bundled library with no rule.
    run_log(
        Command::new("python3")
            .arg(repo.join(VERIFY_WRAP))
            .arg(&i.strata)
            .arg(&pkg),
        &nemochonk_log,
        true,
    )
    .context("verify_pkg.py failed for nemochonk")?;
    ensure!(
        util::is_executable(&pkg.join("strata-nemochonk")),
        "no strata-nemochonk program in {}: see {}",
        pkg.display(),
        nemochonk_log.display()
    );
    ensure!(
        pkg.join("engine-component.json").is_file(),
        "no engine-component.json in {}: see {}",
        pkg.display(),
        nemochonk_log.display()
    );
    ui::ok(format!("NemoChonk engine: {}", pkg.display()));

    Ok(Engine {
        engine_dir: stage,
        kpack: Some(layout.kpack()),
        shapes: Some(layout.shapes()),
        targets: format!("HIP {}", section.gpu_targets),
        dist: format!("TheRock ROCm {}", dist_version(hip)),
    })
}

/// The CUDA engine (02-build.sh, cuda): build_cuda_linux.sh with the dist's nvcc first on PATH.
fn cuda_engine(i: &Inputs, section: &StrataSection) -> Result<Engine> {
    let cuda = PathBuf::from(&section.cuda_path);
    let layout = &i.layout;
    ensure!(
        util::is_executable(&cuda.join("bin/nvcc")),
        "the CUDA dist recorded for strata ({}) is gone: run cargo run -p xtask -- configure again",
        cuda.display()
    );

    ui::warn("  === Engine (CUDA) ===");
    ui::head(format!(
        "Building {} for sm {}, CUDA {}",
        section.cuda_variant,
        section.cuda_archs,
        dist_version(&cuda)
    ));
    let mut extra = section.cmake_extra.clone();
    if section.lto {
        push_arg(&mut extra, "-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON");
    }
    let _sccache = sccache_daemon(&extra);

    util::remove_all(&layout.cuda_pkg())?;
    let log = layout.backend_root.join("engine.log");
    ui::dim(format!("progress: tail -f {}", log.display()));
    run_log(
        &mut cuda_engine_command(
            &i.build(&extra),
            &cuda,
            &section.cuda_variant,
            &section.cuda_archs,
        ),
        &log,
        false,
    )?;
    let engine_dir = cuda_engine_dir(&layout.cuda_pkg()).with_context(|| {
        format!(
            "CUDA engine build failed: no strata binary under {}, see {}",
            layout.cuda_pkg().display(),
            log.display()
        )
    })?;
    Ok(Engine {
        engine_dir,
        kpack: None,
        shapes: None,
        targets: format!("CUDA sm {}", section.cuda_archs),
        dist: format!("CUDA {}", dist_version(&cuda)),
    })
}

/// The folder of the CUDA package that holds a `strata` binary (pkg/<name>/strata), first by name.
fn cuda_engine_dir(pkg: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(pkg)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("strata").is_file())
        .collect();
    dirs.sort();
    dirs.into_iter().next()
}

/// The Terminal archive through package_terminal.py (its cache under the build root); the older
/// archives of the same platform are removed first. Returns the archive written.
fn terminal(layout: &StrataLayout, commit: &str, build_root: &Path) -> Result<PathBuf> {
    let dir = layout.terminal();
    let is_archive =
        |n: &str| n.starts_with("strata-terminal-") && n.ends_with("-linux-x86_64.tar.gz");
    for old in names_in(&dir, "strata-terminal-")?
        .iter()
        .filter(|n| is_archive(n))
    {
        fs::remove_file(dir.join(old))?;
    }
    let log = layout.backend_root.join("terminal.log");
    run_log(
        &mut terminal_command(&layout.clone, &dir, &build_root.join("cache"), commit),
        &log,
        false,
    )
    .context("package_terminal.py failed")?;
    names_in(&dir, "strata-terminal-")?
        .into_iter()
        .find(|n| is_archive(n))
        .map(|n| dir.join(n))
        .with_context(|| {
            format!(
                "package_terminal.py wrote no archive into {}",
                dir.display()
            )
        })
}

/// The build-info.sh the package phase reads: what the last build of the backend is.
fn build_info_text(backend: &str, src: &Source, engine: &Engine, archive: &Path) -> String {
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
#[path = "build_strata_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "build_strata_patch_tests.rs"]
mod patch_tests;
