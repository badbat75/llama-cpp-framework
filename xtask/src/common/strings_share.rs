//! The framework's text file (`cli.toml`, the messages the programs print),
//! installed read-only beside the binaries:
//! `<root>/share/strings/` (`/usr/share/private-ai/strings/` on Linux), from `crates/core/strings/`. Every
//! program finds it from its own path (`<root>/bin/pai`,
//! `paths::strings_dir`) and reads it at startup.

use super::{ui, util};
use anyhow::{Context, Result};
use std::path::Path;

/// Copy every `*.toml` of the language folder into `to`: `<root>/share/strings`
/// (Windows, macOS), `/usr/share/private-ai/strings` (the Linux packages).
pub fn stage(to: &Path) -> Result<()> {
    let from = util::repo_root()
        .join("crates")
        .join("core")
        .join("strings");
    std::fs::create_dir_all(to)?;
    let mut n = 0;
    for e in std::fs::read_dir(&from).with_context(|| format!("reading {}", from.display()))? {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        if e.file_type()?.is_file() && name.ends_with(".toml") {
            std::fs::copy(e.path(), to.join(&name))
                .with_context(|| format!("copying {} into {}", name, to.display()))?;
            n += 1;
        }
    }
    ui::dim(format!(
        "Staged the language files: {n} in {}",
        to.display()
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GR2 4: the shipped texts are `cli.toml` alone. `stage` copies every
    /// `*.toml` of the folder, and every package installs what it stages: the
    /// Linux packages stage it into `share/strings` (`linux/package.rs`), whose
    /// every file belongs to the core (`components.rs`'s `shared_data`), as do
    /// the Windows MSI and the macOS `.pkg`. The GUI's file goes to every
    /// machine, and since the GUI left the workspace (GR3) nothing reads it.
    #[test]
    fn gr2_4_the_shipped_texts_are_the_cli_file_only() {
        let to = std::env::temp_dir().join(format!("private-ai-strings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&to);
        stage(&to).expect("stage the texts");
        let mut names: Vec<String> = std::fs::read_dir(&to)
            .expect("read the staged folder")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let _ = std::fs::remove_dir_all(&to);
        assert_eq!(
            names,
            ["cli.toml"],
            "GR2 4: the staged texts go into every package: only a file a program reads goes"
        );
    }
}
