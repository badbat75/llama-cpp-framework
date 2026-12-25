//! `build strata --backend hip|cuda` on Windows (ARCHITECTURE.md section (12), "S10f: our MSI", point
//! 3): xtask runs cmake itself. The command lines and BUILD.json are in common/strata_windows.rs, the
//! checkout, the logged run and build-info.sh in common/strata_build.rs. The dist's libraries are not
//! staged here: the package phase takes them from the dist.

use super::WinConfig;
use crate::common::dists::{dist_version, Dists};
use crate::common::llama::{sccache_version, SccacheDaemon};
use crate::common::llvm_openmp;
use crate::common::strata::{layout, StrataLayout, StrataSection};
use crate::common::strata_build::{build_info_text, run_log, source, Engine, Source};
use crate::common::strata_package::backend_name;
use crate::common::strata_windows::{
    build_json, check_cuda_dist, check_geometry, engine_dirs, hipblaslt_version, recorded_sccache,
    start_sccache, steps, terminal_args, BuildFacts, Inputs, Step,
};
use crate::common::ui;
use crate::common::util::{self, cmd};
use crate::Backend;
use anyhow::{bail, ensure, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// What a tree was configured with, kept in it.
const CONFIGURED: &str = "xtask-configure.txt";

pub fn run(backend: Backend) -> Result<()> {
    let cfg = WinConfig::load()?;
    let section = cfg.strata_part(backend)?;
    let root = Some(Path::new(&cfg.dist_root)).filter(|p| !p.as_os_str().is_empty());
    let dists = Dists::resolve(root, None)?;
    // What the last steps need, asked before the hours of the first ones.
    python()?;
    let dist = match backend {
        Backend::Hip => {
            ensure!(
                Path::new(&section.hip_path).is_dir(),
                "no ROCm dist recorded ({:?}): install one and run cargo run -p xtask -- configure again",
                section.hip_path
            );
            super::hip_env(&cfg);
            std::env::set_var("ROCM_PATH", &section.hip_path);
            PathBuf::from(&section.hip_path)
        }
        Backend::Cuda => {
            let cuda = dists.find_cuda().with_context(|| {
                format!(
                    "no CUDA toolkit under {}: scripts\\00-install-prerequisites.ps1 installs it",
                    dists.cuda_root().display()
                )
            })?;
            check_cuda_dist(&section, &dist_version(&cuda))?;
            std::env::set_var("CUDA_PATH", &cuda);
            util::path_prepend(&cuda.join("bin"), true);
            cuda
        }
    };
    // Only inkling2, a shape of hip, uses OpenMP.
    let openmp = match backend {
        Backend::Hip => llvm_openmp::find(&dists.root, &llvm_openmp::pinned()?)?,
        Backend::Cuda => PathBuf::new(),
    };
    super::vs_env(&cfg)?;

    let build_root = util::build_root();
    let layout = layout(&build_root, backend);
    fs::create_dir_all(layout.engine_out())?;
    fs::create_dir_all(layout.terminal())?;

    ui::say("");
    ui::warn("  === Strata ===");
    let src = source(&layout, &util::repo_root().join("patches").join("strata"))?;
    let sccache_version = recorded_sccache(&section.cmake_extra)
        .map(|sccache| sccache_version(Path::new(sccache)))
        .unwrap_or_default();
    let inputs = Inputs {
        strata: &layout.clone,
        layout: &layout,
        section: &section,
        cuda: &dist,
        openmp: &openmp,
        version: &src.version,
        sccache_version: &sccache_version,
    };
    let engine = engine(&inputs, backend, &src, &section, &dist)?;

    ui::say("");
    ui::warn("  === Terminal ===");
    let archive = terminal(&layout, &src.commit, &build_root)?;
    fs::write(
        layout.build_info(),
        build_info_text(backend_name(backend), &src, &engine, &archive),
    )?;

    ui::say("");
    ui::ok(format!(
        "Build complete: Strata {}, {}",
        src.tag, engine.targets
    ));
    ui::say("");
    Ok(())
}

/// Python 3, which the Terminal's packaging runs on. The name alone proves nothing: without Python,
/// Windows answers it with a link to its store.
fn python() -> Result<()> {
    let version = util::output(cmd("python").arg("--version")).unwrap_or_default();
    ensure!(
        version.starts_with("Python 3."),
        "python on PATH is not a Python 3, and the Strata build needs one for the Terminal"
    );
    Ok(())
}

/// Builds every program of `backend`, then lays the staged tree.
fn engine(
    inputs: &Inputs,
    backend: Backend,
    src: &Source,
    section: &StrataSection,
    dist: &Path,
) -> Result<Engine> {
    let layout = inputs.layout;
    let (archs, targets, dist_name) = match backend {
        Backend::Hip => (
            &section.gpu_targets,
            format!("HIP {}", section.gpu_targets),
            "TheRock ROCm",
        ),
        Backend::Cuda => (
            &section.cuda_archs,
            format!("CUDA sm {}", section.cuda_archs),
            "CUDA",
        ),
    };
    let dist_name = format!("{dist_name} {}", dist_version(dist));

    ui::say("");
    ui::warn("  === Engine ===");
    ui::head(format!(
        "Building for {targets}, {} jobs, {dist_name}",
        section.build_jobs
    ));
    let steps = steps(inputs, backend);
    {
        let _sccache = start_sccache(&section.cmake_extra, SccacheDaemon::start)?;
        for step in &steps {
            build(step)?;
        }
    }
    for step in steps.iter().filter(|s| s.tree.ends_with("q4_lite")) {
        geometry(&step.tree.join("strata.exe"), "q4_lite")?;
    }

    // The old record goes first: a build stopped from here on must not be packaged as the old one.
    util::remove_all(&layout.build_info())?;
    util::remove_all(&layout.stage())?;
    util::remove_all(&layout.shapes())?;
    for product in steps.iter().flat_map(|s| &s.products) {
        for place in &product.staged {
            fs::create_dir_all(place.parent().unwrap_or(place))?;
            fs::copy(&product.built, place)
                .with_context(|| format!("copying {}", product.built.display()))?;
        }
    }
    let hipblaslt = match backend {
        Backend::Hip => Some(dist_hipblaslt(dist)?),
        Backend::Cuda => None,
    };
    let kqp_fix = kqp_fix(inputs.strata, backend)?;
    for (shape, dir) in engine_dirs(inputs, backend) {
        let facts = BuildFacts {
            shape,
            version: &src.version,
            commit: &src.commit,
            archs,
            hipblaslt,
            kqp_fix,
        };
        let json = serde_json::to_string_pretty(&build_json(backend, &facts))?;
        fs::write(dir.join("BUILD.json"), json + "\n")?;
        // The other shapes' programs read no table.
        if let (Some(version), None | Some("q4_lite")) = (hipblaslt, shape) {
            tuning(inputs.strata, &dir, archs, version, &layout.engine_out())?;
        }
    }
    ui::ok(format!("Staged: {}", layout.stage().display()));

    Ok(Engine {
        engine_dir: layout.stage(),
        kpack: None,
        shapes: (backend == Backend::Hip).then(|| layout.shapes()),
        targets,
        dist: dist_name,
    })
}

/// Refuses a program that was not built for the geometry `want`. It loads the dist's libraries,
/// which `hip_env` put on PATH.
fn geometry(program: &Path, want: &str) -> Result<()> {
    let said = util::output(cmd(program).arg("--geometry"))
        .with_context(|| format!("{} --geometry failed", program.display()))?;
    check_geometry(want, &said).with_context(|| program.display().to_string())
}

/// Configures and builds one tree, with cmake's output in a log beside it.
fn build(step: &Step) -> Result<()> {
    let log = step.tree.with_extension("log");
    let programs: Vec<String> = step
        .products
        .iter()
        .filter_map(|p| Some(p.built.file_name()?.to_string_lossy().into_owned()))
        .collect();
    ui::head(format!("{} (log: {})", programs.join(", "), log.display()));

    // A cache keeps a removed define, and some variables (CUDAFLAGS) count only at a tree's first
    // configure: a tree configured any other way, or not to the end, starts again.
    let tools = std::env::var("VCToolsVersion").unwrap_or_default();
    let wanted = format!("{:?}\n{:?}\n{tools}\n", step.configure, step.env);
    let record = step.tree.join(CONFIGURED);
    if fs::read_to_string(&record).ok().as_deref() != Some(&wanted) {
        util::remove_all(&step.tree)?;
    }
    let started = Instant::now();
    let env = || step.env.iter().map(|(k, v)| (k, v));
    run_log(cmd("cmake").args(&step.configure).envs(env()), &log, false)?;
    fs::write(&record, wanted)?;
    run_log(cmd("cmake").args(&step.build).envs(env()), &log, true)?;
    step.check()
        .with_context(|| format!("see {}", log.display()))?;
    ui::dim(format!(
        "  {:.1} min",
        started.elapsed().as_secs_f64() / 60.0
    ));
    Ok(())
}

/// The version of the dist's hipBLASLt.
fn dist_hipblaslt(dist: &Path) -> Result<u32> {
    let header = dist.join(r"include\hipblaslt\hipblaslt-version.h");
    let text =
        fs::read_to_string(&header).with_context(|| format!("reading {}", header.display()))?;
    hipblaslt_version(&text)
        .with_context(|| format!("no hipBLASLt version in {}", header.display()))
}

/// The KQP fixes the source carries: upstream's script prints their level, or nothing.
fn kqp_fix(strata: &Path, backend: Backend) -> Result<Option<u32>> {
    let script = strata.join("tools/packaging/kqp_fix.py");
    let said = util::output(
        cmd("python")
            .arg(&script)
            .arg(backend_name(backend))
            .arg("--repo")
            .arg(strata),
    )
    .with_context(|| format!("{} failed", script.display()))?;
    match said.trim() {
        "" => Ok(None),
        level => Ok(Some(level.parse().with_context(|| {
            format!("{} answered {level:?}", script.display())
        })?)),
    }
}

/// Upstream's tuning tables for these families and this hipBLASLt, in `<dir>/tuning`.
fn tuning(strata: &Path, dir: &Path, archs: &str, version: u32, logs: &Path) -> Result<()> {
    run_log(
        cmd("python")
            .arg(strata.join("tools/packaging/stage_tuning.py"))
            .arg("--stage")
            .arg(dir)
            .args(["--archs", archs, "--version", &version.to_string()]),
        &logs.join("tuning.log"),
        true,
    )
}

/// The Terminal's zip; the older ones are removed first.
fn terminal(layout: &StrataLayout, commit: &str, build_root: &Path) -> Result<PathBuf> {
    let dir = layout.terminal();
    let archives = || -> Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            if name.starts_with("strata-terminal-") && name.ends_with("-windows-x86_64.zip") {
                found.push(dir.join(name));
            }
        }
        Ok(found)
    };
    for old in archives()? {
        fs::remove_file(old)?;
    }
    let cache = build_root.join("cache");
    run_log(
        cmd("python").args(terminal_args(&layout.clone, &dir, &cache, commit)),
        &layout.backend_root.join("terminal.log"),
        false,
    )?;
    match archives()?.pop() {
        Some(archive) => Ok(archive),
        None => bail!(
            "package_terminal.py wrote no archive into {}",
            dir.display()
        ),
    }
}
