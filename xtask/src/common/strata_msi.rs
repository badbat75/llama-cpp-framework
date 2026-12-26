//! `package strata` on Windows, all but the processes (ARCHITECTURE.md section (12), "S10f: our MSI",
//! points 1, 2, 6 and 10): the builds it takes, the trees `installer/strata.wxs` harvests and what it
//! is given. What reads a program's import table is the caller's, so the tests run on every OS.

use crate::common::dists::dist_version;
use crate::common::licenses::{libraries_under, stage_strata, Entry, Sources};
use crate::common::llvm_openmp::{self, Pin};
use crate::common::msi;
use crate::common::strata::{layout, StrataSection};
use crate::common::strata_package::{
    backend_name, package_name, package_version, read_any_build_info, BuildInfo, CORE,
};
use crate::common::strata_windows::{engine_dirs, steps, Inputs};
use crate::common::util::{gfx_arch, repo_root};
use crate::common::vc_runtime;
use crate::common::versions_share;
use crate::common::windows_imports::{self, is_pe};
use crate::Backend;
use anyhow::{bail, ensure, Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Where the libraries a backend needs are taken from.
pub struct Libraries<'a> {
    /// The ROCm dist (hip) or the CUDA one (cuda).
    pub dist: &'a Path,
    /// Visual Studio's redist folder (`vc_runtime::redist_dir`).
    pub redist: &'a Path,
    /// The folder of LLVM's OpenMP runtime (`llvm_openmp::find`) and its pin.
    pub openmp: &'a Path,
    pub openmp_pin: &'a Pin,
}

/// What the installer's defines are made of.
pub struct Package<'a> {
    /// Strata's release tag.
    pub tag: &'a str,
    /// The framework's version of this tree.
    pub framework: &'a str,
    /// The tree of the required part.
    pub core: &'a Path,
    /// The tree of each backend the package holds.
    pub trees: &'a [(Backend, PathBuf)],
    pub license_rtf: &'a Path,
    /// The bytes of all the trees.
    pub payload: u64,
}

/// The builds under `build_root` a package is made of: `backend`'s, or both. Refuses a build that is
/// missing or not whole, and two of different Strata commits.
pub fn builds(build_root: &Path, backend: Option<Backend>) -> Result<Vec<(Backend, BuildInfo)>> {
    let wanted = match backend {
        Some(b) => vec![b],
        None => vec![Backend::Hip, Backend::Cuda],
    };
    let mut found = Vec::new();
    for backend in wanted {
        let info = read_any_build_info(&layout(build_root, backend).build_info(), backend)?;
        check_whole(build_root, backend, &info)?;
        found.push((backend, info));
    }
    if let [(_, hip), (_, cuda)] = &found[..] {
        ensure!(
            (&hip.tag, &hip.commit) == (&cuda.tag, &cuda.commit),
            "the builds are of two revisions of Strata, hip of {} ({}) and cuda of {} ({}): run xtask build strata again for the older one",
            hip.tag,
            hip.commit,
            cuda.tag,
            cuda.commit
        );
    }
    Ok(found)
}

/// Refuses a build that lacks a file its steps leave.
fn check_whole(build_root: &Path, backend: Backend, info: &BuildInfo) -> Result<()> {
    let layout = layout(build_root, backend);
    // Only where the files go is read: that depends on the version alone.
    let inputs = Inputs {
        strata: &layout.clone,
        layout: &layout,
        section: &StrataSection::default(),
        cuda: Path::new(""),
        openmp: Path::new(""),
        version: &info.engine_version,
        sccache_version: "",
    };
    let programs = steps(&inputs, backend)
        .into_iter()
        .flat_map(|step| step.products)
        .flat_map(|product| product.staged);
    let records = engine_dirs(&inputs, backend)
        .into_iter()
        .map(|(_, dir)| dir.join("BUILD.json"));
    for file in programs
        .chain(records)
        .chain([info.terminal_archive.clone()])
    {
        ensure!(
            file.is_file(),
            "the {name} build is not whole, it has no {}: run xtask build strata --backend {name} again",
            file.display(),
            name = backend_name(backend)
        );
    }
    Ok(())
}

