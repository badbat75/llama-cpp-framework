//! `build strata` as data (ARCHITECTURE.md section (12), "S10f: our MSI", points 3, 4 and 6, and
//! "S13"): the cmake builds of each backend, the programs they must leave, BUILD.json, and what is
//! read from the source and copied from it beside them. Nothing is run here, so the tests run on
//! every OS; `strata_build.rs` runs the builds: Windows's (`windows/build_strata.rs`) and Linux's
//! cuda ones. The flags are those of upstream's
//! scripts (`tools/packaging/build_{hip,cuda}_linux.sh`, `build_split_hip.sh`,
//! `terminal/tools/hip/build_windows.bat`): compare them at each Strata release.

use crate::common::elf;
use crate::common::llama::sccache_caches_nvcc;
use crate::common::llvm_openmp;
use crate::common::strata::{cuda_variant, offload_flags, StrataLayout, StrataSection};
use crate::common::strata_build::stage_products;
use crate::common::strata_package::backend_name;
use crate::common::util;
use crate::Backend;
use anyhow::{ensure, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The families of the split engines, upstream's list: they are written for no other.
const SPLIT_ARCHS: &str = "gfx1201;gfx1200;gfx11-generic";

/// The card counts the split engines are built for.
const SPLIT_CARDS: [u32; 3] = [2, 3, 4];

/// The model shapes that are engines of their own; hip's alone.
const SHAPES: [&str; 4] = ["hy4", "inkling2", "q4_lite", "nemochonk"];

/// What the builds of one backend are made from.
pub struct Inputs<'a> {
    /// The Strata clone.
    pub strata: &'a Path,
    pub layout: &'a StrataLayout,
    /// The configure keys, the ROCm dist among them.
    pub section: &'a StrataSection,
    /// The CUDA dist.
    pub cuda: &'a Path,
    /// The folder of LLVM's OpenMP runtime (`llvm_openmp::find`).
    pub openmp: &'a Path,
    /// The engine's version, in the shapes' folder names.
    pub version: &'a str,
    /// `sccache --version`'s first line, empty without one: whether it may wrap nvcc
    /// (`sccache_caches_nvcc`).
    pub sccache_version: &'a str,
}

/// A program a build leaves, and every place of the staged tree it is copied to.
pub struct Product {
    pub built: PathBuf,
    pub staged: Vec<PathBuf>,
}

/// One cmake build tree.
pub struct Step {
    pub tree: PathBuf,
    /// The arguments of `cmake` that configure it, `-S` and `-B` among them.
    pub configure: Vec<String>,
    /// The arguments of `cmake` that build it.
    pub build: Vec<String>,
    /// The environment both need beyond Visual Studio's and the dist's.
    pub env: Vec<(String, String)>,
    pub products: Vec<Product>,
}

impl Step {
    /// Refuses a build that left one of its programs out, or a split engine without the code of one
    /// of its families, by the program's name.
    pub fn check(&self) -> Result<()> {
        let families = self
            .configure
            .iter()
            .find_map(|arg| arg.strip_prefix("-DSTRATA_SPLIT_HIP_ARCHS="));
        for product in &self.products {
            let program = product.built.display();
            ensure!(product.built.is_file(), "the build left no {program}");
            let Some(families) = families else { continue };
            let bytes = std::fs::read(&product.built)?;
            let text = String::from_utf8_lossy(&bytes);
            for family in families.split(';') {
                // The name clang's offload bundle gives a family's code.
                ensure!(
                    text.contains(&format!("amdhsa--{family}")),
                    "{program} has no code for {family}"
                );
            }
        }
        Ok(())
    }
}

