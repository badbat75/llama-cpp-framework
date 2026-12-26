//! Strata, the second engine (ARCHITECTURE.md "Strata as the second engine", slice S2): the pure
//! parts of its configure and build on Linux, ported from strata-framework's 01-configure.sh,
//! 02-build.sh and common.sh. The processes run in `strata_build.rs` and `linux/build_strata.rs`.

use crate::common::dists::dist_version;
use crate::common::util;
use crate::Backend;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Strata's repository (strata-framework's installer/dist-sources.sh, STRATA_REPO).
pub const STRATA_REPO: &str = "https://github.com/Niko1221/Strata.git";

/// llama.cpp's repository, where Strata's pinned commit lives (LLAMA_CPP_REPO).
pub const LLAMA_CPP_REPO: &str = "https://github.com/ggml-org/llama.cpp.git";

/// The archs of the hip engine when nothing narrows them (01-configure.sh ALL_HIP_ARCHS).
pub const HIP_ARCHS: &str =
    "gfx1030;gfx1031;gfx1100;gfx1101;gfx1102;gfx1103;gfx1150;gfx1151;gfx1200;gfx1201";

/// The newest stable Strata release tag of a tag list (02-build.sh): `v` and three or four numbers,
/// compared as versions. Pre-releases, nightlies and other names are not release tags.
pub fn newest_release_tag(tags: &[&str]) -> Option<String> {
    tags.iter()
        .filter_map(|t| release_version(t).map(|v| (v, *t)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, t)| t.to_string())
}

/// The numbers of a release tag, `vX.Y.Z` or `vX.Y.Z.W`; None for any other name.
fn release_version(tag: &str) -> Option<Vec<u64>> {
    let parts: Vec<&str> = tag.strip_prefix('v')?.split('.').collect();
    if !(3..=4).contains(&parts.len()) {
        return None;
    }
    parts
        .iter()
        .map(|p| {
            (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
                .then(|| p.parse().ok())
                .flatten()
        })
        .collect()
}

/// The llama.cpp commit Strata's terminal/setup.py pins (`LLAMA_CPP_COMMIT = "<40 hex>"`, the first
/// such line, anchored at the start of the line as 02-build.sh's sed is).
pub fn llama_commit_pin(setup_py: &str) -> Option<String> {
    setup_py.lines().find_map(|line| {
        let rest = line
            .strip_prefix("LLAMA_CPP_COMMIT")?
            .trim_start()
            .strip_prefix('=')?
            .trim_start()
            .strip_prefix('"')?;
        let hex = rest.get(..40)?;
        let hex_ok = hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        (hex_ok && rest.as_bytes().get(40) == Some(&b'"')).then(|| hex.to_string())
    })
}

/// The engine's project version (engine/CMakeLists.txt, `project(strata VERSION X.Y.Z ...)`, leading
/// blanks allowed), the first such line.
pub fn engine_version(cmake_lists: &str) -> Option<String> {
    cmake_lists.lines().find_map(|line| {
        let rest = line.trim_start().strip_prefix("project(strata VERSION ")?;
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
        let version = &rest[..end];
        (!version.is_empty() && rest[end..].starts_with(' ')).then(|| version.to_string())
    })
}

/// The HIP variant name of a `;`-separated arch list (02-build.sh's case).
pub fn hip_variant(gpu_targets: &str) -> &'static str {
    match gpu_targets {
        "gfx1200" | "gfx1201" | "gfx1200;gfx1201" => "rx9070",
        "gfx1100" | "gfx1101" | "gfx1102" => "rx7900",
        HIP_ARCHS => "all",
        _ => "local",
    }
}

/// The CUDA variant and its archs for a toolkit's version (01-configure.sh): 13.x is cuda13,
/// 12.x is cuda12, anything else has no variant.
pub fn cuda_variant(toolkit_version: &str) -> Option<(&'static str, &'static str)> {
    if toolkit_version.starts_with("13.") {
        Some(("cuda13", "75;86;89;120"))
    } else if toolkit_version.starts_with("12.") {
        Some(("cuda12", "60;61;70;75;80;86;89"))
    } else {
        None
    }
}

