//! Strata's packages (ARCHITECTURE.md "Strata as the second engine", packaging and S3): the pure parts of
//! `strata` and `strata-<backend>`, read from the build-info.sh of `linux/build_strata.rs`. The staging and
//! the .deb and .rpm builds are in `linux/package_strata.rs`.

use crate::common::licenses;
use crate::common::rocm_package;
use crate::common::util;
use crate::Backend;
use anyhow::{bail, ensure, Context, Result};
use std::path::{Path, PathBuf};

/// The release of the packages built from one Strata tag: `<tag>+pai<REVISION>`.
pub const REVISION: u32 = 1;

/// What the last build of one backend is, read back from its build-info.sh (`build_info_text`).
#[derive(Debug, Clone, PartialEq)]
pub struct BuildInfo {
    pub backend: String,
    pub tag: String,
    pub commit: String,
    pub engine_version: String,
    pub llama_commit: String,
    pub targets: String,
    pub dist: String,
    pub engine_dir: PathBuf,
    pub shapes_dir: Option<PathBuf>,
    pub kpack_dir: Option<PathBuf>,
    pub terminal_archive: PathBuf,
}

/// The core package's name.
pub const CORE: &str = "strata";

/// The folder name of a backend in the build root and under /opt/strata.
pub fn backend_name(backend: Backend) -> &'static str {
    match backend {
        Backend::Hip => "hip",
        Backend::Cuda => "cuda",
    }
}

/// The backend package's name (`strata-hip`, `strata-cuda`).
pub fn package_name(backend: Backend) -> String {
    format!("strata-{}", backend_name(backend))
}

/// The package version of a Strata release tag (`v0.2.31` gives `0.2.31+pai1`, `v0.2.36.1` gives
/// `0.2.36.1+pai1`). Only a release tag of three or four numbers is packaged: a nightly or a release
/// candidate is refused.
pub fn package_version(tag: &str) -> Result<String> {
    let Some(numbers) = tag.strip_prefix('v') else {
        bail!("{tag:?} is not a release tag (vX.Y.Z or vX.Y.Z.W)");
    };
    let parts: Vec<&str> = numbers.split('.').collect();
    let numeric = (3..=4).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    ensure!(
        numeric,
        "{tag:?} is not a release tag (vX.Y.Z or vX.Y.Z.W): only a release is packaged, not a nightly or a candidate"
    );
    Ok(format!("{numbers}+pai{REVISION}"))
}

/// Refuses a Strata clone that is not at the build's commit: the package takes its licences from there.
pub fn check_clone(clone: &Path, info: &BuildInfo) -> Result<()> {
    let head = util::output(
        util::cmd("git")
            .arg("-C")
            .arg(clone)
            .args(["rev-parse", "HEAD"]),
    )
    .with_context(|| format!("the Strata clone {} names no commit", clone.display()))?;
    ensure!(
        head.trim() == info.commit,
        "the {backend} build is of Strata's commit {}, and the clone {}, which both backends share, is at {}: run xtask build strata --backend {backend} again",
        info.commit,
        clone.display(),
        head.trim(),
        backend = info.backend
    );
    Ok(())
}

/// [`read_any_build_info`] for Linux, where a hip build carries the RCCL kernel archives.
pub fn read_build_info(path: &Path, backend: Backend) -> Result<BuildInfo> {
    let info = read_any_build_info(path, backend)?;
    ensure!(
        backend != Backend::Hip || info.kpack_dir.is_some(),
        "{} holds no BUILD_KPACK_DIR: run xtask build strata again",
        path.display()
    );
    Ok(info)
}

