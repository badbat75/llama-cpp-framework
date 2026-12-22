//! Pins of the Strata packages (linux/package_strata.rs): the rpm licence field, the payload compression,
//! the warning for a file over GitHub's release asset limit and the hard links of repeated engine files.

use super::*;
use std::os::unix::fs::MetadataExt;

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

/// The staged files under /opt/strata/hip that hold one content each, and the mode the source gives them.
const REPEATS: [(&str, &str, u32); 9] = [
    ("engine/a.bin", "same", 0o644),
    ("engine/rocblas/library/a.bin", "same", 0o664),
    ("shapes/one/engine/a.bin", "same", 0o644),
    ("engine/tool", "same", 0o755),
    ("shapes/one/engine/tool", "same", 0o755),
    ("shapes/one/engine/other.bin", "SAME", 0o644),
    ("engine/empty", "", 0o644),
    ("shapes/one/engine/empty", "", 0o644),
    (".kpack/a.bin", "same", 0o644),
];

/// Writes `text` at `path` with `mode`, making the folders above it.
fn put(path: &Path, text: &str, mode: u32) {
    fs::create_dir_all(path.parent().expect("a parent")).expect("scratch folder");
    fs::write(path, text).expect("scratch file");
    set_mode(path, mode).expect("scratch mode");
}

/// A backend package staged by `stage_backend` from a small scratch build holding REPEATS, a symlink in
/// engine/ and, in the Terminal archive, files of the same content. Returns the scratch base and the root.
fn staged(name: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("xtask-gs1-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let build = base.join("build");
    for (rel, text, mode) in REPEATS {
        let (top, rest) = rel.split_once('/').expect("a folder and a file");
        put(&build.join(top).join(rest), text, mode);
    }
    std::os::unix::fs::symlink("a.bin", build.join("engine/link.bin")).expect("scratch link");
    let terminal = base.join("terminal/strata-terminal-x");
    put(&terminal.join("VERSION"), "1.0\n", 0o644);
    put(&terminal.join("bin/strata"), "same", 0o755);
    put(&terminal.join("one.bin"), "same", 0o644);
    put(&terminal.join("two.bin"), "same", 0o644);
    let archive = base.join("terminal.tar.gz");
    run_cmd(
        cmd("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(base.join("terminal"))
            .arg("strata-terminal-x"),
    )
    .expect("tar packs the scratch Terminal");
    let layout = layout(&base.join("layout"), Backend::Hip);
    put(&layout.llama_clone.join("LICENSE"), "MIT\n", 0o644);
    let info = BuildInfo {
        backend: "hip".into(),
        tag: "v0.2.31".into(),
        commit: "c".into(),
        engine_version: "0.2.31".into(),
        llama_commit: "c".into(),
        targets: "HIP gfx1100".into(),
        dist: "TheRock ROCm 10.2.0".into(),
        engine_dir: build.join("engine"),
        shapes_dir: Some(build.join("shapes")),
        kpack_dir: Some(build.join(".kpack")),
        terminal_archive: archive,
    };
    let root = base.join("root");
    stage_backend(
        &root,
        Backend::Hip,
        &info,
        &layout,
        &StrataSection::default(),
        "0.2.31+pai2",
        "MIT License\n",
    )
    .expect("stage_backend stages the scratch build");
    (base, root)
}

/// The inode of a path under /opt/strata/hip of `root`, a symlink not followed.
fn inode(root: &Path, rel: &str) -> u64 {
    fs::symlink_metadata(root.join("opt/strata/hip").join(rel))
        .unwrap_or_else(|e| panic!("{rel}: {e}"))
        .ino()
}

/// Every path of REPEATS still holds its own bytes under `root`.
fn assert_bytes(root: &Path) {
    for (rel, text, _) in REPEATS {
        let held = fs::read_to_string(root.join("opt/strata/hip").join(rel));
        assert_eq!(held.expect(rel), text, "{rel}: the bytes changed");
    }
}

/// The equal files of an unpacked or staged tree share their inode, the two modes apart.
fn assert_linked(root: &Path) {
    let plain = inode(root, "engine/a.bin");
    for rel in ["engine/rocblas/library/a.bin", "shapes/one/engine/a.bin"] {
        assert_eq!(inode(root, rel), plain, "{rel}: not a link of engine/a.bin");
    }
    assert_eq!(
        inode(root, "engine/tool"),
        inode(root, "shapes/one/engine/tool"),
        "the two programs are not one inode"
    );
}

#[test]
fn gs1_equal_engine_files_are_staged_as_one_inode() {
    let (base, root) = staged("stage");
    assert_linked(&root);
    assert_bytes(&root);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn gs1_other_files_keep_their_own_inode() {
    let (base, root) = staged("apart");
    let alone = [
        "engine/a.bin",
        "engine/tool",
        "shapes/one/engine/other.bin",
        "engine/empty",
        "shapes/one/engine/empty",
        ".kpack/a.bin",
        "terminal/1.0/bin/strata",
        "terminal/1.0/one.bin",
        "terminal/1.0/two.bin",
    ];
    let inodes: BTreeSet<u64> = alone.iter().map(|rel| inode(&root, rel)).collect();
    assert_eq!(inodes.len(), alone.len(), "some of {alone:?} were merged");
    let tree = root.join("opt/strata/hip");
    for (rel, mode) in [("engine/a.bin", 0o644), ("engine/tool", 0o755)] {
        let held = fs::metadata(tree.join(rel)).expect(rel).mode() & 0o777;
        assert_eq!(held, mode, "{rel}: the mode changed");
    }
    assert_eq!(
        fs::read_link(tree.join("engine/link.bin")).expect("still a symlink"),
        Path::new("a.bin")
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn gs1_the_deb_unpacks_with_the_links_and_the_same_bytes() {
    let (base, root) = staged("deb");
    let file = base.join("small.deb");
    build_deb(&Deb {
        root: &root,
        pkg: "strata-hip",
        version: "0.2.31+pai2",
        maintainer: "tester <tester@example.invalid>",
        file: &file,
        summary: "small",
        long: "small",
        depends: "",
        breaks: None,
    })
    .expect("dpkg-deb builds the small tree");
    let unpacked = base.join("unpacked");
    run_cmd(cmd("dpkg-deb").arg("-x").arg(&file).arg(&unpacked)).expect("dpkg-deb unpacks");
    assert_linked(&unpacked);
    assert_bytes(&unpacked);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn gs1_the_rpm_unpacks_with_the_links_and_the_same_bytes() {
    if ["rpmbuild", "rpm2cpio", "cpio"]
        .iter()
        .any(|tool| which(tool).is_none())
    {
        return;
    }
    let (base, root) = staged("rpm");
    let work = base.join("work");
    fs::create_dir_all(&work).expect("scratch work folder");
    let file = work.join("small.rpm");
    build_rpm(&Build {
        root: &root,
        pkg: "strata-hip",
        backend: Backend::Hip,
        version: "0.2.31+pai2",
        release: "1",
        work: &work,
        file: &file,
        summary: "small",
        long: "small",
    })
    .expect("rpmbuild builds the small tree");
    let unpacked = base.join("unpacked");
    fs::create_dir_all(&unpacked).expect("scratch unpack folder");
    run_cmd(
        cmd("sh")
            .current_dir(&unpacked)
            .args(["-c", "rpm2cpio \"$1\" | cpio -idm --quiet", "sh"])
            .arg(&file),
    )
    .expect("rpm2cpio and cpio unpack");
    assert_linked(&unpacked);
    assert_bytes(&unpacked);
    let _ = fs::remove_dir_all(&base);
}
