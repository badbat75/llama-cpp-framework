use super::*;
use std::fs;
use std::path::PathBuf;

const DIST: &str = "10.2.0";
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

#[test]
fn gs3_the_runtime_takes_the_payload_and_hiprtc() {
    let (base, rocm, hip) = fake("set");
    let runtime = base.join("runtime");
    build_runtime(&rocm, &hip, &runtime, DIST).expect("the runtime is staged");
    for rel in PAYLOAD {
        let held = runtime.join(RUNTIME).join(rel);
        assert_eq!(
            fs::read(&held).ok().as_deref(),
            Some(rel.as_bytes()),
            "the runtime lacks {rel}"
        );
    }
    for stem in ["libhiprtc", "libhiprtc-builtins"] {
        let held = runtime.join(RUNTIME).join(format!("lib/{stem}.so.7"));
        assert!(
            fs::symlink_metadata(&held).is_ok_and(|m| m.is_file()),
            "{stem}.so.7 is not a file of the runtime"
        );
        assert_eq!(fs::read(&held).expect("hiprtc"), stem.as_bytes());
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