/// `path` as cmake writes paths: in its flags a backslash is an escape.
fn slashed(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

/// The folder of a shape's engine (`<version>-windows-x86_64-hip`, package_engine.py's name for it).
fn shape_dir(inputs: &Inputs, shape: &str) -> PathBuf {
    inputs
        .layout
        .shape_engine(shape)
        .join(format!("{}-windows-x86_64-hip", inputs.version))
}

/// The engine folders of `backend` and the shape of each, `None` for the main engine.
pub fn engine_dirs(inputs: &Inputs, backend: Backend) -> Vec<(Option<&'static str>, PathBuf)> {
    let mut dirs = vec![(None, inputs.layout.stage())];
    if backend == Backend::Hip {
        dirs.extend(SHAPES.map(|shape| (Some(shape), shape_dir(inputs, shape))));
    }
    dirs
}

/// A step of the source folder `source` in the tree `engine/<tree>`: the Release build of `targets`,
/// which leaves `products` (the path in the tree, the places it is staged to).
fn step(
    inputs: &Inputs,
    source: &str,
    tree: &str,
    defines: Vec<String>,
    targets: &[&str],
    products: Vec<(&str, Vec<PathBuf>)>,
) -> Step {
    let tree = inputs.layout.engine_out().join(tree);
    let at = tree.display().to_string();
    let mut configure: Vec<String> = vec![
        "-G".into(),
        "Ninja".into(),
        "-S".into(),
        inputs.strata.join(source).display().to_string(),
        "-B".into(),
        at.clone(),
        "-DCMAKE_BUILD_TYPE=Release".into(),
    ];
    configure.extend(defines);
    let mut build: Vec<String> = vec![
        "--build".into(),
        at,
        "-j".into(),
        inputs.section.build_jobs.to_string(),
        "--target".into(),
    ];
    build.extend(targets.iter().map(|t| t.to_string()));
    let products = products
        .into_iter()
        .map(|(built, staged)| Product {
            built: tree.join(built),
            staged,
        })
        .collect();
    Step {
        tree,
        configure,
        build,
        env: Vec::new(),
        products,
    }
}

fn defines(of: &[&str]) -> Vec<String> {
    of.iter().map(|d| format!("-D{d}")).collect()
}

/// The builds of `backend`, in order.
pub fn steps(inputs: &Inputs, backend: Backend) -> Vec<Step> {
    match backend {
        Backend::Hip => hip_steps(inputs),
        Backend::Cuda => cuda_steps(inputs),
    }
}

const ENGINE: &str = "engine";
const READER: &str = "terminal/tools/vision";

fn hip_steps(inputs: &Inputs) -> Vec<Step> {
    let section = inputs.section;
    let archs = &section.gpu_targets;
    let rocm = slashed(Path::new(&section.hip_path));
    let llvm = format!("{rocm}/lib/llvm");
    let flags = format!("--rocm-path={rocm} --rocm-device-lib-path={llvm}/amdgcn/bitcode");
    let toolchain = [
        format!("-DCMAKE_C_COMPILER={llvm}/bin/clang.exe"),
        format!("-DCMAKE_CXX_COMPILER={llvm}/bin/clang++.exe"),
        format!("-DCMAKE_HIP_COMPILER={llvm}/bin/clang++.exe"),
        format!("-DCMAKE_HIP_COMPILER_ROCM_ROOT={rocm}"),
        format!("-DCMAKE_PREFIX_PATH={rocm}"),
        format!("-DCMAKE_HIP_FLAGS={flags}"),
    ];
    let offload = util::repo_root().join("xtask/strata/hip-offload.cmake");
    let offload = offload_flags(section.offload_jobs, Path::new(&slashed(&offload)));
    // Every engine takes these; the readers have no use for the last two.
    let shared = || {
        let extra = section.cmake_extra.split_whitespace();
        let own = extra.chain(offload.split_whitespace()).map(String::from);
        toolchain.iter().cloned().chain(own).collect::<Vec<_>>()
    };
    let engine = |archs: &str, more: Vec<String>| {
        let mut all = shared();
        all.extend(defines(&[
            "STRATA_ENABLE_HIP=ON",
            "STRATA_ENABLE_CUDA=OFF",
            "STRATA_BUILD_TESTS=OFF",
            "STRATA_NATIVE_EXPERTS=ON",
            "STRATA_PORTABLE=ON",
            &format!("CMAKE_HIP_ARCHITECTURES={archs}"),
        ]));
        all.extend(more);
        all
    };
    let stage = inputs.layout.stage();
    let shape = |name: &str, program: &str| vec![shape_dir(inputs, name).join(program)];
    // The render looks for both readers beside q4_lite's engine too.
    let reader = |program: &str| {
        let mut places = vec![stage.join(program)];
        places.extend(shape("q4_lite", program));
        places
    };

    let mut main = engine(archs, defines(&["STRATA_BUILD_HY4=ON"]));
    // The main tree makes inkling2 too, the one program with OpenMP.
    main.push(llvm_openmp::cmake_arg(inputs.openmp));

    let cards = SPLIT_CARDS.map(|n| n.to_string()).join(";");
    let split_targets = SPLIT_CARDS.map(|n| format!("strata-split-{n}"));
    let split_built = SPLIT_CARDS.map(|n| format!("src/split/strata-split-{n}.exe"));
    let split_products = SPLIT_CARDS
        .iter()
        .zip(&split_built)
        .map(|(n, built)| {
            let staged = stage.join(format!("strata-split-{n}-amd.exe"));
            (built.as_str(), vec![staged])
        })
        .collect();
    // As upstream builds them: the rest of the tree is for gfx1201, the split for its own list.
    let split = engine(
        "gfx1201",
        defines(&[
            "STRATA_BUILD_SPLIT=ON",
            &format!("STRATA_SPLIT_CARDS={cards}"),
            &format!("STRATA_SPLIT_HIP_ARCHS={SPLIT_ARCHS}"),
        ]),
    );

    let mut nemochonk = shared();
    nemochonk.push(format!("-DNC_HIP_ARCH={archs}"));

    let mut vision_hip = toolchain.to_vec();
    vision_hip.extend(defines(&[
        &format!("CMAKE_CXX_FLAGS={flags}"),
        "STRATA_PORTABLE=ON",
        "STRATA_VISION_HIP=ON",
        &format!("STRATA_VISION_HIP_ARCHS={archs}"),
    ]));

    vec![
        step(
            inputs,
            ENGINE,
            "b",
            main,
            &["strata", "strata-device", "strata-hy4", "strata-inkling"],
            vec![
                ("strata.exe", vec![stage.join("strata.exe")]),
                ("strata-device.exe", vec![stage.join("strata-device.exe")]),
                ("strata-hy4.exe", shape("hy4", "strata-hy4.exe")),
                (
                    "src/inkling2/strata-inkling.exe",
                    shape("inkling2", "strata-inkling.exe"),
                ),
            ],
        ),
        step(
            inputs,
            ENGINE,
            "split",
            split,
            &split_targets.each_ref().map(String::as_str),
            split_products,
        ),
        step(
            inputs,
            ENGINE,
            "q4_lite",
            engine(archs, defines(&["STRATA_GEOMETRY=q4_lite"])),
            &["strata"],
            vec![("strata.exe", shape("q4_lite", "strata.exe"))],
        ),
        step(
            inputs,
            "engine/src/nemochonk/hip",
            "nemochonk",
            nemochonk,
            // Its output is called strata-nemochonk.
            &["ncx"],
            vec![(
                "strata-nemochonk.exe",
                shape("nemochonk", "strata-nemochonk.exe"),
            )],
        ),
        step(
            inputs,
            READER,
            "bv",
            defines(&[
                "CMAKE_C_COMPILER=cl",
                "CMAKE_CXX_COMPILER=cl",
                "STRATA_PORTABLE=ON",
                "STRATA_VISION_CUDA=OFF",
            ]),
            &["strata-vision"],
            vec![("bin/strata-vision.exe", reader("strata-vision.exe"))],
        ),
        step(
            inputs,
            READER,
            "bh",
            vision_hip,
            &["strata-vision"],
            vec![("bin/strata-vision-hip.exe", reader("strata-vision-hip.exe"))],
        ),
    ]
}

/// The families as machine code, and the last one also as PTX, for the cards after it.
fn cuda_architectures(archs: &str) -> String {
    let archs: Vec<&str> = archs.split(';').filter(|a| !a.is_empty()).collect();
    let mut all: Vec<String> = archs.iter().map(|a| format!("{a}-real")).collect();
    all.extend(archs.last().map(|a| format!("{a}-virtual")));
    all.join(";")
}

/// The sccache the engines' cmake arguments name as their C++ launcher.
pub fn recorded_sccache(cmake_extra: &str) -> Option<&str> {
    cmake_extra
        .split_whitespace()
        .find_map(|arg| arg.strip_prefix("-DCMAKE_CXX_COMPILER_LAUNCHER="))
        .filter(|path| path.contains("sccache"))
}

/// What differs between the OSes in the two CUDA trees.
struct Toolchain {
    /// The programs' suffix.
    suffix: &'static str,
    /// The compilers, for both trees.
    compilers: Vec<String>,
    /// What the engine's tree alone takes.
    engine: Vec<String>,
    /// The environment of both.
    env: Vec<(String, String)>,
}

fn cuda_steps(inputs: &Inputs) -> Vec<Step> {
    let cuda = slashed(inputs.cuda);
    // CUDA 13.5's headers refuse cl's traditional preprocessor. Not CMAKE_CUDA_FLAGS, which would
    // replace cmake's own flags for cl. Two families of a file at a time: the heaviest files take
    // minutes for each, alone at the end of the build.
    let flags = "-Xcompiler=/Zc:preprocessor --threads 2";
    cuda_trees(
        inputs,
        Toolchain {
            suffix: ".exe",
            compilers: defines(&[
                "CMAKE_C_COMPILER=cl",
                "CMAKE_CXX_COMPILER=cl",
                &format!("CMAKE_CUDA_COMPILER={cuda}/bin/nvcc.exe"),
                &format!("CUDAToolkit_ROOT={cuda}"),
            ]),
            // cl's debug information in the objects (/Z7) and not in one PDB for all of them (/Zi),
            // which parallel compiles through sccache cannot open (C1041), /FS or not.
            engine: defines(&["STRATA_KEEP_SYMBOLS=ON"]),
            env: vec![("CUDAFLAGS".into(), flags.into())],
        },
    )
}

/// The two cmake builds of Linux's engine; hip's are still upstream's scripts'.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn linux_steps(inputs: &Inputs, backend: Backend) -> Vec<Step> {
    match backend {
        Backend::Hip => Vec::new(),
        Backend::Cuda => {
            let mut engine = defines(&["STRATA_Q6K_EXPERTS=ON"]);
            if inputs.section.lto {
                engine.extend(defines(&["CMAKE_INTERPROCEDURAL_OPTIMIZATION=ON"]));
            }
            let nvcc = format!("{}/bin/nvcc", slashed(inputs.cuda));
            cuda_trees(
                inputs,
                Toolchain {
                    suffix: "",
                    compilers: Vec::new(),
                    engine,
                    env: vec![("CUDACXX".into(), nvcc)],
                },
            )
        }
    }
}

