//! Pins of the Strata packages (linux/package_strata.rs): the rpm licence field, the payload compression
//! and the warning for a file over GitHub's release asset limit.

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

/// A scratch root of one empty payload folder, and an empty work folder beside it.
fn tiny_tree(name: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("xtask-payload-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (root, work) = (base.join("root"), base.join("work"));
    fs::create_dir_all(root.join("usr/share/doc/strata")).expect("scratch tree");
    fs::create_dir_all(&work).expect("scratch work folder");
    normalise(&base).expect("scratch modes");
    (root, work)
}

#[test]
fn the_rpm_spec_asks_for_an_xz_payload_of_level_6_on_all_threads() {
    let (root, work) = tiny_tree("rpm");
    // The spec is on disk before rpmbuild runs, so the outcome of rpmbuild itself is not the pin.
    let _ = build_rpm(&Build {
        root: &root,
        pkg: CORE,
        backend: Backend::Hip,
        version: "1.0+1",
        release: "1",
        work: &work,
        file: &work.join("tiny.rpm"),
        summary: "tiny",
        long: "tiny",
    });
    let spec = fs::read_to_string(work.join(format!("{CORE}.spec"))).expect("the spec");
    let payload: Vec<&str> = spec
        .lines()
        .filter(|l| l.contains("_binary_payload"))
        .collect();
    assert_eq!(payload, ["%global _binary_payload w6T0.xzdio"]);
    let _ = fs::remove_dir_all(work.parent().expect("base"));
}

#[test]
fn the_deb_is_compressed_with_xz() {
    let (root, work) = tiny_tree("deb");
    let file = work.join("tiny.deb");
    build_deb(&Deb {
        root: &root,
        pkg: CORE,
        version: "1.0+1",
        maintainer: "tester <tester@example.invalid>",
        file: &file,
        summary: "tiny",
        long: "tiny",
        depends: "",
        breaks: None,
    })
    .expect("dpkg-deb builds a tiny tree");
    let listed = std::process::Command::new("ar")
        .arg("t")
        .arg(&file)
        .output()
        .expect("ar lists the .deb members");
    let members = String::from_utf8_lossy(&listed.stdout);
    let data: Vec<&str> = members
        .lines()
        .filter(|m| m.starts_with("data.tar"))
        .collect();
    assert_eq!(data, ["data.tar.xz"]);
    let _ = fs::remove_dir_all(work.parent().expect("base"));
}

/// GitHub refuses a release asset of this size or more.
const ASSET_LIMIT: u64 = 2_147_483_648;

#[test]
fn a_package_file_warns_from_2_gib_exactly() {
    let file = Path::new("dist/strata-hip.deb");
    assert_eq!(size_warning(file, ASSET_LIMIT - 1), None);
    assert!(
        size_warning(file, ASSET_LIMIT).is_some(),
        "a file of exactly 2 GiB must warn"
    );
}

#[test]
fn the_size_warning_names_the_file_its_size_and_githubs_limit() {
    let bytes = 2_441_341_029;
    let text = size_warning(Path::new("dist/strata-hip.rpm"), bytes).expect("over the limit");
    assert!(text.contains("strata-hip.rpm"), "{text}");
    assert!(
        text.contains("2.27 GiB") || text.contains("2441341029"),
        "{text}"
    );
    assert!(text.contains("GitHub") && text.contains("2 GiB"), "{text}");
}
