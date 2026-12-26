//! What the Windows package holds beyond the harvested tree: the
//! executables of the cargo workspace that `xtask package` stages into
//! `bin\`, and (in the tests) the manager's and the bff's services and the machine-wide data
//! tree under `%ProgramData%\private-ai` that `installer\private-ai-framework.wxs`
//! registers and creates. The tests read the `.wxs` as XML, so they run on
//! every OS; nothing here builds the MSI.

/// The cargo workspace's executables that `xtask package` copies from
/// cargo's release dir into `staging\bin\` on Windows.
#[cfg_attr(not(windows), allow(dead_code))]
pub const CARGO_EXES: &[&str] = &[
    "pai-manager.exe",
    "pai.exe",
    "pai-bff.exe",
    "pai-gateway.exe",
];

/// The `gateway.ini` the framework's MSI lays down: the gateway's own defaults,
/// written out.
#[cfg_attr(not(windows), allow(dead_code))]
pub const GATEWAY_INI: &str =
    "[Gateway]\r\nBind = localhost\r\nPort = 23600\r\nSource = manager\r\n";

use crate::common::util;
use crate::{Backend, Product};
use anyhow::{bail, Context};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The products `xtask package` builds an MSI of on Windows: `product`, or
/// both when None.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn products(product: Option<Product>) -> Vec<Product> {
    match product {
        Some(p) => vec![p],
        None => vec![Product::Llama, Product::Framework],
    }
}

/// The MSI's file name: `llama.cpp-v<release>-<arch>.msi` for the engine
/// (`llama.cpp-v<release>-minimal-<arch>.msi` for the minimal build, never a
/// release), `private-ai-framework-v<version>-<arch>.msi` for the framework.
/// `llama_build` of a build number is `v<release>+<ref>` (`v1.2.0+b13550`).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn file_name(
    product: Product,
    framework_version: &str,
    llama_build: &str,
    arch: &str,
    minimal: bool,
) -> String {
    match product {
        Product::Llama if minimal => format!("llama.cpp-{llama_build}-minimal-{arch}.msi"),
        Product::Llama => format!("llama.cpp-{llama_build}-{arch}.msi"),
        Product::Framework => format!("private-ai-framework-v{framework_version}-{arch}.msi"),
    }
}

/// The engine's MSI ProductVersion, from its release tag (`v1.0.0` ->
/// `1.0.0`); refuses what is not a release an MSI version can hold
/// (ProductVersion: major and minor at most 255, build at most 65535).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn product_version(llama_build: &str) -> anyhow::Result<String> {
    let Some(version) = llama_build
        .strip_prefix('v')
        .filter(|_| util::is_release_tag(llama_build))
    else {
        bail!("llama.cpp {llama_build:?} is not a release (vX.Y.Z): an MSI needs one");
    };
    let fields: Vec<u64> = version
        .split('.')
        .map(|f| f.parse::<u64>())
        .collect::<Result<_, _>>()?;
    if fields[0] > 255 || fields[1] > 255 || fields[2] > 65535 {
        bail!("llama.cpp {llama_build} does not fit an MSI ProductVersion (255.255.65535 at most)");
    }
    Ok(version.to_string())
}

/// The library whose `RunClean` starts what the MSIs run as SYSTEM
/// (`crates/msi/`), as cargo names it.
#[cfg_attr(not(windows), allow(dead_code))]
pub const STARTER_DLL: &str = "pai_msi.dll";

/// How cargo builds [`STARTER_DLL`].
#[cfg_attr(not(windows), allow(dead_code))]
pub struct StarterBuild {
    pub args: Vec<&'static str>,
    pub env: Vec<(&'static str, String)>,
    /// Where the build leaves the library.
    pub dll: PathBuf,
}

/// The build of the starter under `build_root`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn starter_build(build_root: &Path) -> StarterBuild {
    // Its own target folder: the static C runtime is not for the framework's programs.
    let target = build_root.join("starter-target");
    StarterBuild {
        args: vec!["build", "--release", "-p", "pai-msi"],
        env: vec![
            ("CARGO_TARGET_DIR", target.display().to_string()),
            (
                "CARGO_ENCODED_RUSTFLAGS",
                "-Ctarget-feature=+crt-static".to_string(),
            ),
        ],
        dll: target.join("release").join(STARTER_DLL),
    }
}

