//! S2 and NC1/NC2 tests (ARCHITECTURE.md "Strata as the second engine"; NC1 and NC2, PLAN.md 13c
//! "NC", are the NemoChonk engine): the pure parts of Strata's configure and build, ported from
//! strata-framework's tests/01-configure.bats, 02-build.bats and common.bats.
//! Nothing here runs a command or reads a file: the command builders are inspected as data.

use super::*;
use crate::Backend;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = "/build-root";

fn args(c: &Command) -> Vec<String> {
    c.get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

/// The value a command sets for one variable; None when it is not set (or removed).
fn env(c: &Command, key: &str) -> Option<String> {
    c.get_envs()
        .find(|(k, _)| k.to_string_lossy() == key)
        .and_then(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()))
}

fn program(c: &Command) -> String {
    c.get_program().to_string_lossy().into_owned()
}

/// The argument after `flag`, when the command carries the pair.
fn value_of(c: &Command, flag: &str) -> Option<String> {
    let a = args(c);
    a.iter()
        .position(|x| x == flag)
        .and_then(|i| a.get(i + 1).cloned())
}

/// The first argument is the script the command runs (`bash <script>`, `python3 <script>`).
fn runs(c: &Command, script: &str) -> bool {
    args(c)
        .first()
        .is_some_and(|a| Path::new(a).ends_with(script))
}

/// Everything one engine build of a backend is given, owned so `EngineBuild` can borrow it.
struct Inputs {
    strata: PathBuf,
    llama: PathBuf,
    layout: StrataLayout,
    hip: PathBuf,
    archs: String,
    version: String,
    commit: String,
    jobs: u32,
    extra: String,
}

fn inputs(backend: Backend) -> Inputs {
    let root = Path::new(ROOT);
    let layout = layout(root, backend);
    Inputs {
        strata: layout.clone.clone(),
        llama: layout.llama_clone.clone(),
        layout,
        hip: PathBuf::from("/dist/TheRock/10.2.0/linux"),
        archs: "gfx1100;gfx1201".into(),
        version: "0.2.31".into(),
        commit: "3cf03257f219afbe7334045ff7c6a06ac68c627d".into(),
        jobs: 18,
        extra: "-DSTRATA_BUILD_HY4=ON".into(),
    }
}

fn build_of(i: &Inputs) -> EngineBuild<'_> {
    EngineBuild {
        strata: &i.strata,
        llama: &i.llama,
        layout: &i.layout,
        hip: &i.hip,
        archs: &i.archs,
        version: &i.version,
        commit: &i.commit,
        jobs: i.jobs,
        extra: &i.extra,
    }
}

// ── Release tag (02-build.sh: the newest vX.Y.Z or vX.Y.Z.W, as versions) ──

#[test]
fn s2_tag_picks_the_highest_stable_release_compared_as_versions() {
    assert_eq!(
        newest_release_tag(&["v0.2.9", "v0.2.31", "v0.2.10"]).as_deref(),
        Some("v0.2.31"),
    );
}

#[test]
fn s2_tag_ignores_pre_releases_nightlies_and_other_names() {
    let tags = [
        "v0.3.0-rc1",
        "v0.3.0-beta.2",
        "nightly-2026.12.01",
        "main",
        "0.2.40",
        "v0.2.31.1.2",
        "v0.2.31",
    ];
    assert_eq!(newest_release_tag(&tags).as_deref(), Some("v0.2.31"));
}

#[test]
fn s2_tag_takes_a_four_part_release_over_its_three_part_base() {
    assert_eq!(
        newest_release_tag(&["v0.2.31", "v0.2.31.1"]).as_deref(),
        Some("v0.2.31.1"),
    );
}

#[test]
fn s2_tag_without_a_stable_release_is_none() {
    assert_eq!(newest_release_tag(&["v1.0", "v0.3.0-rc1"]), None);
    assert_eq!(newest_release_tag(&[]), None);
}

// ── The llama.cpp pin (02-build.sh reads LLAMA_CPP_COMMIT of terminal/setup.py) ──
// The fixture line is the one the installed Terminal 0.1.80 carries; the pin of the tag the
// coordinator builds is read on the machine, not here.

const PIN: &str = "CUDA_VERSION = 13\nLLAMA_CPP_COMMIT = \"3cf03257f219afbe7334045ff7c6a06ac68c627d\"  # the pin\n";

#[test]
fn s2_llama_pin_reads_the_quoted_40_hex_commit_with_a_trailing_comment() {
    assert_eq!(
        llama_commit_pin(PIN).as_deref(),
        Some("3cf03257f219afbe7334045ff7c6a06ac68c627d"),
    );
}

#[test]
fn s2_llama_pin_refuses_what_the_script_refuses() {
    for (why, text) in [
        (
            "upper-case hex",
            "LLAMA_CPP_COMMIT = \"3CF03257F219AFBE7334045FF7C6A06AC68C627D\"\n",
        ),
        (
            "39 hex digits",
            "LLAMA_CPP_COMMIT = \"3cf03257f219afbe7334045ff7c6a06ac68c627\"\n",
        ),
        (
            "a commented-out line",
            "# LLAMA_CPP_COMMIT = \"3cf03257f219afbe7334045ff7c6a06ac68c627d\"\n",
        ),
        (
            "an indented line (the script's sed anchors at column 0)",
            "    LLAMA_CPP_COMMIT = \"3cf03257f219afbe7334045ff7c6a06ac68c627d\"\n",
        ),
        ("no line at all", "CUDA_VERSION = 13\n"),
    ] {
        assert_eq!(llama_commit_pin(text), None, "{why} is not a pin");
    }
}

