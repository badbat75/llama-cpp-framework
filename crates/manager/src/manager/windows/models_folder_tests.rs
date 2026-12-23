//! NS6w-2: the glue of a models-folder save on real NTFS (Windows CI).

use super::*;
use crate::manager::windows::judge_models_folder;
use pai_core::checks::Refusal;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(program: &str, args: &[&str]) -> String {
    let done = Command::new(program).args(args).output().expect(program);
    assert!(done.status.success(), "{program} {args:?}: {done:?}");
    String::from_utf8_lossy(&done.stdout).into_owned()
}

fn text(path: &Path) -> &str {
    path.to_str().expect("utf-8")
}

/// A temporary root spelled as its final path (`%TEMP%` may be an 8.3 name).
fn root() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let full = std::fs::canonicalize(dir.path()).expect("canonicalize");
    let full = text(&full);
    let full = PathBuf::from(full.strip_prefix(r"\\?\").unwrap_or(full));
    (dir, full)
}

/// A folder whose rights are the Administrators', this user's and `services` for
/// `NT SERVICE\ALL SERVICES`, nothing inherited.
fn folder(root: &Path, name: &str, services: Option<&str>) -> PathBuf {
    let path = root.join(name);
    std::fs::create_dir_all(&path).expect("a folder");
    let user = format!(
        "{}\\{}:(OI)(CI)F",
        std::env::var("USERDOMAIN").expect("USERDOMAIN"),
        std::env::var("USERNAME").expect("USERNAME")
    );
    let grant = services.map(|rights| format!("*S-1-5-80-0:(OI)(CI){rights}"));
    let mut args = vec![
        text(&path),
        "/inheritance:r",
        "/grant:r",
        "*S-1-5-32-544:(OI)(CI)F",
        &user,
    ];
    args.extend(grant.as_deref());
    run("icacls", &args);
    path
}

fn judge(path: &str) -> Result<(), Refusal> {
    judge_models_folder(path, &NtfsFolder)
}

fn key(answer: Result<(), Refusal>) -> &'static str {
    answer.expect_err("a refusal").key
}

#[test]
fn ns6w2_a_folder_the_services_read_passes_and_keeps_its_rights() {
    let (_dir, root) = root();
    let read = folder(&root, "read", Some("RX"));
    let before = run("icacls", &[text(&read)]);
    assert_eq!(judge(text(&read)), Ok(()));
    assert_eq!(
        judge(&format!("{}\\", text(&read))),
        Ok(()),
        "a trailing separator"
    );
    assert_eq!(run("icacls", &[text(&read)]), before, "no rights are set");
}

#[test]
fn ns6w2_a_folder_with_no_entry_for_the_services_is_refused() {
    let (_dir, root) = root();
    let locked = folder(&root, "locked", None);
    let before = run("icacls", &[text(&locked)]);
    assert_eq!(
        key(judge(text(&locked))),
        "node-models-dir-services-no-read"
    );
    assert_eq!(run("icacls", &[text(&locked)]), before, "no rights are set");
}

#[test]
fn ns6w2_a_missing_folder_and_a_file_are_missing() {
    let (_dir, root) = root();
    let file = root.join("a.txt");
    std::fs::write(&file, "x").expect("a file");
    for path in [root.join("not-there"), file] {
        assert_eq!(
            key(judge(text(&path))),
            "node-models-dir-missing",
            "{path:?}"
        );
    }
}

#[test]
fn ns6w2_a_junction_and_a_folder_below_one_are_refused_naming_the_real_path() {
    let (_dir, root) = root();
    let real = folder(&root, "real", Some("RX"));
    std::fs::create_dir(real.join("below")).expect("below");
    let link = root.join("link");
    run("cmd", &["/C", "mklink", "/J", text(&link), text(&real)]);
    for (typed, meant) in [
        (link.clone(), real.clone()),
        (link.join("below"), real.join("below")),
    ] {
        let refusal = judge(text(&typed)).expect_err("refused");
        assert_eq!(refusal.key, "node-models-dir-link", "{typed:?}");
        assert_eq!(refusal.values.len(), 2, "{typed:?}: {:?}", refusal.values);
        assert_eq!(refusal.values[0], text(&typed));
        assert!(
            refusal.values[1].eq_ignore_ascii_case(text(&meant)),
            "{typed:?}: {:?} does not name {meant:?}",
            refusal.values
        );
    }
}

#[test]
fn ns6w2_a_subst_drive_is_refused_as_a_link() {
    let (_dir, root) = root();
    let real = folder(&root, "substituted", Some("RX"));
    std::fs::create_dir(real.join("below")).expect("below");
    let drive = ('P'..='Z')
        .map(|letter| format!("{letter}:"))
        .find(|drive| !Path::new(&format!("{drive}\\")).exists())
        .expect("a free drive letter");
    run("subst", &[&drive, text(&real)]);
    let answer = judge(&format!("{drive}\\below"));
    run("subst", &[&drive, "/d"]);
    assert_eq!(key(answer), "node-models-dir-link");
}

/// The form the refusal's command writes a drive root in is one `icacls` takes (a listing).
#[test]
fn ns6w2_icacls_takes_a_drive_root_written_with_a_dot() {
    run("icacls", &[r"C:\."]);
}
