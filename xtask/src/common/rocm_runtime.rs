//! The ROCm runtime package, named by its dist, and the links the engine's
//! packages hold into it (ARCHITECTURE.md, "One copy of the GPU runtimes for
//! every engine").

use crate::common::licenses;
pub use crate::common::rocm_package::{package, PACKAGE_PREFIX, REVISION};
use crate::common::util::{cmd, run};
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// The build revision of `llama.cpp-rocm` on the same dist.
macro_rules! links_revision {
    () => {
        "1"
    };
}

/// The `.rpm` Release of `llama.cpp-rocm` as links. It starts with a digit:
/// rpm ranks letters below digits, and the package before the links has a
/// numeric release.
pub const LINKS_RPM_RELEASE: &str = concat!("1.pai", links_revision!());

/// The folder of the engine's libraries and runtimes, under a package root.
const BASE: &str = "usr/lib/private-ai";

/// The libraries of the dist that only the other engine loads.
const OTHER_ENGINE: [&str; 2] = ["libhiprtc.so.7", "libhiprtc-builtins.so.7"];

/// The version of `llama.cpp-rocm` once it is links into the runtime of `dist`.
pub fn linked_version(dist: &str) -> String {
    format!("{dist}+pai{}", links_revision!())
}

/// The files and links under `dir`, at any depth, not following links.
fn files_under(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                dirs.push(entry.path());
            } else {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Writes under `runtime_root` the payload of `private-ai-rocm-<dist>`: the
/// ROCm files staged in `rocm_root`, and the libraries of the dist at `hip`
/// that only the other engine loads.
pub fn build_runtime(rocm_root: &Path, hip: &Path, runtime_root: &Path, dist: &str) -> Result<()> {
    let base = rocm_root.join(BASE);
    let into = runtime_root.join(BASE).join("rocm").join(dist);
    for from in files_under(&base)? {
        let to = into.join(from.strip_prefix(&base)?);
        fs::create_dir_all(to.parent().expect("a file has a folder"))?;
        if from.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(&from)?, &to)?;
        } else {
            // Its own inode (a reflink where the filesystem has them): what
            // happens to the package's file must not reach the runtime's.
            fs::copy(&from, &to).with_context(|| format!("copying {}", from.display()))?;
        }
    }
    fs::create_dir_all(into.join("lib"))?;
    for name in OTHER_ENGINE {
        let from = hip.join("lib").join(name);
        fs::copy(&from, into.join("lib").join(name))
            .with_context(|| format!("copying {}", from.display()))?;
    }
    Ok(())
}

/// Whether `shipped` is `held` once a copy of `held` (written at `scratch`)
/// has RUNPATH `$ORIGIN`.
fn equal_but_for_runpath(shipped: &[u8], held: &Path, scratch: &Path) -> Result<bool> {
    if !shipped.starts_with(b"\x7fELF") {
        return Ok(false);
    }
    fs::copy(held, scratch)?;
    // A file patchelf cannot take is a file that differs.
    let patched = run(cmd("patchelf")
        .args(["--set-rpath", "$ORIGIN"])
        .arg(scratch))
    .is_ok();
    let equal = patched && fs::read(scratch)? == shipped;
    fs::remove_file(scratch)?;
    Ok(equal)
}

/// Replaces each file of `package_root` that the runtime of `dist` under
/// `runtime_root` holds with a link to it, after comparing the two.
pub fn link(package_root: &Path, runtime_root: &Path, dist: &str) -> Result<()> {
    let base = package_root.join(BASE);
    let runtime = runtime_root.join(BASE).join("rocm").join(dist);
    let scratch = runtime_root.with_extension("runpath");
    for file in files_under(&base)? {
        let rel = file.strip_prefix(&base)?;
        let held = runtime.join(rel);
        if file.is_symlink() || !held.is_file() {
            continue;
        }
        // Relative, both ends being under the same folder.
        let mut target: PathBuf = rel.components().skip(1).map(|_| "..").collect();
        target.extend(["rocm", dist]);
        target.push(rel);
        replace_with_link(&file, &held, &target, &scratch, dist)?;
    }
    Ok(())
}

/// Replaces `file` with a link to `target`, where `held` of the runtime of
/// `dist` will be, after comparing the two files.
fn replace_with_link(
    file: &Path,
    held: &Path,
    target: &Path,
    scratch: &Path,
    dist: &str,
) -> Result<()> {
    let shipped = fs::read(file)?;
    if shipped != fs::read(held)? && !equal_but_for_runpath(&shipped, held, scratch)? {
        bail!(
            "{} differs from the file of {} by more than its RUNPATH",
            file.display(),
            package(dist)
        );
    }
    fs::remove_file(file)?;
    std::os::unix::fs::symlink(target, file).with_context(|| format!("linking {}", file.display()))
}

/// The file of the runtime at `runtime` for the engine file `file`: a kernel
/// file by its path from its kernel store, a `.kpack` archive and a library by
/// name.
fn held_by(runtime: &Path, file: &Path) -> Option<PathBuf> {
    let parts: Vec<&str> = file.iter().filter_map(|p| p.to_str()).collect();
    let name = *parts.last()?;
    let store = parts
        .windows(2)
        .position(|w| matches!(w[0], "rocblas" | "hipblaslt") && w[1] == "library");
    let candidates = if let Some(at) = store {
        vec![Path::new("lib").join(parts[at..].join("/"))]
    } else if matches!(parts.iter().rev().nth(1), Some(&"kpack" | &".kpack")) {
        vec![Path::new(".kpack").join(name)]
    } else if name.ends_with(".so") || name.contains(".so.") {
        ["lib", "lib/rocm_sysdeps/lib"]
            .map(|dir| Path::new(dir).join(name))
            .to_vec()
    } else {
        Vec::new()
    };
    candidates
        .into_iter()
        .find(|rel| runtime.join(rel).is_file())
}