/// Reads one backend's build-info.sh, refusing a missing file, a missing key and a file of another backend.
/// The kernel archives may be missing: ROCm's Windows dist has no RCCL.
pub fn read_any_build_info(path: &Path, backend: Backend) -> Result<BuildInfo> {
    let text = std::fs::read_to_string(path).with_context(|| {
        format!(
            "no build-info.sh at {}: run xtask build strata --backend {} first",
            path.display(),
            backend_name(backend)
        )
    })?;
    // `Some("")` is a key written empty, `None` a key the file does not hold.
    let value = |key: &str| -> Option<String> {
        text.lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == key)
            .map(|(_, v)| v.trim().trim_matches('\'').to_string())
    };
    let required = |key: &str| -> Result<String> {
        match value(key) {
            Some(v) if !v.is_empty() => Ok(v),
            _ => bail!(
                "{} holds no {key}: run xtask build strata again",
                path.display()
            ),
        }
    };
    let built = required("BUILD_BACKEND")?;
    ensure!(
        built == backend_name(backend),
        "{} is the build-info of a {built} build, not {}",
        path.display(),
        backend_name(backend)
    );
    let optional = |key: &str| value(key).filter(|v| !v.is_empty()).map(PathBuf::from);
    // A hip build carries the shape engines; a cuda build carries none.
    let shapes_dir = match backend {
        Backend::Hip => Some(PathBuf::from(required("BUILD_SHAPES_DIR")?)),
        Backend::Cuda => optional("BUILD_SHAPES_DIR"),
    };
    Ok(BuildInfo {
        backend: built,
        tag: required("BUILD_STRATA_TAG")?,
        commit: required("BUILD_STRATA_COMMIT")?,
        engine_version: required("BUILD_ENGINE_VERSION")?,
        llama_commit: required("BUILD_LLAMA_COMMIT")?,
        targets: required("BUILD_TARGETS")?,
        dist: required("BUILD_DIST")?,
        engine_dir: PathBuf::from(required("BUILD_ENGINE_DIR")?),
        shapes_dir,
        kpack_dir: optional("BUILD_KPACK_DIR"),
        terminal_archive: PathBuf::from(required("BUILD_TERMINAL_ARCHIVE")?),
    })
}

/// The backend package's payload under the package root: (destination, source). A source is a folder
/// copied whole, or the Terminal's `.tar.gz` (unpacked into the destination), or None for the link
/// `bin/strata`, which the stage writes itself.
pub fn payload(backend: Backend, info: &BuildInfo) -> Vec<(String, Option<PathBuf>)> {
    let root = format!("opt/strata/{}", backend_name(backend));
    let mut out = vec![(format!("{root}/engine"), Some(info.engine_dir.clone()))];
    if let Some(shapes) = &info.shapes_dir {
        out.push((format!("{root}/shapes"), Some(shapes.clone())));
    }
    // librccl looks for its kpack archives in ../.kpack beside engine/, so the name carries the dot.
    if let Some(kpack) = &info.kpack_dir {
        out.push((format!("{root}/.kpack"), Some(kpack.clone())));
    }
    out.push((
        format!("{root}/terminal"),
        Some(info.terminal_archive.clone()),
    ));
    out.push((format!("{root}/bin/strata"), None));
    out
}

/// The files and their text of the core package `strata` (unit, target, wants link, tmpfiles line, version
/// file). The wants link's text is its target: the stage writes it as a symlink, as the framework does.
pub fn core_texts(version: &str) -> Vec<(String, String)> {
    vec![
        (
            "usr/lib/systemd/system/strata@.service".into(),
            instance_unit(),
        ),
        ("usr/lib/systemd/system/strata.target".into(), target_unit()),
        (
            "usr/lib/systemd/system/multi-user.target.wants/strata.target".into(),
            "../strata.target".into(),
        ),
        (
            "usr/lib/tmpfiles.d/strata.conf".into(),
            "# Strata's config folder, created at boot: it holds the server and model profiles, the instance profiles and the instance record.\n\
             d /etc/strata 0755 root root -\n"
                .into(),
        ),
        (
            "usr/share/private-ai/strata/versions/strata".into(),
            format!("{version}\n"),
        ),
    ]
}

