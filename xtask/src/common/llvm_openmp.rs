//! LLVM's OpenMP runtime, which the Windows engines link in place of Visual
//! Studio's (that one may not be shipped): the pin of
//! `installer/llvm-openmp.psd1`, its files in the dist root and the CMake
//! argument (ARCHITECTURE.md, "The Windows packages carry every library they
//! need").

use super::util;
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

/// The runtime, as the engine's libraries import it.
pub const DLL: &str = "libomp.dll";
const IMPORT_LIBRARY: &str = "libomp.lib";

/// `installer/llvm-openmp.psd1`: LLVM's release and the archive it is taken from.
#[derive(Debug)]
pub struct Pin {
    pub version: String,
    // The archive is the prerequisites script's, which reads the file itself.
    #[cfg_attr(not(test), allow(dead_code))]
    pub url: String,
    #[cfg_attr(not(test), allow(dead_code))]
    pub sha256: String,
    /// Of `libomp.dll`.
    pub dll_sha256: String,
    /// Of `libomp.lib`.
    pub lib_sha256: String,
}

/// The pin in the text of its file; a key that is missing or empty is named.
pub fn pin(text: &str) -> Result<Pin> {
    let field = |key: &str| {
        text.lines()
            .filter_map(|line| line.split_once('='))
            .find(|(name, _)| name.trim() == key)
            .and_then(|(_, value)| value.trim().strip_prefix('\'')?.strip_suffix('\''))
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .with_context(|| format!("installer/llvm-openmp.psd1: {key} is missing or empty"))
    };
    Ok(Pin {
        version: field("Version")?,
        url: field("Url")?,
        sha256: field("Sha256")?,
        dll_sha256: field("DllSha256")?,
        lib_sha256: field("LibSha256")?,
    })
}

/// What `installer/llvm-openmp.psd1` pins.
#[cfg(windows)]
pub fn pinned() -> Result<Pin> {
    let path = util::repo_root().join("installer").join("llvm-openmp.psd1");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    pin(&text)
}

/// The folder of the pinned version, `<dist_root>/LLVM-OpenMP/<version>/windows`,
/// with its three files; a missing one is named, and so is one of the two that
/// are linked when it is not the pinned one: other accounts may write there.
pub fn find(dist_root: &Path, pin: &Pin) -> Result<PathBuf> {
    let version = &pin.version;
    let dir = dist_root.join("LLVM-OpenMP").join(version).join("windows");
    for file in [DLL, IMPORT_LIBRARY, "omp.h"] {
        if !dir.join(file).is_file() {
            bail!(
                "{file} of LLVM's OpenMP runtime {version} is not in {}: run scripts\\00-install-prerequisites.ps1, which puts it there",
                dir.display()
            );
        }
    }
    for (file, sha256) in [(DLL, &pin.dll_sha256), (IMPORT_LIBRARY, &pin.lib_sha256)] {
        if !util::sha256_matches(&dir.join(file), sha256) {
            bail!(
                "{file} in {} is not the one installer/llvm-openmp.psd1 pins (its SHA-256 differs): run scripts\\00-install-prerequisites.ps1, which lays it again",
                dir.display()
            );
        }
    }
    Ok(dir)
}

/// Refuses a runtime staged in `stage_bin`, which is what enters the MSI, that is not the
/// pinned one. A missing one is the import guard's to refuse.
pub fn check_staged(stage_bin: &Path, pin: &Pin) -> Result<()> {
    let file = stage_bin.join(DLL);
    if file.exists() && !util::sha256_matches(&file, &pin.dll_sha256) {
        bail!(
            "{} is not the {DLL} installer/llvm-openmp.psd1 pins (its SHA-256 differs): it changed after it was checked in the dist root, so nothing is packaged",
            file.display()
        );
    }
    Ok(())
}

/// The import library in `dir`, as CMake writes paths.
fn import_library(dir: &Path) -> String {
    format!(
        "{}/{IMPORT_LIBRARY}",
        dir.display().to_string().replace('\\', "/")
    )
}

/// Makes CMake link the runtime in `dir`.
pub fn cmake_arg(dir: &Path) -> String {
    format!("-DOpenMP_libomp_LIBRARY:FILEPATH={}", import_library(dir))
}

/// Is `cached`, the library a build's CMake cache names (empty when it names
/// none), another one than that of `dir`?
pub fn moved(cached: &str, dir: &Path) -> bool {
    !cached.is_empty()
        && !cached
            .replace('\\', "/")
            .eq_ignore_ascii_case(&import_library(dir))
}

#[cfg(test)]
#[path = "llvm_openmp_tests.rs"]
mod tests;