#[test]
fn s2_llama_pin_takes_the_first_assignment() {
    let text = "LLAMA_CPP_COMMIT = \"1111111111111111111111111111111111111111\"\n\
                LLAMA_CPP_COMMIT = \"2222222222222222222222222222222222222222\"\n";
    assert_eq!(
        llama_commit_pin(text).as_deref(),
        Some("1111111111111111111111111111111111111111"),
    );
}

// ── The engine's project version (02-build.sh, ENGINE_VERSION) ──

#[test]
fn s2_engine_version_reads_the_cmake_project_line_with_leading_blanks() {
    let text =
        "cmake_minimum_required(VERSION 3.20)\n  project(strata VERSION 0.2.31 LANGUAGES C CXX)\n";
    assert_eq!(engine_version(text).as_deref(), Some("0.2.31"));
    assert_eq!(engine_version("project(other VERSION 1.0)\n"), None);
}

// ── The hip archs and variants (01-configure.sh, 02-build.sh) ──

#[test]
fn s2_hip_default_archs_are_the_ten_archs_of_the_hip_variants() {
    assert_eq!(
        HIP_ARCHS,
        "gfx1030;gfx1031;gfx1100;gfx1101;gfx1102;gfx1103;gfx1150;gfx1151;gfx1200;gfx1201",
    );
}

#[test]
fn s2_hip_variant_names_the_packaged_variant_of_the_targets() {
    assert_eq!(hip_variant("gfx1200"), "rx9070");
    assert_eq!(hip_variant("gfx1201"), "rx9070");
    assert_eq!(hip_variant("gfx1200;gfx1201"), "rx9070");
    assert_eq!(hip_variant("gfx1100"), "rx7900");
    assert_eq!(hip_variant("gfx1102"), "rx7900");
    assert_eq!(
        hip_variant(
            "gfx1030;gfx1031;gfx1100;gfx1101;gfx1102;gfx1103;gfx1150;gfx1151;gfx1200;gfx1201"
        ),
        "all"
    );
}

#[test]
fn s2_hip_variant_of_any_other_arch_list_is_local() {
    assert_eq!(hip_variant("gfx1030"), "local");
    assert_eq!(hip_variant("gfx1100;gfx1101;gfx1102"), "local");
}

// ── The CUDA variant by the toolkit's major version (01-configure.sh) ──

#[test]
fn s2_cuda_variant_follows_the_toolkit_major_version() {
    assert_eq!(cuda_variant("13.2.0"), Some(("cuda13", "75;86;89;120")));
    assert_eq!(
        cuda_variant("12.8"),
        Some(("cuda12", "60;61;70;75;80;86;89"))
    );
}

#[test]
fn s2_cuda_variant_refuses_other_majors_and_lookalikes() {
    for v in ["11.8", "130.1", "13", "", "113.0"] {
        assert_eq!(cuda_variant(v), None, "{v:?} has no variant");
    }
}

// ── The engine's cmake arguments (01-configure.sh, CFG_CMAKE_EXTRA) ──

#[test]
fn s2_cmake_extra_adds_the_sccache_launchers_when_sccache_is_found() {
    assert_eq!(
        cmake_extra(Some(Path::new("/usr/bin/sccache")), None),
        "-DCMAKE_C_COMPILER_LAUNCHER=/usr/bin/sccache -DCMAKE_CXX_COMPILER_LAUNCHER=/usr/bin/sccache -DCMAKE_HIP_COMPILER_LAUNCHER=/usr/bin/sccache",
    );
}

#[test]
fn s2_cmake_extra_without_sccache_is_empty() {
    assert_eq!(cmake_extra(None, None), "");
}

#[test]
fn s2_cmake_extra_keeps_a_hand_edit_even_an_empty_one() {
    let sc = Path::new("/usr/bin/sccache");
    assert_eq!(cmake_extra(Some(sc), Some("")), "");
    assert_eq!(cmake_extra(Some(sc), Some("-DX=1")), "-DX=1");
}

// ── The [strata] part of config-build.toml ──

fn section() -> StrataSection {
    StrataSection {
        hip_path: "/dist/TheRock/10.2.0/linux".into(),
        cuda_path: "/dist/CUDA/13.2.0/linux".into(),
        gpu_targets: HIP_ARCHS.into(),
        cuda_variant: "cuda13".into(),
        cuda_archs: "75;86;89;120".into(),
        build_jobs: 18,
        lto: false,
        offload_jobs: 4,
        cmake_extra: "-DX=1".into(),
    }
}

#[derive(Serialize, Deserialize)]
struct Doc {
    strata: StrataSection,
}

#[test]
fn s2_strata_section_is_the_strata_table_with_the_configure_keys() {
    let text = toml::to_string(&Doc { strata: section() }).expect("serialise");
    assert!(
        text.lines().any(|l| l.trim() == "[strata]"),
        "no [strata] table in:\n{text}"
    );
    for key in [
        "hip_path",
        "cuda_path",
        "gpu_targets",
        "cuda_variant",
        "cuda_archs",
        "build_jobs",
        "lto",
        "offload_jobs",
        "cmake_extra",
    ] {
        assert!(
            text.lines()
                .any(|l| l.trim_start().starts_with(&format!("{key} "))),
            "key {key} missing from:\n{text}"
        );
    }
}

#[test]
fn s2_strata_section_reads_back_what_it_wrote() {
    let text = toml::to_string(&Doc { strata: section() }).expect("serialise");
    let back: Doc = toml::from_str(&text).expect("parse");
    assert_eq!(back.strata, section());
}