/// The engine's extra cmake arguments (01-configure.sh): an old value, even an empty one, is kept;
/// else, with sccache found, its launcher for C, CXX and HIP; else nothing.
pub fn cmake_extra(sccache: Option<&Path>, old: Option<&str>) -> String {
    match (old, sccache) {
        (Some(old), _) => old.to_string(),
        (None, Some(sc)) => {
            let sc = sc.display();
            format!(
                "-DCMAKE_C_COMPILER_LAUNCHER={sc} -DCMAKE_CXX_COMPILER_LAUNCHER={sc} -DCMAKE_HIP_COMPILER_LAUNCHER={sc}"
            )
        }
        (None, None) => String::new(),
    }
}

/// Default parallel build jobs: 3/4 of the logical cores, and never all of them (common.sh).
pub fn default_jobs(cores: u32) -> u32 {
    (cores * 3 / 4).min(cores.saturating_sub(1)).max(1)
}

/// The `[strata]` part of config-build.toml: the configure keys of strata-framework's config-build.sh.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StrataSection {
    pub hip_path: String,
    pub cuda_path: String,
    pub gpu_targets: String,
    pub cuda_variant: String,
    pub cuda_archs: String,
    pub build_jobs: u32,
    pub lto: bool,
    pub offload_jobs: u32,
    pub cmake_extra: String,
}

/// The first configure key the build of one backend needs and `section` leaves empty (02-build.sh
/// dies on one): the hip build needs `gpu_targets`, the cuda build `cuda_variant` and `cuda_archs`.
pub fn missing_key(section: &StrataSection, backend: Backend) -> Option<&'static str> {
    let keys: &[(&'static str, &str)] = match backend {
        Backend::Hip => &[("gpu_targets", &section.gpu_targets)],
        Backend::Cuda => &[
            ("cuda_variant", &section.cuda_variant),
            ("cuda_archs", &section.cuda_archs),
        ],
    };
    keys.iter().find(|(_, v)| v.is_empty()).map(|(key, _)| *key)
}

/// Refuses a section with a [`missing_key`], by the key's name in config-build.toml.
#[cfg(any(target_os = "linux", test))]
pub fn check_section(section: &StrataSection, backend: Backend) -> anyhow::Result<()> {
    if let Some(key) = missing_key(section, backend) {
        bail!("the [strata] part sets no {key}: a {backend:?} build needs it");
    }
    Ok(())
}

/// build.status says the engine reached STAGE-DONE: a line that starts with the marker (02-build.sh's grep).
pub fn stage_done(status_text: &str) -> bool {
    status_text.lines().any(|l| l.starts_with("STAGE-DONE"))
}

/// The engine gate of 02-build.sh: the decision is STAGE-DONE alone; the exit code is recorded for the
/// message and does not decide it.
pub fn engine_ok(exit_ok: bool, status_text: &str) -> bool {
    let _ = exit_ok;
    stage_done(status_text)
}

/// The folders the q4_lite step creates before its package (02-build.sh's mkdir -p of the shape's engine folder).
pub fn q4_lite_package_dirs(layout: &StrataLayout) -> Vec<PathBuf> {
    vec![layout.shape_engine("q4_lite")]
}

/// The `[strata]` table as config-build.toml writes it.
#[derive(Serialize)]
struct Table<'a> {
    strata: &'a StrataSection,
}

/// The `[strata]` table of config-build.toml, as TOML text.
pub fn section_toml(section: &StrataSection) -> Result<String> {
    Ok(toml::to_string(&Table { strata: section })?)
}

