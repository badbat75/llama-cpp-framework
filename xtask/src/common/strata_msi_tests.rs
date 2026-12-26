//! S10f8: what Strata's MSI is made of. The programs and libraries are fakes: each one's text is the
//! names it imports, one a line. The imports are those of the trial builds of 2026-12-25, delay-loaded
//! ones included. No MSI is built.

use super::*;
use crate::common::strata::{layout, StrataLayout};
use crate::common::strata_build::{build_info_text, Engine, Source};
use crate::common::strata_package::backend_name;
use crate::common::util;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;

const TAG: &str = "v0.2.44";
const COMMIT: &str = "f41c904";
/// The folder of a shape's program, `@` in the paths below.
const SHAPE: &str = "0.2.44-windows-x86_64-hip";
const ARCHIVE: &str = "strata-terminal-0.1.96-windows-x86_64.zip";
/// The text of the pinned libomp.dll.
const LIBOMP: &str = "KERNEL32.dll";

/// Every program of a hip build with its imports, under the backend's `engine` folder.
const HIP: [(&str, &str); 13] = [
    (
        "stage/strata.exe",
        "amdhip64_7.dll KERNEL32.dll MSVCP140.dll MSVCP140_ATOMIC_WAIT.dll hipblas.dll",
    ),
    ("stage/strata-device.exe", "amdhip64_7.dll MSVCP140.dll"),
    ("stage/strata-split-2-amd.exe", "amdhip64_7.dll"),
    ("stage/strata-split-3-amd.exe", "amdhip64_7.dll"),
    ("stage/strata-split-4-amd.exe", "amdhip64_7.dll"),
    ("stage/strata-vision.exe", "KERNEL32.dll"),
    ("stage/strata-vision-hip.exe", "amdhip64_7.dll hipblas.dll"),
    (
        "shapes/hy4/engine/@/strata-hy4.exe",
        "amdhip64_7.dll MSVCP140.dll",
    ),
    (
        "shapes/inkling2/engine/@/strata-inkling.exe",
        "libomp.dll amdhip64_7.dll",
    ),
    (
        "shapes/q4_lite/engine/@/strata.exe",
        "amdhip64_7.dll MSVCP140_ATOMIC_WAIT.dll hipblas.dll",
    ),
    ("shapes/q4_lite/engine/@/strata-vision.exe", "KERNEL32.dll"),
    (
        "shapes/q4_lite/engine/@/strata-vision-hip.exe",
        "amdhip64_7.dll",
    ),
    (
        "shapes/nemochonk/engine/@/strata-nemochonk.exe",
        "amdhip64_7.dll hipblas.dll",
    ),
];

const CUDA: [(&str, &str); 2] = [
    (
        "stage/strata.exe",
        "cublas64_13.dll cublasLt64_13.dll KERNEL32.dll",
    ),
    ("stage/strata-vision.exe", "cublas64_13.dll KERNEL32.dll"),
];

/// The folders of a hip tree that hold programs.
fn hip_folders() -> Vec<String> {
    let shapes = ["hy4", "inkling2", "q4_lite", "nemochonk"];
    let shapes = shapes.map(|s| format!("hip/shapes/{s}/engine/{SHAPE}"));
    [vec!["hip/engine".to_string()], shapes.to_vec()].concat()
}

