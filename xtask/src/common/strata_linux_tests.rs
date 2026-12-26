//! S13f: Linux's CUDA engine of Strata without upstream's scripts. The command lines are those of
//! the reference build (`build_cuda_linux.sh` of v0.2.44, its CMakeCache.txt), so that sccache finds
//! the reference's objects again. Nothing is compiled: the tools are a fake.

use super::*;
use crate::common::strata::{layout, StrataLayout};
use anyhow::bail;
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

const CUDA: &str = "/dists/CUDA/13.5.1/linux";
const SCCACHE: &str = "/usr/local/bin/sccache";
const ARCHS: &str = "75-real;86-real;89-real;120-real;120-virtual";
const COMMIT: &str = "464a7bde8c67caf98a65a971fa8bc9856720941c";

fn section() -> StrataSection {
    let launchers = ["C", "CXX", "HIP"]
        .map(|l| format!("-DCMAKE_{l}_COMPILER_LAUNCHER={SCCACHE}"))
        .join(" ");
    StrataSection {
        cuda_path: CUDA.into(),
        cuda_variant: "cuda13".into(),
        cuda_archs: "75;86;89;120".into(),
        build_jobs: 9,
        lto: true,
        cmake_extra: launchers,
        ..Default::default()
    }
}

fn steps_of(section: &StrataSection, sccache_version: &str) -> Vec<Step> {
    let layout = layout(Path::new("/work/build"), Backend::Cuda);
    let inputs = Inputs {
        strata: &layout.clone,
        layout: &layout,
        section,
        cuda: Path::new(CUDA),
        openmp: Path::new(""),
        version: "0.1.96",
        sccache_version,
    };
    linux_steps(&inputs, Backend::Cuda)
}

fn slashed_all(args: &[String]) -> Vec<String> {
    args.iter().map(|a| a.replace('\\', "/")).collect()
}

/// The engine's tree and the reader's.
fn trees(section: &StrataSection, sccache_version: &str) -> [Step; 2] {
    let steps = steps_of(section, sccache_version);
    let found = steps.len();
    steps
        .try_into()
        .unwrap_or_else(|_| panic!("{found} builds, not the engine's and the reader's"))
}

/// The `-D` arguments of a tree, none given twice. Their order reaches no compile line.
fn defines_of(step: &Step) -> BTreeSet<String> {
    let all: Vec<String> = slashed_all(&step.configure)
        .into_iter()
        .filter(|a| a.starts_with("-D"))
        .collect();
    let keys: BTreeSet<&str> = all.iter().filter_map(|a| a.split('=').next()).collect();
    assert_eq!(keys.len(), all.len(), "a define given twice: {all:?}");
    all.into_iter().collect()
}

fn set(all: &[&str]) -> BTreeSet<String> {
    all.iter().map(|a| format!("-D{a}")).collect()
}

fn launcher(language: &str) -> String {
    format!("CMAKE_{language}_COMPILER_LAUNCHER={SCCACHE}")
}

// ── The command lines, against the reference's ──────────────────────────

#[test]
fn s13f_the_engine_is_configured_and_built_as_the_reference_was() {
    let [engine, _] = trees(&section(), "sccache 0.23.0");
    assert_eq!(
        slashed_all(&engine.configure)[..6],
        [
            "-G",
            "Ninja",
            "-S",
            "/work/build/strata/source/engine",
            "-B",
            "/work/build/strata/cuda/engine/b",
        ]
    );
    // No rpath, no flags, no compiler but what the reference had: RUNPATH is patchelf's.
    let archs = format!("CMAKE_CUDA_ARCHITECTURES={ARCHS}");
    let (c, cxx, hip, cuda) = (
        launcher("C"),
        launcher("CXX"),
        launcher("HIP"),
        launcher("CUDA"),
    );
    let want = set(&[
        "CMAKE_BUILD_TYPE=Release",
        "STRATA_ENABLE_CUDA=ON",
        "STRATA_BUILD_TESTS=OFF",
        "STRATA_EXPERIMENTAL_SM60=OFF",
        "STRATA_NATIVE_EXPERTS=ON",
        "STRATA_PORTABLE=ON",
        "STRATA_Q6K_EXPERTS=ON",
        "STRATA_BUILD_HY4_FLASH=ON",
        &archs,
        &c,
        &cxx,
        &hip,
        // The one addition: the reference's sccache did not wrap nvcc.
        &cuda,
        "CMAKE_INTERPROCEDURAL_OPTIMIZATION=ON",
    ]);
    assert_eq!(defines_of(&engine), want);
    assert_eq!(
        slashed_all(&engine.build),
        [
            "--build",
            "/work/build/strata/cuda/engine/b",
            "-j",
            "9",
            "--target",
            "strata"
        ]
    );
}

