//! Configure phase (cargo run -p xtask -- configure): detects paths and tools and writes
//! build/linux/config-build.toml. Run it after the prerequisites and again
//! whenever the ROCm dist changes (the compiler path and the GPU targets are
//! derived from it). CUDA, NCCL and Vulkan are not recorded: the build finds
//! the newest of each on every run. The dist root in use is RECORDED, so
//! build, package and the next configure use it without being told again. The
//! build dir is recorded the same way: `configure --build-dir <path>` moves
//! the whole build there, this file staying in build/linux/.

use super::config::{self, BuildConfig};
use crate::common::dists::{dist_version, newest_dist, Dists};
use crate::common::report::Rows;
use crate::common::rocm::{gpu_targets, GPU_TARGETS_FALLBACK};
use crate::common::strata::{
    cmake_extra, cuda_variant, default_jobs, keep_hand_edits, StrataSection, HIP_ARCHS,
};
use crate::common::ui;
use crate::common::util::{self, which};
use anyhow::{bail, Result};
use std::path::PathBuf;

pub fn run(
    llama_cpp_dir: Option<PathBuf>,
    dist_root: Option<PathBuf>,
    build_dir: Option<PathBuf>,
) -> Result<()> {
    let recorded = config::load_optional().ok().flatten();
    let old_strata = recorded.as_ref().and_then(|c| c.strata.clone());
    let dists = Dists::resolve(
        dist_root.as_deref(),
        recorded.as_ref().map(|c| c.dist_root.as_str()),
    )?;
    // The dir the build lives in, reused as dist_root is: --build-dir wins,
    // else what the config recorded, else blank, which every phase resolves
    // to build/<os>. Blank is recorded blank, never the resolved default: a
    // recorded absolute default is a stale path the moment the checkout
    // moves, while blank keeps resolving to build/<os> wherever the repo
    // sits. The clone default follows the root, so a new root starts its own
    // clone.
    let build_dir = build_dir
        .map(|d| d.display().to_string())
        .unwrap_or_else(|| recorded.map(|c| c.build_dir).unwrap_or_default());
    let root = util::resolve_build_root(&util::repo_root(), &build_dir);
    let llama_dir = util::absolute(&llama_cpp_dir.unwrap_or_else(|| root.join("llama.cpp")));
    let mut rows = Rows { gaps: Vec::new() };

    ui::say("");
    ui::head("  Private AI Framework: Environment Check (Linux)");
    ui::head("  ==============================================");
    ui::say("");

    // An explicit HIP_PATH / ROCM_PATH naming a usable dist wins; otherwise
    // the newest complete one under the ROCm root.
    let mut hip: Option<PathBuf> = ["HIP_PATH", "ROCM_PATH"]
        .iter()
        .filter_map(|v| {
            std::env::var_os(v)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        })
        .find(|c| util::is_executable(&c.join("lib/llvm/bin/clang++")))
        .map(|c| c.canonicalize().unwrap_or(c));
    if hip.is_none() {
        hip = dists.find_rocm();
    }
    match &hip {
        Some(h) => rows.ok("HipPath", h.display().to_string()),
        None => rows.opt(
            "HipPath",
            "not found (needed for HIP/ROCm; run scripts/00-install-prerequisites.sh)",
        ),
    }

    let mut targets = hip.as_deref().map(gpu_targets).unwrap_or_default();
    if !targets.is_empty() {
        rows.ok(
            "GpuTargets",
            format!(
                "{} archs from the installed ROCm dist",
                targets.split(';').count()
            ),
        );
        ui::dim(format!("                         {targets}"));
    } else {
        targets = GPU_TARGETS_FALLBACK.to_string();
        rows.opt(
            "GpuTargets",
            "no kernel list found in the dist, using the 7.14.0 snapshot",
        );
    }

    rows.ok("BuildDir", root.display().to_string());
    rows.ok("LlamaCppDir", llama_dir.display().to_string());
    rows.ok(
        "DistRoot",
        format!(
            "{} (<Name>/<Version>/{})",
            dists.root.display(),
            util::OS_DIR
        ),
    );

    match dists.find_cuda() {
        Some(d) => rows.ok("CUDA Toolkit", d.display().to_string()),
        None => rows.opt(
            "CUDA Toolkit",
            format!(
                "none under {} (needed for CUDA)",
                dists.cuda_root().display()
            ),
        ),
    }
    match dists.find_nccl() {
        Some(d) => rows.ok("NCCL", d.display().to_string()),
        None => rows.opt(
            "NCCL",
            format!(
                "none under {} (optional: split-mode tensor between CUDA cards)",
                dists.nccl_root().display()
            ),
        ),
    }
    match dists.find_vulkan() {
        Some(d) => rows.ok("Vulkan SDK", d.display().to_string()),
        None => rows.opt(
            "Vulkan SDK",
            format!(
                "none under {} (needed for Vulkan)",
                dists.vulkan_root().display()
            ),
        ),
    }

    ui::say("");
    ui::head("  Tools");
    ui::head("  -----");

    for tool in ["git", "cmake", "ninja", "g++"] {
        match which(tool) {
            Some(p) => rows.ok(tool, p.display().to_string()),
            None => rows.miss(tool, "run scripts/00-install-prerequisites.sh"),
        }
    }
    // The build phase builds the web UI with npm.
    for tool in ["node", "npm"] {
        match which(tool) {
            Some(p) => rows.ok(tool, p.display().to_string()),
            None => rows.miss(tool, "run scripts/00-install-prerequisites.sh"),
        }
    }
    // cargo builds the framework's programs; rustup puts it in ~/.cargo/bin, which
    // only a new login shell has on PATH.
    let home_cargo = util::home().join(".cargo/bin/cargo");
    match which("cargo").or_else(|| util::is_executable(&home_cargo).then_some(home_cargo)) {
        Some(p) => rows.ok("cargo", p.display().to_string()),
        None => rows.miss("cargo", "run scripts/00-install-prerequisites.sh"),
    }

    // Compiler: the clang shipping in the ROCm dist when there is one, so the
    // host half and the HIP device half of the build come from the same LLVM
    // (as on Windows), then a system clang, then GCC. Full paths: the dist's
    // clang is not on PATH and nothing here puts it there machine-wide.
    let (cc, cxx) = match &hip {
        Some(h) if util::is_executable(&h.join("lib/llvm/bin/clang")) => {
            (h.join("lib/llvm/bin/clang"), h.join("lib/llvm/bin/clang++"))
        }
        _ => match (which("clang"), which("clang++")) {
            (Some(c), Some(cx)) => (c, cx),
            _ => (
                which("gcc").unwrap_or_else(|| "gcc".into()),
                which("g++").unwrap_or_else(|| "g++".into()),
            ),
        },
    };
    rows.ok("C compiler", cc.display().to_string());
    rows.ok("C++ compiler", cxx.display().to_string());

    // Linker: lld, but only the one shipping WITH the compiler above (looked
    // up next to it and nowhere else). It is what makes GGML_LTO work with
    // clang: -flto=thin objects are LLVM bitcode, which GNU ld cannot link
    // without a plugin, and llama.cpp then turns LTO off silently. Blank is a
    // supported state (GCC, or a clang without lld): CMake keeps the default.
    let lld = cc.parent().map(|d| d.join("ld.lld")).unwrap_or_default();
    let is_clang = cc
        .file_name()
        .map(|n| n.to_string_lossy().starts_with("clang"))
        .unwrap_or(false);
    let linker_type = if is_clang && util::is_executable(&lld) {
        rows.ok("Linker", format!("lld ({})", lld.display()));
        "LLD"
    } else {
        rows.opt("Linker", "system default (no lld next to the compiler)");
        ""
    };

    // Strata (the second engine): its own dists, which need more files than llama.cpp's, and its
    // [strata] part. A re-run keeps the hand edits of the old part (keep_hand_edits).
    let strata_hip = newest_dist(
        &dists.rocm_root(),
        &[
            &dists.sources.rocm.marker,
            "lib/llvm/bin/clang++",
            "lib/cmake/hip/hip-config.cmake",
            "lib/llvm/amdgcn/bitcode",
            "lib/rocblas/library",
            "lib/hipblaslt/library",
        ],
    );
    let strata_cuda = newest_dist(
        &dists.cuda_root(),
        &[
            &dists.sources.cuda.marker,
            "bin/nvcc",
            "lib64/libcudart.so",
            "lib64/libcublas.so",
            "lib64/libcublasLt.so",
        ],
    )
    .filter(|d| cuda_variant(&dist_version(d)).is_some());
    let (cuda_variant_name, cuda_archs) = strata_cuda
        .as_deref()
        .and_then(|d| cuda_variant(&dist_version(d)))
        .map(|(v, a)| (v.to_string(), a.to_string()))
        .unwrap_or_default();
    let sccache = which("sccache");
    let strata = keep_hand_edits(
        StrataSection {
            hip_path: strata_hip
                .as_deref()
                .map(|h| h.display().to_string())
                .unwrap_or_default(),
            cuda_path: strata_cuda
                .as_deref()
                .map(|c| c.display().to_string())
                .unwrap_or_default(),
            gpu_targets: HIP_ARCHS.into(),
            cuda_variant: cuda_variant_name,
            cuda_archs,
            build_jobs: default_jobs(
                std::thread::available_parallelism()
                    .map(|n| n.get() as u32)
                    .unwrap_or(1),
            ),
            lto: false,
            offload_jobs: 4,
            cmake_extra: cmake_extra(sccache.as_deref(), None),
        },
        old_strata,
    );
    match &strata_hip {
        Some(h) => rows.ok("Strata HIP", h.display().to_string()),
        None => rows.opt(
            "Strata HIP",
            "no complete TheRock dist (build strata --backend hip cannot run)",
        ),
    }
    match &strata_cuda {
        Some(c) => rows.ok(
            "Strata CUDA",
            format!("{} ({})", c.display(), strata.cuda_variant),
        ),
        None => rows.opt(
            "Strata CUDA",
            "no CUDA 12 or 13 dist (build strata --backend cuda cannot run)",
        ),
    }

    // nvcc compiles the host half of every .cu with a HOST compiler, and
    // supports a narrow range of them: the distro's g++, not the ROCm clang.
    let cuda_host = which("g++")
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    rows.summary();

    BuildConfig {
        dist_root: dists.root.display().to_string(),
        llama_cpp_dir: llama_dir.display().to_string(),
        hip_path: hip.map(|h| h.display().to_string()).unwrap_or_default(),
        gpu_targets: targets,
        build_type: "Release".into(),
        c_compiler: cc.display().to_string(),
        cxx_compiler: cxx.display().to_string(),
        linker_type: linker_type.into(),
        cuda_host_compiler: cuda_host,
        build_jobs: util::default_build_jobs(),
        build_dir,
        strata: Some(strata),
    }
    .save()?;
    ui::ok(format!(
        "  build/{}/config-build.toml written.",
        util::OS_DIR
    ));
    ui::say("");

    // A failure when required tools are missing, so callers can script on it;
    // the config is still written above to ease fixing the gaps incrementally.
    if !rows.gaps.is_empty() {
        bail!("{} required tool(s) missing", rows.gaps.len());
    }
    Ok(())
}
