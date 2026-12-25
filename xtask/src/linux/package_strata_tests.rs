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
    let sfnx = layout.clone.join("engine/third_party/sfnx");
    put(&sfnx.join("LICENSE"), "sFNX's MIT", 0o644);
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

/// The engines come with Strata's own list only, which does not name every folder of its third_party.
#[test]
fn s10f8_the_backend_package_carries_the_texts_of_the_third_party_code() {
    let (base, root) = staged("third-party");
    let texts: Vec<String> = fs::read_dir(root.join("usr/share/private-ai/licenses/strata-hip"))
        .expect("the package's licences")
        .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    fs::remove_dir_all(&base).unwrap();
    assert!(texts.iter().any(|t| t == "sFNX's MIT"), "{texts:?}");
    let readme = |t: &&String| t.contains("llama.cpp.txt:") && t.contains("sfnx");
    assert!(texts.iter().any(|t| readme(&t)), "{texts:?}");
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

/// Where a symlink at `rel` of a package leads, as a path under the package root.
fn link_target(root: &Path, rel: &str) -> Option<PathBuf> {
    let target = fs::read_link(root.join(rel)).ok()?;
    let mut out = PathBuf::new();
    if target.is_relative() {
        out.push(Path::new(rel).parent().expect("a folder"));
    }
    for part in target.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::Normal(name) => out.push(name),
            _ => {}
        }
    }
    Some(out)
}

const HELD_DIR: &str = "usr/lib/private-ai/rocm/10.2.0";

