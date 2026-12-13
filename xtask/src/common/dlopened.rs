//! The profiler's attach family, dlopened by the register at attach time:
//! the Windows package stages them beside the register's DLL, the import
//! walk cannot see them. The Linux twin is `with_dlopened` in
//! `xtask/src/linux/package.rs` (189071dc); this one is the Windows naming
//! of the attach family, copied from the dist's `bin\`.

use anyhow::Result;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// The attach family's names as the Windows dist keeps them in its `bin\`:
/// the libraries the register LoadLibrarys at attach time
/// (`ROCP_TOOL_ATTACH=1`).
pub const ATTACH_FAMILY: [&str; 3] = [
    "rocprofiler-sdk.dll",
    "rocprofiler-sdk-attach.dll",
    "rocprofiler-sdk-rocattach.dll",
];

/// The register's DLL, the gate of the walk: the family joins only with it
/// staged, the register being what LoadLibrarys them.
const REGISTER: &str = "rocprofiler-register.dll";

/// The dlopened profiler libraries join the staged `bin\` only with the
/// register's DLL in it: no PE import of any staged binary shows them, the
/// register LoadLibrarying them at attach time (`ROCP_TOOL_ATTACH=1`), so
/// the import walk cannot find them. Each name the dist's `bin\` keeps is
/// copied flat into the staged `bin\` beside the register, and its own PE
/// import closure (`imports_of`, the names resolved inside the dist) joins
/// too. The names, as the Windows dist keeps them in its `bin\`:
/// `rocprofiler-sdk.dll`, `rocprofiler-sdk-attach.dll` and
/// `rocprofiler-sdk-rocattach.dll`; a dist that keeps one stages it, one it
/// does not keeps. A staged `bin\` without the register, or a dist without
/// one of the libraries, adds nothing for it.
pub fn with_dlopened(
    stage_bin: &Path,
    dist_bin: &Path,
    imports_of: impl Fn(&Path) -> Result<Vec<String>>,
) -> Result<()> {
    if !stage_bin.join(REGISTER).is_file() {
        return Ok(());
    }
    let mut pending: VecDeque<PathBuf> = VecDeque::new();
    for name in ATTACH_FAMILY {
        let src = dist_bin.join(name);
        if !src.is_file() {
            continue;
        }
        let dest = stage_bin.join(name);
        std::fs::copy(&src, &dest)?;
        pending.push_back(dest);
    }
    // The copied DLLs' own imports join too, resolved inside the dist and
    // skipping what the staged bin\ already holds, as the main walk does.
    while let Some(bin) = pending.pop_front() {
        for name in imports_of(&bin)? {
            let dest = stage_bin.join(&name);
            if dest.exists() {
                continue;
            }
            let src = dist_bin.join(&name);
            if !src.is_file() {
                continue;
            }
            std::fs::copy(&src, &dest)?;
            pending.push_back(dest);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "dlopened_tests.rs"]
mod tests;