/// The text of `installer/msi-check-data-roots.ps1` with the roots it judges
/// filled in, names under `%ProgramData%` (`private-ai`, `llama.cpp`).
pub fn data_roots_script(script: &str, roots: &[&str]) -> String {
    fill_data_roots(script, roots, "")
}

/// `delete` is the folder under `%ProgramData%` the script deletes when its
/// roots are good; empty, it only checks them.
fn fill_data_roots(script: &str, roots: &[&str], delete: &str) -> String {
    script
        .replace("'{ROOTS}'", &format!("'{}'", roots.join("', '")))
        .replace("'{DELETE}'", &format!("'{delete}'"))
}

/// What the MSI built from `wxs` runs of `installer/msi-check-data-roots.ps1`,
/// given as `script`: each WiX variable that embeds it, with its text filled in.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn data_roots_vars(wxs: &str, script: &str) -> Vec<(&'static str, String)> {
    // The framework's manager writes in both roots, and its uninstall deletes
    // nothing in them.
    let (roots, delete): (&[&str], _) = if wxs == self::wxs(Product::Framework) {
        (&["private-ai", "llama.cpp"], None)
    } else if wxs == STRATA_WXS {
        (&["private-ai"], Some(r"private-ai\strata"))
    } else {
        (&["llama.cpp"], Some("llama.cpp"))
    };
    let mut vars = vec![("CheckDataRootsCmd", data_roots_script(script, roots))];
    if let Some(delete) = delete {
        vars.push(("DeleteDataCmd", fill_data_roots(script, roots, delete)));
    }
    vars
}

/// The text of the response file that gives `wix build` its defines, one a line.
/// A value WiX would not take as it is written is refused: a final backslash or
/// a quote swallows the next define, and `%NAME%` is replaced (so two `%` are
/// refused, whatever is between them).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn wix_defines(defines: &[(&str, String)]) -> anyhow::Result<String> {
    let mut text = String::new();
    for (name, value) in defines {
        if value.ends_with('\\') || value.contains('"') || value.matches('%').count() > 1 {
            bail!("the WiX define {name} may not end in a backslash, hold a quote or hold two %: {value}");
        }
        text += &format!("-d \"{name}={value}\"\r\n");
    }
    Ok(text)
}

/// Refuses an MSI of 2 GiB or more, which GitHub takes in no release;
/// `options` is what to do about it.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn check_size(file: &str, bytes: u64, options: &str) -> anyhow::Result<()> {
    const GIB: u64 = 1 << 30;
    if bytes >= 2 * GIB {
        bail!(
            "{file} is {:.2} GiB, over GitHub's 2 GiB release-asset limit. Options: {options}.",
            bytes as f64 / GIB as f64
        );
    }
    Ok(())
}

/// Strata's MSI source, relative to the repo root.
#[cfg_attr(not(windows), allow(dead_code))]
pub const STRATA_WXS: &str = "installer/strata.wxs";

/// Strata's MSI ProductVersion, from its release tag: Windows Installer
/// compares three fields, so a tag's fourth number goes into the third,
/// `X.Y.(Z*100+W)` (`v0.2.36.1` -> `0.2.3601`). Refuses a tag that is not a
/// release or does not fit.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn strata_product_version(tag: &str) -> anyhow::Result<String> {
    let version = tag
        .strip_prefix('v')
        .filter(|v| util::is_dotted_version(v) && (3..=4).contains(&v.split('.').count()));
    let Some(version) = version else {
        bail!("Strata {tag:?} is not a release (vX.Y.Z or vX.Y.Z.W): an MSI needs one");
    };
    let fields: Vec<u64> = version
        .split('.')
        .map(|f| f.parse::<u64>())
        .collect::<Result<_, _>>()
        .with_context(|| format!("Strata {tag}"))?;
    let fourth = fields.get(3).copied().unwrap_or(0);
    if fields[0] > 255 || fields[1] > 255 || fields[2] > 654 || fourth > 99 {
        bail!("Strata {tag} does not fit an MSI ProductVersion (v255.255.654.99 at most)");
    }
    let third = fields[2] * 100 + fourth;
    Ok(format!("{}.{}.{third}", fields[0], fields[1]))
}

