//! `.claude/agents` and `.claude/skills` are links to the folders OpenCode and
//! Claude Code share. The checkout is used from Linux and Windows, and a link
//! made from Linux on NTFS is a file link to Windows, which cannot open it as
//! a folder: Claude Code then misses every role and skill without a word.

use crate::common::util::repo_root;
use std::{collections::BTreeMap, fs, io, path::Path};

/// Every file under `dir`, by its path relative to it, with its bytes.
fn tree(dir: &Path) -> io::Result<BTreeMap<String, Vec<u8>>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_dir() {
            for (rel, bytes) in tree(&entry.path())? {
                found.insert(format!("{name}/{rel}"), bytes);
            }
        } else {
            found.insert(name, fs::read(entry.path())?);
        }
    }
    Ok(found)
}

/// `link` opens as a folder holding what `source` holds. `shown` and `target`
/// are the link and its target as the repair commands spell them.
fn check(link: &Path, source: &Path, shown: &str, target: &str) -> Result<(), String> {
    // `del` removes a file link; `rmdir` a folder link, leaving its target.
    let repair = |delete: &str| {
        format!(
            "Repair from Windows, in the repo root:\n  cmd /c {delete} {shown}\n  \
             cmd /c mklink /D {shown} {target}"
        )
    };
    let held = tree(link).map_err(|e| {
        let delete = if link.is_dir() { "rmdir" } else { "del" };
        format!(
            "{shown} does not open as a folder ({e}): a link made from Linux is a \
             file link to Windows, and Claude Code then misses what it names.\n{}",
            repair(delete)
        )
    })?;
    let wanted = tree(source).map_err(|e| format!("{}: {e}", source.display()))?;
    if held != wanted {
        return Err(format!(
            "{shown} does not hold what {target} holds.\n{}",
            repair("rmdir")
        ));
    }
    Ok(())
}

#[test]
fn claude_agents_and_skills_open_as_the_shared_folders() {
    let repo = repo_root();
    let broken: Vec<String> = [("agents", ".opencode/agents"), ("skills", ".agents/skills")]
        .iter()
        .filter_map(|(name, source)| {
            check(
                &repo.join(".claude").join(name),
                &repo.join(source),
                &format!(".claude\\{name}"),
                &format!("..\\{}", source.replace('/', "\\")),
            )
            .err()
        })
        .collect();
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}
