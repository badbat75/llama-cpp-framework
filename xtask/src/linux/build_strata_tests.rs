//! S2 and NC1 tests of the Linux Strata build's own helpers (build_strata.rs): the config's [strata]
//! part read back, the build-info.sh the package phase reads, the CUDA engine folder, and the cmake
//! extra of the NemoChonk build (NC1, PLAN.md 13c "NC"). Nothing runs a build.

use super::*;
use crate::common::strata::{section_toml, StrataSection};
use crate::linux::config::BuildConfig;
use std::fs;

/// A config-build.toml with every key the configure phase writes before the [strata] part.
const HEAD: &str = "dist_root = '/dist'\nllama_cpp_dir = '/b/llama.cpp'\nhip_path = '/dist/hip'\n\
gpu_targets = 'gfx1100'\nbuild_type = 'Release'\nc_compiler = 'clang'\ncxx_compiler = 'clang++'\n\
linker_type = 'LLD'\ncuda_host_compiler = 'g++'\nbuild_jobs = 6\n";

fn section() -> StrataSection {
    StrataSection {
        hip_path: "/dist/hip".into(),
        cuda_path: "/dist/CUDA/13.2.0/linux".into(),
        gpu_targets: "gfx1100".into(),
        cuda_variant: "cuda13".into(),
        cuda_archs: "75;86;89;120".into(),
        build_jobs: 8,
        lto: true,
        offload_jobs: 2,
        cmake_extra: "-DX=1".into(),
    }
}

#[test]
fn s2_config_reads_back_the_strata_table_the_configure_phase_writes() {
    let text = format!("{HEAD}\n{}", section_toml(&section()).expect("serialise"));
    let cfg: BuildConfig = toml::from_str(&text).expect("the config parses");
    assert_eq!(cfg.strata, Some(section()));
}

#[test]
fn s2_config_without_a_strata_part_has_none() {
    let cfg: BuildConfig = toml::from_str(HEAD).expect("an old config parses");
    assert_eq!(
        cfg.strata, None,
        "a config from before Strata reads as no Strata part"
    );
}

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

/// A fresh folder under the temp dir for one test.
fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("xtask-s2-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("scratch dir");
    d
}

#[test]
fn s2_cuda_engine_dir_is_the_package_folder_one_level_down_with_a_strata_binary() {
    let pkg = scratch("cuda-pkg-one-level");
    fs::create_dir_all(pkg.join("a")).unwrap();
    fs::write(pkg.join("a/strata"), b"x").unwrap();
    fs::create_dir_all(pkg.join("b")).unwrap();
    fs::write(pkg.join("b/other"), b"x").unwrap();
    let got = cuda_engine_dir(&pkg);
    let _ = fs::remove_dir_all(&pkg);
    assert_eq!(got, Some(pkg.join("a")));
}

#[test]
fn s2_cuda_engine_dir_ignores_a_binary_too_shallow_or_too_deep() {
    let pkg = scratch("cuda-pkg-depth");
    fs::write(pkg.join("strata"), b"x").unwrap();
    fs::create_dir_all(pkg.join("c/deep")).unwrap();
    fs::write(pkg.join("c/deep/strata"), b"x").unwrap();
    let got = cuda_engine_dir(&pkg);
    let _ = fs::remove_dir_all(&pkg);
    assert_eq!(got, None);
}

// ── (c) The saved config text: BuildConfig::render, which save writes ──

fn config_with(strata: Option<StrataSection>) -> BuildConfig {
    BuildConfig {
        dist_root: "/dist".into(),
        llama_cpp_dir: "/b/llama.cpp".into(),
        hip_path: "/dist/hip".into(),
        gpu_targets: "gfx1100".into(),
        build_type: "Release".into(),
        c_compiler: "clang".into(),
        cxx_compiler: "clang++".into(),
        linker_type: "LLD".into(),
        cuda_host_compiler: "g++".into(),
        build_jobs: 6,
        build_dir: String::new(),
        strata,
    }
}

#[test]
fn s2_rendered_config_reads_back_its_strata_table() {
    let text = config_with(Some(section())).render();
    let back: BuildConfig = toml::from_str(&text).expect("the rendered config parses");
    assert_eq!(back.strata, Some(section()));
    assert_eq!(back.dist_root, "/dist", "a top-level key reads back too");
    assert_eq!(back.build_jobs, 6);
}

#[test]
fn s2_rendered_config_without_strata_has_no_strata_table() {
    let text = config_with(None).render();
    assert!(
        !text.contains("[strata]"),
        "a config with no Strata part names [strata]:\n{text}"
    );
    let back: BuildConfig = toml::from_str(&text).expect("the rendered config parses");
    assert_eq!(back.strata, None);
}

// ── NC1: the cmake extra of the NemoChonk build (PLAN.md 13c "NC") ──

#[test]
fn nc1_nemochonk_extra_appends_the_rocm_flags_to_the_engine_extra() {
    assert_eq!(
        nemochonk_extra("A B", Path::new("/dist/hip")),
        "A B -DCMAKE_HIP_COMPILER=/dist/hip/llvm/bin/clang++ -DCMAKE_HIP_COMPILER_ROCM_ROOT=/dist/hip"
    );
}

#[test]
fn nc1_nemochonk_extra_with_no_engine_extra_is_the_flags_alone() {
    assert_eq!(
        nemochonk_extra("", Path::new("/dist/hip")),
        "-DCMAKE_HIP_COMPILER=/dist/hip/llvm/bin/clang++ -DCMAKE_HIP_COMPILER_ROCM_ROOT=/dist/hip"
    );
}
