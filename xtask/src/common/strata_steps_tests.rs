//! S10f4 and S10f5: what the Windows builds of Strata are asked for and must leave. The arguments
//! pinned are those whose loss breaks the build or ships another engine; the flags come from the
//! trial builds of 2026-12-25. Nothing is compiled.

use super::*;
use crate::common::llvm_openmp;
use crate::common::strata::{layout, HIP_ARCHS};
use anyhow::bail;
use std::collections::{BTreeMap, BTreeSet};

const VERSION: &str = "0.2.44";
const ROCM: &str = "E:/TheRock/10.2.0/windows";

struct Fixture {
    layout: StrataLayout,
    section: StrataSection,
    sccache_version: &'static str,
}

impl Fixture {
    fn new(root: &Path, backend: Backend) -> Self {
        Self {
            layout: layout(root, backend),
            section: StrataSection {
                hip_path: ROCM.replace('/', "\\"),
                gpu_targets: HIP_ARCHS.into(),
                cuda_variant: "cuda13".into(),
                cuda_archs: "75;86;89;120".into(),
                build_jobs: 7,
                offload_jobs: 3,
                cmake_extra: "-DCMAKE_CXX_COMPILER_LAUNCHER=C:/tools/sccache.exe".into(),
                ..Default::default()
            },
            sccache_version: "sccache 0.23.0",
        }
    }

    fn steps(&self, backend: Backend) -> Vec<Step> {
        let inputs = Inputs {
            strata: &self.layout.clone,
            layout: &self.layout,
            section: &self.section,
            cuda: Path::new(r"E:\CUDA\13.5.1\windows"),
            openmp: openmp(),
            version: VERSION,
            sccache_version: self.sccache_version,
        };
        steps(&inputs, backend)
    }

    /// `path` under the backend's `engine` folder, with `/`.
    fn staged(&self, path: &Path) -> String {
        let path = path.strip_prefix(self.layout.engine_out());
        slashed(path.expect("staged under the backend's engine folder"))
    }
}

fn openmp() -> &'static Path {
    Path::new(r"E:\LLVM-OpenMP\23.1.7\windows")
}

fn slashed(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

fn builds(backend: Backend) -> Vec<Step> {
    Fixture::new(Path::new("/b"), backend).steps(backend)
}

/// The file name of a built program.
fn name(product: &Product) -> String {
    let path = slashed(&product.built);
    path.rsplit('/').next().unwrap().to_string()
}

/// The steps that leave a program called `program`.
fn making<'a>(steps: &'a [Step], program: &str) -> Vec<&'a Step> {
    let found: Vec<&Step> = steps
        .iter()
        .filter(|s| s.products.iter().any(|p| name(p) == program))
        .collect();
    assert!(!found.is_empty(), "no build leaves {program}");
    found
}

/// The value of the define `key` (`-DKEY=` or `-DKEY:TYPE=`), the last one given as cmake takes it.
fn define<'a>(step: &'a Step, key: &str) -> Option<&'a str> {
    step.configure
        .iter()
        .filter_map(|arg| arg.strip_prefix("-D")?.split_once('='))
        .rfind(|(k, _)| k.split(':').next() == Some(key))
        .map(|(_, value)| value)
}

/// The argument after `flag`.
fn after<'a>(args: &'a [String], flag: &str) -> &'a str {
    let at = args.iter().position(|a| a == flag);
    let at = at.unwrap_or_else(|| panic!("no {flag} in {args:?}"));
    &args[at + 1]
}

// ── What each backend makes ─────────────────────────────────────────────

/// Where every staged program goes, for the whole backend.
fn staged(backend: Backend) -> BTreeSet<String> {
    let f = Fixture::new(Path::new("/b"), backend);
    f.steps(backend)
        .iter()
        .flat_map(|s| &s.products)
        .flat_map(|p| &p.staged)
        .map(|path| f.staged(path))
        .collect()
}

/// Linux's list. The render looks for the picture readers beside `q4_lite`'s engine, and for each
/// shape's program under its own name (`strata_cfg.rs`, `engine_file`).
#[test]
fn s10f4_hip_makes_the_engine_its_readers_the_splits_and_the_four_shapes() {
    let want = [
        "stage/strata.exe",
        "stage/strata-device.exe",
        "stage/strata-split-2-amd.exe",
        "stage/strata-split-3-amd.exe",
        "stage/strata-split-4-amd.exe",
        "stage/strata-vision.exe",
        "stage/strata-vision-hip.exe",
        "shapes/hy4/engine/0.2.44-windows-x86_64-hip/strata-hy4.exe",
        "shapes/inkling2/engine/0.2.44-windows-x86_64-hip/strata-inkling.exe",
        "shapes/q4_lite/engine/0.2.44-windows-x86_64-hip/strata.exe",
        "shapes/q4_lite/engine/0.2.44-windows-x86_64-hip/strata-vision.exe",
        "shapes/q4_lite/engine/0.2.44-windows-x86_64-hip/strata-vision-hip.exe",
        "shapes/nemochonk/engine/0.2.44-windows-x86_64-hip/strata-nemochonk.exe",
    ];
    assert_eq!(staged(Backend::Hip), want.map(String::from).into());
}