/// `strata@.service`: one Strata server, started and stopped through the manager. The ExecStart is the
/// manager's run-instance; its real run comes with the Strata launch slice (S6).
fn instance_unit() -> String {
    "# Started and stopped through the manager; at boot once enabled\n\
     # (systemctl enable strata@<id>, the server's start at boot).\n\
     \n\
     [Unit]\n\
     Description=Strata server %i (Private AI Framework)\n\
     After=network-online.target private-ai-manager.service\n\
     Wants=network-online.target\n\
     # The launcher is the framework's, which this package does not require.\n\
     ConditionFileIsExecutable=/usr/libexec/private-ai/pai-manager\n\
     # Ordering only: the target pulls nothing in.\n\
     Before=strata.target\n\
     \n\
     [Service]\n\
     Type=exec\n\
     User=private-ai\n\
     Group=private-ai\n\
     SupplementaryGroups=render video\n\
     StateDirectory=private-ai/.local/share/private-ai\n\
     StateDirectoryMode=0750\n\
     RuntimeDirectory=strata-%i\n\
     RuntimeDirectoryMode=0700\n\
     Environment=XDG_RUNTIME_DIR=/run/strata-%i XDG_STATE_HOME=/var/lib/private-ai/.local/share/private-ai/state/%i\n\
     ExecStart=/usr/libexec/private-ai/pai-manager run-instance strata %i\n\
     ExecStartPost=/usr/libexec/private-ai/pai-manager wait-ready %i\n\
     TimeoutStartSec=11min\n\
     KillMode=mixed\n\
     TimeoutStopSec=330\n\
     MemorySwapMax=0\n\
     LimitRTTIME=infinity\n\
     # systemd-oomd picks an engine last: a Strata server holds the GPU memory the node is for.\n\
     ManagedOOMPreference=avoid\n\
     Restart=on-abnormal\n\
     RestartSec=5\n\
     \n\
     [Install]\n\
     WantedBy=multi-user.target\n"
        .into()
}

/// `strata.target`: the one name every instance is ordered before. Static, starts nothing.
fn target_unit() -> String {
    "# Ordered before by every Strata instance (strata@.service, Before=). Nothing enables it and it\n\
     # starts nothing.\n\
     \n\
     [Unit]\n\
     Description=Strata servers (Private AI Framework)\n"
        .into()
}

/// The files and their text of the backend package (its version file, its copyright).
pub fn backend_texts(
    backend: Backend,
    version: &str,
    strata_licence: &str,
) -> Vec<(String, String)> {
    let name = package_name(backend);
    let b = backend_name(backend);
    let (vendor, engine_libs) = match backend {
        Backend::Hip => (
            "AMD ROCm",
            format!(
                "The engine folders under /opt/strata/{b} hold Strata's and llama.cpp's own code and\n\
                 libomp from the ROCm distribution (TheRock), under their own licences\n\
                 (/usr/share/private-ai/licenses/{name}/README.txt). Their ROCm runtime libraries (hiprtc\n\
                 among them) and kernel files are links into private-ai-rocm-<dist>, the package this one\n\
                 depends on, which carries their licences."
            ),
        ),
        Backend::Cuda => (
            "NVIDIA CUDA Toolkit",
            format!(
                "The libraries under /opt/strata/{b}/engine are redistributed unmodified from the NVIDIA CUDA Toolkit,\n\
                 under their own licences (/usr/share/private-ai/licenses/{name}/README.txt)."
            ),
        ),
    };
    let copyright = format!(
        "{name} {version} packages Strata for {vendor}.\n\n\
         {engine_libs}\n\n\
         The Terminal under /opt/strata/{b}/terminal is Strata's Python server with its own CPython and\n\
         the Python packages it bundles. Each carries its licence text, which stays installed beside it:\n\
         /opt/strata/{b}/terminal/current/python/lib/python3.12/LICENSE.txt and the licences of each\n\
         *.dist-info under /opt/strata/{b}/terminal/current.\n\n\
         Strata licence:\n\n{strata_licence}",
    );
    vec![
        (
            format!("usr/share/private-ai/strata/versions/{name}"),
            format!("{version}\n"),
        ),
        (format!("usr/share/doc/{name}/copyright"), copyright),
    ]
}

/// The `Depends` of a backend package: the core package at the same version.
pub fn deb_depends(_backend: Backend, version: &str) -> String {
    format!("{CORE} (= {version})")
}

/// `deb_depends`, with the ROCm runtime of `dist` for a hip package.
pub fn deb_runtime_depends(backend: Backend, version: &str, dist: &str) -> String {
    let core = deb_depends(backend, version);
    match backend {
        Backend::Hip => format!(
            "{core}, {} (>= {})",
            rocm_package::package(dist),
            rocm_package::REVISION
        ),
        Backend::Cuda => core,
    }
}