/// A fresh configure's section with the hand edits of the old one carried over (01-configure.sh
/// sources the old config): the knobs set by hand (gpu_targets, build_jobs, lto, offload_jobs,
/// cmake_extra) come from `old`; the paths and the variant come from `fresh`.
pub fn keep_hand_edits(fresh: StrataSection, old: Option<StrataSection>) -> StrataSection {
    match old {
        None => fresh,
        Some(old) => StrataSection {
            gpu_targets: if old.gpu_targets.is_empty() {
                fresh.gpu_targets
            } else {
                old.gpu_targets
            },
            build_jobs: old.build_jobs,
            lto: old.lto,
            offload_jobs: old.offload_jobs,
            cmake_extra: old.cmake_extra,
            ..fresh
        },
    }
}

/// Where one backend's Strata build keeps its files under the build root (02-build.sh, common.sh).
#[derive(Debug, Clone, PartialEq)]
pub struct StrataLayout {
    /// The Strata clone (`git clone` of strata-framework).
    pub clone: PathBuf,
    /// The llama.cpp checkout at Strata's pin.
    pub llama_clone: PathBuf,
    /// `<build root>/strata/<backend>/`.
    pub backend_root: PathBuf,
}

/// The layout of one backend under the framework's build root.
pub fn layout(build_root: &Path, backend: Backend) -> StrataLayout {
    let strata = build_root.join("strata");
    let name = match backend {
        Backend::Hip => "hip",
        Backend::Cuda => "cuda",
    };
    StrataLayout {
        clone: strata.join("source"),
        llama_clone: strata.join("llama.cpp"),
        backend_root: strata.join(name),
    }
}

impl StrataLayout {
    /// `<backend>/engine`: the engine's build folders (stage, shapes, b, split, q4_lite, nemochonk).
    pub fn engine_out(&self) -> PathBuf {
        self.backend_root.join("engine")
    }
    /// `engine/stage`: the engine's staged binaries and libraries.
    pub fn stage(&self) -> PathBuf {
        self.engine_out().join("stage")
    }
    /// `engine/shapes`: one folder per shape engine, each with its `engine/<package>/`.
    pub fn shapes(&self) -> PathBuf {
        self.engine_out().join("shapes")
    }
    /// `shapes/<shape>/engine`: the package of one shape engine.
    pub fn shape_engine(&self, shape: &str) -> PathBuf {
        self.shapes().join(shape).join("engine")
    }
    /// `engine/shape-src/<shape>`: the program and the libraries it loads, before its package.
    pub fn shape_src(&self, shape: &str) -> PathBuf {
        self.engine_out().join("shape-src").join(shape)
    }
    /// The program a shape's build leaves in the engine's build folder (`b`).
    pub fn shape_exe(&self, shape: &str) -> PathBuf {
        let b = self.engine_out().join("b");
        match shape {
            "inkling2" => b.join("src/inkling2/strata-inkling"),
            _ => b.join(format!("strata-{shape}")),
        }
    }
    /// `engine/q4_lite`: the q4_lite shape's own build.
    pub fn q4_lite_out(&self) -> PathBuf {
        self.engine_out().join("q4_lite")
    }
    /// `engine/split`: the split engines' build (build_split_hip.sh).
    pub fn split_out(&self) -> PathBuf {
        self.engine_out().join("split")
    }
    /// `engine/nemochonk`: the NemoChonk pack runtime's build folder (its CMake tree is `b/`).
    pub fn nemochonk_out(&self) -> PathBuf {
        self.engine_out().join("nemochonk")
    }
    /// `engine/pkg`: the CUDA engine's package.
    pub fn cuda_pkg(&self) -> PathBuf {
        self.engine_out().join("pkg")
    }
    /// `<backend>/kpack`: the RCCL kpack archives (hip).
    pub fn kpack(&self) -> PathBuf {
        self.backend_root.join("kpack")
    }
    /// `<backend>/terminal`: the Terminal archive.
    pub fn terminal(&self) -> PathBuf {
        self.backend_root.join("terminal")
    }
    /// `<backend>/build-info.sh`: what the last build of the backend is.
    pub fn build_info(&self) -> PathBuf {
        self.backend_root.join("build-info.sh")
    }
}