/// Every file under `dir`, at any depth.
pub fn files_under(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
            let entry = entry?;
            match entry.file_type()?.is_dir() {
                true => dirs.push(entry.path()),
                false => files.push(entry.path()),
            }
        }
    }
    files.sort();
    Ok(files)
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to.parent().unwrap_or(to))?;
    fs::copy(from, to)
        .with_context(|| format!("copying {} to {}", from.display(), to.display()))?;
    Ok(())
}

/// Copies the files of `from` that `wanted` takes, by their path in it, to `to`; never debug symbols.
fn copy_tree(from: &Path, to: &Path, wanted: impl Fn(&Path) -> bool) -> Result<()> {
    for file in files_under(from)? {
        let rel = file.strip_prefix(from)?;
        let symbols = rel
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdb"));
        if !symbols && wanted(rel) {
            copy(&file, &to.join(rel))?;
        }
    }
    Ok(())
}

/// The programs and libraries under `dir`, by the folder that holds them.
fn programs_by_folder(dir: &Path) -> Result<BTreeMap<PathBuf, Vec<PathBuf>>> {
    let mut folders: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for file in files_under(dir)?.into_iter().filter(|f| is_pe(f)) {
        let folder = file.parent().unwrap_or(dir).to_path_buf();
        folders.entry(folder).or_default().push(file);
    }
    Ok(folders)
}

/// Libraries to copy: the name in lower case, the file.
type Found = BTreeMap<String, PathBuf>;

/// What `files` import and `find` has a file for, and what those import in turn.
fn closure<'a>(
    files: impl IntoIterator<Item = &'a PathBuf>,
    find: impl Fn(&str) -> Option<PathBuf>,
    imports_of: impl Fn(&Path) -> Result<Vec<String>>,
) -> Result<Found> {
    let mut found = Found::new();
    let mut pending: Vec<PathBuf> = files.into_iter().cloned().collect();
    while let Some(file) = pending.pop() {
        for name in imports_of(&file)? {
            let key = name.to_ascii_lowercase();
            if found.contains_key(&key) {
                continue;
            }
            if let Some(from) = find(&name) {
                pending.push(from.clone());
                found.insert(key, from);
            }
        }
    }
    Ok(found)
}

fn copy_libraries(found: &Found, to: &Path) -> Result<()> {
    for file in found.values() {
        copy(file, &to.join(file.file_name().unwrap_or_default()))?;
    }
    Ok(())
}

/// The HIP runtime in the dist's `bin`, with what it imports there. No import shows `amd_comgr`: the
/// runtime asks for it by name.
fn hip_runtime(bin: &Path, imports_of: impl Fn(&Path) -> Result<Vec<String>>) -> Result<Found> {
    let mut runtime = Found::new();
    for prefix in ["amdhip64_", "amd_comgr"] {
        let before = runtime.len();
        for entry in fs::read_dir(bin).with_context(|| format!("reading {}", bin.display()))? {
            let file = entry?.path();
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let name = name.to_ascii_lowercase();
            if name.starts_with(prefix) && name.ends_with(".dll") {
                runtime.insert(name, file);
            }
        }
        ensure!(
            runtime.len() > before,
            "no {prefix}*.dll in {}: the engines would load the graphics driver's",
            bin.display()
        );
    }
    let seeds: Vec<PathBuf> = runtime.values().cloned().collect();
    runtime.extend(closure(&seeds, |name| in_folder(bin, name), imports_of)?);
    Ok(runtime)
}

fn in_folder(dir: &Path, name: &str) -> Option<PathBuf> {
    Some(dir.join(name)).filter(|file| file.is_file())
}

/// The kernels of the dist that ROCm's libraries in `rocm/bin` look for beside themselves: those of the
/// `families`, and what names no family.
fn copy_kernels(dist: &Path, rocm: &Path, families: &[&str]) -> Result<()> {
    let wanted = |rel: &Path| {
        // A family is a folder of hipBLASLt's and a part of a file's name in rocBLAS'.
        rel.iter().all(|part| {
            gfx_arch(&part.to_string_lossy()).is_none_or(|family| families.contains(&family))
        })
    };
    for library in ["bin/rocblas/library", "bin/hipblaslt/library"] {
        copy_tree(&dist.join(library), &rocm.join(library), wanted)?;
    }
    copy_tree(&dist.join(".kpack"), &rocm.join(".kpack"), |rel| {
        let name = rel.to_string_lossy();
        name.starts_with("blas_lib_") && name.ends_with(".kpack") && wanted(rel)
    })
}