#[test]
fn s2_a_rerun_keeps_the_hand_edits_of_the_old_section() {
    let fresh = StrataSection {
        build_jobs: 18,
        ..section()
    };
    let old = StrataSection {
        gpu_targets: "gfx1100".into(),
        build_jobs: 8,
        lto: true,
        offload_jobs: 2,
        cmake_extra: "-DX=1".into(),
        ..section()
    };
    let got = keep_hand_edits(fresh, Some(old));
    assert_eq!(got.gpu_targets, "gfx1100", "narrowed archs kept");
    assert_eq!(got.build_jobs, 8, "hand-set jobs kept, not the default 18");
    assert!(got.lto, "the LTO toggle kept");
    assert_eq!(got.offload_jobs, 2, "offload jobs kept");
    assert_eq!(got.cmake_extra, "-DX=1", "hand-edited cmake arguments kept");
}

#[test]
fn s2_a_rerun_refreshes_the_paths_and_the_variant() {
    let fresh = section();
    let old = StrataSection {
        cuda_path: "/dist/CUDA/13.1.0/linux".into(),
        cuda_variant: "cuda12".into(),
        cuda_archs: "60".into(),
        hip_path: String::new(),
        ..section()
    };
    let got = keep_hand_edits(fresh.clone(), Some(old));
    assert_eq!(got.cuda_path, fresh.cuda_path);
    assert_eq!(got.hip_path, fresh.hip_path);
    assert_eq!(got.cuda_variant, fresh.cuda_variant);
    assert_eq!(got.cuda_archs, fresh.cuda_archs);
}

#[test]
fn s2_a_first_configure_takes_the_fresh_section() {
    assert_eq!(keep_hand_edits(section(), None), section());
}

// ── The stage layout under the build root (02-build.sh, common.sh) ──

#[test]
fn s2_layout_engine_stage_shapes_and_q4_lite_sit_under_the_backend() {
    let l = layout(Path::new(ROOT), Backend::Hip);
    let engine = Path::new(ROOT).join("strata/hip/engine");
    assert_eq!(l.engine_out(), engine);
    assert_eq!(l.stage(), engine.join("stage"));
    assert_eq!(l.shapes(), engine.join("shapes"));
    assert_eq!(l.shape_engine("hy4"), engine.join("shapes/hy4/engine"));
    assert_eq!(l.q4_lite_out(), engine.join("q4_lite"));
    assert_eq!(l.split_out(), engine.join("split"));
}

#[test]
fn s2_layout_terminal_kpack_and_build_info_sit_under_the_backend() {
    let l = layout(Path::new(ROOT), Backend::Hip);
    let backend = Path::new(ROOT).join("strata/hip");
    assert_eq!(l.terminal(), backend.join("terminal"));
    assert_eq!(l.kpack(), backend.join("kpack"));
    assert_eq!(l.build_info(), backend.join("build-info.sh"));
}

#[test]
fn s2_layout_cuda_package_sits_in_the_engine_folder() {
    let l = layout(Path::new(ROOT), Backend::Cuda);
    assert_eq!(l.cuda_pkg(), Path::new(ROOT).join("strata/cuda/engine/pkg"));
}

#[test]
fn s2_layout_each_shape_exe_is_in_the_engine_build_folder() {
    let l = layout(Path::new(ROOT), Backend::Hip);
    let b = Path::new(ROOT).join("strata/hip/engine/b");
    assert_eq!(l.shape_exe("hy4"), b.join("strata-hy4"));
    assert_eq!(
        l.shape_exe("inkling2"),
        b.join("src/inkling2/strata-inkling")
    );
}

#[test]
fn s2_layout_llama_checkout_is_the_strata_one_not_the_framework_one() {
    let l = layout(Path::new(ROOT), Backend::Hip);
    assert_eq!(l.llama_clone, Path::new(ROOT).join("strata/llama.cpp"));
    assert_ne!(l.llama_clone, Path::new(ROOT).join("llama.cpp"));
}

#[test]
fn s2_layout_strata_clone_is_apart_from_the_llama_checkout_and_the_trees() {
    let l = layout(Path::new(ROOT), Backend::Hip);
    assert_ne!(l.clone, l.llama_clone);
    assert!(
        !l.clone.starts_with(&l.backend_root),
        "the Strata clone sits inside the backend tree"
    );
    assert!(
        !l.llama_clone.starts_with(&l.backend_root),
        "the llama checkout sits inside the backend tree"
    );
}

#[test]
fn s2_layout_hip_and_cuda_trees_do_not_nest() {
    let hip = layout(Path::new(ROOT), Backend::Hip).backend_root;
    let cuda = layout(Path::new(ROOT), Backend::Cuda).backend_root;
    assert_ne!(hip, cuda);
    assert!(!hip.starts_with(&cuda) && !cuda.starts_with(&hip));
}

// ── stage_rccl (common.bats, pure parts) ──

#[test]
fn s2_rccl_scratch_is_never_the_stage_nor_inside_it() {
    let stage = Path::new(ROOT).join("strata/hip/engine/stage");
    let scratch = rccl_collect_scratch(&stage);
    assert!(
        scratch != stage && !scratch.starts_with(&stage),
        "collect_libs.py would write into the stage: {}",
        scratch.display()
    );
}

#[test]
fn s2_rccl_licences_are_the_five_texts_by_their_stage_names() {
    let names: Vec<&str> = rccl_licences().iter().map(|(n, _)| *n).collect();
    assert_eq!(
        names,
        [
            "rocm-rccl.txt",
            "amd-smi.txt",
            "rocm-core.txt",
            "libnl.txt",
            "libmnl.txt"
        ],
    );
}