/// The file name of Strata's MSI at the package version `version`
/// (`0.2.44+pai1`); `backend` is the one a package for tests holds alone.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn strata_file_name(version: &str, backend: Option<Backend>, arch: &str) -> String {
    let product = match backend {
        None => "strata",
        Some(Backend::Hip) => "strata-hip",
        Some(Backend::Cuda) => "strata-cuda",
    };
    format!("{product}-v{version}-{arch}.msi")
}

/// Where a product is staged before its MSI is built, under `build_root`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn staging_dir(build_root: &Path, product: Product) -> PathBuf {
    build_root.join("staging").join(match product {
        Product::Llama => "llama",
        Product::Framework => "framework",
    })
}

/// The GPU backends the engine's MSI offers one by one: the SDK's name (its
/// version file is `llama.cpp-<sdk>`), its label in the bundling, the
/// backend's library and the `.wxs` variable naming its staging tree.
#[cfg_attr(not(windows), allow(dead_code))]
pub const BACKENDS: [(&str, &str, &str, &str); 3] = [
    ("rocm", "ROCm", "ggml-hip.dll", "RocmDir"),
    ("cuda", "CUDA", "ggml-cuda.dll", "CudaDir"),
    ("vulkan", "Vulkan", "ggml-vulkan.dll", "VulkanDir"),
];

/// The backend a staged file of the engine is installed with, by its path in
/// the staging tree; None is the engine's own. `bundled` is what the bundling
/// took from each dist into `bin\`, by label.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn backend_of(rel: &str, bundled: &BTreeMap<&str, Vec<String>>) -> Option<&'static str> {
    let rel = rel.replace('\\', "/").to_ascii_lowercase();
    if [".kpack/", "bin/rocblas/", "bin/hipblaslt/"]
        .iter()
        .any(|dir| rel.starts_with(dir))
    {
        return Some("rocm");
    }
    BACKENDS
        .iter()
        .find(|(sdk, label, library, _)| {
            if let Some(package) = rel.strip_prefix("share/versions/") {
                return package.strip_prefix("llama.cpp-") == Some(sdk);
            }
            rel.strip_prefix("bin/").is_some_and(|name| {
                name == *library
                    || bundled
                        .get(label)
                        .is_some_and(|names| names.iter().any(|n| n.eq_ignore_ascii_case(name)))
            })
        })
        .map(|(sdk, ..)| *sdk)
}

/// Whether the Windows loader takes an image of this `SizeOfImage` (the PE
/// optional header's): above the limit LoadLibrary fails with error 193, and
/// ggml then skips the backend without a word. The limit is not documented:
/// it was found between the two sizes the test names.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_loads_image(size: u32) -> bool {
    size < 0x7700_0000
}

/// The `.wxs` of a product, relative to the repo root.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn wxs(product: Product) -> &'static str {
    match product {
        Product::Llama => "installer/llama.cpp.wxs",
        Product::Framework => "installer/private-ai-framework.wxs",
    }
}

/// The engine's read-only defaults on Windows, staged into
/// `share\defaults\` of llama.cpp's MSI: (file name, content).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn engine_defaults() -> Vec<(&'static str, String)> {
    vec![
        (
            "server@default.ini",
            include_str!("../../../crates/core/defaults/windows/server@default.ini").to_string(),
        ),
        (
            "models.ini",
            include_str!("../../../crates/core/defaults/windows/models.ini").to_string(),
        ),
        (
            "instance-profiles.ini",
            include_str!("../../../crates/core/defaults/windows/instance-profiles.ini").to_string(),
        ),
        (
            "instances.ini",
            include_str!("../../../crates/core/defaults/windows/instances.ini").to_string(),
        ),
    ]
}

/// The product and version of an MSI file this package phase writes
/// (`llama.cpp-v1.0.0-x64.msi` -> engine `1.0.0`, and so
/// `llama.cpp-v1.0.0+b13550-x64.msi`, the version its Apps entry shows;
/// `private-ai-framework-v2.99.1-x64.msi` -> framework `2.99.1`); None for
/// any other name, the earlier two-version framework name included.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn msi_product(name: &str) -> Option<(Product, String)> {
    let stem = name.strip_suffix("-x64.msi")?;
    let (product, version) = if let Some(v) = stem.strip_prefix("llama.cpp-v") {
        let v = v.strip_suffix("-minimal").unwrap_or(v);
        // The ref of a build number, `+b13550`, is no part of the version.
        let release = match v.split_once('+') {
            Some((release, r)) if util::llama_cpp_build_ref(r).is_some() => release,
            _ => v,
        };
        (Product::Llama, release)
    } else {
        (
            Product::Framework,
            stem.strip_prefix("private-ai-framework-v")?,
        )
    };
    util::is_release_tag(&format!("v{version}")).then(|| (product, version.to_string()))
}