/// Refuses a file of `files` that needs a library neither they nor Windows hold.
fn check_imports<'a>(
    dir: &Path,
    files: impl IntoIterator<Item = &'a PathBuf>,
    imports_of: impl Fn(&Path) -> Result<Vec<String>>,
) -> Result<()> {
    let mut read = Vec::new();
    for file in files {
        read.push((file.strip_prefix(dir)?.to_path_buf(), imports_of(file)?));
    }
    windows_imports::check(&read)
}

/// Lays the tree of one backend in `dir`: the build, `terminal` (the Terminal's archive, unpacked) and
/// every library its programs need. Refuses a program that would not find one of them.
pub fn stage_backend(
    dir: &Path,
    backend: Backend,
    info: &BuildInfo,
    terminal: &Path,
    libraries: &Libraries,
    imports_of: impl Fn(&Path) -> Result<Vec<String>>,
) -> Result<()> {
    let dist = libraries.dist;
    ensure!(
        info.dist.split_whitespace().last() == Some(dist_version(dist).as_str()),
        "the {} build was made with {}, and the dist found is {}: build it again, or install that dist",
        backend_name(backend),
        info.dist,
        dist.display()
    );
    let root = dir.join(backend_name(backend));
    let (engine, shapes) = (root.join("engine"), root.join("shapes"));
    copy_tree(&info.engine_dir, &engine, |_| true)?;
    if let Some(from) = &info.shapes_dir {
        copy_tree(from, &shapes, |_| true)?;
    }

    let mut folders = programs_by_folder(&engine)?;
    if shapes.is_dir() {
        folders.extend(programs_by_folder(&shapes)?);
    }
    let rocm = engine.join("rocm");
    // `runtime` goes beside the programs of every folder; `shared` is there once.
    let (runtime, shared) = match backend {
        Backend::Hip => {
            let bin = dist.join("bin");
            let runtime = hip_runtime(&bin, &imports_of)?;
            let shared = closure(
                folders.values().flatten(),
                |name| {
                    in_folder(&bin, name)
                        .filter(|_| !runtime.contains_key(&name.to_ascii_lowercase()))
                },
                &imports_of,
            )?;
            let families = info.targets.trim_start_matches("HIP ").split(';');
            copy_kernels(dist, &rocm, &families.collect::<Vec<_>>())?;
            (runtime, shared)
        }
        Backend::Cuda => {
            let bin = dist.join("bin").join("x64");
            let find = |name: &str| in_folder(&bin, name);
            let runtime = closure(folders.values().flatten(), find, &imports_of)?;
            (runtime, Found::new())
        }
    };
    copy_libraries(&shared, &rocm.join("bin"))?;

    // The C++ runtime and OpenMP's, of the folder's programs and of the libraries above.
    let find = |name: &str| match name.eq_ignore_ascii_case(llvm_openmp::DLL) {
        true => in_folder(libraries.openmp, llvm_openmp::DLL),
        false => vc_runtime::find(libraries.redist, name),
    };
    for (folder, programs) in &folders {
        let users = programs
            .iter()
            .chain(runtime.values())
            .chain(shared.values());
        copy_libraries(&closure(users, find, &imports_of)?, folder)?;
        copy_libraries(&runtime, folder)?;
        // The copy, not the dist root's file again: that one may change after `find`.
        llvm_openmp::check_staged(folder, libraries.openmp_pin)?;

        // A program finds what is beside it and what is in rocm/bin, nothing else.
        let mut reachable = programs_by_folder(folder)?
            .remove(folder)
            .unwrap_or_default();
        let shared = shared.values().filter_map(|file| file.file_name());
        reachable.extend(shared.map(|name| rocm.join("bin").join(name)));
        check_imports(dir, &reachable, &imports_of)?;
    }

    let current = root.join("terminal").join("current");
    copy_tree(terminal, &current, |_| true)?;
    // Python brings its own libraries.
    let programs = programs_by_folder(&current)?;
    check_imports(dir, programs.values().flatten(), &imports_of)?;

    let version = package_version(&info.tag)?;
    versions_share::stage(&versions(dir), &package_name(backend), &version, &[])
}