#[test]
fn s2_rccl_kpack_names_follow_the_archs_in_order() {
    assert_eq!(
        rccl_kpack_names("gfx1100;gfx1201"),
        ["rccl_lib_gfx1100.kpack", "rccl_lib_gfx1201.kpack"],
    );
}

#[test]
fn s2_rccl_copies_only_the_libraries_the_stage_lacks() {
    let got = rccl_libs_to_copy(
        &["librccl.so.1", "libamdhip64.so.7", "libamd_smi.so.27"],
        &["libamdhip64.so.7", "SYSTEM-LIBS.txt"],
    );
    assert_eq!(got, ["librccl.so.1", "libamd_smi.so.27"]);
}

// Unix paths, compared as text: this build runs on Linux only.
#[cfg(unix)]
#[test]
fn s2_collect_libs_gets_the_binary_the_searches_and_an_out_outside_the_stage() {
    let i = inputs(Backend::Hip);
    let hp = PathBuf::from("/dist/TheRock/10.2.0/linux");
    let lib = hp.join("lib");
    let sys = hp.join("lib/rocm_sysdeps/lib");
    let stage = i.layout.stage();
    let scratch = rccl_collect_scratch(&stage);
    let c = collect_libs_command(
        &i.strata,
        &lib.join("librccl.so.1"),
        &[lib.as_path(), sys.as_path()],
        "librccl.so.1",
        &scratch,
        &i.hip,
        &i.archs,
    );
    assert!(runs(&c, "collect_libs.py"), "{:?}", args(&c));
    assert_eq!(
        value_of(&c, "--binary"),
        Some(lib.join("librccl.so.1").display().to_string())
    );
    assert_eq!(value_of(&c, "--also").as_deref(), Some("librccl.so.1"));
    let out = value_of(&c, "--out").expect("no --out");
    assert!(
        !Path::new(&out).starts_with(&stage),
        "--out is in the stage: {out}"
    );
    let searches: Vec<String> = args(&c)
        .windows(2)
        .filter(|w| w[0] == "--search")
        .map(|w| w[1].clone())
        .collect();
    assert_eq!(
        searches,
        [lib.display().to_string(), sys.display().to_string()]
    );
    // The NC2 fix (build_hip_linux.sh:101, build.py:529-531): collect_libs.py keeps the kernel
    // data files whose names carry a wanted gfx arch plus the nameless ones, so the command names
    // the dist's rocblas and hipblaslt libraries and the configured archs as a comma list (the
    // fixture's archs, `gfx1100;gfx1201`, joined).
    let data: Vec<String> = args(&c)
        .windows(2)
        .filter(|w| w[0] == "--data")
        .map(|w| w[1].clone())
        .collect();
    assert_eq!(
        data,
        [
            format!("{}=rocblas/library", lib.join("rocblas/library").display()),
            format!(
                "{}=hipblaslt/library",
                lib.join("hipblaslt/library").display()
            ),
        ],
        "the --data sources are not the dist's rocblas and hipblaslt libraries"
    );
    assert_eq!(
        value_of(&c, "--data-arch").as_deref(),
        Some("gfx1100,gfx1201"),
        "--data-arch is not the fixture archs as a comma list"
    );
}

// ── The engine builds (02-build.sh; 02-build.bats, as data) ──

#[test]
fn s2_every_engine_build_keeps_no_debug_symbols() {
    let hip = inputs(Backend::Hip);
    let cuda = inputs(Backend::Cuda);
    let split = hip.layout.split_out().join("split-toolchain.cmake");
    let commands = [
        hip_engine_command(&build_of(&hip), "rx9070", &hip.layout.split_out()),
        split_engine_command(&build_of(&hip), &split),
        q4_lite_command(&build_of(&hip)),
        cuda_engine_command(
            &build_of(&cuda),
            Path::new("/dist/CUDA/13.2.0/linux"),
            "cuda13",
            "75;86;89;120",
        ),
    ];
    for c in &commands {
        assert_eq!(
            env(c, "STRATA_KEEP_SYMBOLS").as_deref(),
            Some("0"),
            "{} {:?} keeps symbols",
            program(c),
            args(c)
        );
    }
}

#[test]
fn s2_hip_engine_runs_build_hip_linux_without_a_package() {
    let i = inputs(Backend::Hip);
    let split = i.layout.split_out();
    let c = hip_engine_command(&build_of(&i), "rx9070", &split);
    assert_eq!(program(&c), "bash");
    assert!(
        runs(&c, "tools/packaging/build_hip_linux.sh"),
        "{:?}",
        args(&c)
    );
    assert_eq!(env(&c, "NO_PACKAGE").as_deref(), Some("1"));
    assert_eq!(
        env(&c, "SHAPE"),
        None,
        "the main engine is not a shape build"
    );
}

#[test]
fn s2_hip_engine_takes_its_inputs_from_the_layout_and_the_config() {
    let i = inputs(Backend::Hip);
    let split = i.layout.split_out();
    let c = hip_engine_command(&build_of(&i), "rx9070", &split);
    let want = [
        ("VARIANT", "rx9070".to_string()),
        ("ARCHS", i.archs.clone()),
        ("HP", i.hip.display().to_string()),
        ("SRC", i.strata.display().to_string()),
        ("LLAMA", i.llama.display().to_string()),
        ("OUT", i.layout.engine_out().display().to_string()),
        ("SPLIT_DIR", split.display().to_string()),
        ("PKGVER", i.version.clone()),
        ("COMMIT", i.commit.clone()),
        ("JOBS", i.jobs.to_string()),
        ("STRATA_CMAKE_EXTRA", i.extra.clone()),
    ];
    for (key, value) in want {
        assert_eq!(env(&c, key).as_deref(), Some(value.as_str()), "{key}");
    }
}