fn cuda_trees(inputs: &Inputs, os: Toolchain) -> Vec<Step> {
    let section = inputs.section;
    let mut toolchain = os.compilers;
    toolchain.extend(defines(&[
        &format!(
            "CMAKE_CUDA_ARCHITECTURES={}",
            cuda_architectures(&section.cuda_archs)
        ),
        "STRATA_PORTABLE=ON",
    ]));
    // Decided here and not by configure: whether sccache may wrap nvcc is its version's matter. A
    // launcher named by hand stays the only one.
    if let Some(sccache) = recorded_sccache(&section.cmake_extra) {
        if sccache_caches_nvcc(inputs.sccache_version)
            && !section.cmake_extra.contains("CMAKE_CUDA_COMPILER_LAUNCHER")
        {
            toolchain.push(format!("-DCMAKE_CUDA_COMPILER_LAUNCHER={sccache}"));
        }
    }
    let mut engine = toolchain.clone();
    engine.extend(section.cmake_extra.split_whitespace().map(String::from));
    // The families of cuda12 start below the oldest one the engine takes unasked.
    let sm60 = match section.cuda_variant.as_str() {
        "cuda12" => "ON",
        _ => "OFF",
    };
    engine.extend(defines(&[
        "STRATA_ENABLE_CUDA=ON",
        "STRATA_BUILD_TESTS=OFF",
        "STRATA_NATIVE_EXPERTS=ON",
        "STRATA_BUILD_HY4_FLASH=ON",
    ]));
    engine.extend(os.engine);
    engine.extend(defines(&[&format!("STRATA_EXPERIMENTAL_SM60={sm60}")]));
    let mut reader = toolchain;
    reader.extend(defines(&["STRATA_VISION_CUDA=ON"]));

    let stage = inputs.layout.stage();
    let program = format!("strata{}", os.suffix);
    let vision = format!("strata-vision{}", os.suffix);
    let mut steps = vec![
        step(
            inputs,
            ENGINE,
            "b",
            engine,
            &["strata"],
            vec![(&program, vec![stage.join(&program)])],
        ),
        step(
            inputs,
            READER,
            "bv",
            reader,
            &["strata-vision"],
            vec![(&format!("bin/{vision}"), vec![stage.join(&vision)])],
        ),
    ];
    for step in &mut steps {
        step.env = os.env.clone();
    }
    steps
}