#[test]
fn s10f5_cuda_makes_the_engine_and_its_reader_alone() {
    let want = ["stage/strata.exe", "stage/strata-vision.exe"];
    assert_eq!(staged(Backend::Cuda), want.map(String::from).into());
}

/// What `check` says of the split engines, whole and then with strata-split-4.exe spoilt by `spoil`.
/// A whole one names each of its families as clang's offload bundle does.
fn checks_of_the_splits(test: &str, spoil: impl Fn(&Path, &str)) -> [Result<()>; 2] {
    let root = std::env::temp_dir().join(format!("xtask-strata-win-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let steps = Fixture::new(&root, Backend::Hip).steps(Backend::Hip);
    let split = making(&steps, "strata-split-4.exe")[0];
    let families = define(split, "STRATA_SPLIT_HIP_ARCHS").unwrap();
    let whole: String = families
        .split(';')
        .map(|family| format!("\0hip-amdgcn-amd-amdhsa--{family}\0"))
        .collect();
    for product in &split.products {
        std::fs::create_dir_all(product.built.parent().unwrap()).unwrap();
        std::fs::write(&product.built, &whole).unwrap();
    }
    let before = split.check();
    let last = split.products.iter().find(|p| name(p).contains("-4"));
    spoil(&last.unwrap().built, &whole);
    let after = split.check();
    std::fs::remove_dir_all(&root).unwrap();
    [before, after]
}

/// cmake leaves a split engine out with a message only, so the build looks for every program.
#[test]
fn s10f4_a_program_the_build_did_not_leave_stops_it_by_name() {
    let [whole, without] =
        checks_of_the_splits("gone", |exe, _| std::fs::remove_file(exe).unwrap());
    whole.expect("every program is there");
    let said = without.expect_err("strata-split-4.exe is gone").to_string();
    assert!(said.contains("strata-split-4"), "{said}");
}

/// As build_split_hip.sh checks. The family's name elsewhere in the program is no code for it.
#[test]
fn s10f4_a_split_without_the_code_of_a_family_stops_the_build() {
    let [whole, without] = checks_of_the_splits("family", |exe, whole| {
        let less = whole.replace("amdhsa--gfx1200", "amdhsa--gfx1201");
        std::fs::write(exe, less + "needs gfx1200 or newer").unwrap();
    });
    whole.expect("every family is there");
    let said = format!("{:#}", without.expect_err("there is no gfx1200 code"));
    for wanted in ["strata-split-4", "gfx1200"] {
        assert!(said.contains(wanted), "no {wanted} in: {said}");
    }
}

/// `said` is what `strata --geometry` prints.
#[test]
fn s10f4_an_engine_of_another_geometry_is_refused() {
    check_geometry("q4_lite", "q4_lite\r\n").expect("its own geometry");
    let refused = check_geometry("q4_lite", "flash_next\r\n");
    let said = format!("{:#}", refused.expect_err("the main engine's geometry"));
    for wanted in ["q4_lite", "flash_next"] {
        assert!(said.contains(wanted), "no {wanted} in: {said}");
    }
}

/// The dist is found at build time, the variant and its families were recorded by configure.
#[test]
fn s10f5_a_cuda_dist_of_another_variant_than_the_recorded_one_stops_the_build() {
    let recorded = Fixture::new(Path::new("/b"), Backend::Cuda).section;
    check_cuda_dist(&recorded, "13.6.0").expect("cuda13, as recorded");
    // The last one has no variant at all.
    for found in ["12.8", "14.0.1"] {
        let refused = check_cuda_dist(&recorded, found);
        let said = format!("{:#}", refused.expect_err(found));
        for wanted in ["cuda13", found, "configure"] {
            assert!(said.contains(wanted), "no {wanted} in: {said}");
        }
    }
}

// ── The command lines ───────────────────────────────────────────────────

/// The source tree, the cmake target and the defines that make each program what it is.
#[test]
fn s10f4_each_hip_program_is_built_from_its_own_tree_target_and_options() {
    let steps = builds(Backend::Hip);
    let engine = ("engine", "STRATA_ENABLE_HIP", "ON");
    for (program, target, (tree, key, value)) in [
        ("strata-device.exe", "strata-device", engine),
        (
            "strata-split-3.exe",
            "strata-split-3",
            ("engine", "STRATA_SPLIT_CARDS", "2;3;4"),
        ),
        (
            "strata-hy4.exe",
            "strata-hy4",
            ("engine", "STRATA_BUILD_HY4", "ON"),
        ),
        ("strata-inkling.exe", "strata-inkling", engine),
        (
            "strata-nemochonk.exe",
            "ncx",
            ("engine/src/nemochonk/hip", "NC_HIP_ARCH", HIP_ARCHS),
        ),
        (
            "strata-vision.exe",
            "strata-vision",
            ("terminal/tools/vision", "STRATA_VISION_CUDA", "OFF"),
        ),
        (
            "strata-vision-hip.exe",
            "strata-vision",
            ("terminal/tools/vision", "STRATA_VISION_HIP", "ON"),
        ),
    ] {
        let step = making(&steps, program)[0];
        let source = after(&step.configure, "-S").replace('\\', "/");
        assert!(source.ends_with(&format!("source/{tree}")), "{program}");
        assert_eq!(define(step, key), Some(value), "{program}: {key}");
        let build = &step.build;
        assert!(build.iter().any(|a| a == target), "{program}: {build:?}");
    }
}

/// Both are called strata.exe: only the geometry, and a tree of its own, tell them apart.
#[test]
fn s10f4_the_q4_lite_geometry_is_in_its_own_shape_alone() {
    let f = Fixture::new(Path::new("/b"), Backend::Hip);
    let steps = f.steps(Backend::Hip);
    let geometry: BTreeMap<String, Option<&str>> = steps
        .iter()
        .flat_map(|s| s.products.iter().map(move |p| (s, p)))
        .filter(|(_, p)| name(p) == "strata.exe")
        .map(|(s, p)| (f.staged(&p.staged[0]), define(s, "STRATA_GEOMETRY")))
        .collect();
    let q4 = "shapes/q4_lite/engine/0.2.44-windows-x86_64-hip/strata.exe";
    let want = [
        (q4.to_string(), Some("q4_lite")),
        ("stage/strata.exe".to_string(), None),
    ];
    assert_eq!(geometry, want.into());
}

/// `StrataGpuTargets` whole, as one argument, in each tree's own key. The split engines have a list
/// of their own, Linux's: they know no other family.
#[test]
fn s10f4_the_ten_families_reach_every_hip_program() {
    let steps = builds(Backend::Hip);
    for (program, key) in [
        ("strata.exe", "CMAKE_HIP_ARCHITECTURES"),
        ("strata-device.exe", "CMAKE_HIP_ARCHITECTURES"),
        ("strata-hy4.exe", "CMAKE_HIP_ARCHITECTURES"),
        ("strata-inkling.exe", "CMAKE_HIP_ARCHITECTURES"),
        ("strata-nemochonk.exe", "NC_HIP_ARCH"),
        ("strata-vision-hip.exe", "STRATA_VISION_HIP_ARCHS"),
    ] {
        for step in making(&steps, program) {
            assert_eq!(define(step, key), Some(HIP_ARCHS), "{program}");
        }
    }
    let split = making(&steps, "strata-split-2.exe")[0];
    assert_eq!(
        define(split, "STRATA_SPLIT_HIP_ARCHS"),
        Some("gfx1201;gfx1200;gfx11-generic")
    );
}

/// cmake refuses cl beside clang for HIP, and a backslash in its flags is an escape.
#[test]
fn s10f4_the_hip_half_is_compiled_by_the_dist_s_clang() {
    let steps = builds(Backend::Hip);
    let clang = format!("{ROCM}/lib/llvm/bin/clang.exe");
    let clangxx = format!("{ROCM}/lib/llvm/bin/clang++.exe");
    let flags = format!("--rocm-path={ROCM} --rocm-device-lib-path={ROCM}/lib/llvm/amdgcn/bitcode");
    for program in [
        "strata.exe",
        "strata-split-2.exe",
        "strata-hy4.exe",
        "strata-nemochonk.exe",
        "strata-vision-hip.exe",
    ] {
        for step in making(&steps, program) {
            for (key, want) in [
                ("CMAKE_C_COMPILER", clang.as_str()),
                ("CMAKE_CXX_COMPILER", &clangxx),
                ("CMAKE_HIP_COMPILER", &clangxx),
                ("CMAKE_HIP_COMPILER_ROCM_ROOT", ROCM),
                ("CMAKE_PREFIX_PATH", ROCM),
                ("CMAKE_HIP_FLAGS", &flags),
            ] {
                assert_eq!(define(step, key), Some(want), "{program}: {key}");
            }
        }
    }
    let reader = making(&steps, "strata-vision.exe")[0];
    assert_eq!(define(reader, "CMAKE_CXX_COMPILER"), Some("cl"));
}

/// Without LLVM's own library cmake finds Visual Studio's, which may not be shipped.
#[test]
fn s10f4_inkling2_links_llvm_s_openmp() {
    let steps = builds(Backend::Hip);
    let args = &making(&steps, "strata-inkling.exe")[0].configure;
    assert!(args.contains(&llvm_openmp::cmake_arg(openmp())), "{args:?}");
}

/// The families as machine code, and the last one also as PTX for the cards after it. CUDA 13.5's
/// headers refuse cl's old preprocessor; the flag goes through `CUDAFLAGS`, since the define would
/// replace cmake's own flags for cl.
#[test]
fn s10f5_the_cuda_programs_are_built_by_the_dist_s_nvcc_for_every_family() {
    let steps = builds(Backend::Cuda);
    for (program, key) in [
        ("strata.exe", "STRATA_ENABLE_CUDA"),
        ("strata-vision.exe", "STRATA_VISION_CUDA"),
    ] {
        let step = making(&steps, program)[0];
        for (key, want) in [
            (key, "ON"),
            ("CMAKE_CXX_COMPILER", "cl"),
            ("CMAKE_CUDA_COMPILER", "E:/CUDA/13.5.1/windows/bin/nvcc.exe"),
            (
                "CMAKE_CUDA_ARCHITECTURES",
                "75-real;86-real;89-real;120-real;120-virtual",
            ),
        ] {
            assert_eq!(define(step, key), Some(want), "{program}: {key}");
        }
        let flags = step.env.iter().find(|(k, _)| k == "CUDAFLAGS");
        assert!(
            flags.is_some_and(|(_, v)| v.contains("-Xcompiler=/Zc:preprocessor")),
            "{program}: {flags:?}"
        );
    }
}

/// Off by default upstream, on in Linux's build: without it a Hy4 file is refused.
#[test]
fn s10f5_the_cuda_engine_reads_hy4_flash() {
    let steps = builds(Backend::Cuda);
    let engine = making(&steps, "strata.exe")[0];
    assert_eq!(define(engine, "STRATA_BUILD_HY4_FLASH"), Some("ON"));
}

/// Upstream's own option puts cl's debug information in each object (/Z7). Without it (/Zi) the compilers
/// share one PDB, which fails through sccache (C1041). The HIP programs are clang's.
#[test]
fn s10f5_the_cuda_engine_s_compilers_share_no_pdb() {
    let steps = builds(Backend::Cuda);
    let engine = making(&steps, "strata.exe")[0];
    assert_eq!(define(engine, "STRATA_KEEP_SYMBOLS"), Some("ON"));
    for step in builds(Backend::Hip) {
        assert_eq!(define(&step, "STRATA_KEEP_SYMBOLS"), None);
    }
}

/// Else the CPU half is compiled for the build machine's processor. NemoChonk's tree has no such
/// option.
#[test]
fn s10f4_the_programs_run_on_another_processor() {
    for backend in [Backend::Hip, Backend::Cuda] {
        let steps = builds(backend);
        assert!(!steps.is_empty(), "{backend:?} builds nothing");
        for step in steps {
            let made: Vec<String> = step.products.iter().map(name).collect();
            assert_eq!(define(&step, "CMAKE_BUILD_TYPE"), Some("Release"));
            if made != ["strata-nemochonk.exe"] {
                assert_eq!(define(&step, "STRATA_PORTABLE"), Some("ON"), "{made:?}");
            }
        }
    }
}

/// Two configurations in one tree would each undo the other's.
#[test]
fn s10f4_each_build_configures_and_builds_a_tree_of_its_own() {
    for backend in [Backend::Hip, Backend::Cuda] {
        let steps = builds(backend);
        assert!(!steps.is_empty(), "{backend:?} builds nothing");
        let mut trees = BTreeSet::new();
        for step in &steps {
            let tree = after(&step.configure, "-B");
            assert_eq!(after(&step.build, "--build"), tree);
            for product in &step.products {
                assert!(product.built.starts_with(tree), "{:?}", product.built);
            }
            assert!(trees.insert(tree), "{tree} is configured twice");
        }
    }
}

/// `StrataBuildJobs`, `StrataOffloadJobs` and `StrataCmakeExtra`, whose sccache is the compile cache.
#[test]
fn s10f4_the_configured_jobs_and_arguments_reach_the_engine_builds() {
    for backend in [Backend::Hip, Backend::Cuda] {
        let steps = builds(backend);
        for step in &steps {
            assert_eq!(after(&step.build, "-j"), "7");
        }
        for engine in making(&steps, "strata.exe") {
            assert_eq!(
                define(engine, "CMAKE_CXX_COMPILER_LAUNCHER"),
                Some("C:/tools/sccache.exe")
            );
            let offload = (backend == Backend::Hip).then_some("3");
            assert_eq!(define(engine, "STRATA_FW_OFFLOAD_JOBS"), offload);
        }
    }
}

/// The CUDA launcher of the engine and of the picture reader.
fn cuda_launchers(cmake_extra: &str, sccache_version: &'static str) -> [Option<String>; 2] {
    let mut f = Fixture::new(Path::new("/b"), Backend::Cuda);
    f.section.cmake_extra = cmake_extra.into();
    f.sccache_version = sccache_version;
    let steps = f.steps(Backend::Cuda);
    ["strata.exe", "strata-vision.exe"].map(|program| {
        define(making(&steps, program)[0], "CMAKE_CUDA_COMPILER_LAUNCHER").map(String::from)
    })
}

const CXX_SCCACHE: &str = "-DCMAKE_CXX_COMPILER_LAUNCHER=C:/tools/sccache.exe";

/// Decided at build time: a machine configured before nvcc was cached has no such argument recorded.
#[test]
fn sc1_the_recorded_sccache_wraps_nvcc_in_both_cuda_builds() {
    let sccache = Some("C:/tools/sccache.exe".to_string());
    assert_eq!(
        cuda_launchers(CXX_SCCACHE, "sccache 0.20.0"),
        [sccache.clone(), sccache]
    );
}

#[test]
fn sc1_an_old_or_unrecorded_sccache_leaves_nvcc_unwrapped() {
    assert_eq!(cuda_launchers(CXX_SCCACHE, "sccache 0.19.0"), [None, None]);
    assert_eq!(
        cuda_launchers("-DSTRATA_X=1", "sccache 0.23.0"),
        [None, None]
    );
}

/// A hand edit wins. It reaches the engine alone, as the rest of `StrataCmakeExtra`.
#[test]
fn sc1_a_cuda_launcher_named_by_hand_is_kept() {
    let extra = format!("{CXX_SCCACHE} -DCMAKE_CUDA_COMPILER_LAUNCHER=C:/tools/other.exe");
    assert_eq!(
        cuda_launchers(&extra, "sccache 0.23.0"),
        [Some("C:/tools/other.exe".to_string()), None]
    );
}

/// The launchers are on the command lines: with no sccache behind them nothing compiles. The key is
/// named because a configure keeps its value.
#[test]
fn sc1_a_recorded_sccache_that_does_not_start_stops_the_build() {
    let started = start_sccache(CXX_SCCACHE, |_| -> Result<()> { bail!("no answer") });
    let said = format!("{:#}", started.expect_err("it did not start"));
    for wanted in ["C:/tools/sccache.exe", "no answer", "StrataCmakeExtra"] {
        assert!(said.contains(wanted), "no {wanted} in: {said}");
    }
}

#[test]
fn sc1_without_a_recorded_sccache_none_is_started() {
    let started = start_sccache("-DSTRATA_X=1", |_| -> Result<()> { bail!("started") });
    assert_eq!(started.expect("nothing to start"), None);
}

// ── S13b: every command line, word for word ─────────────────────────────

/// What one tree is asked: the configure line, the build line, the environment.
type Lines = (Vec<String>, Vec<String>, Vec<(String, String)>);

fn lines(backend: Backend) -> Vec<Lines> {
    builds(backend)
        .into_iter()
        .map(|s| (s.configure, s.build, s.env))
        .collect()
}

/// The lines of the tree `tree` of the source folder `source`, with `args` after the build type.
fn expected(backend: Backend, source: &str, tree: &str, args: &[&str], targets: &[&str]) -> Lines {
    let f = Fixture::new(Path::new("/b"), backend);
    let source = f.layout.clone.join(source).display().to_string();
    let tree = f.layout.engine_out().join(tree).display().to_string();
    let head = ["-G", "Ninja", "-S", &source, "-B", &tree];
    let mut configure: Vec<String> = head.map(String::from).into();
    configure.push("-DCMAKE_BUILD_TYPE=Release".into());
    configure.extend(args.iter().map(|a| a.to_string()));
    let mut build: Vec<String> = ["--build", &tree, "-j", "7", "--target"]
        .map(String::from)
        .into();
    build.extend(targets.iter().map(|t| t.to_string()));
    (configure, build, Vec::new())
}

#[test]
fn s13b_guard_the_hip_command_lines_are_unchanged_word_for_word() {
    let hip = |source: &str, tree: &str, args: &[&str], targets: &[&str]| {
        expected(Backend::Hip, source, tree, args, targets)
    };
    let compiler = |key: &str, name: &str| format!("-D{key}={ROCM}/lib/llvm/bin/{name}");
    let c = compiler("CMAKE_C_COMPILER", "clang.exe");
    let cxx = compiler("CMAKE_CXX_COMPILER", "clang++.exe");
    let hipc = compiler("CMAKE_HIP_COMPILER", "clang++.exe");
    let rocm_root = format!("-DCMAKE_HIP_COMPILER_ROCM_ROOT={ROCM}");
    let prefix = format!("-DCMAKE_PREFIX_PATH={ROCM}");
    let flags = format!("--rocm-path={ROCM} --rocm-device-lib-path={ROCM}/lib/llvm/amdgcn/bitcode");
    let hip_flags = format!("-DCMAKE_HIP_FLAGS={flags}");
    let cxx_flags = format!("-DCMAKE_CXX_FLAGS={flags}");
    let include = format!(
        "-DCMAKE_PROJECT_TOP_LEVEL_INCLUDES={}/xtask/strata/hip-offload.cmake",
        slashed(&util::repo_root())
    );
    let arch = format!("-DCMAKE_HIP_ARCHITECTURES={HIP_ARCHS}");
    let nc_arch = format!("-DNC_HIP_ARCH={HIP_ARCHS}");
    let vision_archs = format!("-DSTRATA_VISION_HIP_ARCHS={HIP_ARCHS}");
    let openmp_arg = llvm_openmp::cmake_arg(openmp());

    let toolchain = [&c, &cxx, &hipc, &rocm_root, &prefix, &hip_flags].map(String::as_str);
    let own = [CXX_SCCACHE, include.as_str(), "-DSTRATA_FW_OFFLOAD_JOBS=3"];
    let shared = [&toolchain[..], &own[..]].concat();
    let engine = |arch: &str, more: &[&str]| -> Vec<String> {
        let fixed = [
            "-DSTRATA_ENABLE_HIP=ON",
            "-DSTRATA_ENABLE_CUDA=OFF",
            "-DSTRATA_BUILD_TESTS=OFF",
            "-DSTRATA_NATIVE_EXPERTS=ON",
            "-DSTRATA_PORTABLE=ON",
            arch,
        ];
        let all = [&shared[..], &fixed[..], more].concat();
        all.into_iter().map(String::from).collect()
    };
    fn refs(of: &[String]) -> Vec<&str> {
        of.iter().map(String::as_str).collect()
    }

    let main = engine(&arch, &["-DSTRATA_BUILD_HY4=ON", &openmp_arg]);
    let split = engine(
        "-DCMAKE_HIP_ARCHITECTURES=gfx1201",
        &[
            "-DSTRATA_BUILD_SPLIT=ON",
            "-DSTRATA_SPLIT_CARDS=2;3;4",
            "-DSTRATA_SPLIT_HIP_ARCHS=gfx1201;gfx1200;gfx11-generic",
        ],
    );
    let q4_lite = engine(&arch, &["-DSTRATA_GEOMETRY=q4_lite"]);
    let nemochonk = [&shared[..], &[nc_arch.as_str()]].concat();
    let bv = [
        "-DCMAKE_C_COMPILER=cl",
        "-DCMAKE_CXX_COMPILER=cl",
        "-DSTRATA_PORTABLE=ON",
        "-DSTRATA_VISION_CUDA=OFF",
    ];
    let vision = [
        cxx_flags.as_str(),
        "-DSTRATA_PORTABLE=ON",
        "-DSTRATA_VISION_HIP=ON",
        &vision_archs,
    ];
    let bh = [&toolchain[..], &vision[..]].concat();

    let want = vec![
        hip(
            "engine",
            "b",
            &refs(&main),
            &["strata", "strata-device", "strata-hy4", "strata-inkling"],
        ),
        hip(
            "engine",
            "split",
            &refs(&split),
            &["strata-split-2", "strata-split-3", "strata-split-4"],
        ),
        hip("engine", "q4_lite", &refs(&q4_lite), &["strata"]),
        hip(
            "engine/src/nemochonk/hip",
            "nemochonk",
            &nemochonk,
            &["ncx"],
        ),
        hip("terminal/tools/vision", "bv", &bv, &["strata-vision"]),
        hip("terminal/tools/vision", "bh", &bh, &["strata-vision"]),
    ];
    assert_eq!(lines(Backend::Hip), want);
}

#[test]
fn s13b_guard_the_cuda_command_lines_are_unchanged_word_for_word() {
    let toolchain = [
        "-DCMAKE_C_COMPILER=cl",
        "-DCMAKE_CXX_COMPILER=cl",
        "-DCMAKE_CUDA_COMPILER=E:/CUDA/13.5.1/windows/bin/nvcc.exe",
        "-DCUDAToolkit_ROOT=E:/CUDA/13.5.1/windows",
        "-DCMAKE_CUDA_ARCHITECTURES=75-real;86-real;89-real;120-real;120-virtual",
        "-DSTRATA_PORTABLE=ON",
        "-DCMAKE_CUDA_COMPILER_LAUNCHER=C:/tools/sccache.exe",
    ];
    let engine = [
        CXX_SCCACHE,
        "-DSTRATA_ENABLE_CUDA=ON",
        "-DSTRATA_BUILD_TESTS=OFF",
        "-DSTRATA_NATIVE_EXPERTS=ON",
        "-DSTRATA_BUILD_HY4_FLASH=ON",
        "-DSTRATA_KEEP_SYMBOLS=ON",
        "-DSTRATA_EXPERIMENTAL_SM60=OFF",
    ];
    let engine = [&toolchain[..], &engine[..]].concat();
    let reader = [&toolchain[..], &["-DSTRATA_VISION_CUDA=ON"]].concat();
    let cudaflags = vec![(
        "CUDAFLAGS".to_string(),
        "-Xcompiler=/Zc:preprocessor --threads 2".to_string(),
    )];
    let want: Vec<Lines> = [
        ("engine", "b", &engine, "strata"),
        ("terminal/tools/vision", "bv", &reader, "strata-vision"),
    ]
    .into_iter()
    .map(|(source, tree, args, target)| {
        let (configure, build, _) = expected(Backend::Cuda, source, tree, args, &[target]);
        (configure, build, cudaflags.clone())
    })
    .collect();
    assert_eq!(lines(Backend::Cuda), want);
}

// ── BUILD.json and the Terminal ─────────────────────────────────────────

fn facts(shape: Option<&'static str>) -> BuildFacts<'static> {
    BuildFacts {
        shape,
        version: VERSION,
        commit: "f41c904",
        archs: "gfx1200;gfx1201",
        hipblaslt: Some(100500),
        kqp_fix: Some(1),
    }
}

/// What the render (`lib_dirs`) and Strata's Control read.
#[test]
fn s10f4_the_hip_engine_s_build_json_names_its_libraries_families_and_fixes() {
    let json = build_json(Backend::Hip, &facts(None));
    assert_eq!(json["version"], VERSION);
    assert_eq!(json["lib_dirs"], serde_json::json!(["rocm/bin"]));
    assert_eq!(json["archs"], serde_json::json!(["gfx1200", "gfx1201"]));
    assert_eq!(json["hipblaslt_version"], 100500);
    assert_eq!(json["kqp_fix"], 1);
}

/// With the key, the render would look for a ROCm of the shape's own; without it, it takes the main
/// engine's.
#[test]
fn s10f4_a_shape_s_build_json_names_no_library_folder() {
    let json = build_json(Backend::Hip, &facts(Some("q4_lite")));
    assert_eq!(json["version"], VERSION);
    assert_eq!(json.get("lib_dirs"), None);
}

#[test]
fn s10f5_the_cuda_build_json_has_no_rocm_key() {
    let cuda = BuildFacts {
        archs: "75;86;89;120",
        hipblaslt: None,
        ..facts(None)
    };
    let json = build_json(Backend::Cuda, &cuda);
    assert_eq!(json["version"], VERSION);
    assert_eq!(json["kqp_fix"], 1);
    for key in ["lib_dirs", "hipblaslt_version"] {
        assert_eq!(json.get(key), None, "{key}");
    }
}

/// The last family is built as PTX too, for the cards after it: without the mark Strata's Control
/// takes the picture reader for one with no code for them. HIP has none.
#[test]
fn s10f5_the_cuda_build_json_marks_the_ptx() {
    let cuda = BuildFacts {
        archs: "75;86;89;120",
        hipblaslt: None,
        ..facts(None)
    };
    assert_eq!(build_json(Backend::Cuda, &cuda)["ptx"], true);
    assert_eq!(build_json(Backend::Hip, &facts(None)).get("ptx"), None);
}

/// The mark is a claim about the source: Strata's Control turns a default on by it.
#[test]
fn s10f4_a_source_without_the_fix_leaves_no_mark() {
    let without = BuildFacts {
        kqp_fix: None,
        ..facts(None)
    };
    let json = build_json(Backend::Hip, &without);
    assert_eq!(json["version"], VERSION);
    assert_eq!(json.get("kqp_fix"), None);
}

#[test]
fn s10f4_the_terminal_is_made_for_windows_at_the_commit() {
    let args = terminal_args(
        Path::new("src"),
        Path::new("out"),
        Path::new("c"),
        "f41c904",
    );
    let script = args.first().map(|a| a.replace('\\', "/"));
    assert_eq!(
        script.as_deref(),
        Some("src/tools/packaging/package_terminal.py")
    );
    for (flag, want) in [
        ("--target", "windows-x86_64"),
        ("--commit", "f41c904"),
        ("--out", "out"),
        ("--cache", "c"),
    ] {
        assert_eq!(after(&args, flag), want, "{flag}");
    }
}

/// A folder holding a stand-in Strata source and a staged engine, removed when the test ends.
struct Tree(PathBuf);

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Tree {
    fn new(test: &str) -> Self {
        let root = std::env::temp_dir().join(format!("xtask-s13c-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("stage")).unwrap();
        Self(root)
    }

    fn source(&self) -> PathBuf {
        self.0.join("source")
    }

    fn stage(&self) -> PathBuf {
        self.0.join("stage")
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.source().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The file names in the staged `tuning/`, none when there is no such folder.
    fn staged_tables(&self) -> BTreeSet<String> {
        std::fs::read_dir(self.stage().join("tuning"))
            .into_iter()
            .flatten()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }
}

fn kqp_of(test: &str, header: &str) -> Option<u32> {
    let tree = Tree::new(test);
    tree.write("engine/include/strata/core/mtp.hpp", header);
    kqp_fix(&tree.source())
}

#[test]
fn s13c_a_drafter_s_graph_of_65_or_more_marks_the_fix() {
    let header = |n: &str| format!("#pragma once\nconstexpr  int kMtpGraphT={n} ;\n");
    assert_eq!(kqp_of("kqp65", &header("65")), Some(1));
    assert_eq!(kqp_of("kqp129", &header("129")), Some(1));
}

#[test]
fn s13c_a_drafter_s_graph_of_9_leaves_no_mark() {
    assert_eq!(kqp_of("kqp9", "constexpr int kMtpGraphT = 9;\n"), None);
    assert_eq!(kqp_of("kqp64", "constexpr int kMtpGraphT = 64;\n"), None);
}

#[test]
fn s13c_a_header_without_the_constant_leaves_no_mark() {
    let header = "constexpr int kMtpGraphTail = 65;\ngraph_[kMtpGraphT] = {};\n";
    assert_eq!(kqp_of("kqp-none", header), None);
}

#[test]
fn s13c_a_source_without_the_header_leaves_no_mark() {
    assert_eq!(kqp_fix(&Tree::new("kqp-gone").source()), None);
}

const TABLES: &str = "terminal/tools/hip";

fn table(header: &str, arch: &str, version: u32) -> String {
    format!("# solution IDs\n{header} {arch} {version}\nbf16 1 2560 1 4096 541\n")
}

#[test]
fn s13c_the_tables_of_the_built_families_and_this_version_are_copied_by_exact_name() {
    const V1: &str = "STRATA_HIPBLASLT_TUNING_V1";
    let tree = Tree::new("copy");
    let first = table(V1, "gfx1201", 100500);
    // The second form of the header, and on the first line.
    let second = "STRATA_HIPBLASLT_TUNING_V2 gfx1100 100500\nbf16 1 2560 1 4096 9\n";
    tree.write(&format!("{TABLES}/gfx1201-hipblaslt-100500.txt"), &first);
    tree.write(&format!("{TABLES}/gfx1100-hipblaslt-100500.txt"), second);
    // Another build of the same version, another version, a family not built.
    for (name, arch, version) in [
        ("gfx1100-hipblaslt-100500-rocm102.txt", "gfx1100", 100500),
        ("gfx1201-hipblaslt-100202.txt", "gfx1201", 100202),
        ("gfx1151-hipblaslt-100500.txt", "gfx1151", 100500),
    ] {
        tree.write(&format!("{TABLES}/{name}"), &table(V1, arch, version));
    }

    stage_tuning(
        &tree.source(),
        &tree.stage(),
        "gfx1100;gfx1103;gfx1201",
        100500,
    )
    .unwrap();

    let want = [
        "gfx1100-hipblaslt-100500.txt",
        "gfx1201-hipblaslt-100500.txt",
    ];
    assert_eq!(tree.staged_tables(), want.map(String::from).into());
    let staged = |name: &str| std::fs::read_to_string(tree.stage().join("tuning").join(name));
    assert_eq!(staged(want[0]).unwrap(), second);
    assert_eq!(staged(want[1]).unwrap(), first);
}

#[test]
fn s13c_a_table_whose_header_disagrees_with_its_name_stops_the_build() {
    const V1: &str = "STRATA_HIPBLASLT_TUNING_V1";
    let name = "gfx1201-hipblaslt-100500.txt";
    let late = format!("#\n#\n{V1} gfx1201 100500\n");
    for (test, text) in [
        ("family", table(V1, "gfx1200", 100500)),
        ("version", table(V1, "gfx1201", 100202)),
        (
            "form",
            table("STRATA_HIPBLASLT_TUNING_V3", "gfx1201", 100500),
        ),
        ("late", late),
        ("empty", String::new()),
    ] {
        let tree = Tree::new(test);
        tree.write(&format!("{TABLES}/{name}"), &text);
        let err = stage_tuning(&tree.source(), &tree.stage(), "gfx1201", 100500)
            .expect_err(test)
            .to_string();
        assert!(err.contains(name), "{test}: {err}");
        assert_eq!(tree.staged_tables(), BTreeSet::new(), "{test}");
    }
}

/// Upstream reads the header in text mode, so Windows line ends are accepted.
#[test]
fn s13c_a_header_with_crlf_line_ends_is_accepted() {
    let tree = Tree::new("crlf");
    let text = table("STRATA_HIPBLASLT_TUNING_V1", "gfx1201", 100500).replace('\n', "\r\n");
    tree.write(&format!("{TABLES}/gfx1201-hipblaslt-100500.txt"), &text);
    stage_tuning(&tree.source(), &tree.stage(), "gfx1201", 100500).unwrap();
    let staged = tree.stage().join("tuning/gfx1201-hipblaslt-100500.txt");
    assert_eq!(std::fs::read_to_string(staged).unwrap(), text);
}

#[test]
fn s13c_a_family_without_a_table_leaves_no_tuning_folder() {
    let tree = Tree::new("none");
    // No folder of tables at all, then only the other build's table.
    for round in ["no folder", "rocm102 alone"] {
        stage_tuning(&tree.source(), &tree.stage(), "gfx1100", 100500).expect(round);
        assert!(!tree.stage().join("tuning").exists(), "{round}");
        tree.write(
            &format!("{TABLES}/gfx1100-hipblaslt-100500-rocm102.txt"),
            &table("STRATA_HIPBLASLT_TUNING_V1", "gfx1100", 100500),
        );
    }
}

#[test]
fn s13c_the_families_without_a_table_are_told_to_the_caller() {
    const V1: &str = "STRATA_HIPBLASLT_TUNING_V1";
    let tree = Tree::new("missing");
    tree.write(
        &format!("{TABLES}/gfx1100-hipblaslt-100500.txt"),
        &table(V1, "gfx1100", 100500),
    );
    // Only for another version of hipBLASLt.
    tree.write(
        &format!("{TABLES}/gfx1200-hipblaslt-100202.txt"),
        &table(V1, "gfx1200", 100202),
    );

    let missing = stage_tuning(
        &tree.source(),
        &tree.stage(),
        "gfx1030;gfx1100;gfx1200",
        100500,
    )
    .unwrap();

    assert_eq!(missing, ["gfx1030", "gfx1200"]);
    let staged = ["gfx1100-hipblaslt-100500.txt".to_string()];
    assert_eq!(tree.staged_tables(), staged.into());
}

#[test]
fn s13c_a_table_that_cannot_be_written_stops_the_build() {
    let tree = Tree::new("write");
    tree.write(
        &format!("{TABLES}/gfx1201-hipblaslt-100500.txt"),
        &table("STRATA_HIPBLASLT_TUNING_V1", "gfx1201", 100500),
    );
    // A file where the folder goes.
    std::fs::write(tree.stage().join("tuning"), "").unwrap();
    assert!(stage_tuning(&tree.source(), &tree.stage(), "gfx1201", 100500).is_err());
}