/// Replaces each engine file, kernel file and `.kpack` archive under
/// `package_root`'s `opt/strata/<backend>/` that the runtime of `dist` under
/// `runtime_root` holds with a link to it, after comparing the two. The
/// Terminal is left alone.
pub fn link_engine(package_root: &Path, runtime_root: &Path, dist: &str) -> Result<()> {
    let held_dir = Path::new(BASE).join("rocm").join(dist);
    let runtime = runtime_root.join(&held_dir);
    let scratch = runtime_root.with_extension("runpath");
    let strata = package_root.join("opt/strata");
    for backend in fs::read_dir(&strata).with_context(|| format!("reading {}", strata.display()))? {
        let backend = backend?.path();
        for part in ["engine", "shapes", ".kpack"] {
            let dir = backend.join(part);
            if !dir.is_dir() {
                continue;
            }
            for file in files_under(&dir)? {
                if file.is_symlink() {
                    continue;
                }
                let Some(rel) = held_by(&runtime, file.strip_prefix(&backend)?) else {
                    // A library of the dist left real means a stale runtime.
                    let name = file.file_name().unwrap_or_default().to_string_lossy();
                    if (name.ends_with(".so") || name.contains(".so."))
                        && name != "libomp.so"
                        && !licenses::is_llama_cpp(&name)
                    {
                        bail!(
                            "{} is not in {}: run cargo run -p xtask -- package llama.cpp to build it again",
                            file.display(),
                            package(dist)
                        );
                    }
                    continue;
                };
                // Relative: up to the package root, then down.
                let folder = file.strip_prefix(package_root)?.components().skip(1);
                let target: PathBuf = folder
                    .map(|_| Path::new(".."))
                    .chain([held_dir.as_path(), rel.as_path()])
                    .collect();
                replace_with_link(&file, &runtime.join(&rel), &target, &scratch, dist)?;
            }
        }
    }
    Ok(())
}

/// Refuses llama.cpp's `gpu_targets` (they name the kernels the runtime
/// holds) that lack one of Strata's.
pub fn targets_cover(llama: &str, strata: &str) -> Result<()> {
    let held: Vec<&str> = llama.split(';').collect();
    let missing: Vec<&str> = strata
        .split(';')
        .filter(|target| !target.is_empty() && !held.contains(target))
        .collect();
    if !missing.is_empty() {
        bail!(
            "the ROCm runtime has no kernels for {}, which Strata is built for: add them to gpu_targets in build/linux/config-build.toml and run cargo run -p xtask -- package llama.cpp",
            missing.join(", ")
        );
    }
    Ok(())
}

/// The `.deb` control file of the runtime package of `dist`.
pub fn deb_control(
    dist: &str,
    arch: &str,
    maintainer: &str,
    installed_size: &str,
    depends: &str,
) -> String {
    let depends = if depends.is_empty() {
        String::new()
    } else {
        format!("Depends: {depends}\n")
    };
    format!(
        "Package: {}\nVersion: {REVISION}\nArchitecture: {arch}\nMaintainer: {maintainer}\n\
         Installed-Size: {installed_size}\n{depends}Section: utils\nPriority: optional\n\
         Description: ROCm {dist} runtime and kernels for the Private AI engines\n \
         The ROCm runtime libraries and kernel files the engines' packages link to.\n",
        package(dist)
    )
}

/// The names of the libraries under `root`, as alternatives of a regular
/// expression. libomp is named too: it comes with llama.cpp, not from the
/// system.
fn library_stems(root: &Path) -> String {
    let mut stems: std::collections::BTreeSet<String> = files_under(&root.join(BASE))
        .unwrap_or_default()
        .iter()
        .filter_map(|p| p.file_name()?.to_str())
        .filter(|n| n.starts_with("lib"))
        .filter_map(|n| Some(n[..n.find(".so")?].to_string()))
        .map(|stem| stem.replace('+', "\\\\+").replace('.', "\\\\."))
        .collect();
    stems.insert("libomp".into());
    stems.into_iter().collect::<Vec<_>>().join("|")
}

/// The `.spec` of the runtime package of `dist`, whose payload is `root`.
pub fn rpm_spec(dist: &str, license: &str, root: &Path) -> String {
    let package = package(dist);
    let files: String = [
        format!("{BASE}/rocm/{dist}"),
        format!("usr/share/doc/{package}"),
        format!("usr/share/private-ai/licenses/rocm-{dist}"),
    ]
    .iter()
    .filter(|dir| root.join(dir).is_dir())
    .map(|dir| format!("/{dir}\n"))
    .collect();
    format!(
        r#"Name:           {package}
Version:        {REVISION}
Release:        1
Summary:        ROCm {dist} runtime and kernels for the Private AI engines
License:        {license}

%global debug_package %{{nil}}
%global __strip /bin/true
%global __os_install_post %{{nil}}
%global _build_id_links none
%global _binary_payload w3T0.zstdio
%global __provides_exclude_from ^/{BASE}/.*$
%global __requires_exclude ^({libraries})\\.so

%description
The ROCm runtime libraries and kernel files the engines' packages link to.

%install
cp -a "{root}/." "%{{buildroot}}/"

%files
%defattr(-,root,root,-)
{files}"#,
        libraries = library_stems(root),
        root = root.display(),
    )
}

#[cfg(all(test, target_os = "linux"))]
#[path = "rocm_runtime_tests.rs"]
mod tests;