/// Refuses a CUDA dist of another variant than the one configure recorded with its families.
pub fn check_cuda_dist(section: &StrataSection, toolkit_version: &str) -> Result<()> {
    let recorded = section.cuda_variant.as_str();
    ensure!(
        cuda_variant(toolkit_version).is_some_and(|(found, _)| found == recorded),
        "the CUDA dist found is {toolkit_version}, and the Strata build is configured for \
         {recorded:?}: run cargo run -p xtask -- configure again"
    );
    if recorded == "cuda12" {
        // Pascal's families, what cuda12 is built for.
        for arch in ["60", "61", "70"] {
            ensure!(
                section.cuda_archs.split(';').any(|a| a == arch),
                "the cuda12 build lacks the Pascal family {arch} in {:?}: run cargo run -p xtask \
                 -- configure again",
                section.cuda_archs
            );
        }
    }
    Ok(())
}

/// Refuses an engine whose `--geometry` said another name than `want`.
pub fn check_geometry(want: &str, said: &str) -> Result<()> {
    let said = said.trim();
    ensure!(
        said == want,
        "the engine built for the geometry {want} says it is {said:?}"
    );
    Ok(())
}

/// Starts the sccache recorded in `StrataCmakeExtra` with `start`; `None` when none is recorded. The
/// recorded launchers are on the command lines, so one that does not start stops the build.
pub fn start_sccache<D>(
    cmake_extra: &str,
    start: impl FnOnce(&Path) -> Result<D>,
) -> Result<Option<D>> {
    recorded_sccache(cmake_extra)
        .map(|sccache| {
            start(Path::new(sccache))
                .with_context(|| format!("{sccache}, recorded in StrataCmakeExtra, does not start"))
        })
        .transpose()
}