/// The folder of the version files in a tree.
fn versions(dir: &Path) -> PathBuf {
    dir.join("share").join("versions")
}

/// Lays the tree of the required part in `dir`: the version file and the licences of what `trees` hold.
/// `strata` is the Strata clone.
pub fn stage_core(
    dir: &Path,
    version: &str,
    trees: &[(Backend, PathBuf)],
    sources: &Sources,
    strata: &Path,
) -> Result<Vec<Entry>> {
    versions_share::stage(&versions(dir), CORE, version, &[])?;
    // Not the Terminal's: it carries the licences of its own beside them.
    // And the starter's: it is in the MSI, not in a tree.
    let libraries: BTreeSet<String> = trees
        .iter()
        .flat_map(|(backend, tree)| {
            let root = tree.join(backend_name(*backend));
            [root.join("engine"), root.join("shapes")]
        })
        .flat_map(|folder| libraries_under(&folder))
        .chain([msi::STARTER_DLL.to_string()])
        .collect();
    let libraries: Vec<String> = libraries.into_iter().collect();
    let nemochonk = trees.iter().any(|(backend, _)| *backend == Backend::Hip);
    stage_strata(&licences(dir), &libraries, sources, strata, nemochonk)
}

/// The folder of the licences in the tree of the required part.
pub fn licences(dir: &Path) -> PathBuf {
    dir.join("share").join("licenses")
}

/// What `installer/strata.wxs` is given; `encode` turns a script's text into its value.
pub fn defines(
    package: &Package,
    encode: impl Fn(&str) -> String,
) -> Result<Vec<(&'static str, String)>> {
    let script = |name: &str| {
        let path = repo_root().join("installer").join(name);
        fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))
    };
    let mut defines = vec![
        ("Version", msi::strata_product_version(package.tag)?),
        ("PackageVersion", package_version(package.tag)?),
        ("FrameworkMin", package.framework.to_string()),
        ("StagingDir", package.core.display().to_string()),
        (
            "EstimatedSizeKb",
            package.payload.div_ceil(1024).to_string(),
        ),
        ("LicenseRtf", package.license_rtf.display().to_string()),
    ];
    for (backend, tree) in package.trees {
        let name = match backend {
            Backend::Hip => "HipDir",
            Backend::Cuda => "CudaDir",
        };
        defines.push((name, tree.display().to_string()));
    }
    for (name, file) in [
        ("StopInstancesCmd", "msi-strata-stop-instances.ps1"),
        ("StartInstancesCmd", "msi-strata-start-instances.ps1"),
        ("RemoveInstancesCmd", "msi-strata-remove-instances.ps1"),
        ("RestartManagerCmd", "msi-strata-restart-manager.ps1"),
    ] {
        defines.push((name, encode(&script(file)?)));
    }
    let check = script("msi-check-data-roots.ps1")?;
    for (name, text) in msi::data_roots_vars(msi::STRATA_WXS, &check) {
        defines.push((name, encode(&text)));
    }
    Ok(defines)
}

/// Refuses an MSI that cannot be one file of a GitHub release.
pub fn check_size(file: &str, bytes: u64) -> Result<()> {
    let options = "fewer card families (StrataGpuTargets, StrataCudaArchs), or a package for each backend (--backend)";
    msi::check_size(file, bytes, options)
}

/// Refuses a program Windows does not load (`msi::windows_loads_image`), by its `SizeOfImage`.
pub fn check_images(programs: &[(PathBuf, u32)]) -> Result<()> {
    for (program, image) in programs {
        if !msi::windows_loads_image(*image) {
            bail!(
                "{} is an image of {image} bytes: Windows does not load one this large (error 193). Build it for fewer card families (StrataGpuTargets, StrataCudaArchs)",
                program.display()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "strata_msi_tests.rs"]
mod tests;
