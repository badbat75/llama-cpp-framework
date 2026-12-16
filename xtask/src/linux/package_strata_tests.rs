//! Pins of the Strata packages' rpm licence field (linux/package_strata.rs `rpm_license`).

use super::*;

/// A scratch build root holding a licence README for `name`, or none when `readme` is None.
fn root_with(name: &str, readme: Option<&str>) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("xtask-rpm-licence-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    if let Some(text) = readme {
        let dir = root.join("usr/share/private-ai/licenses").join(name);
        fs::create_dir_all(&dir).expect("scratch licence folder");
        fs::write(dir.join("README.txt"), text).expect("scratch README");
    }
    root
}

#[test]
fn the_core_package_bundles_no_library_so_its_licence_is_mit_alone() {
    // The core ships no licence folder: its field is Strata's MIT, as a llama.cpp package with no library.
    let root = root_with("strata", None);
    assert_eq!(
        rpm_license(&root, "strata").expect("no README is not an error for the core"),
        "MIT"
    );
    // Positive control: a backend with its README names the libgomp terms beside MIT.
    let root = root_with("strata-hip", Some("libgomp.txt: libgomp\n"));
    assert_eq!(
        rpm_license(&root, "strata-hip").expect("the backend README"),
        "MIT AND GPL-3.0-or-later WITH GCC-exception-3.1"
    );
    let _ = fs::remove_dir_all(&root);
}