#[test]
fn s2_split_engine_is_built_by_its_script_with_the_engine_arguments_as_toolchain() {
    let i = inputs(Backend::Hip);
    let toolchain = i.layout.engine_out().join("split-toolchain.cmake");
    let c = split_engine_command(&build_of(&i), &toolchain);
    assert_eq!(program(&c), "bash");
    assert!(
        runs(&c, "tools/packaging/build_split_hip.sh"),
        "{:?}",
        args(&c)
    );
    assert_eq!(
        env(&c, "CMAKE_TOOLCHAIN_FILE"),
        Some(toolchain.display().to_string())
    );
    assert_eq!(
        env(&c, "B"),
        Some(i.layout.split_out().display().to_string())
    );
    assert_eq!(env(&c, "GG"), Some(i.llama.display().to_string()));
}

#[test]
fn s2_q4_lite_is_its_own_shape_build_into_its_own_folder() {
    let i = inputs(Backend::Hip);
    let c = q4_lite_command(&build_of(&i));
    assert_eq!(env(&c, "SHAPE").as_deref(), Some("q4_lite"));
    assert_eq!(env(&c, "VARIANT").as_deref(), Some("framework"));
    assert_eq!(
        env(&c, "OUT"),
        Some(i.layout.q4_lite_out().display().to_string())
    );
    assert_eq!(env(&c, "SPLIT_DIR"), None, "q4_lite takes no split engines");
    assert_eq!(
        env(&c, "STRATA_CMAKE_EXTRA"),
        Some(i.extra.clone()),
        "the arguments the caller composed reach the build untouched"
    );
}

#[test]
fn s2_cuda_engine_takes_its_variant_the_toolkit_and_the_llama_checkout() {
    let i = inputs(Backend::Cuda);
    let cuda = PathBuf::from("/dist/CUDA/13.2.0/linux");
    let c = cuda_engine_command(&build_of(&i), &cuda, "cuda13", "75;86;89;120");
    assert_eq!(program(&c), "sh");
    assert!(
        runs(&c, "tools/packaging/build_cuda_linux.sh"),
        "{:?}",
        args(&c)
    );
    assert_eq!(env(&c, "VARIANT").as_deref(), Some("cuda13"));
    assert_eq!(env(&c, "ARCHS").as_deref(), Some("75;86;89;120"));
    assert_eq!(
        env(&c, "CUDACXX"),
        Some(cuda.join("bin/nvcc").display().to_string())
    );
    let path = env(&c, "PATH").expect("no PATH");
    assert_eq!(
        path.split(':').next(),
        Some(cuda.join("bin").display().to_string().as_str()),
        "nvcc's folder is not first on PATH"
    );
    assert_eq!(
        env(&c, "OUT"),
        Some(i.layout.cuda_pkg().display().to_string())
    );
    assert_eq!(
        env(&c, "BUILD"),
        Some(i.layout.engine_out().join("b").display().to_string())
    );
    assert_eq!(
        env(&c, "BUILD_VISION_DIR"),
        Some(i.layout.engine_out().join("bv").display().to_string())
    );
    assert_eq!(
        env(&c, "STRATA_GGML_DIR"),
        Some(i.llama.display().to_string())
    );
}

#[test]
fn s2_shapes_are_cmake_targets_of_the_engine_build() {
    let i = inputs(Backend::Hip);
    let c = shapes_build_command(&build_of(&i));
    assert_eq!(program(&c), "cmake");
    let a = args(&c);
    assert_eq!(a.first().map(String::as_str), Some("--build"));
    assert_eq!(
        a.get(1).map(String::as_str),
        Some(
            i.layout
                .engine_out()
                .join("b")
                .display()
                .to_string()
                .as_str()
        )
    );
    let targets: Vec<&str> = a
        .iter()
        .skip_while(|x| *x != "--target")
        .skip(1)
        .take_while(|x| !x.starts_with('-'))
        .map(String::as_str)
        .collect();
    assert_eq!(targets, ["strata-hy4", "strata-inkling"]);
    assert_eq!(value_of(&c, "-j").as_deref(), Some("18"));
}

#[test]
fn s2_shape_package_is_the_framework_variant_into_its_shape_folder() {
    let i = inputs(Backend::Hip);
    for shape in ["hy4", "inkling2", "q4_lite"] {
        let c = shape_package_command(&build_of(&i), shape);
        assert_eq!(value_of(&c, "--shape").as_deref(), Some(shape));
        assert_eq!(value_of(&c, "--variant").as_deref(), Some("framework"));
        assert_eq!(
            value_of(&c, "--build-id"),
            Some(format!("{}+rocm", i.commit))
        );
        assert_eq!(
            value_of(&c, "--out"),
            Some(i.layout.shape_engine(shape).display().to_string())
        );
    }
}

#[test]
fn s2_only_q4_lite_is_packaged_as_its_whole_stage() {
    let i = inputs(Backend::Hip);
    let q4 = shape_package_command(&build_of(&i), "q4_lite");
    let hy4 = shape_package_command(&build_of(&i), "hy4");
    assert!(
        args(&q4).iter().any(|a| a == "--tree"),
        "q4_lite is not packaged whole"
    );
    assert!(
        !args(&hy4).iter().any(|a| a == "--tree"),
        "hy4 is packaged whole"
    );
}

