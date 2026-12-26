//! `package strata [--backend hip|cuda]` on Windows (ARCHITECTURE.md section (12), "S10f: our MSI"):
//! one MSI of the builds `build strata` left, both backends or the one named, in .\dist\. What it
//! holds is in common/strata_msi.rs; the WiX run is the other packages' (package.rs).

use super::build_llama::load_build_env;
use super::package::{
    build_msi, build_starter, pe_image_size, pe_imports, ready_wix, text_command,
};
use crate::common::licenses::{strata_installer_page, Sources};
use crate::common::llvm_openmp;
use crate::common::msi;
use crate::common::strata::layout;
use crate::common::strata_msi::{
    builds, check_images, check_size, defines, files_under, licences, stage_backend, stage_core,
    Libraries, Package,
};
use crate::common::strata_package::{check_clone, package_name, package_version, CORE};
use crate::common::ui;
use crate::common::util::{self, cmd, run as run_cmd};
use crate::common::vc_runtime;
use crate::common::version;
use crate::common::windows_imports::is_pe;
use crate::Backend;
use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub fn run(backend: Option<Backend>, keep_staging: bool, wix_arg: Option<PathBuf>) -> Result<()> {
    let started = Instant::now();
    let (cfg, dists) = load_build_env()?;
    let build_root = util::build_root();
    let repo = util::repo_root();

    // Everything that can be missing, asked before the staging.
    let builds = builds(&build_root, backend)?;
    let (first, info) = builds.first().context("no backend to package")?;
    let version = package_version(&info.tag)?;
    let clone = layout(&build_root, *first).clone;
    check_clone(&clone, info)?;
    let framework = version::framework()?;
    let wix = ready_wix(&cfg, wix_arg)?;
    let redist = vc_runtime::redist_dir(std::env::var_os("VCToolsRedistDir").as_deref())?;
    let openmp_pin = llvm_openmp::pinned()?;
    let openmp = llvm_openmp::find(&dists.root, &openmp_pin)?;
    let starter = build_starter(&build_root)?;
    ui::head(format!("Strata: {version}"));

    let staging = build_root.join("staging");
    let mut sources = Sources {
        llama_cpp: PathBuf::from(&cfg.llama_cpp_dir),
        ..Default::default()
    };
    let mut trees = Vec::new();
    for (backend, info) in &builds {
        let dist = match backend {
            Backend::Hip => PathBuf::from(cfg.strata_part(*backend)?.hip_path),
            Backend::Cuda => dists.find_cuda().with_context(|| {
                format!("no CUDA toolkit under {}", dists.cuda_root().display())
            })?,
        };
        match backend {
            Backend::Hip => sources.rocm = Some(dist.clone()),
            Backend::Cuda => sources.cuda = Some(dist.clone()),
        }
        ui::head(format!("Staging {}...", package_name(*backend)));
        let unpacked = staging.join("strata-terminal");
        let terminal = unpack(&info.terminal_archive, &unpacked)?;
        let tree = staging.join(package_name(*backend));
        util::remove_all(&tree)?;
        let libraries = Libraries {
            dist: &dist,
            redist: &redist,
            openmp: &openmp,
            openmp_pin: &openmp_pin,
        };
        stage_backend(&tree, *backend, info, &terminal, &libraries, pe_imports)?;
        util::remove_all(&unpacked)?;
        trees.push((*backend, tree));
    }
    let core = staging.join(CORE);
    util::remove_all(&core)?;
    let entries = stage_core(&core, &version, &trees, &sources, &clone)?;
    // Beside the trees: it is shown by the installer, not installed.
    let license_rtf = staging.join("strata.license.rtf");
    fs::write(
        &license_rtf,
        strata_installer_page(&licences(&core), &entries)?,
    )?;

    let mut payload = 0;
    let mut images = Vec::new();
    for tree in trees.iter().map(|(_, tree)| tree).chain([&core]) {
        for file in files_under(tree)? {
            payload += fs::metadata(&file)?.len();
            if is_pe(&file) {
                images.push((
                    file.strip_prefix(tree)?.to_path_buf(),
                    pe_image_size(&file)?,
                ));
            }
        }
    }
    check_images(&images)?;

    let out_dir = repo.join("dist");
    fs::create_dir_all(&out_dir)?;
    let out_file = out_dir.join(msi::strata_file_name(&version, backend, "x64"));
    let package = Package {
        tag: &info.tag,
        framework: &framework,
        core: &core,
        trees: &trees,
        license_rtf: &license_rtf,
        payload,
    };
    let mut given = defines(&package, text_command)?;
    given.push(("StarterDll", starter.display().to_string()));
    ui::head(format!(
        "Building {} ({:.2} GB of payload)...",
        out_file.display(),
        payload as f64 / (1u64 << 30) as f64
    ));
    let bytes = build_msi(
        &wix,
        &repo.join(msi::STRATA_WXS),
        &staging.join("strata.wix-obj"),
        &given,
        &out_file,
        check_size,
    )?;

    if !keep_staging {
        for tree in trees.iter().map(|(_, tree)| tree).chain([&core]) {
            util::remove_all(tree)?;
        }
    }
    let secs = started.elapsed().as_secs();
    ui::say("");
    ui::ok(format!(
        "Installer created: {} ({:.1} MB, {:02}:{:02})",
        out_file.display(),
        bytes as f64 / (1 << 20) as f64,
        secs / 60,
        secs % 60
    ));
    ui::say("");
    Ok(())
}

/// Unpacks the Terminal's zip in `dir`, made afresh, and returns the one folder it holds. Windows' own
/// tar reads a zip; another one first on PATH (Git's) does not.
fn unpack(archive: &Path, dir: &Path) -> Result<PathBuf> {
    util::remove_all(dir)?;
    fs::create_dir_all(dir)?;
    let system = std::env::var_os("SystemRoot").context("SystemRoot is not set")?;
    let tar = Path::new(&system).join(r"System32\tar.exe");
    run_cmd(cmd(tar).arg("-xf").arg(archive).arg("-C").arg(dir))?;
    let mut held = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    let folder = held.pop().filter(|e| held.is_empty() && e.path().is_dir());
    folder
        .map(|e| e.path())
        .with_context(|| format!("{} does not hold one folder alone", archive.display()))
}