#[test]
fn s13f_the_reader_is_configured_and_built_as_the_reference_was() {
    let [_, reader] = trees(&section(), "sccache 0.23.0");
    assert_eq!(
        slashed_all(&reader.configure)[..6],
        [
            "-G",
            "Ninja",
            "-S",
            "/work/build/strata/source/terminal/tools/vision",
            "-B",
            "/work/build/strata/cuda/engine/bv",
        ]
    );
    let archs = format!("CMAKE_CUDA_ARCHITECTURES={ARCHS}");
    let cuda = launcher("CUDA");
    // Neither the engine's extra arguments nor LTO, as in the reference.
    let want = set(&[
        "CMAKE_BUILD_TYPE=Release",
        "STRATA_VISION_CUDA=ON",
        "STRATA_PORTABLE=ON",
        &archs,
        &cuda,
    ]);
    assert_eq!(defines_of(&reader), want);
    assert_eq!(
        slashed_all(&reader.build),
        [
            "--build",
            "/work/build/strata/cuda/engine/bv",
            "-j",
            "9",
            "--target",
            "strata-vision"
        ]
    );
}

/// `CUDAFLAGS` is Windows': here it would change every compile line.
#[test]
fn s13f_both_trees_find_the_dist_s_nvcc_and_add_no_flag() {
    for step in trees(&section(), "sccache 0.23.0") {
        let env: Vec<(&str, String)> = step
            .env
            .iter()
            .map(|(k, v)| (k.as_str(), v.replace('\\', "/")))
            .collect();
        assert_eq!(env, [("CUDACXX", format!("{CUDA}/bin/nvcc"))]);
    }
}

#[test]
fn s13f_the_programs_are_staged_under_their_linux_names() {
    let staged: Vec<(String, Vec<String>)> = trees(&section(), "")
        .iter()
        .flat_map(|s| &s.products)
        .map(|p| {
            let places: Vec<String> = p.staged.iter().map(|s| s.display().to_string()).collect();
            (
                p.built.display().to_string().replace('\\', "/"),
                slashed_all(&places),
            )
        })
        .collect();
    let at = "/work/build/strata/cuda/engine";
    assert_eq!(
        staged,
        [
            (format!("{at}/b/strata"), vec![format!("{at}/stage/strata")]),
            (
                format!("{at}/bv/bin/strata-vision"),
                vec![format!("{at}/stage/strata-vision")]
            ),
        ]
    );
}

#[test]
fn s13f_nvcc_goes_through_sccache_only_when_its_version_caches_it() {
    for (version, wrapped) in [
        ("sccache 0.20.0", true),
        ("sccache 0.19.1", false),
        ("", false),
    ] {
        for step in trees(&section(), version) {
            let has = defines_of(&step)
                .iter()
                .any(|a| a.starts_with("-DCMAKE_CUDA_COMPILER_LAUNCHER="));
            assert_eq!(has, wrapped, "{version:?}: {:?}", step.tree);
        }
    }
    // Whatever nvcc gets, C and CXX keep theirs.
    let [engine, _] = trees(&section(), "");
    let defines = defines_of(&engine);
    for language in ["C", "CXX"] {
        let define = format!("-D{}", launcher(language));
        assert!(defines.contains(&define), "{defines:?}");
    }
}

#[test]
fn s13f_cuda12_asks_for_the_pascal_cards_and_lto_off_asks_for_none() {
    let mut section = section();
    section.cuda_variant = "cuda12".into();
    section.lto = false;
    let [engine, _] = trees(&section, "");
    let defines = defines_of(&engine);
    assert!(
        defines.contains("-DSTRATA_EXPERIMENTAL_SM60=ON"),
        "{defines:?}"
    );
    assert!(
        !defines.iter().any(|a| a.contains("INTERPROCEDURAL")),
        "{defines:?}"
    );
}

#[test]
fn s13f_a_cuda12_build_without_the_pascal_families_is_refused() {
    let mut section = section();
    section.cuda_variant = "cuda12".into();
    section.cuda_archs = "60;61;70;75;80;86;89".into();
    check_cuda_dist(&section, "12.9.1").expect("the whole list is accepted");
    for lacking in ["60", "61", "70"] {
        section.cuda_archs = "60;61;70;75;80;86;89"
            .split(';')
            .filter(|a| *a != lacking)
            .collect::<Vec<_>>()
            .join(";");
        let refused = check_cuda_dist(&section, "12.9.1");
        let said = format!("{:#}", refused.expect_err(lacking));
        assert!(said.contains(lacking), "{said}");
    }
}

