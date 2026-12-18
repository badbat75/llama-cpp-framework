//! The list of architectures the packaged llama.cpp supports (LA1), written as
//! `architectures.txt` into the engine's package: one `general.architecture` name per line,
//! read out of the clone's `src/llama-arch.cpp` (`LLM_ARCH_NAMES`).

use anyhow::{anyhow, Context, Result};
use std::path::Path;

/// The file's name in the package.
pub const FILE_NAME: &str = "architectures.txt";

/// The list text for the source of `llama-arch.cpp`: the spellings of `LLM_ARCH_NAMES` in the
/// file's order, one per line, `(unknown)` left out. The map's reading follows
/// `crates/app/arch_tables.rs`, which needs the constants too and so keeps its own.
pub fn list_text(source: &str) -> Result<String, String> {
    let body = source
        .split_once("LLM_ARCH_NAMES = {")
        .and_then(|(_, rest)| rest.split_once("\n};"))
        .ok_or("LLM_ARCH_NAMES not found")?
        .0;
    let text: String = body
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.trim().strip_prefix('{')?.split_once(',')?;
            rest.split('"').nth(1)
        })
        .filter(|name| *name != "(unknown)")
        .map(|name| format!("{name}\n"))
        .collect();
    if text.is_empty() {
        return Err("LLM_ARCH_NAMES has no architecture names".into());
    }
    Ok(text)
}

/// Write `<dir>/architectures.txt` from `<clone>/src/llama-arch.cpp`, making `dir`.
pub fn stage(dir: &Path, clone: &Path) -> Result<()> {
    let source_path = clone.join("src").join("llama-arch.cpp");
    let source = std::fs::read_to_string(&source_path)
        .with_context(|| format!("reading {}", source_path.display()))?;
    let text = list_text(&source).map_err(|e| anyhow!("{}: {e}", source_path.display()))?;
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let file = dir.join(FILE_NAME);
    std::fs::write(&file, text).with_context(|| format!("writing {}", file.display()))
}

#[cfg(test)]
#[path = "architectures_tests.rs"]
mod tests;