/// A build root with both builds, the dists, and the place a tree goes to.
struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Fixture {
    fn new(test: &str) -> Self {
        let root = std::env::temp_dir().join(format!("xtask-s10f8-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let f = Self(root);
        for (file, imports) in [
            ("bin/amdhip64_7.dll", "rocm_kpack.dll KERNEL32.dll"),
            ("bin/rocm_kpack.dll", "VCRUNTIME140.dll"),
            // The HIP runtime asks for it by name: no import shows it.
            ("bin/amd_comgr.dll", "VCRUNTIME140.dll"),
            ("bin/hipblas.dll", "rocblas.dll MSVCP140.dll"),
            ("bin/rocblas.dll", "libhipblaslt.dll amdhip64_7.dll"),
            ("bin/libhipblaslt.dll", "amdhip64_7.dll"),
            ("bin/unused.dll", ""),
            ("bin/rocblas/library/shared.dat", ""),
            ("bin/rocblas/library/Tensile_gfx1200.dat", ""),
            ("bin/rocblas/library/Tensile_gfx908.dat", ""),
            ("bin/hipblaslt/library/gfx1201/kernels.dat", ""),
            ("bin/hipblaslt/library/gfx908/kernels.dat", ""),
            (".kpack/blas_lib_gfx1201.kpack", ""),
            (".kpack/blas_lib_gfx908.kpack", ""),
        ] {
            f.lay(format!("TheRock/10.2.0/windows/{file}"), imports);
        }
        for (file, imports) in [
            ("CUDA/13.5.1/windows/bin/x64/cublas64_13.dll", ""),
            ("CUDA/13.5.1/windows/bin/x64/cublasLt64_13.dll", ""),
            ("redist/x64/Microsoft.VC145.CRT/msvcp140.dll", ""),
            (
                "redist/x64/Microsoft.VC145.CRT/msvcp140_atomic_wait.dll",
                "",
            ),
            ("redist/x64/Microsoft.VC145.CRT/vcruntime140.dll", ""),
            (
                "redist/debug_nonredist/x64/Microsoft.VC145.OpenMP.LLVM/libomp140.x86_64.dll",
                "",
            ),
            ("LLVM-OpenMP/libomp.dll", LIBOMP),
            ("unpacked/strata.py", ""),
            ("unpacked/python/python.exe", ""),
            ("unpacked/python/python312.dll", ""),
        ] {
            f.lay(file, imports);
        }
        f.build(Backend::Hip, TAG, COMMIT);
        f.build(Backend::Cuda, TAG, COMMIT);
        f
    }

    fn lay(&self, path: impl AsRef<Path>, imports: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, imports.replace(' ', "\n")).unwrap();
    }

    fn layout(&self, backend: Backend) -> StrataLayout {
        layout(&self.0, backend)
    }

    /// Lays a file of the hip build.
    fn lay_built(&self, file: &str, imports: &str) {
        let out = self.layout(Backend::Hip).engine_out();
        self.lay(out.join(file.replace('@', SHAPE)), imports);
    }

    fn engine(&self, backend: Backend) -> Engine {
        let layout = self.layout(backend);
        let hip = backend == Backend::Hip;
        let (targets, dist) = match backend {
            Backend::Hip => ("HIP gfx1200;gfx1201", "TheRock ROCm 10.2.0"),
            Backend::Cuda => ("CUDA sm 75;86;89;120", "CUDA 13.5.1"),
        };
        Engine {
            engine_dir: layout.stage(),
            // ROCm's Windows dist has no RCCL.
            kpack: None,
            shapes: hip.then(|| layout.shapes()),
            targets: targets.into(),
            dist: dist.into(),
        }
    }

    /// What `xtask build strata` leaves of `backend`.
    fn build(&self, backend: Backend, tag: &str, commit: &str) {
        let layout = self.layout(backend);
        let programs = match backend {
            Backend::Hip => &HIP[..],
            Backend::Cuda => &CUDA[..],
        };
        for (program, imports) in programs {
            let program = layout.engine_out().join(program.replace('@', SHAPE));
            self.lay(program.with_file_name("BUILD.json"), "{}");
            self.lay(program, imports);
        }
        let archive = layout.terminal().join(ARCHIVE);
        self.lay(&archive, "");
        let source = Source {
            tag: tag.into(),
            commit: commit.into(),
            version: tag.trim_start_matches('v').into(),
            llama_commit: "3cf0325".into(),
        };
        let engine = self.engine(backend);
        let text = build_info_text(backend_name(backend), &source, &engine, &archive);
        fs::write(layout.build_info(), text).unwrap();
    }

    fn tree(&self) -> PathBuf {
        self.0.join("tree")
    }

    /// Lays the tree of `backend` afresh, its libraries from `dist`.
    fn stage_from(&self, backend: Backend, dist: &str) -> Result<()> {
        let _ = fs::remove_dir_all(self.tree());
        let engine = self.engine(backend);
        let info = BuildInfo {
            backend: backend_name(backend).into(),
            tag: TAG.into(),
            commit: COMMIT.into(),
            engine_version: "0.2.44".into(),
            llama_commit: "3cf0325".into(),
            targets: engine.targets,
            dist: engine.dist,
            engine_dir: engine.engine_dir,
            shapes_dir: engine.shapes,
            kpack_dir: engine.kpack,
            terminal_archive: self.layout(backend).terminal().join(ARCHIVE),
        };
        let sha256 = Sha256::digest(LIBOMP);
        let pin = Pin {
            version: "23.1.7".into(),
            url: String::new(),
            sha256: String::new(),
            dll_sha256: sha256.iter().map(|b| format!("{b:02x}")).collect(),
            lib_sha256: String::new(),
        };
        let libraries = Libraries {
            dist: &self.0.join(dist),
            redist: &self.0.join("redist"),
            openmp: &self.0.join("LLVM-OpenMP"),
            openmp_pin: &pin,
        };
        stage_backend(
            &self.tree(),
            backend,
            &info,
            &self.0.join("unpacked"),
            &libraries,
            |file| {
                Ok(fs::read_to_string(file)?
                    .lines()
                    .map(String::from)
                    .collect())
            },
        )
    }

    fn stage(&self, backend: Backend) -> Result<()> {
        let dist = match backend {
            Backend::Hip => "TheRock/10.2.0/windows",
            Backend::Cuda => "CUDA/13.5.1/windows",
        };
        self.stage_from(backend, dist)
    }

    /// Why no hip tree is laid.
    fn refusal(&self) -> String {
        format!("{:#}", self.stage(Backend::Hip).expect_err("it was staged"))
    }

    /// The names in a folder of the staged tree, in lower case.
    fn names(&self, folder: &str) -> BTreeSet<String> {
        let dir = self.tree().join(folder);
        let entries = fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        entries
            .map(|e| e.unwrap().file_name().to_string_lossy().to_lowercase())
            .collect()
    }
}

fn says(said: &str, wanted: &[&str]) {
    for wanted in wanted {
        assert!(said.contains(wanted), "no {wanted} in: {said}");
    }
}

// ── The builds it takes ─────────────────────────────────────────────────

#[test]
fn s10f8_a_package_takes_both_builds_or_the_one_named() {
    let f = Fixture::new("builds");
    let backends = |backend| -> Vec<Backend> {
        let found = builds(&f.0, backend).unwrap_or_else(|e| panic!("{backend:?}: {e:#}"));
        assert!(found.iter().all(|(_, info)| info.tag == TAG));
        found.iter().map(|(b, _)| *b).collect()
    };
    assert_eq!(backends(None), [Backend::Hip, Backend::Cuda]);
    fs::remove_file(f.layout(Backend::Cuda).build_info()).unwrap();
    assert_eq!(backends(Some(Backend::Hip)), [Backend::Hip]);
}

#[test]
fn s10f8_a_missing_build_is_named_with_the_command_that_makes_it() {
    let f = Fixture::new("missing");
    fs::remove_file(f.layout(Backend::Cuda).build_info()).unwrap();
    let said = builds(&f.0, None).expect_err("there is no cuda build");
    says(&format!("{said:#}"), &["build strata --backend cuda"]);
}

#[test]
fn s10f8_builds_of_two_revisions_are_refused_naming_both() {
    let f = Fixture::new("revisions");
    for (tag, commit) in [("v0.2.45", COMMIT), (TAG, "0a1b2c3")] {
        f.build(Backend::Cuda, tag, commit);
        let said = builds(&f.0, None).expect_err("two revisions");
        let both = ["hip", TAG, COMMIT, "cuda", tag, commit];
        says(&format!("{said:#}"), &both);
    }
}

#[test]
fn s10f8_a_build_that_is_not_whole_is_refused_by_what_it_lacks() {
    let f = Fixture::new("whole");
    let layout = f.layout(Backend::Hip);
    let hy4 = layout.shape_engine("hy4").join(SHAPE);
    for lacks in [
        layout.stage().join("strata-split-3-amd.exe"),
        hy4.join("strata-hy4.exe"),
        layout.stage().join("BUILD.json"),
        layout.terminal().join(ARCHIVE),
    ] {
        f.build(Backend::Hip, TAG, COMMIT);
        fs::remove_file(&lacks).unwrap();
        let name = lacks.file_name().unwrap().to_str().unwrap();
        let said = builds(&f.0, None).expect_err(name);
        says(&format!("{said:#}"), &[name, "hip"]);
    }
}

// ── A backend's tree ────────────────────────────────────────────────────

/// The folders the installer's source and the render name.
#[test]
fn s10f8_a_tree_holds_the_build_the_terminal_and_the_version() {
    let f = Fixture::new("tree");
    f.stage(Backend::Hip).unwrap();
    for (program, _) in HIP {
        let program = program.replace('@', SHAPE).replace("stage/", "engine/");
        let program = f.tree().join("hip").join(program);
        assert!(program.is_file(), "no {}", program.display());
        assert!(program.with_file_name("BUILD.json").is_file());
    }
    for file in ["strata.py", "python/python.exe"] {
        let file = f.tree().join("hip/terminal/current").join(file);
        assert!(file.is_file(), "no {}", file.display());
    }
    let version = fs::read_to_string(f.tree().join("share/versions/strata-hip")).unwrap();
    assert_eq!(version.trim(), "0.2.44+pai1");
}

/// System32, where the driver's HIP runtime is, comes before PATH: only a copy beside the program is
/// sure to be the one loaded.
#[test]
fn s10f8_the_hip_runtime_is_beside_every_program_and_nowhere_else() {
    let f = Fixture::new("runtime");
    f.stage(Backend::Hip).unwrap();
    let runtime = [
        "amdhip64_7.dll",
        "amd_comgr.dll",
        "rocm_kpack.dll",
        "vcruntime140.dll",
    ];
    for folder in hip_folders() {
        let names = f.names(&folder);
        for library in runtime {
            assert!(names.contains(library), "{folder} has no {library}");
        }
    }
    let shared = f.names("hip/engine/rocm/bin");
    for library in runtime {
        assert!(!shared.contains(library), "{library} is in rocm/bin too");
    }
}

/// One copy, which the shapes use too, with the kernels of the families the engine was built for.
#[test]
fn s10f8_the_other_rocm_libraries_are_there_once_with_the_built_families_kernels() {
    let f = Fixture::new("rocm");
    f.stage(Backend::Hip).unwrap();
    let shared = f.names("hip/engine/rocm/bin");
    for library in ["hipblas.dll", "rocblas.dll", "libhipblaslt.dll"] {
        assert!(shared.contains(library), "no {library} in rocm/bin");
        for folder in hip_folders() {
            assert!(!f.names(&folder).contains(library), "{library}: {folder}");
        }
    }
    assert!(!shared.contains("unused.dll"));
    for (folder, wanted) in [
        (
            "bin/rocblas/library",
            &["shared.dat", "tensile_gfx1200.dat"][..],
        ),
        ("bin/hipblaslt/library", &["gfx1201"]),
        (".kpack", &["blas_lib_gfx1201.kpack"]),
    ] {
        let names = f.names(&format!("hip/engine/rocm/{folder}"));
        assert_eq!(names, wanted.iter().map(|n| n.to_string()).collect());
    }
}

/// The programs and the tuning tables were made for the dist they were built with.
#[test]
fn s10f8_a_dist_of_another_version_than_the_build_s_is_refused() {
    let f = Fixture::new("dist");
    let refused = f.stage_from(Backend::Hip, "TheRock/10.3.0/windows");
    let said = format!("{:#}", refused.expect_err("built with 10.2.0"));
    says(&said, &["10.2.0", "10.3.0"]);
}

/// A library of the C++ runtime of its own, which the import table spells in capitals.
#[test]
fn s10f8_q4_lite_has_msvcp140_atomic_wait_beside_it() {
    let f = Fixture::new("atomic");
    f.stage(Backend::Hip).unwrap();
    let names = f.names(&format!("hip/shapes/q4_lite/engine/{SHAPE}"));
    assert!(names.contains("msvcp140_atomic_wait.dll"), "{names:?}");
}

#[test]
fn s10f8_inkling2_has_the_pinned_openmp_beside_it() {
    let f = Fixture::new("openmp");
    f.stage(Backend::Hip).unwrap();
    let names = f.names(&format!("hip/shapes/inkling2/engine/{SHAPE}"));
    assert!(names.contains("libomp.dll"), "{names:?}");

    f.lay("LLVM-OpenMP/libomp.dll", "another");
    says(&f.refusal(), &["libomp.dll", "SHA-256"]);
}

/// It may not be shipped: Visual Studio keeps it under `debug_nonredist`.
#[test]
fn s10f8_visual_studio_s_openmp_stops_the_package() {
    let f = Fixture::new("libomp140");
    let program = "shapes/inkling2/engine/@/strata-inkling.exe";
    f.lay_built(program, "libomp140.x86_64.dll amdhip64_7.dll");
    says(
        &f.refusal(),
        &["libomp140.x86_64.dll", "strata-inkling.exe"],
    );
}

/// Another program's folder does not help, nor do the Terminal's own libraries.
#[test]
fn s10f8_a_library_only_another_folder_holds_stops_the_package() {
    let f = Fixture::new("folders");
    f.lay_built("shapes/q4_lite/engine/@/helper.dll", "");
    for library in ["helper.dll", "python312.dll"] {
        let imports = format!("{library} amdhip64_7.dll");
        f.lay_built("shapes/hy4/engine/@/strata-hy4.exe", &imports);
        says(&f.refusal(), &[library, "strata-hy4.exe"]);
    }
}

/// Python loads its modules' libraries from more than one folder. Windows' own are those the real
/// Terminal's python312.dll and zlib1.dll import.
#[test]
fn s10f8_the_terminal_s_libraries_may_be_in_any_folder_of_it() {
    let f = Fixture::new("terminal");
    let python = "unpacked/python/python312.dll";
    f.lay("unpacked/python/DLLs/zlib1.dll", "msvcrt.dll KERNEL32.dll");
    f.lay(python, "zlib1.dll bcrypt.dll");
    f.stage(Backend::Hip).unwrap();

    f.lay(python, "nowhere.dll");
    says(&f.refusal(), &["nowhere.dll", "python312.dll"]);
}

/// Python's modules are libraries under another extension. Windows' own are those the modules of the
/// real Terminal import.
#[test]
fn s10f8_the_terminal_s_python_modules_are_checked_too() {
    let f = Fixture::new("pyd");
    let module = "unpacked/python/DLLs/_msi.pyd";
    f.lay(
        module,
        "cabinet.dll msi.dll pdh.dll POWRPROF.dll PROPSYS.dll RPCRT4.dll WINMM.dll python312.dll",
    );
    f.stage(Backend::Hip).unwrap();

    f.lay(module, "nowhere.dll");
    says(&f.refusal(), &["nowhere.dll", "_msi.pyd"]);
}

/// No import shows it, so the import guard cannot: the engines would load the graphics driver's.
#[test]
fn s10f8_a_dist_without_amd_comgr_stops_the_package() {
    let f = Fixture::new("comgr");
    fs::remove_file(f.0.join("TheRock/10.2.0/windows/bin/amd_comgr.dll")).unwrap();
    says(&f.refusal(), &["amd_comgr"]);
}

#[test]
fn s10f8_a_cuda_tree_has_its_libraries_beside_the_engine() {
    let f = Fixture::new("cuda");
    f.stage(Backend::Cuda).unwrap();
    let names = f.names("cuda/engine");
    for file in ["strata.exe", "cublas64_13.dll", "cublaslt64_13.dll"] {
        assert!(names.contains(file), "no {file} in {names:?}");
    }
    assert!(f.tree().join("cuda/terminal/current/strata.py").is_file());
}

/// The Terminal's CPython carries its debug symbols: dead weight in a package.
#[test]
fn s10f9_no_debug_symbols_are_staged_from_any_folder() {
    let f = Fixture::new("pdb");
    for symbols in [
        "unpacked/python/python.pdb",
        "unpacked/python/DLLs/_msi.PDB",
        "TheRock/10.2.0/windows/bin/rocblas/library/shared.pdb",
    ] {
        f.lay(symbols, "");
    }
    for symbols in ["stage/strata.pdb", "shapes/q4_lite/engine/@/strata.pdb"] {
        f.lay_built(symbols, "");
    }
    let cuda = f.layout(Backend::Cuda).engine_out();
    f.lay(cuda.join("stage/strata.pdb"), "");
    for backend in [Backend::Hip, Backend::Cuda] {
        f.stage(backend).unwrap();
        let staged = files_under(&f.tree()).unwrap();
        let symbols: Vec<_> = staged
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdb")))
            .collect();
        assert!(symbols.is_empty(), "{backend:?} staged {symbols:?}");
        // The files beside them are staged as before.
        let root = f.tree().join(backend_name(backend));
        for kept in [
            "engine/strata.exe",
            "engine/BUILD.json",
            "terminal/current/python/python312.dll",
        ] {
            assert!(root.join(kept).is_file(), "{backend:?} has no {kept}");
        }
    }
}

// ── The required part and the installer's defines ───────────────────────

/// The Terminal's libraries bring their texts themselves, and licenses.rs does not know them all.
#[test]
fn s10f8_the_required_part_has_the_version_and_the_engines_licences() {
    let f = Fixture::new("core");
    for file in [
        "clone/LICENSE",
        "clone/tools/packaging/nemochonk/NOTICE-nemochonk.txt",
        "clone/tools/packaging/notices/strata-static-components.txt",
        "clone/engine/third_party/sfnx/LICENSE",
        "llama/LICENSE",
        "hip/hip/engine/amdhip64_7.dll",
        "hip/hip/terminal/current/python/DLLs/sqlite3.dll",
        "cuda/cuda/engine/msvcp140.dll",
    ] {
        f.lay(file, "text");
    }
    let sources = Sources {
        llama_cpp: f.0.join("llama"),
        ..Default::default()
    };
    let hip = (Backend::Hip, f.0.join("hip"));
    let cuda = (Backend::Cuda, f.0.join("cuda"));
    let (clone, core, alone) = (f.0.join("clone"), f.0.join("core"), f.0.join("alone"));
    stage_core(&core, "0.2.44+pai1", &[hip, cuda.clone()], &sources, &clone).unwrap();
    let version = fs::read_to_string(core.join("share/versions/strata")).unwrap();
    assert_eq!(version.trim(), "0.2.44+pai1");
    let readme = fs::read_to_string(core.join("share/licenses/README.txt")).unwrap();
    // The starter is in the MSI, not in a tree.
    says(
        &readme,
        &["amdhip64_7.dll", "msvcp140.dll", "NemoChonk", "pai_msi.dll"],
    );

    // NemoChonk is an engine of hip's.
    stage_core(&alone, "0.2.44+pai1", &[cuda], &sources, &clone).unwrap();
    let licences = alone.join("share/licenses");
    assert!(licences.join("LICENSE-strata.txt").is_file());
    assert!(!licences.join("NOTICE-nemochonk.txt").exists());
}

fn defines_of(trees: &[(Backend, PathBuf)]) -> Vec<(&'static str, String)> {
    let package = Package {
        tag: "v0.2.36.1",
        framework: "2.99.9",
        core: Path::new("core-tree"),
        trees,
        license_rtf: Path::new("page.rtf"),
        payload: 2049,
    };
    defines(&package, |script| format!("encoded:{script}")).unwrap()
}

/// Every variable the source reads and no other, for each package that can be made of it. The
/// starter's is the package phase's to give, which builds it.
#[test]
fn s10f8_the_installer_source_gets_every_variable_it_reads() {
    let wxs = fs::read_to_string(util::repo_root().join("installer/strata.wxs")).unwrap();
    let read: BTreeSet<&str> = wxs
        .split("$(var.")
        .skip(1)
        .map(|rest| rest.split(')').next().unwrap())
        .collect();
    let hip = (Backend::Hip, PathBuf::from("hip-tree"));
    let cuda = (Backend::Cuda, PathBuf::from("cuda-tree"));
    for (trees, without) in [
        (vec![hip.clone(), cuda.clone()], ""),
        (vec![hip], "CudaDir"),
        (vec![cuda], "HipDir"),
    ] {
        let given = defines_of(&trees);
        let given: BTreeSet<&str> = given
            .iter()
            .map(|(name, _)| *name)
            .chain(["StarterDll"])
            .collect();
        let wanted = read.iter().copied().filter(|name| *name != without);
        assert_eq!(given, wanted.collect(), "without {without:?}");
    }
}

#[test]
fn s10f8_the_installer_source_gets_strata_s_versions_trees_and_scripts() {
    let given = defines_of(&[(Backend::Hip, PathBuf::from("hip-tree"))]);
    let value = |name: &str| -> &str {
        let found = given.iter().find(|(n, _)| *n == name);
        &found.unwrap_or_else(|| panic!("no {name}")).1
    };
    for (name, wanted) in [
        ("Version", "0.2.3601"),
        ("PackageVersion", "0.2.36.1+pai1"),
        ("FrameworkMin", "2.99.9"),
        ("StagingDir", "core-tree"),
        ("HipDir", "hip-tree"),
        ("LicenseRtf", "page.rtf"),
        ("EstimatedSizeKb", "3"),
    ] {
        assert_eq!(value(name), wanted, "{name}");
    }
    for (name, script) in [
        ("StopInstancesCmd", "msi-strata-stop-instances.ps1"),
        ("StartInstancesCmd", "msi-strata-start-instances.ps1"),
        ("RemoveInstancesCmd", "msi-strata-remove-instances.ps1"),
        ("RestartManagerCmd", "msi-strata-restart-manager.ps1"),
    ] {
        let path = util::repo_root().join("installer").join(script);
        let text = fs::read_to_string(path).unwrap();
        assert!(value(name) == format!("encoded:{text}"), "{name}");
    }
    assert!(value("DeleteDataCmd").contains(r"private-ai\strata"));
}

// ── The finished package ────────────────────────────────────────────────

/// GitHub's limit for a release's file; a package of one backend is the way out.
#[test]
fn s10f8_an_msi_of_2_gib_is_refused() {
    const LIMIT: u64 = 2 << 30;
    check_size("strata.msi", LIMIT - 1).unwrap();
    let said = check_size("strata.msi", LIMIT).expect_err("2 GiB");
    says(&format!("{said:#}"), &["strata.msi", "2 GiB", "--backend"]);
}

/// The ten card families in one program are why one could grow so large.
#[test]
fn s10f8_a_program_windows_does_not_load_is_refused() {
    let small = (PathBuf::from("strata.exe"), 0x0800_0000);
    let large = (PathBuf::from("strata-hy4.exe"), 0x7700_0000);
    check_images(std::slice::from_ref(&small)).unwrap();
    let said = check_images(&[small, large]).expect_err("too large to load");
    says(&format!("{said:#}"), &["strata-hy4.exe"]);
}