#[test]
fn s2_terminal_is_packaged_for_linux_x86_64_at_the_commit() {
    let i = inputs(Backend::Hip);
    let cache = Path::new(ROOT).join("cache");
    let c = terminal_command(&i.strata, &i.layout.terminal(), &cache, &i.commit);
    assert_eq!(program(&c), "python3");
    assert!(
        runs(&c, "tools/packaging/package_terminal.py"),
        "{:?}",
        args(&c)
    );
    assert_eq!(value_of(&c, "--target").as_deref(), Some("linux-x86_64"));
    assert_eq!(value_of(&c, "--commit"), Some(i.commit.clone()));
    assert_eq!(value_of(&c, "--cache"), Some(cache.display().to_string()));
    assert_eq!(
        value_of(&c, "--out"),
        Some(i.layout.terminal().display().to_string())
    );
}

// ── Helpers of the configure and build (01-configure.sh common.sh, 02-build.sh) ──

#[test]
fn s2_default_jobs_is_three_quarters_of_the_cores_and_never_all_of_them() {
    assert_eq!(default_jobs(24), 18);
    assert_eq!(default_jobs(8), 6);
    assert_eq!(default_jobs(4), 3);
    assert_eq!(default_jobs(2), 1, "a two-core box leaves one core free");
}

#[test]
fn s2_default_jobs_is_at_least_one() {
    assert_eq!(default_jobs(1), 1);
    assert_eq!(default_jobs(0), 1);
}

