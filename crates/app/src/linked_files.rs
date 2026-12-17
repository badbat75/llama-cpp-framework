//! The model files a model profile links, and deleting them together with the
//! model profile. The rules (which files a profile links, which references keep
//! one, what a delete removes) live in `pai_core::linked_files` since CM2
//! (ARCHITECTURE.md "An instance serves only its own model profiles", decision
//! 8), over the profile's raw INI section (`ini::Section`), so the manager
//! reads the same rules while it deletes a profile. What stays here is `pai`'s
//! own half: the adapter that maps a `ModelProfile` onto a section, and every
//! line of presentation (the row label and detail, the selection summary, the
//! status line after a delete).
//!
//! The rules themselves are summarised in the core module's header: keep is the
//! default, a file another model profile references is never deleted unless the
//! caller lifts the refusal, a split model is ONE entry, and empty folders go
//! only strictly inside ModelsDir's four subfolders.

use std::collections::BTreeMap;
use std::path::Path;

use pai_core::ini::Section;

use crate::model_profiles::ModelProfile;
use crate::strings;

// The test module below reads these through `use super::*`; the rules that
// used them moved to core with the delete.
#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::path::PathBuf;

pub use pai_core::gguf_shape::shard_set;
pub use pai_core::linked_files::{delete, LinkedFile, Outcome, Role};

/// The delete confirmation's rows: what a linked file shows beside its tick.
pub trait Row {
    /// `Model: name.gguf (2 shards)`.
    fn row_label(&self) -> String;
    /// The size, then where it is or who else uses it.
    fn row_detail(&self) -> String;
}

impl Row for LinkedFile {
    fn row_label(&self) -> String {
        format!("{}: {}", role_label(self.role), self.name())
    }

    fn row_detail(&self) -> String {
        let size = crate::hf::format_size(self.size);
        if self.in_use() {
            strings::fill("in-use-kept", &[&size, &bracketed(&self.used_by)])
        } else {
            let dir = self
                .path
                .parent()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default();
            format!("{size}  ·  {dir}")
        }
    }
}

/// The row label's head in the dialog and the CLI's lines.
fn role_label(role: Role) -> String {
    match role {
        Role::Model => strings::t("role-model"),
        Role::Mmproj => "MMProj".to_string(),
        Role::Draft => strings::t("drafter"),
        Role::Ple => "PLE".to_string(),
    }
}