// ── What follows the compile ────────────────────────────────────────────

/// `readelf` and `patchelf` over files known by name. The built `strata` has the reference's
/// RUNPATH, the dist's folder.
#[derive(Default)]
struct Tools {
    /// The RUNPATH patchelf left on a file.
    patched: BTreeMap<PathBuf, String>,
    /// patchelf says it worked and changes nothing.
    deaf: bool,
    broken_patchelf: bool,
    /// The file whose stack is executable.
    exec_stack: &'static str,
    /// What `libcublas` needs beyond the base system.
    cublas_needs: Option<&'static str>,
}

impl Tools {
    fn run(&mut self, command: &mut Command) -> Result<String> {
        let program = Path::new(command.get_program());
        let tool = program.file_name().unwrap().to_string_lossy().into_owned();
        let args: Vec<String> = command
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let file = PathBuf::from(args.last().expect("a file"));
        assert!(file.is_file(), "{tool} on no file: {}", file.display());
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        match (tool.as_str(), args[0].as_str()) {
            ("patchelf", "--set-rpath") => {
                assert_eq!(args[1], "$ORIGIN");
                if self.broken_patchelf {
                    bail!("patchelf failed for {name}");
                }
                if !self.deaf {
                    self.patched.insert(file, args[1].clone());
                }
                Ok(String::new())
            }
            ("readelf", "-lW") => {
                let flags = if name == self.exec_stack {
                    "RWE"
                } else {
                    "RW "
                };
                Ok(format!(
                    "Program Headers:\n  GNU_STACK      0x000000 0x0000000000000000 \
                     0x0000000000000000 0x000000 0x000000 {flags} 0x10\n"
                ))
            }
            ("readelf", "-dW") => Ok(self.dynamic(&file, &name)),
            _ => bail!("unexpected: {tool} {args:?}"),
        }
    }

    fn dynamic(&self, file: &Path, name: &str) -> String {
        let system = ["libstdc++.so.6", "libm.so.6", "libgcc_s.so.1", "libc.so.6"];
        let dist = ["libcudart.so.13", "libcublas.so.13", "libcublasLt.so.13"];
        let mut needed: Vec<&str> = system.to_vec();
        match name {
            "strata" => needed.extend(dist),
            "strata-vision" => needed.extend(&dist[..2]),
            "libcublas.so.13" => needed.extend(self.cublas_needs),
            _ => {}
        }
        let built = (name == "strata").then(|| format!("{CUDA}/lib"));
        let runpath = self.patched.get(file).cloned().or(built);
        let mut text = String::from("Dynamic section at offset 0x1000 contains 30 entries:\n");
        for lib in needed {
            text += &format!(" 0x0000000000000001 (NEEDED)  Shared library: [{lib}]\n");
        }
        if let Some(path) = runpath {
            text += &format!(" 0x000000000000001d (RUNPATH)  Library runpath: [{path}]\n");
        }
        text
    }
}

