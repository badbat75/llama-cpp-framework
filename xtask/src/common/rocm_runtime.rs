//! The ROCm runtime package, named by its dist, and the links the engine's
//! packages hold into it (ARCHITECTURE.md, "One copy of the GPU runtimes for
//! every engine").

use crate::common::util::{cmd, run};
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// The start of the runtime package's name; the dist follows.
pub const PACKAGE_PREFIX: &str = "private-ai-rocm-";

/// The version of the runtime package: raised when its file set changes for
/// the same dist.
pub const REVISION: u32 = 1;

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

/// The name of the runtime package of `dist`.
pub fn package(dist: &str) -> String {
    format!("{PACKAGE_PREFIX}{dist}")
}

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
        let shipped = fs::read(&file)?;
        if shipped != fs::read(&held)? && !equal_but_for_runpath(&shipped, &held, &scratch)? {
            bail!(
                "{} differs from the file of {} by more than its RUNPATH",
                file.display(),
                package(dist)
            );
        }
        // Relative, both ends being under the same folder.
        let mut target: PathBuf = rel.components().skip(1).map(|_| "..").collect();
        target.extend(["rocm", dist]);
        target.push(rel);
        fs::remove_file(&file)?;
        std::os::unix::fs::symlink(&target, &file)
            .with_context(|| format!("linking {}", file.display()))?;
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