/// `[a], [b]`: model profile ids the way every status line writes them.
fn bracketed(ids: &[String]) -> String {
    ids.iter()
        .map(|id| format!("[{id}]"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string_lossy().into_owned())
}

/// The profile as the section the core rules read: its id, the keys they look
/// at, and its name under the `display-name` key (a profile with no name set
/// shows its id there, as every row does).
fn section_of(p: &ModelProfile) -> Section {
    let mut keys = BTreeMap::new();
    keys.insert("model".to_string(), p.model.clone());
    keys.insert("mmproj".to_string(), p.mmproj.clone());
    keys.insert("model-draft".to_string(), p.model_draft.clone());
    keys.insert("hf-repo-draft".to_string(), p.hf_repo_draft.clone());
    if !p.name.is_empty() {
        keys.insert(
            pai_core::profile_ids::MODEL_NAME_KEY.to_string(),
            p.name.clone(),
        );
    }
    Section {
        id: p.id.clone(),
        keys,
        comments: Vec::new(),
    }
}

/// The files `target` links that exist on disk, model first, then the mmproj,
/// then the drafter; a path linked under two keys is listed once. `all` is
/// every model profile of both INI files (it may include `target` itself, which is
/// skipped by id), for the in-use check. The core rules over the profiles'
/// sections.
pub fn linked_files(target: &ModelProfile, all: &[ModelProfile]) -> Vec<LinkedFile> {
    let sections: Vec<Section> = all.iter().map(section_of).collect();
    pai_core::linked_files::linked_files(&section_of(target), &sections)
}

/// One line saying what a confirm would remove, for the dialog under its
/// list: the ticked entries of `files` (`ticked` is parallel to it).
pub fn selection_summary(files: &[LinkedFile], ticked: &[bool]) -> String {
    let chosen: Vec<&LinkedFile> = files
        .iter()
        .zip(ticked)
        .filter(|(f, t)| **t && !f.in_use())
        .map(|(f, _)| f)
        .collect();
    if chosen.is_empty() {
        return strings::t("delete-model-profile-only");
    }
    let bytes: u64 = chosen.iter().map(|f| f.size).sum();
    let names: Vec<String> = chosen.iter().map(|f| f.name()).collect();
    strings::fill(
        "delete-also-files",
        &[&crate::hf::format_size(bytes), &names.join(", ")],
    )
}

/// The status line after a delete: `(text, is_error)`. An error only when a
/// file could not be removed; a file kept because another model profile uses it is
/// the rule working, not a failure.
pub fn report(id: &str, out: &Outcome) -> (String, bool) {
    let mut parts = vec![strings::fill("deleted-model-profile", &[&id])];
    if !out.removed.is_empty() {
        let bytes: u64 = out.removed.iter().map(|(_, s)| s).sum();
        let names: Vec<String> = out.removed.iter().map(|(f, _)| file_name(f)).collect();
        let n = out.removed.len();
        let size = crate::hf::format_size(bytes);
        parts.push(if n == 1 {
            strings::fill("removed-file-one", &[&size, &names.join(", ")])
        } else {
            strings::fill("removed-file-many", &[&n, &size, &names.join(", ")])
        });
    }
    if !out.dirs_removed.is_empty() {
        let n = out.dirs_removed.len();
        parts.push(if n == 1 {
            strings::t("empty-folder-one")
        } else {
            strings::fill("empty-folder-many", &[&n])
        });
    }
    for (name, ids) in &out.kept {
        parts.push(strings::fill("kept-in-use", &[&name, &bracketed(ids)]));
    }
    for (f, e) in &out.failed {
        parts.push(strings::fill("could-not-delete", &[&f.display(), &e]));
    }
    (parts.join("; "), !out.failed.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model_profile(id: &str, model: &str, mmproj: &str, draft: &str) -> ModelProfile {
        ModelProfile {
            id: id.into(),
            model: model.into(),
            mmproj: mmproj.into(),
            model_draft: draft.into(),
            ..ModelProfile::default()
        }
    }

    fn touch(p: &Path, bytes: usize) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![0u8; bytes]).unwrap();
    }

    fn s(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn shard_set_expands_any_shard_to_the_whole_set() {
        let dir = Path::new("d");
        let set = shard_set(&dir.join("m-Q4-00002-of-00003.gguf"));
        assert_eq!(
            set,
            vec![
                dir.join("m-Q4-00001-of-00003.gguf"),
                dir.join("m-Q4-00002-of-00003.gguf"),
                dir.join("m-Q4-00003-of-00003.gguf"),
            ]
        );
        // The extension keeps its spelling.
        assert_eq!(
            shard_set(&dir.join("x-00001-of-00002.GGUF"))[1],
            dir.join("x-00002-of-00002.GGUF")
        );
    }

    #[test]
    fn shard_set_of_a_plain_file_is_the_file() {
        for name in [
            "m.gguf",
            "m-1-of-2.gguf",
            "m-00001-of-00002.bin",
            "m-00001-of-00000.gguf",
        ] {
            let p = Path::new("d").join(name);
            assert_eq!(shard_set(&p), vec![p.clone()], "{name}");
        }
    }

    #[test]
    fn linked_files_lists_what_exists_with_sizes_and_users() {
        let dir = tempfile::tempdir().unwrap();
        let m = dir.path();
        let s1 = m
            .join("models")
            .join("o")
            .join("r")
            .join("s-00001-of-00002.gguf");
        let s2 = s1.with_file_name("s-00002-of-00002.gguf");
        let mm = m.join("mmprojs").join("o").join("r").join("mmproj.gguf");
        touch(&s1, 10);
        touch(&s2, 20);
        touch(&mm, 5);
        let target = model_profile("t", &s(&s1), &s(&mm), &s(&m.join("mtps").join("gone.gguf")));
        let all = vec![
            target.clone(),
            model_profile("other", "x.gguf", &s(&mm), ""),
        ];
        let files = linked_files(&target, &all);
        assert_eq!(files.len(), 2, "a drafter not on disk is not listed");
        assert_eq!(files[0].role, Role::Model);
        assert_eq!(files[0].files, vec![s1.clone(), s2.clone()]);
        assert_eq!(files[0].size, 30);
        assert!(!files[0].in_use());
        assert_eq!(
            files[0].row_label(),
            "Model: s-00001-of-00002.gguf (2 shards)"
        );
        assert_eq!(files[1].role, Role::Mmproj);
        assert_eq!(files[1].used_by, ["other"]);
        assert!(
            files[1].row_detail().contains("in use by [other]"),
            "{}",
            files[1].row_detail()
        );
        // A path under two keys is one entry.
        let doubled = model_profile("d", &s(&mm), &s(&mm), "");
        assert_eq!(linked_files(&doubled, &[]).len(), 1);
    }

    #[test]
    fn selection_summary_says_what_goes() {
        let lf = |name: &str, size: u64, used: &[&str]| LinkedFile {
            role: Role::Model,
            path: PathBuf::from(name),
            files: vec![PathBuf::from(name)],
            size,
            used_by: used.iter().map(|u| u.to_string()).collect(),
        };
        let files = vec![lf("a.gguf", 2 << 30, &[]), lf("b.gguf", 1 << 30, &["x"])];
        assert!(selection_summary(&files, &[false, false]).starts_with("Only the model profile"));
        // An in-use entry never counts, even if a tick reached it.
        assert_eq!(
            selection_summary(&files, &[true, true]),
            "Also deletes from disk, 2.00 GiB: a.gguf."
        );
    }

    #[test]
    fn delete_removes_files_then_only_empty_repo_folders() {
        let dir = tempfile::tempdir().unwrap();
        let m = dir.path();
        let repo = m.join("models").join("org").join("repo");
        let s1 = repo.join("s-00001-of-00002.gguf");
        let s2 = repo.join("s-00002-of-00002.gguf");
        touch(&s1, 3);
        touch(&s2, 4);
        // The org folder holds another repo: it must stay.
        let keep = m.join("models").join("org").join("other").join("k.gguf");
        touch(&keep, 1);
        let draft = m.join("mtps").join("org2").join("repo").join("d.gguf");
        touch(&draft, 2);
        let target = model_profile("t", &s(&s1), "", &s(&draft));
        let files = linked_files(&target, &[]);
        let out = delete(&files, &s(m), false);
        assert_eq!(out.removed.len(), 3);
        assert!(out.failed.is_empty() && out.kept.is_empty());
        assert!(!s1.exists() && !s2.exists() && !draft.exists());
        assert!(!repo.exists(), "the emptied repo folder goes");
        assert!(
            keep.exists() && m.join("models").join("org").is_dir(),
            "a folder with content stays"
        );
        assert!(
            !m.join("mtps").join("org2").exists(),
            "an emptied org folder goes too"
        );
        assert!(
            m.join("models").is_dir() && m.join("mtps").is_dir(),
            "the subfolders themselves stay"
        );
        assert_eq!(out.dirs_removed.len(), 3, "{:?}", out.dirs_removed);
        let (text, err) = report("t", &out);
        assert!(!err);
        assert!(text.starts_with("Deleted [t]; removed 3 files"), "{text}");
        assert!(text.contains("3 empty folders removed"), "{text}");
    }

    #[test]
    fn delete_keeps_shared_unless_forced_and_reports_failures() {
        let dir = tempfile::tempdir().unwrap();
        let m = dir.path();
        let mm = m.join("mmprojs").join("p.gguf");
        touch(&mm, 1);
        let shared = LinkedFile {
            role: Role::Mmproj,
            path: mm.clone(),
            files: vec![mm.clone()],
            size: 1,
            used_by: vec!["other".into()],
        };
        let out = delete(std::slice::from_ref(&shared), &s(m), false);
        assert!(mm.exists(), "in use: kept");
        assert_eq!(
            out.kept,
            vec![("p.gguf".to_string(), vec!["other".to_string()])]
        );
        let (text, err) = report("t", &out);
        assert!(
            !err && text.contains("kept p.gguf: in use by [other]"),
            "{text}"
        );
        let out = delete(std::slice::from_ref(&shared), &s(m), true);
        assert!(!mm.exists() && out.removed.len() == 1, "forced");
        assert!(
            m.join("mmprojs").is_dir(),
            "a file directly in the subfolder leaves it alone"
        );

        // A path that cannot be removed (a folder here) is reported, and the
        // next file still goes.
        let blocker = m.join("models").join("r").join("b.gguf");
        fs::create_dir_all(&blocker).unwrap();
        let fine = m.join("models").join("r").join("f.gguf");
        touch(&fine, 1);
        let entry = |p: &Path| LinkedFile {
            role: Role::Model,
            path: p.to_path_buf(),
            files: vec![p.to_path_buf()],
            size: 0,
            used_by: Vec::new(),
        };
        let out = delete(&[entry(&blocker), entry(&fine)], &s(m), false);
        assert_eq!(out.failed.len(), 1);
        assert!(!fine.exists());
        assert!(
            blocker.is_dir() && out.dirs_removed.is_empty(),
            "the folder still has content"
        );
        let (text, err) = report("t", &out);
        assert!(err && text.contains("could not delete"), "{text}");
    }
}