/// The folder collect_libs.py writes its scratch copy into, beside the stage (stage_rccl).
pub fn rccl_collect_scratch(stage: &Path) -> PathBuf {
    stage.parent().unwrap_or(stage).join("rccl-collect")
}

/// The five licence texts stage_rccl copies into `<stage>/licenses/`: (name in the stage, source).
/// A source under `installer/licenses/` is relative to the repo root; any other is relative to the
/// dist root.
pub fn rccl_licences() -> Vec<(&'static str, &'static str)> {
    vec![
        ("rocm-rccl.txt", "share/doc/rccl/LICENSE.txt"),
        ("amd-smi.txt", "share/doc/amd-smi-lib/LICENSE.txt"),
        ("rocm-core.txt", "share/doc/rocm-core/LICENSE.md"),
        ("libnl.txt", "installer/licenses/libnl.txt"),
        ("libmnl.txt", "installer/licenses/libmnl.txt"),
    ]
}

/// The kpack archive names of a `;`-separated arch list (`rccl_lib_<arch>.kpack`), in order.
pub fn rccl_kpack_names(archs: &str) -> Vec<String> {
    archs
        .split(';')
        .filter(|a| !a.is_empty())
        .map(|a| format!("rccl_lib_{a}.kpack"))
        .collect()
}

/// The collected libraries the stage lacks, in the collected order (stage_rccl copies and patches
/// only these).
pub fn rccl_libs_to_copy(collected: &[&str], stage: &[&str]) -> Vec<String> {
    collected
        .iter()
        .filter(|name| !stage.contains(name))
        .map(|name| name.to_string())
        .collect()
}

/// The inputs every engine build of one backend shares.
pub struct EngineBuild<'a> {
    pub strata: &'a Path,
    pub llama: &'a Path,
    pub layout: &'a StrataLayout,
    pub hip: &'a Path,
    pub archs: &'a str,
    pub version: &'a str,
    pub commit: &'a str,
    pub jobs: u32,
    /// The engine's cmake arguments, as the caller composed them.
    pub extra: &'a str,
}

/// build_hip_linux.sh for the engine (`NO_PACKAGE=1`, `SPLIT_DIR` of the split build).
pub fn hip_engine_command(b: &EngineBuild, variant: &str, split_dir: &Path) -> Command {
    let mut c = Command::new("bash");
    c.arg(b.strata.join("tools/packaging/build_hip_linux.sh"))
        .env("VARIANT", variant)
        .env("ARCHS", b.archs)
        .env("HP", b.hip)
        .env("SRC", b.strata)
        .env("LLAMA", b.llama)
        .env("OUT", b.layout.engine_out())
        .env("SPLIT_DIR", split_dir)
        .env("PKGVER", b.version)
        .env("COMMIT", b.commit)
        .env("JOBS", b.jobs.to_string())
        .env("NO_PACKAGE", "1")
        .env("STRATA_KEEP_SYMBOLS", "0")
        .env("STRATA_CMAKE_EXTRA", b.extra);
    c
}

/// build_split_hip.sh, the split engines, with the engine's cmake arguments as a toolchain file.
pub fn split_engine_command(b: &EngineBuild, toolchain: &Path) -> Command {
    let mut c = Command::new("bash");
    c.arg(b.strata.join("tools/packaging/build_split_hip.sh"))
        .env("CMAKE_TOOLCHAIN_FILE", toolchain)
        .env("SRC", b.strata)
        .env("B", b.layout.split_out())
        .env("HP", b.hip)
        .env("GG", b.llama)
        .env("JOBS", b.jobs.to_string())
        .env("STRATA_KEEP_SYMBOLS", "0");
    c
}