/// What `xtask install` installs from `dir` on Windows, in order: the
/// newest (last written) MSI of llama.cpp, then the newest of the
/// framework; a product with no MSI there is left out (the framework's MSI
/// itself refuses to install without the engine).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn install_plan(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(Product, std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let (product, _) = msi_product(&e.file_name().to_string_lossy())?;
                    let written = e.metadata().ok()?.modified().ok()?;
                    Some((product, written, e.path()))
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort_by_key(|(_, written, _)| std::cmp::Reverse(*written));
    [Product::Llama, Product::Framework]
        .into_iter()
        .filter_map(|p| {
            found
                .iter()
                .find(|(q, _, _)| *q == p)
                .map(|(_, _, f)| f.clone())
        })
        .collect()
}

/// The Apps entry each product's MSI writes (64-bit view), where `xtask
/// install` reads the installed version and the ProductCode of a downgrade.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn uninstall_key(product: Product) -> &'static str {
    match product {
        Product::Llama => r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\llama.cpp",
        Product::Framework => {
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\private-ai"
        }
    }
}

/// What `xtask install <file>...` installs on Windows, in order: at most
/// one MSI of llama.cpp and one of the framework, the engine first (the
/// framework's MSI refuses to install without it), whatever order they
/// were given in. Refuses a file not named as `xtask package` names an MSI,
/// and two files of the same product.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn files_plan(files: &[PathBuf]) -> anyhow::Result<Vec<PathBuf>> {
    let mut by_product: Vec<(Product, &PathBuf)> = Vec::new();
    for f in files {
        let name = f.file_name().unwrap_or_default().to_string_lossy();
        let Some((product, _)) = msi_product(&name) else {
            bail!(
                "{name} is not named as xtask package names an MSI (llama.cpp-v<release>-x64.msi, private-ai-framework-v<version>-x64.msi)"
            );
        };
        if let Some((_, other)) = by_product.iter().find(|(p, _)| *p == product) {
            bail!(
                "two files of the same product: {} and {}; give one",
                other.display(),
                f.display()
            );
        }
        by_product.push((product, f));
    }
    Ok([Product::Llama, Product::Framework]
        .into_iter()
        .filter_map(|p| {
            by_product
                .iter()
                .find(|(q, _)| *q == p)
                .map(|(_, f)| (*f).clone())
        })
        .collect())
}

/// The msiexec arguments that remove `product`'s installed version (its
/// ProductCode `product_code`) before a downgrade, basic UI. llama.cpp's
/// adds `KEEPINSTANCES=1`: the instance services stay (and its MSI stops
/// and records the running ones), so the older release installed next
/// finds them again.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn removal_args(product: Product, product_code: &str) -> Vec<String> {
    let mut args = vec!["/x".to_string(), product_code.to_string(), "/qb".into()];
    if product == Product::Llama {
        args.push("KEEPINSTANCES=1".into());
    }
    args
}

/// What `wix extension list -g` answered, read from its exit status and its
/// output (stdout and stderr together).
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, PartialEq)]
pub enum WixExtensionList {
    /// WIX7015: WiX v7+ builds nothing until `wix eula accept <id>`.
    EulaNeeded,
    /// The global extensions, one per line; empty when none is installed.
    Listed(String),
    /// Any other failure, with what WiX printed.
    Failed(String),
}

/// Reads `wix extension list -g`: WiX 7 exits non-zero with no output when
/// no global extension is installed (a fresh runner), which is an empty
/// list, not a failure.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn wix_extension_list(success: bool, text: &str) -> WixExtensionList {
    if success || text.trim().is_empty() {
        WixExtensionList::Listed(text.to_string())
    } else if text.contains("WIX7015") {
        WixExtensionList::EulaNeeded
    } else {
        WixExtensionList::Failed(text.to_string())
    }
}

#[cfg(test)]
#[path = "msi_tests.rs"]
mod tests;