/// A clone, a CUDA dist and two finished trees on disk.
struct Built {
    root: PathBuf,
    layout: StrataLayout,
    section: StrataSection,
    cuda: PathBuf,
    steps: Vec<Step>,
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

impl Drop for Built {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Built {
    fn new() -> Self {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let made = MADE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("xtask-s13f-{}-{made}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let layout = layout(&root, Backend::Cuda);
        let cuda = root.join("cuda");
        for lib in ["libcudart.so.13", "libcublas.so.13", "libcublasLt.so.13"] {
            write(&cuda.join("lib").join(lib), lib);
        }
        write(
            &layout.clone.join("engine/include/strata/core/mtp.hpp"),
            "constexpr int kMtpGraphT = 65;\n",
        );
        let steps = [
            ("b", "strata", "strata"),
            ("bv", "bin/strata-vision", "strata-vision"),
        ]
        .map(|(tree, built, staged)| {
            let tree = layout.engine_out().join(tree);
            let built = tree.join(built);
            write(&built, staged);
            Step {
                tree,
                configure: Vec::new(),
                build: Vec::new(),
                env: Vec::new(),
                products: vec![Product {
                    built,
                    staged: vec![layout.stage().join(staged)],
                }],
            }
        })
        .into();
        Self {
            root,
            layout,
            section: section(),
            cuda,
            steps,
        }
    }

    fn stage(&self, tools: &mut Tools) -> Result<()> {
        let inputs = Inputs {
            strata: &self.layout.clone,
            layout: &self.layout,
            section: &self.section,
            cuda: &self.cuda,
            openmp: Path::new(""),
            version: "0.1.96",
            sccache_version: "",
        };
        stage_linux_cuda(&inputs, &self.steps, COMMIT, "13.5.1", &mut |c| {
            tools.run(c)
        })
    }

    fn staged(&self) -> BTreeSet<String> {
        std::fs::read_dir(self.layout.stage())
            .expect("a staged folder")
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    fn refusal(&self, mut tools: Tools) -> String {
        format!("{:#}", self.stage(&mut tools).expect_err("accepted"))
    }
}

const ELF: [&str; 5] = [
    "strata",
    "strata-vision",
    "libcublas.so.13",
    "libcublasLt.so.13",
    "libcudart.so.13",
];

/// No `engine-component.json`, no `SYSTEM-LIBS.txt`, no system library, and nothing of an older
/// build.
#[test]
fn s13f_the_stage_holds_the_programs_their_libraries_and_build_json() {
    let built = Built::new();
    write(&built.layout.stage().join("libold.so.1"), "old");
    built.stage(&mut Tools::default()).expect("staged");
    let mut want: BTreeSet<String> = ELF.map(String::from).into();
    want.insert("BUILD.json".into());
    assert_eq!(built.staged(), want);
}

/// The reference's one defect: `strata` kept the dist's folder as its RUNPATH.
#[test]
fn s13f_every_staged_program_and_library_gets_origin_alone() {
    let built = Built::new();
    let mut tools = Tools::default();
    built.stage(&mut tools).expect("staged");
    let patched: BTreeSet<PathBuf> = tools.patched.keys().cloned().collect();
    let want = ELF.map(|name| built.layout.stage().join(name)).into();
    assert_eq!(patched, want);
}

#[test]
fn s13f_a_runpath_that_stays_on_the_build_machine_stops_the_build() {
    let said = Built::new().refusal(Tools {
        deaf: true,
        ..Default::default()
    });
    assert!(said.contains("RUNPATH"), "{said}");
}

#[test]
fn s13f_a_patchelf_that_fails_stops_the_build() {
    let said = Built::new().refusal(Tools {
        broken_patchelf: true,
        ..Default::default()
    });
    assert!(said.contains("patchelf failed"), "{said}");
}

#[test]
fn s13f_an_executable_stack_stops_the_build_by_name() {
    let said = Built::new().refusal(Tools {
        exec_stack: "libcudart.so.13",
        ..Default::default()
    });
    assert!(said.contains("libcudart.so.13"), "{said}");
    assert!(said.contains("stack"), "{said}");
}

#[test]
fn s13f_a_library_the_dist_does_not_have_stops_the_build_by_name() {
    let built = Built::new();
    let said = built.refusal(Tools {
        cublas_needs: Some("libfoo.so.1"),
        ..Default::default()
    });
    assert!(said.contains("libfoo.so.1"), "{said}");
}

/// The script's keys. On purpose other than its values: `source` names our build, and `ptx` is
/// new (the Terminal refuses the cards after the last family without it).
#[test]
fn s13f_build_json_has_the_script_s_keys_and_ptx() {
    let built = Built::new();
    built.stage(&mut Tools::default()).expect("staged");
    let text =
        std::fs::read_to_string(built.layout.stage().join("BUILD.json")).expect("BUILD.json");
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let want = serde_json::json!({
        "version": "0.1.96",
        "source": format!("xtask build strata {COMMIT}"),
        "archs": "75;86;89;120",
        "cuda": "13.5",
        "portable": true,
        "vision_archs": "75;86;89;120",
        "kqp_fix": 1,
        "ptx": true,
    });
    assert_eq!(json, want);
}

// ── Linux's own build step ──────────────────────────────────────────────

/// `linux/` compiles on Linux alone, so its calls are read as text.
const LINUX: &str = include_str!("../linux/build_strata.rs");

#[test]
fn s13f_linux_s_cuda_build_runs_the_shared_steps_and_no_script() {
    for gone in ["cuda_engine_command", "build_cuda_linux"] {
        assert!(!LINUX.contains(gone), "{gone} is still there");
    }
    for call in ["linux_steps(", "build_tree(", "stage_linux_cuda("] {
        assert!(LINUX.contains(call), "no {call}");
    }
}

/// Green from the start: hip goes its old way until S13g.
#[test]
fn s13f_guard_linux_s_hip_build_still_runs_upstream_s_scripts() {
    for call in [
        "hip_engine_command(",
        "split_engine_command(",
        "q4_lite_command(",
        "collect_libs_command(",
        "llama_checkout(",
    ] {
        assert!(LINUX.contains(call), "no {call}");
    }
}
