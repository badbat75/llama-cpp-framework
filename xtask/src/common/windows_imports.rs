//! What a Windows package's programs and libraries import, against what it
//! holds and what every Windows has (ARCHITECTURE.md, "The Windows packages
//! carry every library they need"). The import tables are read by the caller.

use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The libraries of Windows itself, lower case: written down, never "it is in
/// System32", where a build machine has Visual Studio's files too. What is not
/// here stops the package, so a new one is looked up before it is added.
const WINDOWS: &[&str] = &[
    "advapi32.dll",
    "authz.dll",
    "bcrypt.dll",
    "bcryptprimitives.dll",
    "cabinet.dll",
    "cfgmgr32.dll",
    "combase.dll",
    "crypt32.dll",
    "gdi32.dll",
    "iphlpapi.dll",
    "kernel32.dll",
    "msi.dll",
    // The C library of Windows itself, not one of Visual Studio's.
    "msvcrt.dll",
    "netapi32.dll",
    "ntdll.dll",
    "ole32.dll",
    "oleaut32.dll",
    "pdh.dll",
    "powrprof.dll",
    "propsys.dll",
    "psapi.dll",
    "rpcrt4.dll",
    "setupapi.dll",
    "shell32.dll",
    "shlwapi.dll",
    "user32.dll",
    "version.dll",
    "winmm.dll",
    "ws2_32.dll",
    // The prefixes of Windows' API sets, the Universal CRT's among them.
    "api-ms-win-",
    "ext-ms-win-",
];

/// Is `name`, in lower case, one of Windows' own?
fn is_windows(name: &str) -> bool {
    WINDOWS
        .iter()
        .any(|w| name == *w || (w.ends_with('-') && name.starts_with(w)))
}

/// A program or a library, by its extension; `.pyd` is a Python module's.
pub fn is_pe(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        ["exe", "dll", "pyd"]
            .iter()
            .any(|pe| e.eq_ignore_ascii_case(pe))
    })
}

fn lower_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

/// Refuses a library that is neither staged nor on the written list of
/// Windows' own, naming it and the file that imports it. `files` is every
/// staged program and library, by its path in the package, with its imports.
pub fn check(files: &[(PathBuf, Vec<String>)]) -> Result<()> {
    let staged: BTreeSet<String> = files.iter().map(|(file, _)| lower_name(file)).collect();
    let mut missing: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (file, imports) in files {
        for import in imports {
            let name = import.to_ascii_lowercase();
            if !staged.contains(&name) && !is_windows(&name) {
                missing
                    .entry(import)
                    .or_default()
                    .push(file.display().to_string());
            }
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let lines: Vec<String> = missing
        .iter()
        .map(|(library, users)| format!("  {library}, needed by {}", users.join(", ")))
        .collect();
    bail!(
        "The package needs libraries it does not hold and Windows does not have, so these programs would not start on another PC:\n{}\nBring each into the package, or, if it is part of every Windows, add it to the list in xtask/src/common/windows_imports.rs.",
        lines.join("\n")
    )
}

/// Copies into `stage_bin` what its programs and libraries import and `find`
/// has a file for, and what those import in turn. A file already staged stays.
pub fn bundle(
    stage_bin: &Path,
    find: impl Fn(&str) -> Option<PathBuf>,
    imports_of: impl Fn(&Path) -> Result<Vec<String>>,
) -> Result<()> {
    let mut pending: Vec<PathBuf> = std::fs::read_dir(stage_bin)
        .with_context(|| format!("reading {}", stage_bin.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_pe(p))
        .collect();
    while let Some(file) = pending.pop() {
        for name in imports_of(&file)? {
            let Some(from) = find(&name) else { continue };
            // Under the file's own name: an import table may spell it in capitals.
            let to = stage_bin.join(from.file_name().unwrap_or_default());
            if to.exists() {
                continue;
            }
            std::fs::copy(&from, &to)
                .with_context(|| format!("copying {} to {}", from.display(), to.display()))?;
            pending.push(to);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "windows_imports_tests.rs"]
mod tests;