/// build_hip_linux.sh with `SHAPE=q4_lite` (`b.extra` as given, no split engines).
pub fn q4_lite_command(b: &EngineBuild) -> Command {
    let mut c = Command::new("bash");
    c.arg(b.strata.join("tools/packaging/build_hip_linux.sh"))
        .env("SHAPE", "q4_lite")
        .env("VARIANT", "framework")
        .env("ARCHS", b.archs)
        .env("HP", b.hip)
        .env("SRC", b.strata)
        .env("LLAMA", b.llama)
        .env("OUT", b.layout.q4_lite_out())
        .env("PKGVER", b.version)
        .env("COMMIT", b.commit)
        .env("JOBS", b.jobs.to_string())
        .env("NO_PACKAGE", "1")
        .env("STRATA_KEEP_SYMBOLS", "0")
        .env("STRATA_CMAKE_EXTRA", b.extra);
    c
}

/// build_cuda_linux.sh for the engine (`sh`, nvcc first on PATH, the llama checkout as ggml).
/// Only its tests call it since xtask runs cmake itself; S13h removes both.
#[cfg_attr(not(test), allow(dead_code))]
pub fn cuda_engine_command(
    b: &EngineBuild,
    cuda: &Path,
    variant: &str,
    cuda_archs: &str,
) -> Command {
    let mut c = Command::new("sh");
    let path = format!(
        "{}:{}",
        cuda.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    c.arg(b.strata.join("tools/packaging/build_cuda_linux.sh"))
        .env("PATH", path)
        .env("CUDACXX", cuda.join("bin/nvcc"))
        .env("VARIANT", variant)
        .env("ARCHS", cuda_archs)
        .env("OUT", b.layout.cuda_pkg())
        .env("BUILD", b.layout.engine_out().join("b"))
        .env("BUILD_VISION_DIR", b.layout.engine_out().join("bv"))
        .env("STRATA_GGML_DIR", b.llama)
        .env("STRATA_CMAKE_EXTRA", b.extra)
        .env("STRATA_KEEP_SYMBOLS", "0");
    c
}

/// `cmake --build <engine>/b --target strata-hy4 strata-inkling -j <jobs>`.
pub fn shapes_build_command(b: &EngineBuild) -> Command {
    let mut c = Command::new("cmake");
    c.arg("--build")
        .arg(b.layout.engine_out().join("b"))
        .args(["--target", "strata-hy4", "strata-inkling"])
        .arg("-j")
        .arg(b.jobs.to_string());
    c
}

/// package_engine_wrap.py for one shape engine's package (`--tree` for q4_lite, the whole stage).
pub fn shape_package_command(b: &EngineBuild, shape: &str) -> Command {
    let q4 = shape == "q4_lite";
    let src = if q4 {
        b.layout.q4_lite_out().join("stage")
    } else {
        b.layout.shape_src(shape)
    };
    let mut c = Command::new("python3");
    c.arg(package_engine_wrap())
        .arg(b.strata)
        .arg("--src")
        .arg(src)
        .args(["--backend", "hip", "--shape", shape])
        .arg("--version")
        .arg(b.version);
    for arch in b.archs.split(';').filter(|a| !a.is_empty()) {
        c.arg("--arch").arg(arch);
    }
    c.args(["--variant", "framework"])
        .arg("--build-id")
        .arg(format!("{}+rocm", b.commit))
        .arg("--notes")
        .arg(format!(
            "xtask build strata, {} TheRock",
            dist_version(b.hip)
        ))
        .arg("--out")
        .arg(b.layout.shape_engine(shape));
    if q4 {
        c.arg("--tree");
    }
    c
}

/// The packaging wrapper of the repo (xtask/strata/package_engine_wrap.py).
fn package_engine_wrap() -> PathBuf {
    util::repo_root().join("xtask/strata/package_engine_wrap.py")
}

/// collect_libs.py: the libraries a binary loads from `searches`, `also` and the closure, into `out`,
/// plus the kernel data of `dist`'s rocblas and hipblaslt libraries for `archs` (build_hip_linux.sh's
/// DATA array, build.py's hip branch).
pub fn collect_libs_command(
    strata: &Path,
    binary: &Path,
    searches: &[&Path],
    also: &str,
    out: &Path,
    dist: &Path,
    archs: &str,
) -> Command {
    let mut c = Command::new("python3");
    c.arg(strata.join("tools/packaging/collect_libs.py"))
        .arg("--binary")
        .arg(binary)
        .arg("--also")
        .arg(also);
    for s in searches {
        c.arg("--search").arg(s);
    }
    c.arg("--out")
        .arg(out)
        .arg("--data")
        .arg(format!(
            "{}=rocblas/library",
            dist.join("lib/rocblas/library").display()
        ))
        .arg("--data")
        .arg(format!(
            "{}=hipblaslt/library",
            dist.join("lib/hipblaslt/library").display()
        ))
        .arg("--data-arch")
        .arg(archs.replace(';', ","));
    c
}

/// The package folder of the NemoChonk engine: the shape's engine folder with the engine version, the
/// platform and the backend (`<version>-linux-x86_64-hip`, the name package_engine.py gives it).
pub fn nemochonk_package_dir(layout: &StrataLayout, version: &str) -> PathBuf {
    layout
        .shape_engine("nemochonk")
        .join(format!("{version}-linux-x86_64-hip"))
}

/// The HIP compiler and the ROCm root of a dist, as build_hip_linux.sh passes them (its HIPDEFS):
/// the dist's clang++ and the dist itself.
pub fn hip_rocm_flags(hip: &Path) -> String {
    format!(
        "-DCMAKE_HIP_COMPILER={} -DCMAKE_HIP_COMPILER_ROCM_ROOT={}",
        hip.join("llvm/bin/clang++").display(),
        hip.display()
    )
}

/// cmake configure of the engine's standalone HIP tree (engine/src/nemochonk/hip, whose
/// CMakeLists.txt reads NC_HIP_ARCH into CMAKE_HIP_ARCHITECTURES) for the hip backend: the dist is
/// the prefix path and the HIP_PATH/ROCM_PATH environment (build.py's execute(), hip branch), and
/// the RPATH pair is what package_engine.py requires of a release package. `b.extra` arrives split,
/// one argument per -D, as build.py split --extra-cmake itself.
pub fn nemochonk_hip_configure_command(b: &EngineBuild) -> Command {
    let mut c = Command::new("cmake");
    c.arg("-G")
        .arg("Ninja")
        .arg("-S")
        .arg(b.strata.join("engine/src/nemochonk/hip"))
        .arg("-B")
        .arg(b.layout.nemochonk_out().join("b"))
        .arg(format!("-DNC_HIP_ARCH={}", b.archs))
        .arg(format!("-DCMAKE_HIP_ARCHITECTURES={}", b.archs))
        .arg("-DCMAKE_BUILD_TYPE=Release");
    for arg in b.extra.split_whitespace() {
        c.arg(arg);
    }
    c.arg(format!("-DCMAKE_PREFIX_PATH={}", b.hip.display()))
        .arg("-DCMAKE_BUILD_WITH_INSTALL_RPATH=ON")
        .arg("-DCMAKE_INSTALL_RPATH=$ORIGIN")
        .env("HIP_PATH", b.hip)
        .env("ROCM_PATH", b.hip);
    c
}

/// `cmake --build <nemochonk>/b --target ncx -j <jobs>`: the ncx target's OUTPUT_NAME is
/// strata-nemochonk, the file the stage copies.
pub fn nemochonk_build_command(b: &EngineBuild) -> Command {
    let mut c = Command::new("cmake");
    c.arg("--build")
        .arg(b.layout.nemochonk_out().join("b"))
        .arg("--target")
        .arg("ncx")
        .arg("-j")
        .arg(b.jobs.to_string());
    c
}

/// The nemochonk shape's package through the packaging wrapper: `--out` is the parent folder
/// (package_engine.py appends `<version>-<platform>-<backend>` itself), and no --variant, which
/// only the framework shapes carry.
pub fn nemochonk_package_command(b: &EngineBuild) -> Command {
    let mut c = Command::new("python3");
    c.arg(package_engine_wrap())
        .arg(b.strata)
        .arg("--src")
        .arg(b.layout.shape_src("nemochonk"))
        .args(["--backend", "hip"])
        .arg("--version")
        .arg(b.version)
        .arg("--out")
        .arg(b.layout.shape_engine("nemochonk"));
    for arch in b.archs.split(';').filter(|a| !a.is_empty()) {
        c.arg("--arch").arg(arch);
    }
    c.args([
        "--platform",
        "linux-x86_64",
        "--shape",
        "nemochonk",
        "--entrypoint",
        "strata-nemochonk",
        "--include",
        "licenses/*",
    ])
    .arg("--tree")
    .arg("--build-id")
    .arg(format!("{}+rocm-x86_64", &b.commit[..12]));
    c
}

/// package_terminal.py for linux-x86_64 at the commit, its cache under the build root.
pub fn terminal_command(strata: &Path, terminal: &Path, cache: &Path, commit: &str) -> Command {
    let mut c = Command::new("python3");
    c.arg(strata.join("tools/packaging/package_terminal.py"))
        .args(["--out"])
        .arg(terminal)
        .args(["--target", "linux-x86_64", "--commit", commit, "--cache"])
        .arg(cache);
    c
}

/// The toolchain file build_split_hip.sh reads: each `-DKEY=VALUE` of the engine's cmake arguments
/// as a cache entry (02-build.sh). Any other argument is refused.
pub fn split_toolchain(extra: &str) -> Result<String> {
    let mut text = String::from(
        "# Generated by xtask build strata: the engine cmake arguments, for build_split_hip.sh\n",
    );
    for arg in extra.split_whitespace() {
        let Some((name, value)) = arg.strip_prefix("-D").and_then(|kv| kv.split_once('=')) else {
            bail!("cmake argument '{arg}' is not -DKEY=VALUE (the split engines take only those)");
        };
        let key = name.split(':').next().unwrap_or(name);
        text.push_str(&format!("set({key} \"{value}\" CACHE STRING \"\")\n"));
    }
    Ok(text)
}

/// The ThinLTO arguments of the HIP engine (02-build.sh, CFG_LTO=1): the dist's LLVM in charge of C,
/// CXX and the archives, and hip-lto.cmake for the HIP language and the link.
pub fn lto_flags(hip: &Path, hip_lto: &Path) -> String {
    let llvm = hip.join("llvm/bin");
    format!(
        "-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON -DCMAKE_C_COMPILER={} -DCMAKE_CXX_COMPILER={} -DCMAKE_AR={} -DCMAKE_RANLIB={} -DCMAKE_PROJECT_INCLUDE={}",
        llvm.join("clang").display(),
        llvm.join("clang++").display(),
        llvm.join("llvm-ar").display(),
        llvm.join("llvm-ranlib").display(),
        hip_lto.display(),
    )
}

/// The device-image arguments of the HIP engine (hip-offload.cmake, `STRATA_FW_OFFLOAD_JOBS`).
pub fn offload_flags(jobs: u32, hip_offload: &Path) -> String {
    format!(
        "-DCMAKE_PROJECT_TOP_LEVEL_INCLUDES={} -DSTRATA_FW_OFFLOAD_JOBS={jobs}",
        hip_offload.display()
    )
}

#[cfg(test)]
#[path = "strata_tests.rs"]
mod tests;
