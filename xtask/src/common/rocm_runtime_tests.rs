use super::*;
use crate::common::util::{cmd, run};
use std::fs;
use std::path::PathBuf;

const DIST: &str = "10.2.0";
const LIB: &str = "usr/lib/private-ai/lib";
const RUNTIME: &str = "usr/lib/private-ai/rocm/10.2.0";

/// What today's `llama.cpp-rocm` holds, by path under `usr/lib/private-ai`.
const PAYLOAD: [&str; 4] = [
    "lib/libamdhip64.so.7",
    "lib/rocm_sysdeps/lib/librocm_sysdeps_elf.so.1",
    "lib/rocblas/library/TensileLibrary_gfx1200.co",
    ".kpack/blas_lib_gfx1200.kpack",
];

fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("a parent")).expect("scratch folder");
    fs::write(path, bytes).expect("scratch file");
}

/// A scratch base, the staged `llama.cpp-rocm` root and a fake dist holding
/// the two hiprtc libraries behind their soname links.
fn fake(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("xtask-gs3-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (rocm, hip) = (base.join("rocm"), base.join("dist"));
    for rel in PAYLOAD {
        put(&rocm.join("usr/lib/private-ai").join(rel), rel.as_bytes());
    }
    for stem in ["libhiprtc", "libhiprtc-builtins"] {
        put(&hip.join(format!("lib/{stem}.so.7.2")), stem.as_bytes());
        std::os::unix::fs::symlink(
            format!("{stem}.so.7.2"),
            hip.join(format!("lib/{stem}.so.7")),
        )
        .expect("soname link");
    }
    (base, rocm, hip)
}

/// The file the link at `root/rel` installs as, inside the package root
/// `runtime`: its target may be absolute (a path of the installed system) or
/// relative.
fn target(root: &Path, rel: &str, runtime: &Path) -> PathBuf {
    let link = fs::read_link(root.join(rel)).unwrap_or_else(|_| panic!("{rel} is not a link"));
    let joined = Path::new("/")
        .join(rel)
        .parent()
        .expect("a parent")
        .join(link);
    let mut installed = PathBuf::new();
    for part in joined.components() {
        match part {
            std::path::Component::ParentDir => {
                installed.pop();
            }
            std::path::Component::Normal(p) => installed.push(p),
            _ => {}
        }
    }
    runtime.join(installed)
}

#[test]
fn gs3_the_runtime_takes_the_payload_and_hiprtc_and_the_package_is_links() {
    let (base, rocm, hip) = fake("set");
    let runtime = base.join("runtime");
    build_runtime(&rocm, &hip, &runtime, DIST).expect("the runtime is staged");
    link(&rocm, &runtime, DIST).expect("the package is linked");
    for rel in PAYLOAD {
        let held = runtime.join(RUNTIME).join(rel);
        assert_eq!(
            fs::read(&held).ok().as_deref(),
            Some(rel.as_bytes()),
            "the runtime lacks {rel}"
        );
        let shipped = format!("usr/lib/private-ai/{rel}");
        assert_eq!(target(&rocm, &shipped, &runtime), held, "{shipped}");
    }
    for stem in ["libhiprtc", "libhiprtc-builtins"] {
        let held = runtime.join(RUNTIME).join(format!("lib/{stem}.so.7"));
        assert!(
            fs::symlink_metadata(&held).is_ok_and(|m| m.is_file()),
            "{stem}.so.7 is not a file of the runtime"
        );
        assert_eq!(fs::read(&held).expect("hiprtc"), stem.as_bytes());
        // llama.cpp-rocm keeps its own paths: it gets none it did not have.
        assert!(!rocm.join(LIB).join(format!("{stem}.so.7")).exists());
    }
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn gs3_a_file_that_differs_beyond_its_runpath_stops_and_is_named() {
    let (base, rocm, hip) = fake("differs");
    let runtime = base.join("runtime");
    // A real ELF file: AMD's bytes in the runtime, a copy with RUNPATH
    // $ORIGIN in the package, as Strata ships them.
    let elf = format!("{LIB}/libamdhip64.so.7");
    fs::copy("/bin/true", rocm.join(&elf)).expect("an ELF file");
    build_runtime(&rocm, &hip, &runtime, DIST).expect("the runtime is staged");
    run(cmd("patchelf")
        .args(["--set-rpath", "$ORIGIN"])
        .arg(rocm.join(&elf)))
    .expect("patchelf");
    link(&rocm, &runtime, DIST).expect("equal but for the RUNPATH");
    assert_eq!(
        target(&rocm, &elf, &runtime),
        runtime.join(RUNTIME).join("lib/libamdhip64.so.7")
    );
    assert_eq!(
        fs::read(runtime.join(RUNTIME).join("lib/libamdhip64.so.7")).expect("the runtime's"),
        fs::read("/bin/true").expect("the dist's"),
        "the comparison patched the runtime's own file"
    );

    // The same library with a byte more, then a kernel file of other bytes.
    let mut patched = fs::read(runtime.join(RUNTIME).join("lib/libamdhip64.so.7")).expect("elf");
    patched.push(0);
    for (rel, bytes) in [
        (elf.clone(), patched),
        (
            format!("{LIB}/rocblas/library/TensileLibrary_gfx1200.co"),
            b"other kernels".to_vec(),
        ),
    ] {
        let package = base.join("other");
        let _ = fs::remove_dir_all(&package);
        put(&package.join(&rel), &bytes);
        let err = link(&package, &runtime, DIST).expect_err(&rel);
        let file = Path::new(&rel).file_name().expect("a name");
        assert!(
            format!("{err:#}").contains(&*file.to_string_lossy()),
            "the error does not name {rel}: {err:#}"
        );
    }
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn gs4_llama_cpp_targets_that_lack_one_of_stratas_stop_the_package_naming_it() {
    targets_cover("gfx1030;gfx1100;gfx1201", "gfx1100;gfx1201").expect("a superset");
    let err = targets_cover("gfx1030;gfx1100", "gfx1100;gfx1201")
        .expect_err("gfx1201 has no kernels in the runtime");
    assert!(err.to_string().contains("gfx1201"), "{err}");
    let code = include_str!("../linux/package_strata.rs");
    assert!(
        code.contains("targets_cover("),
        "the package phase never checks the targets"
    );
}
