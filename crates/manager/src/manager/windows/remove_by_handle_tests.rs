//! CM9w-2: the delete by handle on real NTFS (Windows CI). The remover is called without the
//! path filter in front (`contained`), which would hide the check on the handle.

use super::*;
use crate::manager::remove_files::{HandleRemover, RemoveChild};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::Command;

/// `FILE_SHARE_READ | FILE_SHARE_WRITE`: a holder that does not share delete.
const SHARE_NO_DELETE: u32 = 0x1 | 0x2;

/// A temporary root spelled as its final path: `%TEMP%` may be an 8.3 name.
fn root() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let full = std::fs::canonicalize(dir.path()).expect("canonicalize");
    let full = full.to_str().expect("utf-8");
    let full = PathBuf::from(full.strip_prefix(r"\\?\").unwrap_or(full));
    (dir, full)
}

fn place(file: &Path) {
    std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
    std::fs::write(file, "gguf").expect("place");
}

fn junction(link: &Path, target: &Path) {
    std::fs::create_dir_all(link.parent().expect("parent")).expect("mkdir");
    let done = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .expect("mklink");
    assert!(done.status.success(), "mklink /J: {done:?}");
}

#[test]
fn a_file_and_the_folders_it_leaves_empty_go() {
    let (_dir, root) = root();
    let org = root.join("models").join("org");
    let file = org.join("repo").join("a.gguf");
    place(&file);
    let out = HandleRemover(NtfsHandles)
        .run(&root, std::slice::from_ref(&file))
        .expect("the report");
    assert_eq!(out.removed, vec![(file, 4)]);
    assert_eq!(out.dirs_removed, vec![org.join("repo"), org.clone()]);
    assert!(!org.exists() && root.join("models").is_dir());
}

#[test]
fn a_file_under_a_junction_stays() {
    let (_dir, root) = root();
    let outside = root.join("outside");
    place(&outside.join("x.gguf"));
    let models = root.join("real");
    junction(&models.join("models").join("link"), &outside);
    let file = models.join("models").join("link").join("x.gguf");
    let out = HandleRemover(NtfsHandles)
        .run(&models, std::slice::from_ref(&file))
        .expect("the report");
    assert!(out.removed.is_empty(), "{out:?}");
    assert_eq!(out.failed.len(), 1);
    assert!(outside.join("x.gguf").is_file());
}

#[test]
fn a_models_folder_that_is_a_junction_deletes_nothing() {
    let (_dir, root) = root();
    let real = root.join("real");
    place(&real.join("models").join("r").join("a.gguf"));
    let models = root.join("linked");
    junction(&models, &real);
    let file = models.join("models").join("r").join("a.gguf");
    let out = HandleRemover(NtfsHandles)
        .run(&models, std::slice::from_ref(&file))
        .expect("the report");
    assert!(out.removed.is_empty(), "{out:?}");
    assert_eq!(out.failed.len(), 1);
    assert!(real.join("models").join("r").join("a.gguf").is_file());
}

#[test]
fn a_file_held_without_delete_sharing_fails_and_stays() {
    let (_dir, root) = root();
    let file = root.join("models").join("r").join("a.gguf");
    place(&file);
    let _held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_NO_DELETE)
        .open(&file)
        .expect("hold");
    let out = HandleRemover(NtfsHandles)
        .run(&root, std::slice::from_ref(&file))
        .expect("the report");
    assert!(out.removed.is_empty(), "{out:?}");
    assert_eq!(out.failed.len(), 1);
    assert!(file.is_file());
}

#[test]
fn a_full_folder_stays() {
    let (_dir, root) = root();
    let repo = root.join("models").join("org").join("repo");
    place(&repo.join("a.gguf"));
    place(&repo.join("b.gguf"));
    let out = HandleRemover(NtfsHandles)
        .run(&root, &[repo.join("a.gguf")])
        .expect("the report");
    assert_eq!(out.removed.len(), 1, "{out:?}");
    assert!(out.dirs_removed.is_empty() && repo.join("b.gguf").is_file());
}

#[test]
fn a_junction_opened_as_a_folder_is_refused() {
    let (_dir, root) = root();
    let target = root.join("target");
    std::fs::create_dir_all(&target).expect("mkdir");
    let link = root.join("link");
    junction(&link, &target);
    let plain = NtfsHandles.open(&target, true).expect("the plain folder");
    assert!(NtfsHandles.is_at(&plain, &target));
    let opened = NtfsHandles.open(&link, true).expect("the junction itself");
    assert!(!NtfsHandles.is_at(&opened, &link));
}
