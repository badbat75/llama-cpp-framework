//! The Linux phases: the dists from their upstream
//! archives, CUDA + Vulkan + HIP (ROCm), a .deb and an .rpm.

pub mod build_llama;
pub mod build_strata;
pub mod config;
pub mod configure;
pub mod dists;
pub mod install;
pub mod package;
pub mod package_strata;
pub mod prereq;
pub mod system_files;

use anyhow::Result;

/// `build framework`: the framework's programs, with `pai` copied next to
/// llama-server.
pub fn build_config() -> Result<()> {
    let (cfg, _) = build_llama::load_build_env()?;
    let target = crate::common::configurator::build(&cfg.llama_cpp_dir, cfg.build_jobs)?;
    crate::common::configurator::install_next_to_server(&target)
}
