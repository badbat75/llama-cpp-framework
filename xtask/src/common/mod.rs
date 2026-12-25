//! What every operating system's phases share: output, paths and processes,
//! the dist layout, the llama.cpp checkout and cmake options, the
//! configurator build, the configure report, the ROCm GPU targets and the
//! package names.

pub mod architectures;
pub mod bench_share;
pub mod cmake_options;
#[cfg(unix)]
pub mod components;
pub mod configurator;
pub mod dists;
#[cfg(any(windows, test))]
pub mod dlopened;
pub mod licenses;
pub mod llama;
#[cfg(unix)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub mod macos_pkg;
pub mod msi;
#[cfg(unix)]
pub mod prereq;
pub mod report;
#[cfg(not(target_os = "macos"))]
pub mod rocm;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod rocm_package;
#[cfg(target_os = "linux")]
pub mod rocm_runtime;
#[cfg(test)]
mod sh11c_tests;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod strata;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod strata_build;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod strata_package;
pub mod strings_share;
pub mod test_phase;
pub mod ui;
pub mod util;
pub mod version;
pub mod versions_share;

/// The web UI's address a first install writes into `bff.ini`: `pai-core`'s
/// one constant, so the packages, the manager, the bff and `pai` read the same
/// value (ARCHITECTURE.md step 13f, "NS5 as designed on what NS4 built"; the
/// code's own default for a file with no `Listen` stays what it was, so an
/// upgrade moves nothing: ARCHITECTURE.md "Default TCP ports").
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const INSTALL_LISTEN: std::net::SocketAddr = pai_core::bff_cfg::INSTALL_LISTEN;