/// What BUILD.json says of an engine folder.
pub struct BuildFacts<'a> {
    /// The model shape of the folder, `None` for the backend's main engine.
    pub shape: Option<&'a str>,
    pub version: &'a str,
    pub commit: &'a str,
    /// The `;`-separated families.
    pub archs: &'a str,
    /// hip's alone.
    pub hipblaslt: Option<u32>,
    /// [`kqp_fix`]'s answer.
    pub kqp_fix: Option<u32>,
}

/// BUILD.json of an engine folder.
pub fn build_json(backend: Backend, facts: &BuildFacts) -> serde_json::Value {
    let archs: Vec<&str> = facts.archs.split(';').filter(|a| !a.is_empty()).collect();
    let mut json = serde_json::json!({
        "version": facts.version,
        "source": format!("xtask build strata {}", facts.commit),
        "backend": backend_name(backend),
        "archs": archs,
    });
    // A shape names no folder: the render then takes the main engine's.
    if backend == Backend::Hip && facts.shape.is_none() {
        json["lib_dirs"] = serde_json::json!(["rocm/bin"]);
    }
    // The last family is there as PTX too; without the mark Strata's Control refuses the cards after
    // it.
    if backend == Backend::Cuda {
        json["ptx"] = true.into();
    }
    if let Some(version) = facts.hipblaslt {
        json["hipblaslt_version"] = version.into();
    }
    if let Some(level) = facts.kqp_fix {
        json["kqp_fix"] = level.into();
    }
    json
}