#[test]
fn s2_split_toolchain_writes_each_define_as_a_cache_entry() {
    let text =
        split_toolchain("-DCMAKE_C_COMPILER_LAUNCHER=/usr/bin/sccache -DSTRATA_FW_OFFLOAD_JOBS=4")
            .expect("valid arguments");
    assert!(
        text.lines()
            .any(|l| l == r#"set(CMAKE_C_COMPILER_LAUNCHER "/usr/bin/sccache" CACHE STRING "")"#),
        "launcher entry missing in:\n{text}"
    );
    assert!(
        text.lines()
            .any(|l| l == r#"set(STRATA_FW_OFFLOAD_JOBS "4" CACHE STRING "")"#),
        "offload entry missing in:\n{text}"
    );
}

#[test]
fn s2_split_toolchain_drops_the_type_of_a_key_and_keeps_the_value_whole() {
    let text = split_toolchain("-DFOO:STRING=a=b").expect("valid argument");
    assert!(
        text.lines()
            .any(|l| l == r#"set(FOO "a=b" CACHE STRING "")"#),
        "entry wrong in:\n{text}"
    );
}

#[test]
fn s2_split_toolchain_refuses_an_argument_that_is_not_a_define() {
    assert!(split_toolchain("-DX=1 -O2").is_err());
}

#[test]
fn s2_lto_flags_name_the_dist_llvm_and_the_framework_lto_include() {
    let hip = Path::new("/dist/hip");
    let llvm = hip.join("llvm/bin");
    let want = format!(
        "-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON -DCMAKE_C_COMPILER={} -DCMAKE_CXX_COMPILER={} -DCMAKE_AR={} -DCMAKE_RANLIB={} -DCMAKE_PROJECT_INCLUDE=/fw/hip-lto.cmake",
        llvm.join("clang").display(),
        llvm.join("clang++").display(),
        llvm.join("llvm-ar").display(),
        llvm.join("llvm-ranlib").display(),
    );
    assert_eq!(lto_flags(hip, Path::new("/fw/hip-lto.cmake")), want);
}

#[test]
fn s2_offload_flags_pass_the_include_and_the_device_image_jobs() {
    assert_eq!(
        offload_flags(4, Path::new("/fw/hip-offload.cmake")),
        "-DCMAKE_PROJECT_TOP_LEVEL_INCLUDES=/fw/hip-offload.cmake -DSTRATA_FW_OFFLOAD_JOBS=4",
    );
}

// ── The reviewer's S2 defects: refusals and gates of 02-build.sh ──

fn full_section() -> StrataSection {
    StrataSection {
        hip_path: "/dist/hip".into(),
        cuda_path: "/dist/CUDA/13.2.0/linux".into(),
        gpu_targets: "gfx1100".into(),
        cuda_variant: "cuda13".into(),
        cuda_archs: "75;86;89;120".into(),
        build_jobs: 6,
        lto: false,
        offload_jobs: 4,
        cmake_extra: String::new(),
    }
}

/// (a) 02-build.sh:59-63: an empty CFG_GPU_TARGETS dies for hip; the message names the key.
#[test]
fn s2_hip_refuses_an_empty_gpu_targets_naming_the_key() {
    let s = StrataSection {
        gpu_targets: String::new(),
        ..full_section()
    };
    let err =
        check_section(&s, Backend::Hip).expect_err("an empty gpu_targets is accepted for hip");
    assert!(
        format!("{err:#}").contains("gpu_targets"),
        "the refusal does not name gpu_targets: {err:#}"
    );
}

/// (a) 02-build.sh:59-63: an empty CUDA variant dies for cuda; the message names the key.
#[test]
fn s2_cuda_refuses_an_empty_variant_naming_the_key() {
    let s = StrataSection {
        cuda_variant: String::new(),
        ..full_section()
    };
    let err = check_section(&s, Backend::Cuda).expect_err("an empty cuda_variant is accepted");
    assert!(
        format!("{err:#}").contains("cuda_variant"),
        "the refusal does not name cuda_variant: {err:#}"
    );
}

/// (a) 02-build.sh:59-63: empty CUDA archs die for cuda; the message names the key.
#[test]
fn s2_cuda_refuses_empty_archs_naming_the_key() {
    let s = StrataSection {
        cuda_archs: String::new(),
        ..full_section()
    };
    let err = check_section(&s, Backend::Cuda).expect_err("empty cuda_archs are accepted");
    assert!(
        format!("{err:#}").contains("cuda_archs"),
        "the refusal does not name cuda_archs: {err:#}"
    );
}

/// (a) Each backend checks only its own keys: hip ignores an empty CUDA part, cuda an empty hip part,
/// and a complete section passes for both.
#[test]
fn s2_each_backend_checks_only_its_own_keys() {
    let no_cuda = StrataSection {
        cuda_variant: String::new(),
        cuda_archs: String::new(),
        ..full_section()
    };
    assert!(
        check_section(&no_cuda, Backend::Hip).is_ok(),
        "hip needs no CUDA keys"
    );
    let no_hip = StrataSection {
        gpu_targets: String::new(),
        ..full_section()
    };
    assert!(
        check_section(&no_hip, Backend::Cuda).is_ok(),
        "cuda needs no gpu_targets"
    );
    assert!(check_section(&full_section(), Backend::Hip).is_ok());
    assert!(check_section(&full_section(), Backend::Cuda).is_ok());
}

/// (b) 02-build.sh:216-220 and 272-276: STAGE-DONE is a line that starts with the marker.
#[test]
fn s2_stage_done_is_a_line_that_starts_with_the_marker() {
    assert!(stage_done("STAGE-DONE\n"));
    assert!(
        stage_done("building\nSTAGE-DONE"),
        "the marker as the last line, no newline"
    );
    assert!(!stage_done("note: STAGE-DONE is not at the start\n"));
    assert!(!stage_done(""));
}

/// (b) The engine gate decides on STAGE-DONE alone: a nonzero exit WITH the marker is accepted.
#[test]
fn s2_engine_gate_accepts_stage_done_whatever_the_exit_code() {
    assert!(
        engine_ok(false, "STAGE-DONE\n"),
        "a nonzero exit with STAGE-DONE is refused"
    );
    assert!(engine_ok(true, "STAGE-DONE\n"));
}

/// (b) A zero exit WITHOUT the marker is refused: the build did not reach its stage.
#[test]
fn s2_engine_gate_refuses_a_zero_exit_without_stage_done() {
    assert!(
        !engine_ok(true, "compile error\n"),
        "a zero exit without STAGE-DONE is accepted"
    );
    assert!(!engine_ok(false, "compile error\n"));
}

/// (d) 02-build.sh:284: the q4_lite shape's engine folder is created before its package.
#[test]
fn s2_q4_lite_package_folder_is_created_before_the_package() {
    let l = layout(Path::new(ROOT), Backend::Hip);
    assert_eq!(q4_lite_package_dirs(&l), vec![l.shape_engine("q4_lite")]);
}

// ── NC1: NemoChonk in the Strata build (PLAN.md 13c "NC"; the layout and folder pieces NC2 reuses) ──

#[test]
fn nc1_layout_nemochonk_build_sits_in_the_engine_folder() {
    let l = layout(Path::new(ROOT), Backend::Hip);
    assert_eq!(
        l.nemochonk_out(),
        PathBuf::from("/build-root/strata/hip/engine/nemochonk")
    );
}

#[test]
fn nc1_nemochonk_package_dir_is_the_shape_package_of_the_engine_version() {
    let l = layout(Path::new(ROOT), Backend::Hip);
    let shapes = PathBuf::from("/build-root/strata/hip/engine/shapes/nemochonk/engine");
    assert_eq!(
        nemochonk_package_dir(&l, "0.1.85"),
        shapes.join("0.1.85-linux-x86_64-hip")
    );
    assert_eq!(
        nemochonk_package_dir(&l, "0.2.35"),
        shapes.join("0.2.35-linux-x86_64-hip")
    );
}

#[cfg(unix)] // Unix paths, compared as text
#[test]
fn nc1_hip_rocm_flags_name_the_dist_clang_and_its_rocm_root() {
    assert_eq!(
        hip_rocm_flags(Path::new("/dist/TheRock/10.2.0/linux")),
        "-DCMAKE_HIP_COMPILER=/dist/TheRock/10.2.0/linux/llvm/bin/clang++ -DCMAKE_HIP_COMPILER_ROCM_ROOT=/dist/TheRock/10.2.0/linux"
    );
}

// ── NC2: the reworked NemoChonk hip step (PLAN.md 13c "NC"): xtask drives the engine's own hip
// tree (engine/src/nemochonk/hip) directly, not tools/packaging/nemochonk/build.py ──

/// The engine's cmake extra as the step composes it for this build (nemochonk_extra appends the
/// hip compiler and the ROCm root to it): sccache, LTO, the dist's clang and its root.
const NC2_EXTRA: &str = "-DCMAKE_C_COMPILER_LAUNCHER=/usr/bin/sccache -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON -DCMAKE_HIP_COMPILER=/dist/TheRock/10.2.0/linux/llvm/bin/clang++ -DCMAKE_HIP_COMPILER_ROCM_ROOT=/dist/TheRock/10.2.0/linux";

/// Criterion 1: cmake configures the STANDALONE hip tree (engine/src/nemochonk/hip, whose
/// CMakeLists.txt reads NC_HIP_ARCH into CMAKE_HIP_ARCHITECTURES), not the nemochonk root
/// (at v0.2.35 build.py's hip branch configured the root, whose generate fails under a HIP-only
/// dist; upstream ef0557c5a (v0.2.36) routes the hip branch to the standalone tree). The dist is
/// the prefix path and the HIP_PATH/ROCM_PATH environment (build.py's execute(), hip branch).
#[test]
fn nc2_nemochonk_hip_configure_command_drives_the_standalone_hip_tree() {
    let mut i = inputs(Backend::Hip);
    i.extra = NC2_EXTRA.into();
    let c = nemochonk_hip_configure_command(&build_of(&i));
    let a = args(&c);
    assert_eq!(program(&c), "cmake");
    assert_eq!(value_of(&c, "-G").as_deref(), Some("Ninja"));
    assert_eq!(
        value_of(&c, "-S").as_deref(),
        Some(
            i.strata
                .join("engine/src/nemochonk/hip")
                .display()
                .to_string()
                .as_str()
        ),
        "the source is not the standalone hip tree: {a:?}"
    );
    assert_eq!(
        value_of(&c, "-B").as_deref(),
        Some(
            i.layout
                .nemochonk_out()
                .join("b")
                .display()
                .to_string()
                .as_str()
        )
    );
    for want in [
        format!("-DNC_HIP_ARCH={}", i.archs),
        format!("-DCMAKE_HIP_ARCHITECTURES={}", i.archs),
        format!("-DCMAKE_PREFIX_PATH={}", i.hip.display()),
    ] {
        assert!(a.contains(&want), "missing {want}: {a:?}");
    }
    // The extra arrives split, one argument per -D: cmake parses each argv element, so one
    // argument with blanks inside would bind the wrong value (build.py split --extra-cmake
    // itself; here the builder does).
    for token in NC2_EXTRA.split_whitespace() {
        assert!(
            a.iter().any(|x| x == token),
            "the extra lost {token}: {a:?}"
        );
    }
    assert!(
        a.iter().all(|x| !x.contains(' ')),
        "an argument carries blanks, the extra did not arrive split: {a:?}"
    );
    assert_eq!(
        env(&c, "HIP_PATH").as_deref(),
        Some(i.hip.display().to_string().as_str())
    );
    assert_eq!(
        env(&c, "ROCM_PATH").as_deref(),
        Some(i.hip.display().to_string().as_str())
    );
}

/// package_engine.py refuses a package whose ELF carries a RUNPATH that is not $ORIGIN based
/// (elf_check.bad_entries); its refusal names the two cmake arguments, as build.py's
/// release_flags passes them. Without them the staged binary keeps the build tree's RPATH.
#[test]
fn nc2_nemochonk_hip_configure_sets_the_origin_rpath_the_packager_requires() {
    let i = inputs(Backend::Hip);
    let c = nemochonk_hip_configure_command(&build_of(&i));
    let a = args(&c);
    for want in [
        "-DCMAKE_BUILD_TYPE=Release",
        "-DCMAKE_BUILD_WITH_INSTALL_RPATH=ON",
        "-DCMAKE_INSTALL_RPATH=$ORIGIN",
    ] {
        assert!(a.iter().any(|x| x == want), "missing {want}: {a:?}");
    }
}

/// Criterion 2: the build names the hip tree's `ncx` target (its OUTPUT_NAME is
/// strata-nemochonk, the file the stage copies) and the configured jobs.
#[cfg(unix)] // Unix paths, compared as text
#[test]
fn nc2_nemochonk_build_command_targets_ncx_with_the_jobs() {
    let i = inputs(Backend::Hip);
    let c = nemochonk_build_command(&build_of(&i));
    assert_eq!(program(&c), "cmake");
    assert_eq!(
        args(&c),
        [
            "--build",
            "/build-root/strata/hip/engine/nemochonk/b",
            "--target",
            "ncx",
            "-j",
            "18",
        ]
    );
}

/// Criterion 3: the package command of the nemochonk shape. No --variant (the framework shapes'
/// flag: a variant would name the package folder `<version>-linux-x86_64-hip-<variant>`, and
/// nemochonk_package_dir has no variant part); --out is the folder package_engine.py writes
/// nemochonk_package_dir into (it appends `<version>-<platform>-<backend>` itself).
#[cfg(unix)] // Unix paths, compared as text
#[test]
fn nc2_nemochonk_package_command_is_the_nemochonk_shape_without_a_variant() {
    let i = inputs(Backend::Hip);
    let c = nemochonk_package_command(&build_of(&i));
    assert_eq!(program(&c), "python3");
    // verify_pkg.py requires --build-id for every platform, and linux-x86_64's must end in
    // -x86_64: the first 12 chars of the commit plus the backend tag, not the full 40-hex rev.
    let build_id = format!("{}+rocm-x86_64", &i.commit[..12]);
    assert_eq!(
        args(&c),
        [
            package_engine_wrap().display().to_string().as_str(),
            i.strata.display().to_string().as_str(),
            "--src",
            "/build-root/strata/hip/engine/shape-src/nemochonk",
            "--backend",
            "hip",
            "--version",
            "0.2.31",
            "--out",
            "/build-root/strata/hip/engine/shapes/nemochonk/engine",
            "--arch",
            "gfx1100",
            "--arch",
            "gfx1201",
            "--platform",
            "linux-x86_64",
            "--shape",
            "nemochonk",
            "--entrypoint",
            "strata-nemochonk",
            "--include",
            "licenses/*",
            // collect_libs stages the rocblas/ and hipblaslt/ data folders and package_engine.py's
            // select() drops non-top-level files without --tree (build.py's hip branch pairs them).
            "--tree",
            "--build-id",
            build_id.as_str(),
        ]
    );
    assert!(
        !args(&c).iter().any(|a| a == "--variant"),
        "the nemochonk package carries the framework shapes' variant flag"
    );
}
