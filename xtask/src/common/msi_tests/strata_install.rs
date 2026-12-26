//! S10f9: what `xtask install` does with Strata's MSI on Windows
//! (`ARCHITECTURE.md` (12), "S10f: our MSI", points 1 and 7). File names,
//! plans and msiexec arguments only: nothing is installed.

use crate::common::msi::{
    apps_entry, files_plan, install_plan, install_runs, strata_backend_plan, strata_file_name,
};
use crate::Backend;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

const LLAMA: &str = "llama.cpp-v1.0.0-x64.msi";
const FRAMEWORK: &str = "private-ai-framework-v2.99.9-x64.msi";
const CODE: &str = "{11111111-2222-3333-4444-555555555555}";

fn strata(version: &str, backend: Option<Backend>) -> String {
    strata_file_name(version, backend, "x64")
}

/// A temporary folder, removed with the value.
struct Dist(PathBuf);

impl Drop for Dist {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dist {
    fn path(&self) -> &Path {
        &self.0
    }
}

/// A folder of empty files, each written `age` seconds before now.
fn dist(files: &[(&str, u64)]) -> Dist {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = Dist(std::env::temp_dir().join(format!(
        "xtask-s10f9-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    std::fs::create_dir_all(dir.path()).unwrap();
    for (name, age) in files {
        let file = std::fs::File::create(dir.path().join(name)).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(*age))
            .unwrap();
    }
    dir
}

fn names(plan: &[PathBuf]) -> Vec<String> {
    plan.iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn s10f9_the_newest_strata_msi_is_installed_after_the_other_two() {
    let (old, new) = (strata("0.2.44+pai2", None), strata("0.2.44+pai1", None));
    // The newest is the last written, not the highest name.
    let dir = dist(&[(&new, 1), (&old, 100), (FRAMEWORK, 50), (LLAMA, 0)]);
    assert_eq!(names(&install_plan(dir.path())), [LLAMA, FRAMEWORK, &new]);
}

#[test]
fn s10f9_a_one_backend_msi_is_not_taken_from_dist_unasked() {
    let full = strata("0.2.44+pai1", None);
    let hip = strata("0.2.45+pai1", Some(Backend::Hip));
    let cuda = strata("0.2.45+pai1", Some(Backend::Cuda));
    let dir = dist(&[(&full, 100), (&hip, 1), (&cuda, 0)]);
    assert_eq!(names(&install_plan(dir.path())), [full]);
    let dir = dist(&[(LLAMA, 0), (&hip, 0), (&cuda, 0)]);
    assert_eq!(names(&install_plan(dir.path())), [LLAMA]);
}

#[test]
fn s10f9_a_named_backend_takes_its_own_newest_msi() {
    let full = strata("0.2.45+pai1", None);
    let old = strata("0.2.44+pai1", Some(Backend::Hip));
    let new = strata("0.2.44+pai2", Some(Backend::Hip));
    let cuda = strata("0.2.45+pai1", Some(Backend::Cuda));
    let dir = dist(&[(&full, 0), (&old, 100), (&new, 50), (&cuda, 0), (LLAMA, 0)]);
    assert_eq!(names(&strata_backend_plan(dir.path(), Backend::Hip)), [new]);
}

#[test]
fn s10f9_files_named_are_ordered_engine_framework_strata() {
    for backend in [None, Some(Backend::Hip), Some(Backend::Cuda)] {
        let msi = strata("0.2.44+pai1", backend);
        let given = [&msi, FRAMEWORK, LLAMA].map(PathBuf::from);
        let plan = files_plan(&given).unwrap_or_else(|e| panic!("{msi}: {e:#}"));
        assert_eq!(names(&plan), [LLAMA, FRAMEWORK, &msi]);
    }
}

/// Every Strata MSI is one product to Windows Installer (one UpgradeCode).
#[test]
fn s10f9_two_strata_files_are_refused_naming_both() {
    let full = strata("0.2.44+pai1", None);
    let hip = strata("0.2.44+pai1", Some(Backend::Hip));
    let said = files_plan(&[PathBuf::from(&full), PathBuf::from(&hip)]).expect_err("two");
    let said = format!("{said:#}");
    assert!(said.contains(&full) && said.contains(&hip), "{said}");
}

#[test]
fn s10f9_strata_s_apps_entry_shows_the_package_version() {
    for backend in [None, Some(Backend::Hip), Some(Backend::Cuda)] {
        let msi = strata("0.2.36.1+pai2", backend);
        assert_eq!(
            apps_entry(&msi),
            Some((
                r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\strata",
                "0.2.36.1+pai2".to_string()
            )),
            "{msi}"
        );
    }
    assert_eq!(apps_entry("strata-v-x64.msi"), None);
    assert_eq!(apps_entry("strata-vulkan-v0.2.44+pai1-x64.msi"), None);
}

fn runs(version: &str, installed: &str) -> Vec<Vec<String>> {
    let msi = strata(version, None);
    let uninstall = format!("MsiExec.exe /I{CODE} STRATA_UNINSTALL=1");
    install_runs(Path::new(&msi), installed, &uninstall).unwrap()
}

fn args(of: &[&str]) -> Vec<String> {
    of.iter().map(|a| a.to_string()).collect()
}

/// No ADDLOCAL and no REMOVE: the MSI's MajorUpgrade keeps the chosen backends.
#[test]
fn s10f9_an_install_upgrade_or_repackage_is_one_run_that_chooses_no_feature() {
    for (version, installed) in [
        ("0.2.44+pai1", ""),
        ("0.2.45+pai1", "0.2.44+pai1"),
        ("0.2.36.1+pai1", "0.2.36+pai1"),
        ("0.2.44+pai1", "0.2.44+pai1"),
        ("0.2.44+pai2", "0.2.44+pai1"),
    ] {
        let msi = strata(version, None);
        assert_eq!(
            runs(version, installed),
            [args(&["/i", &msi, "/qb"])],
            "{version} over {installed:?}"
        );
    }
}

/// A one-backend MSI over a choice that left its backend out would install
/// nothing (MigrateFeatureStates keeps it absent): its line selects the
/// features itself. A repackage is a new ProductCode, so no REINSTALL.
#[test]
fn s10f9_a_one_backend_msi_selects_its_own_feature() {
    for (backend, addlocal) in [
        (Backend::Hip, "ADDLOCAL=Main,HipFeature"),
        (Backend::Cuda, "ADDLOCAL=Main,CudaFeature"),
    ] {
        for (version, installed) in [
            ("0.2.44+pai1", ""),
            ("0.2.45+pai1", "0.2.44+pai1"),
            ("0.2.44+pai2", "0.2.44+pai1"),
            // A downgrade, removed first.
            ("0.2.44+pai1", "0.2.45+pai1"),
        ] {
            let msi = strata(version, Some(backend));
            let uninstall = format!("MsiExec.exe /I{CODE} STRATA_UNINSTALL=1");
            let mut runs = install_runs(Path::new(&msi), installed, &uninstall).unwrap();
            let case = format!("{msi} over {installed:?}: {runs:?}");
            let install = runs.pop().expect("an install run");
            if installed == "0.2.45+pai1" {
                assert_eq!(
                    runs,
                    [args(&["/x", CODE, "/qb", "KEEPINSTANCES=1"])],
                    "{case}"
                );
            } else {
                assert!(runs.is_empty(), "{case}");
            }
            assert_eq!(install[..2], args(&["/i", &msi]), "{case}");
            let mut rest = install[2..].to_vec();
            rest.sort();
            assert_eq!(rest, args(&["/qb", addlocal]), "{case}");
        }
    }
}

#[test]
fn s10f9_a_downgrade_removes_first_and_keeps_the_instances() {
    for (version, installed) in [
        ("0.2.44+pai1", "0.2.45+pai1"),
        ("0.2.36+pai1", "0.2.36.1+pai1"),
    ] {
        let msi = strata(version, None);
        assert_eq!(
            runs(version, installed),
            [
                args(&["/x", CODE, "/qb", "KEEPINSTANCES=1"]),
                args(&["/i", &msi, "/qb"])
            ],
            "{version} over {installed}"
        );
    }
}

#[test]
fn s10f9_a_downgrade_with_no_product_code_is_refused_before_any_run() {
    let msi = strata("0.2.44+pai1", None);
    let said = install_runs(Path::new(&msi), "0.2.45+pai1", "").expect_err("no ProductCode");
    let said = format!("{said:#}");
    assert!(said.contains("Settings"), "{said}");
}