/// A scratch runtime payload and Strata package: the dist's files in the engine
/// and in one shape (the library's copy with Strata's RUNPATH), and Strata's own.
fn gs4_trees(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("xtask-gs4-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (root, runtime) = (base.join("package"), base.join("runtime"));
    let held = runtime.join(HELD_DIR);
    fs::create_dir_all(held.join("lib")).expect("scratch runtime");
    let hip = held.join("lib/libamdhip64.so.7");
    fs::copy("/bin/true", &hip).expect("an ELF file");
    let patched = base.join("patched");
    fs::copy(&hip, &patched).expect("a copy to patch");
    run_cmd(
        cmd("patchelf")
            .args(["--set-rpath", "$ORIGIN"])
            .arg(&patched),
    )
    .expect("patchelf sets the RUNPATH");
    for (rel, text) in [
        ("lib/libhiprtc.so.7", "rtc"),
        ("lib/rocm_sysdeps/lib/librocm_sysdeps_z.so.1", "z"),
        ("lib/rocblas/library/k.co", "kernel"),
        ("lib/hipblaslt/library/gfx1100/h.co", "lt"),
        (".kpack/rccl_lib_gfx1100.kpack", "rccl"),
        (".kpack/blas_lib_gfx1100.kpack", "blas"),
    ] {
        put(&held.join(rel), text, 0o644);
    }
    let tree = root.join("opt/strata/hip");
    for rel in [
        "engine/libamdhip64.so.7",
        "shapes/one/engine/v1/libamdhip64.so.7",
    ] {
        fs::create_dir_all(tree.join(rel).parent().expect("a folder")).expect("scratch folder");
        fs::copy(&patched, tree.join(rel)).expect("scratch library");
    }
    for (rel, text) in [
        ("engine/libhiprtc.so.7", "rtc"),
        ("engine/librocm_sysdeps_z.so.1", "z"),
        ("engine/rocblas/library/k.co", "kernel"),
        ("engine/hipblaslt/library/gfx1100/h.co", "lt"),
        ("engine/kpack/blas_lib_gfx1100.kpack", "blas"),
        (".kpack/rccl_lib_gfx1100.kpack", "rccl"),
        ("shapes/one/engine/v1/rocblas/library/k.co", "kernel"),
        ("engine/strata", "program"),
        ("engine/libomp.so", "omp"),
        ("shapes/one/engine/v1/strata", "program"),
        ("shapes/one/engine/v1/libomp.so", "omp"),
    ] {
        put(&tree.join(rel), text, 0o644);
    }
    (base, root, runtime)
}

#[test]
fn gs4_the_dists_files_become_links_into_the_runtime_and_stratas_own_stay() {
    let (base, root, runtime) = gs4_trees("links");
    crate::common::rocm_runtime::link_engine(&root, &runtime, "10.2.0").expect("the links");
    for (rel, held) in [
        ("engine/libamdhip64.so.7", "lib/libamdhip64.so.7"),
        (
            "shapes/one/engine/v1/libamdhip64.so.7",
            "lib/libamdhip64.so.7",
        ),
        ("engine/libhiprtc.so.7", "lib/libhiprtc.so.7"),
        (
            "engine/librocm_sysdeps_z.so.1",
            "lib/rocm_sysdeps/lib/librocm_sysdeps_z.so.1",
        ),
        ("engine/rocblas/library/k.co", "lib/rocblas/library/k.co"),
        (
            "shapes/one/engine/v1/rocblas/library/k.co",
            "lib/rocblas/library/k.co",
        ),
        (
            "engine/hipblaslt/library/gfx1100/h.co",
            "lib/hipblaslt/library/gfx1100/h.co",
        ),
        (
            "engine/kpack/blas_lib_gfx1100.kpack",
            ".kpack/blas_lib_gfx1100.kpack",
        ),
        (
            ".kpack/rccl_lib_gfx1100.kpack",
            ".kpack/rccl_lib_gfx1100.kpack",
        ),
    ] {
        let rel = format!("opt/strata/hip/{rel}");
        assert_eq!(
            link_target(&root, &rel),
            Some(Path::new(HELD_DIR).join(held)),
            "{rel}"
        );
    }
    let tree = root.join("opt/strata/hip");
    link_repeats(&tree).expect("the hard links still run");
    for name in ["strata", "libomp.so"] {
        let (one, two) = (
            format!("engine/{name}"),
            format!("shapes/one/engine/v1/{name}"),
        );
        assert!(fs::symlink_metadata(tree.join(&one)).expect(&one).is_file());
        assert_eq!(inode(&root, &one), inode(&root, &two), "{name}");
    }
    // The rpm must still not require the libraries that are now links.
    let stems = private_stems(&tree);
    assert!(stems.contains("libamdhip64"), "{stems}");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn gs4_a_file_that_differs_from_the_runtimes_stops_the_package_naming_it() {
    let (base, root, runtime) = gs4_trees("differs");
    put(
        &root.join("opt/strata/hip/shapes/one/engine/v1/rocblas/library/k.co"),
        "other kernel",
        0o644,
    );
    let err = crate::common::rocm_runtime::link_engine(&root, &runtime, "10.2.0")
        .expect_err("a kernel file that differs");
    let text = format!("{err:#}");
    assert!(
        text.contains("shapes/one/engine/v1/rocblas/library/k.co"),
        "{text}"
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn gs4_the_stage_links_into_the_runtime_before_the_hard_links() {
    let code = include_str!("package_strata.rs")
        .split("\nfn stage_backend(")
        .nth(1)
        .expect("stage_backend");
    let body = code.split("\nfn ").next().expect("its body");
    let linked = body
        .find("link_engine(")
        .expect("stage_backend never links into the runtime");
    assert!(linked < body.find("link_repeats(").expect("the hard links"));
}

#[test]
fn gs4_a_library_the_runtime_lacks_stops_the_package_naming_it() {
    let (base, root, runtime) = gs4_trees("lacks");
    let rel = "opt/strata/hip/engine/libhipnew.so.1";
    put(&root.join(rel), "new in the dist", 0o644);
    let err = crate::common::rocm_runtime::link_engine(&root, &runtime, "10.2.0")
        .expect_err("a library the runtime does not hold");
    let text = format!("{err:#}");
    assert!(text.contains(rel), "{text}");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn gs4_the_runtime_unpacked_is_stratas_dist_at_this_trees_revision() {
    let base = std::env::temp_dir().join(format!("xtask-gs4-{}-unpack", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (dist_dir, work) = (base.join("dist"), base.join("work"));
    fs::create_dir_all(&dist_dir).expect("scratch dist");
    fs::create_dir_all(&work).expect("scratch work");
    let wanted = rocm_runtime::REVISION;
    for (dist, revision) in [
        ("10.2.0", wanted + 1),
        ("10.3.0", wanted),
        ("10.2.0", wanted - 1),
        ("10.2.0", wanted),
    ] {
        let package = format!("private-ai-rocm-{dist}");
        let tree = base.join(format!("{package}-{revision}"));
        put(
            &tree.join(format!("usr/lib/private-ai/rocm/{dist}/lib/which")),
            &format!("{dist} v{revision}"),
            0o644,
        );
        put(
            &tree.join("DEBIAN/control"),
            &format!(
                "Package: {package}\nVersion: {revision}\nArchitecture: all\n\
                 Maintainer: t <t@example.invalid>\nDescription: t\n"
            ),
            0o644,
        );
        normalise(&tree).expect("scratch modes");
        run_cmd(
            cmd("dpkg-deb")
                .args(["--root-owner-group", "--build"])
                .arg(&tree)
                .arg(dist_dir.join(format!("{package}-v{revision}-{DEB_ARCH}.deb"))),
        )
        .expect("a small runtime");
    }
    let held = unpack_runtime(&dist_dir, &work, "10.2.0").expect("the runtime");
    assert_eq!(
        fs::read_to_string(held.join("lib/which")).expect("its file"),
        format!("10.2.0 v{wanted}")
    );
    // Only the older and the newer revision are left: neither is used.
    let name = format!("private-ai-rocm-10.2.0-v{wanted}-{DEB_ARCH}.deb");
    fs::remove_file(dist_dir.join(&name)).expect("the wanted file removed");
    let err = unpack_runtime(&dist_dir, &work, "10.2.0").expect_err("no file of this revision");
    assert!(err.to_string().contains(&name), "{err}");
    let _ = fs::remove_dir_all(&base);
}

/// Compiles `source` with `cc` into `out`, with `args` after it.
fn compile(out: &Path, source: &str, args: &[&std::ffi::OsStr]) {
    let folder = out.parent().expect("a folder");
    fs::create_dir_all(folder).expect("scratch folder");
    let code = out.with_extension("c");
    fs::write(&code, source).expect("scratch source");
    run_cmd(cmd("cc").arg(&code).args(args).arg("-o").arg(out)).expect("cc");
    fs::remove_file(code).expect("scratch source removed");
}

#[test]
fn gs4_the_shlibdeps_scan_leaves_the_terminal_out_and_looks_in_the_runtime() {
    let base = std::env::temp_dir().join(format!("xtask-gs4-{}-scan", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (root, held) = (base.join("root"), base.join("held"));
    let tree = root.join("opt/strata/hip");
    let library = |path: &Path, soname: &str| {
        let soname = format!("-Wl,-soname,{soname}");
        let args = ["-shared", "-fPIC", &soname].map(std::ffi::OsStr::new);
        compile(path, "int gs4(void) { return 0; }\n", &args);
    };
    let program = |path: &Path, needs: &Path| {
        let args = [
            std::ffi::OsStr::new("-Wl,--no-as-needed"),
            needs.as_os_str(),
        ];
        compile(path, "int main(void) { return 0; }\n", &args);
    };
    let linked = held.join("lib/libgs4held.so.1");
    library(&linked, "libgs4held.so.1");
    program(&tree.join("engine/strata"), &linked);
    // A library that is nowhere: the scan would stop at the program needing it.
    let gone = base.join("libgs4gone.so.1");
    library(&gone, "libgs4gone.so.1");
    program(&tree.join("terminal/1.0/python"), &gone);
    fs::remove_file(&gone).expect("the library removed");

    let scan = |work: &str, held: &Path| {
        let work = base.join(work);
        fs::create_dir_all(&work).expect("scratch work");
        shlibdeps(&root, Backend::Hip, &work, Some(held))
    };
    let depends = scan("work", &held).expect("the scan");
    assert!(depends.contains("libc6 (>= "), "{depends}");
    scan("control", &base.join("nothing")).expect_err("the library is only in the runtime");
    let _ = fs::remove_dir_all(&base);
}
