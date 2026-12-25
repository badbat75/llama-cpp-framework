//! The Visual C++ runtime a Windows package carries, out of Visual Studio's
//! redist folder of the toolset that built it (ARCHITECTURE.md, "The Windows
//! packages carry every library they need").

use anyhow::{bail, Context, Result};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The redist folder the developer environment names in `VCToolsRedistDir`,
/// which must hold the x64 runtime.
pub fn redist_dir(vc_tools_redist: Option<&OsStr>) -> Result<PathBuf> {
    let dir = vc_tools_redist.map(PathBuf::from).context(
        "Visual Studio's developer environment sets no VCToolsRedistDir, the folder of the C++ runtime the package carries: install the C++ workload",
    )?;
    if find(&dir, "vcruntime140.dll").is_none() {
        bail!(
            "no x64 C++ runtime (vcruntime140.dll) in {}, the folder VCToolsRedistDir names: repair Visual Studio's C++ workload",
            dir.display()
        );
    }
    Ok(dir)
}

/// The library `name` in the x64 runtime of `redist`, whatever its case. Never
/// one of `debug_nonredist`, which may not be shipped: that folder is beside
/// `x64`, the only one looked in.
pub fn find(redist: &Path, name: &str) -> Option<PathBuf> {
    let files = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten();
    files(redist.join("x64"))
        .flat_map(|part| files(part.path()))
        .find(|file| file.file_name().eq_ignore_ascii_case(name))
        .map(|file| file.path())
}

#[cfg(test)]
#[path = "vc_runtime_tests.rs"]
mod tests;