/// The hipBLASLt version of a dist as one number (1.5.0 is 100500), from the text of its
/// `include/hipblaslt/hipblaslt-version.h`.
pub fn hipblaslt_version(header: &str) -> Option<u32> {
    let part = |name: &str| -> Option<u32> {
        header.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next() == Some("#define") && words.next() == Some(name))
                .then(|| words.next()?.parse().ok())?
        })
    };
    let major = part("HIPBLASLT_VERSION_MAJOR")?;
    let minor = part("HIPBLASLT_VERSION_MINOR")?;
    Some(major * 100_000 + minor * 100 + part("HIPBLASLT_VERSION_PATCH")?)
}

/// The arguments of Python that make the Terminal's zip in `out`.
pub fn terminal_args(strata: &Path, out: &Path, cache: &Path, commit: &str) -> Vec<String> {
    let path = |p: &Path| p.display().to_string();
    vec![
        path(&strata.join("tools/packaging/package_terminal.py")),
        "--out".into(),
        path(out),
        "--target".into(),
        "windows-x86_64".into(),
        "--commit".into(),
        commit.into(),
        "--cache".into(),
        path(cache),
    ]
}

/// The level of the KQP fixes the source at `strata` carries for cuda and hip, `None` without one.
pub fn kqp_fix(strata: &Path) -> Option<u32> {
    let header = strata.join("engine/include/strata/core/mtp.hpp");
    let text = std::fs::read(header).ok()?;
    let text = String::from_utf8_lossy(&text)
        .replace('=', " = ")
        .replace(';', " ; ");
    let words: Vec<&str> = text.split_whitespace().collect();
    // Arrays of 9 overflow past a window of 8 rows; upstream's fix makes them 65 wide.
    words.windows(6).find_map(|w| match w {
        ["constexpr", "int", "kMtpGraphT", "=", wide, ";"] => {
            (wide.parse::<u32>().ok()? >= 65).then_some(1)
        }
        _ => None,
    })
}

/// Copies the source's hipBLASLt tuning tables for the `;`-separated `archs` and this `version`
/// into `<dir>/tuning`. Returns the families without a table, which keep plain hipBLAS.
pub fn stage_tuning(strata: &Path, dir: &Path, archs: &str, version: u32) -> Result<Vec<String>> {
    let tables = strata.join("terminal/tools/hip");
    let mut missing = Vec::new();
    for arch in archs.split(';') {
        let name = format!("{arch}-hipblaslt-{version}.txt");
        let table = tables.join(&name);
        if !table.is_file() {
            missing.push(arch.to_string());
            continue;
        }
        let text = std::fs::read(&table).with_context(|| format!("reading {}", table.display()))?;
        let named = ["V1", "V2"].map(|v| format!("STRATA_HIPBLASLT_TUNING_{v} {arch} {version}"));
        // The engine refuses such a table at every start.
        ensure!(
            String::from_utf8_lossy(&text)
                .lines()
                .take(2)
                .any(|line| named.iter().any(|n| n == line.trim())),
            "{}: its header does not name {arch} and hipBLASLt {version}",
            table.display()
        );
        let staged = dir.join("tuning");
        std::fs::create_dir_all(&staged)
            .and_then(|()| std::fs::copy(&table, staged.join(&name)))
            .with_context(|| format!("copying {} to {}", table.display(), staged.display()))?;
    }
    Ok(missing)
}

