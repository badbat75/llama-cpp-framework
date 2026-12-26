//! S10f9: the install phase takes Strata's MSI. Dry runs on files of a
//! temporary folder: the Apps entries are read, nothing is installed.

use super::{run, TEST_DIST};
use std::path::PathBuf;
use std::process::Command;

#[test]
fn s10f9_a_dry_run_takes_a_strata_msi_by_its_name() {
    let dir = std::env::temp_dir().join(format!("xtask-s10f9-run-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "strata-v0.2.44+pai1-x64.msi",
        "strata-hip-v0.2.44+pai1-x64.msi",
    ] {
        let file = dir.join(name);
        std::fs::write(&file, "").unwrap();
        let ran = run(true, None, vec![file]);
        if ran.is_err() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        ran.unwrap_or_else(|e| panic!("{name}: {e:#}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Set in the child that runs the command line, naming its packages' folder.
const CHILD_DIST: &str = "XTASK_S10F9_CHILD_DIST";

/// What leads the error of a failed run in [`said`].
const FAILED: &str = "FAILED: ";

/// Whether one line of `text`, the msiexec lines apart, says that the backend
/// named by any of `other` is removed.
fn says_removed(text: &str, other: &[&str]) -> bool {
    text.lines()
        .filter(|l| !l.contains("msiexec"))
        .map(str::to_lowercase)
        .any(|l| l.contains("remov") && other.iter().any(|o| l.contains(o)))
}

/// Everything `xtask <args>` says, its error included, with a folder of empty
/// `files` in place of .\dist\. It runs in a child, which the calling `test`
/// is run again in: what a phase prints cannot be read in process. `args`
/// must hold `--dry-run`.
fn said(test: &str, files: &[&str], args: &[&str]) -> String {
    assert!(args.contains(&"--dry-run"), "{args:?} would install");
    if let Some(dir) = std::env::var_os(CHILD_DIST) {
        TEST_DIST.with(|d| *d.borrow_mut() = Some(PathBuf::from(dir)));
        let line = std::iter::once("xtask").chain(args.iter().copied());
        let cli = <crate::Cli as clap::Parser>::try_parse_from(line).unwrap();
        if let Err(e) = crate::run(cli) {
            println!("{FAILED}{e:#}");
        }
        std::process::exit(0);
    }
    let dir = std::env::temp_dir().join(format!("xtask-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in files {
        std::fs::write(dir.join(name), "").unwrap();
    }
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("windows::install::tests::{test}"),
            "--nocapture",
        ])
        .env(CHILD_DIST, &dir)
        .output();
    let _ = std::fs::remove_dir_all(&dir);
    let child = child.unwrap();
    let text = [child.stdout, child.stderr].concat();
    let text = String::from_utf8_lossy(&text).into_owned();
    assert!(child.status.success(), "the child failed: {text}");
    text
}

/// S10f9 day-one guard: `install strata` reaches Strata's own plan.
#[test]
fn s10f9_install_strata_installs_strata_alone() {
    let text = said(
        "s10f9_install_strata_installs_strata_alone",
        &["llama.cpp-v1.0.0-x64.msi", "strata-v0.2.44+pai1-x64.msi"],
        &["install", "strata", "--dry-run"],
    );
    assert!(text.contains("strata-v0.2.44+pai1-x64.msi"), "{text}");
    assert!(!text.contains("llama.cpp-v1.0.0-x64.msi"), "{text}");
}

/// S10f9 day-one guard: with a backend too, Strata's own plan is reached.
#[test]
fn s10f9_install_strata_with_a_backend_takes_its_msi() {
    let text = said(
        "s10f9_install_strata_with_a_backend_takes_its_msi",
        &[
            "strata-v0.2.44+pai1-x64.msi",
            "strata-hip-v0.2.44+pai1-x64.msi",
        ],
        &["install", "strata", "--backend", "hip", "--dry-run"],
    );
    assert!(text.contains("strata-hip-v0.2.44+pai1-x64.msi"), "{text}");
    assert!(!text.contains("strata-v0.2.44+pai1-x64.msi"), "{text}");
}

#[test]
fn s10f9_install_strata_with_a_backend_warns_about_the_other_one() {
    let text = said(
        "s10f9_install_strata_with_a_backend_warns_about_the_other_one",
        &["strata-cuda-v0.2.44+pai1-x64.msi"],
        &["install", "strata", "--backend", "cuda", "--dry-run"],
    );
    assert!(says_removed(&text, &["hip", "rocm"]), "{text}");
}

#[test]
fn s10f9_a_full_msi_as_new_leaves_one_backend_msis_unmentioned() {
    for full in ["strata-v0.2.44+pai1-x64.msi", "strata-v0.2.45+pai1-x64.msi"] {
        let text = said(
            "s10f9_a_full_msi_as_new_leaves_one_backend_msis_unmentioned",
            &[full, "strata-hip-v0.2.44+pai1-x64.msi"],
            &["install", "--dry-run"],
        );
        assert!(text.contains(full), "{text}");
        assert!(
            !text.contains("strata-hip-v") && !text.contains("--backend"),
            "{text}"
        );
    }
}

/// S10f9 day-one guard: the full MSI installed is the older one.
#[test]
fn s10f9_a_one_backend_msi_newer_than_the_full_one_is_still_named() {
    let text = said(
        "s10f9_a_one_backend_msi_newer_than_the_full_one_is_still_named",
        &[
            "strata-v0.2.43+pai1-x64.msi",
            "strata-hip-v0.2.44+pai1-x64.msi",
        ],
        &["install", "--dry-run"],
    );
    assert!(text.contains("--backend hip"), "{text}");
}

#[test]
fn s10f9_a_lone_one_backend_msi_fails_with_one_true_message() {
    let text = said(
        "s10f9_a_lone_one_backend_msi_fails_with_one_true_message",
        &["strata-hip-v0.2.44+pai1-x64.msi"],
        &["install", "--dry-run"],
    );
    assert!(
        text.contains(FAILED),
        "nothing installed, no failure: {text}"
    );
    assert!(!text.contains("strata .msi"), "{text}");
    assert_eq!(text.matches("--backend").count(), 1, "{text}");
}

#[test]
fn s10f9_a_lone_one_backend_msi_is_named_with_the_flag_that_installs_it() {
    let msi = "strata-hip-v0.2.44+pai1-x64.msi";
    let text = said(
        "s10f9_a_lone_one_backend_msi_is_named_with_the_flag_that_installs_it",
        &[msi],
        &["install", "--dry-run"],
    );
    assert!(
        text.contains(msi) && text.contains("--backend hip"),
        "{text}"
    );
    assert!(says_removed(&text, &["cuda"]), "{text}");
}

#[test]
fn s10f9_a_one_backend_msi_left_beside_other_products_is_named() {
    let msi = "strata-cuda-v0.2.44+pai1-x64.msi";
    let text = said(
        "s10f9_a_one_backend_msi_left_beside_other_products_is_named",
        &["llama.cpp-v1.0.0-x64.msi", msi],
        &["install", "--dry-run"],
    );
    // The other product is still taken.
    assert!(text.contains("llama.cpp-v1.0.0-x64.msi"), "{text}");
    assert!(
        text.contains(msi) && text.contains("--backend cuda"),
        "{text}"
    );
}
