//! The name and version of the ROCm runtime package, which other packages
//! depend on; its payload is built in `rocm_runtime`.

/// The start of the runtime package's name; the dist follows.
pub const PACKAGE_PREFIX: &str = "private-ai-rocm-";

/// The version of the runtime package: raised when its file set changes for
/// the same dist.
pub const REVISION: u32 = 1;

/// The name of the runtime package of `dist`.
pub fn package(dist: &str) -> String {
    format!("{PACKAGE_PREFIX}{dist}")
}