/// `readelf <option> <file>`, in the language the checks read.
fn readelf(option: &str, file: &Path) -> Command {
    let mut c = Command::new("readelf");
    c.env("LC_ALL", "C").arg(option).arg(file);
    c
}

/// What follows the compile on Linux, for CUDA: the programs, the dist's libraries they need and
/// BUILD.json in a fresh stage, which is the engine folder. `run` runs one tool and returns its
/// stdout.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn stage_linux_cuda(
    inputs: &Inputs,
    steps: &[Step],
    commit: &str,
    cuda_version: &str,
    run: &mut dyn FnMut(&mut Command) -> Result<String>,
) -> Result<()> {
    let stage = inputs.layout.stage();
    util::remove_all(&stage)?;
    stage_products(steps)?;

    let mut programs = Vec::new();
    for place in steps
        .iter()
        .flat_map(|s| &s.products)
        .flat_map(|p| &p.staged)
    {
        let name = place
            .file_name()
            .with_context(|| format!("no program name in {}", place.display()))?
            .to_string_lossy()
            .into_owned();
        programs.push((name, run(&mut readelf("-dW", place))?));
    }
    let needing: Vec<(&str, &str)> = programs
        .iter()
        .map(|(name, dynamic)| (name.as_str(), dynamic.as_str()))
        .collect();
    let major = cuda_version.split('.').next().unwrap_or_default();
    let opened = format!("libcublasLt.so.{major}");
    let folder = inputs.cuda.join("lib");
    let libraries = elf::closure(&needing, &[&opened], &mut |name| {
        let path = folder.join(name);
        if !path.is_file() {
            return Ok(None);
        }
        let dynamic = run(&mut readelf("-dW", &path))?;
        Ok(Some(elf::Library { path, dynamic }))
    })?;
    for (name, path) in &libraries {
        fs::copy(path, stage.join(name)).with_context(|| format!("copying {}", path.display()))?;
    }

    let staged = programs.iter().map(|(name, _)| name);
    for name in staged.chain(libraries.keys()) {
        let file = stage.join(name);
        // `$ORIGIN` goes to patchelf literally, no shell.
        let mut patchelf = Command::new("patchelf");
        patchelf.args(["--set-rpath", "$ORIGIN"]).arg(&file);
        run(&mut patchelf)?;
        elf::check_runpath(name, &run(&mut readelf("-dW", &file))?)?;
        elf::check_stack(name, &run(&mut readelf("-lW", &file))?)?;
    }

    // The keys of upstream's build_cuda_linux.sh, and `ptx` (see `build_json`).
    let toolkit: Vec<&str> = cuda_version.split('.').take(2).collect();
    let mut json = serde_json::json!({
        "version": inputs.version,
        "source": format!("xtask build strata {commit}"),
        "archs": inputs.section.cuda_archs,
        "cuda": toolkit.join("."),
        "portable": true,
        "vision_archs": inputs.section.cuda_archs,
        "ptx": true,
    });
    if let Some(level) = kqp_fix(inputs.strata) {
        json["kqp_fix"] = level.into();
    }
    let path = stage.join("BUILD.json");
    fs::write(&path, format!("{json:#}\n")).with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
#[path = "strata_steps_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "strata_linux_tests.rs"]
mod linux_tests;
