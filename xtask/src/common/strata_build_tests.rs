//! S2 tests of the build-info.sh the package phase reads (strata_build.rs). Nothing runs a build.

use super::*;

fn info(hip: bool) -> String {
    let src = Source {
        tag: "v0.2.31".into(),
        commit: "f41c904".into(),
        version: "0.2.31".into(),
        llama_commit: "3cf03257f219afbe7334045ff7c6a06ac68c627d".into(),
    };
    let engine = Engine {
        engine_dir: "/b/strata/hip/engine/stage".into(),
        kpack: hip.then(|| "/b/strata/hip/kpack".into()),
        shapes: hip.then(|| "/b/strata/hip/engine/shapes".into()),
        targets: "HIP gfx1100".into(),
        dist: "TheRock ROCm 10.2.0".into(),
    };
    build_info_text(
        "hip",
        &src,
        &engine,
        Path::new("/b/strata/hip/terminal/t.tar.gz"),
    )
}

fn keys(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, _)| k.to_string())
        .collect()
}

#[test]
fn s2_build_info_names_the_keys_the_package_phase_reads() {
    assert_eq!(
        keys(&info(true)),
        [
            "BUILD_BACKEND",
            "BUILD_STRATA_TAG",
            "BUILD_STRATA_COMMIT",
            "BUILD_ENGINE_VERSION",
            "BUILD_LLAMA_COMMIT",
            "BUILD_TARGETS",
            "BUILD_DIST",
            "BUILD_ENGINE_DIR",
            "BUILD_SHAPES_DIR",
            "BUILD_KPACK_DIR",
            "BUILD_TERMINAL_ARCHIVE",
        ]
    );
}

#[test]
fn s2_build_info_records_the_hip_values_in_single_quotes() {
    let text = info(true);
    assert!(text.contains("BUILD_BACKEND='hip'\n"), "{text}");
    assert!(text.contains("BUILD_STRATA_TAG='v0.2.31'\n"), "{text}");
    assert!(
        text.contains("BUILD_LLAMA_COMMIT='3cf03257f219afbe7334045ff7c6a06ac68c627d'\n"),
        "{text}"
    );
    assert!(
        text.contains("BUILD_KPACK_DIR='/b/strata/hip/kpack'\n"),
        "{text}"
    );
}

#[test]
fn s2_build_info_leaves_kpack_and_shapes_empty_for_cuda() {
    let text = info(false);
    assert!(text.contains("BUILD_KPACK_DIR=''\n"), "{text}");
    assert!(text.contains("BUILD_SHAPES_DIR=''\n"), "{text}");
}