/// `rpm_relations` of a backend package, with the ROCm runtime of `dist` for a
/// hip package.
pub fn rpm_runtime_relations(
    backend: Backend,
    version: &str,
    release: &str,
    dist: &str,
) -> Vec<String> {
    let mut lines = rpm_relations(Some(backend), version, release);
    if backend == Backend::Hip {
        lines.push(format!(
            "Requires: {} >= {}",
            rocm_package::package(dist),
            rocm_package::REVISION
        ));
    }
    lines
}

/// The `Breaks` of the core package against the framework core older than `release`.
pub fn core_breaks(release: &str) -> String {
    format!("private-ai-framework-core (<< {release})")
}

/// The postinst of a package: its maintainer script. The core applies its tmpfiles.d entry (so /etc/strata
/// exists now, not at the next boot) and reloads systemd so the unit is seen; no package starts a service.
pub fn postinst(package: &str) -> String {
    if package == CORE {
        "#!/bin/sh\nset -e\n\
         if [ -x \"$(command -v systemd-tmpfiles)\" ]; then\n\
         \x20   systemd-tmpfiles ${DPKG_ROOT:+--root=\"$DPKG_ROOT\"} --create strata.conf || true\n\
         fi\n\
         if [ -d /run/systemd/system ]; then\n    systemctl daemon-reload\nfi\n"
            .into()
    } else {
        "#!/bin/sh\nset -e\n# Nothing to start: an instance is started by hand, through the manager.\n".into()
    }
}

/// The libraries (file names) no licence text of the framework's table names. A llama.cpp library is named
/// by llama.cpp's own licence, which every Strata package carries.
pub fn unlicensed(libs: &[String]) -> Vec<String> {
    libs.iter()
        .filter(|lib| licenses::origin(lib).is_none() && !licenses::is_llama_cpp(lib))
        .cloned()
        .collect()
}

/// The source folders the licence check scans for bundled libraries: the payload's, except the Terminal
/// (its own vendored Python carries its own licence texts, which stay installed beside it).
pub fn licence_scan_dirs(payload: &[(String, Option<PathBuf>)]) -> Vec<PathBuf> {
    payload
        .iter()
        .filter(|(dest, _)| !dest.ends_with("/terminal"))
        .filter_map(|(_, source)| source.clone())
        .collect()
}

/// The rpm relation lines of a package: the backend's `Requires` on the core at its rpm version
/// (`0.2.31-pai1`), or the core's `Conflicts` against a framework core older than `release` (rpm has
/// no `Breaks`). `backend` None is the core.
pub fn rpm_relations(backend: Option<Backend>, version: &str, release: &str) -> Vec<String> {
    match backend {
        Some(_) => {
            let (rpm_version, rpm_release) = version.split_once('+').unwrap_or((version, "1"));
            vec![format!("Requires: {CORE} = {rpm_version}-{rpm_release}")]
        }
        None => vec![format!("Conflicts: private-ai-framework-core < {release}")],
    }
}

/// The Terminal's VERSION text, checked as one plain path component (it is a folder name and a symlink
/// target): not empty, no `/`, not `.` or `..`.
pub fn terminal_version(text: &str) -> Result<String> {
    let version = text.trim();
    ensure!(
        !version.is_empty() && version != "." && version != ".." && !version.contains('/'),
        "the Terminal's VERSION {text:?} is not one plain folder name"
    );
    Ok(version.to_string())
}

/// The symlinks of a backend package (link path under the package root, target), with the Terminal's
/// version as `terminal/current`'s target.
pub fn links(backend: Backend, terminal_version: &str) -> Vec<(String, String)> {
    let root = format!("opt/strata/{}", backend_name(backend));
    vec![
        (
            format!("{root}/bin/strata"),
            "../terminal/current/bin/strata".to_string(),
        ),
        (
            format!("{root}/terminal/current"),
            terminal_version.to_string(),
        ),
    ]
}

/// The symlinks of the core package (link path under the package root, target).
pub fn core_links() -> Vec<(String, String)> {
    vec![(
        "usr/lib/systemd/system/multi-user.target.wants/strata.target".to_string(),
        "../strata.target".to_string(),
    )]
}

#[cfg(test)]
#[path = "strata_package_tests.rs"]
mod tests;
