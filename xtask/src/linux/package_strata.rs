//! Package phase of Strata (`xtask package strata --backend hip|cuda`, ARCHITECTURE.md "Strata as the second
//! engine", packaging): the `strata` package (unit, target, tmpfiles line, version file) and the
//! `strata-<backend>` package (the engine, shapes, kpack, Terminal and bin/strata under /opt/strata/<backend>/)
//! of the last build, as a .deb and an .rpm in ./dist/. The names, versions, payload and texts are in
//! common/strata_package.rs; this file stages them and runs dpkg-deb, dpkg-shlibdeps and rpmbuild.

use super::config;
use crate::common::configurator::set_mode;
use crate::common::licenses::{self, Sources};
use crate::common::rocm_runtime::{self, link_engine, targets_cover};
use crate::common::strata::{layout, StrataLayout, StrataSection};
use crate::common::strata_package::{
    backend_name, backend_texts, check_clone, core_breaks, core_links, core_texts,
    deb_runtime_depends, licence_scan_dirs, links, package_name, package_version, payload,
    postinst, read_build_info, rpm_relations, rpm_runtime_relations, terminal_version, unlicensed,
    BuildInfo, CORE,
};
use crate::common::ui;
use crate::common::util::{self, cmd, output, run as run_cmd, which};
use crate::common::version;
use crate::Backend;
use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The architecture each format names it by.
const DEB_ARCH: &str = "amd64";
const RPM_ARCH: &str = "x86_64";

/// The folder under the backend's build folder where the staged trees and the rpm build are kept.
const WORK: &str = "package";

/// The folder under `WORK` where the ROCm runtime package is unpacked.
const RUNTIME: &str = "runtime";

pub fn run(backend: Backend, deb: bool, rpm: bool, keep_staging: bool) -> Result<()> {
    let layout = layout(&util::build_root(), backend);
    let info = read_build_info(&layout.build_info(), backend)?;
    check_clone(&layout.clone, &info)?;
    let version = package_version(&info.tag)?;
    let section = config::load()?.strata.context(
        "no [strata] part in build/linux/config-build.toml: run cargo run -p xtask -- configure first",
    )?;
    let strata_licence = fs::read_to_string(layout.clone.join("LICENSE"))
        .context("Strata's LICENSE: run cargo run -p xtask -- build strata first")?;
    let out_dir = util::repo_root().join("dist");
    fs::create_dir_all(&out_dir)?;
    let work = layout.backend_root.join(WORK);
    util::remove_all(&work)?;
    fs::create_dir_all(&work)?;
    let maintainer = maintainer();
    // A hip package links into the ROCm runtime package: its payload, unpacked.
    let dist = info.dist.split_whitespace().last().unwrap_or_default();
    let held = match backend {
        Backend::Hip => {
            targets_cover(
                &config::load()?.gpu_targets,
                info.targets.trim_start_matches("HIP "),
            )?;
            Some(unpack_runtime(&out_dir, &work, dist)?)
        }
        Backend::Cuda => None,
    };

    let backend_pkg = package_name(backend);
    let core_root = work.join("staging").join(CORE);
    let backend_root = work.join("staging").join(&backend_pkg);
    stage_core(&core_root, &version)?;
    stage_backend(
        &backend_root,
        backend,
        &info,
        &layout,
        &section,
        &version,
        &strata_licence,
    )?;

    // The core needs nothing but its own version's Breaks; the backend package is the core at its version
    // and what its ELF files link.
    let framework = version::framework()?;
    let breaks = core_breaks(&framework);
    let packages = [
        (CORE, core_root.as_path(), String::new(), Some(breaks)),
        (
            backend_pkg.as_str(),
            backend_root.as_path(),
            deb_runtime_depends(backend, &version, dist),
            None,
        ),
    ];
    let mut created = Vec::new();
    for (pkg, root, depends, breaks) in packages {
        let (summary, long) = description(pkg, backend, &info);
        let stem = format!("{pkg}-v{version}");
        if rpm {
            let file = out_dir.join(format!("{stem}-{RPM_ARCH}.rpm"));
            build_rpm(&Build {
                root,
                pkg,
                backend,
                version: &version,
                release: &framework,
                work: &work,
                file: &file,
                summary: &summary,
                long: &long,
            })?;
            created.push(file);
        }
        if deb {
            let file = out_dir.join(format!("{stem}-{DEB_ARCH}.deb"));
            let scanned = if pkg == CORE {
                String::new()
            } else {
                shlibdeps(root, backend, &work, held.as_deref())?
            };
            build_deb(&Deb {
                root,
                pkg,
                version: &version,
                maintainer: &maintainer,
                file: &file,
                summary: &summary,
                long: &long,
                depends: &join_depends(&depends, &scanned),
                breaks: breaks.as_deref(),
            })?;
            created.push(file);
        }
    }

    if !keep_staging {
        util::remove_all(&work)?;
    }
    ui::say("");
    for file in &created {
        ui::ok(format!(
            "Package created: {} ({} MiB)",
            file.display(),
            util::du("-m", file)
        ));
        if let Some(text) = size_warning(file, fs::metadata(file)?.len()) {
            ui::warn(text);
        }
    }
    ui::say("");
    Ok(())
}

/// The core package's staged tree: its unit, target, wants link, tmpfiles line and version file, each at its
/// path; the wants link is a symlink to the target beside it, as the framework's packages ship theirs.
fn stage_core(root: &Path, version: &str) -> Result<()> {
    util::remove_all(root)?;
    let links = core_links();
    for (rel, text) in core_texts(version) {
        let path = root.join(&rel);
        fs::create_dir_all(path.parent().context("a package path with no folder")?)?;
        if let Some((_, target)) = links.iter().find(|(link, _)| *link == rel) {
            std::os::unix::fs::symlink(target, &path)
                .with_context(|| format!("linking {}", path.display()))?;
        } else {
            fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
            set_mode(&path, 0o644)?;
        }
    }
    normalise(root)
}

/// The backend package's staged tree: the payload, the link bin/strata, the version file and copyright, and
/// the licence texts of the bundled libraries.
fn stage_backend(
    root: &Path,
    backend: Backend,
    info: &BuildInfo,
    layout: &StrataLayout,
    section: &StrataSection,
    version: &str,
    strata_licence: &str,
) -> Result<()> {
    util::remove_all(root)?;
    let name = package_name(backend);
    let mut terminal = None;
    for (dest, source) in payload(backend, info) {
        let path = root.join(&dest);
        fs::create_dir_all(path.parent().context("a payload path with no folder")?)?;
        match source {
            // The links follow once the Terminal's version is known.
            None => {}
            Some(src) if src.is_file() => terminal = Some(unpack_terminal(&src, &path)?),
            Some(src) => run_cp(&src, &path)?,
        }
    }
    let terminal = terminal.context("the payload holds no Terminal archive")?;
    for (link, target) in links(backend, &terminal) {
        let path = root.join(&link);
        fs::create_dir_all(path.parent().context("a link path with no folder")?)?;
        std::os::unix::fs::symlink(&target, &path)
            .with_context(|| format!("linking {}", path.display()))?;
    }
    ensure!(
        root.join(format!(
            "opt/strata/{}/terminal/current/bin/strata",
            backend_name(backend)
        ))
        .exists(),
        "the Terminal has no bin/strata: its archive is not a Strata Terminal"
    );
    if backend == Backend::Hip {
        // Ahead of the licences: the package lists what it still holds.
        let dist = info.dist.split_whitespace().last().unwrap_or_default();
        link_engine(root, &layout.backend_root.join(WORK).join(RUNTIME), dist)?;
    }
    for (rel, text) in backend_texts(backend, version, strata_licence) {
        let path = root.join(&rel);
        fs::create_dir_all(path.parent().context("a package path with no folder")?)?;
        fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        set_mode(&path, 0o644)?;
    }
    stage_licences(root, backend, info, layout, section, &name)?;
    normalise(root)?;
    // Last: a later write in place would change every copy at once.
    let saved = link_repeats(&root.join("opt/strata").join(backend_name(backend)))?;
    ui::ok(format!(
        "Equal engine files stored once: {} MiB saved",
        saved >> 20
    ));
    Ok(())
}

/// The payload of `private-ai-rocm-<dist>`, unpacked under `work` from its
/// .deb in `out_dir`; returns the runtime's folder in it.
fn unpack_runtime(out_dir: &Path, work: &Path, dist: &str) -> Result<PathBuf> {
    let package = rocm_runtime::package(dist);
    let deb = out_dir.join(format!(
        "{package}-v{}-{DEB_ARCH}.deb",
        rocm_runtime::REVISION
    ));
    ensure!(
        deb.is_file(),
        "no {}: a hip package, the .rpm too, is compared with the files in it; cargo run -p xtask -- package llama.cpp builds it",
        deb.display()
    );
    let root = work.join(RUNTIME);
    ui::head(format!("Unpacking {package}..."));
    run_cmd(cmd("dpkg-deb").arg("-x").arg(&deb).arg(&root))
        .with_context(|| {
            format!(
                "unpacking {} with dpkg-deb (needed for the .rpm too); cargo run -p xtask -- package llama.cpp builds that file",
                deb.display()
            )
        })?;
    Ok(root.join("usr/lib/private-ai/rocm").join(dist))
}

/// The dist of the runtime unpacked under `work`, which a hip package links into.
fn unpacked_dist(work: &Path) -> Option<String> {
    let dists = work.join(RUNTIME).join("usr/lib/private-ai/rocm");
    let entry = fs::read_dir(dists).ok()?.flatten().next()?;
    Some(entry.file_name().to_string_lossy().into_owned())
}

/// Makes hard links of the equal files (size, mode and content) under `engine/` and `shapes/` of `tree`,
/// across both, the empty ones left alone. Returns the bytes saved.
fn link_repeats(tree: &Path) -> Result<u64> {
    let mut alike: BTreeMap<(u64, u32), Vec<PathBuf>> = BTreeMap::new();
    for path in ["engine", "shapes"]
        .iter()
        .flat_map(|part| walk(&tree.join(part)))
    {
        let meta = fs::metadata(&path)?;
        if meta.len() > 0 {
            let key = (meta.len(), meta.permissions().mode());
            alike.entry(key).or_default().push(path);
        }
    }
    let mut saved = 0;
    for ((len, _), paths) in alike {
        // Only a size and mode that repeat are worth reading.
        if paths.len() < 2 {
            continue;
        }
        let mut firsts = BTreeMap::new();
        for path in paths {
            let mut hash = Sha256::new();
            std::io::copy(&mut fs::File::open(&path)?, &mut hash)
                .with_context(|| format!("reading {}", path.display()))?;
            let first = firsts
                .entry(hash.finalize().to_vec())
                .or_insert_with(|| path.clone());
            if *first != path {
                fs::remove_file(&path)?;
                fs::hard_link(first, &path)
                    .with_context(|| format!("linking {}", path.display()))?;
                saved += len;
            }
        }
    }
    Ok(saved)
}

/// `cp -a SRC DEST`: a folder copied whole, DEST not yet there.
fn run_cp(src: &Path, dest: &Path) -> Result<()> {
    run_cmd(cmd("cp").arg("-a").arg(src).arg(dest))
        .with_context(|| format!("copying {} into the package", src.display()))
}

/// The Terminal archive unpacked into `dest`, its version folder; returns that version.
fn unpack_terminal(archive: &Path, dest: &Path) -> Result<String> {
    fs::create_dir_all(dest)?;
    run_cmd(cmd("tar").arg("-xzf").arg(archive).arg("-C").arg(dest))
        .with_context(|| format!("unpacking {}", archive.display()))?;
    let top = fs::read_dir(dest)?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.is_dir()
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("strata-terminal-"))
        })
        .with_context(|| format!("{} holds no strata-terminal-* folder", archive.display()))?;
    let text = fs::read_to_string(top.join("VERSION"))
        .with_context(|| format!("no VERSION in {}", top.display()))?;
    let version = terminal_version(&text)?;
    fs::rename(&top, dest.join(&version))?;
    Ok(version)
}

/// The licence texts of the bundled libraries in `usr/share/private-ai/licenses/<package>/`, beside
/// llama.cpp's own, with a README naming which text covers which library. A library the table does not name
/// stops the package.
fn stage_licences(
    root: &Path,
    backend: Backend,
    info: &BuildInfo,
    layout: &StrataLayout,
    section: &StrataSection,
    name: &str,
) -> Result<()> {
    // The libraries of the sources the payload copies, the Terminal's left out: its Python carries its own
    // licence texts, which stay installed beside it.
    let mut found = BTreeSet::new();
    // The staged tree: what is now a link is the runtime's to name.
    let staged: Vec<_> = payload(backend, info)
        .into_iter()
        .map(|(dest, source)| {
            let at = source.map(|_| root.join(&dest));
            (dest, at)
        })
        .collect();
    for dir in licence_scan_dirs(&staged) {
        found.extend(licenses::libraries_under(&dir));
    }
    let libs: Vec<String> = found.into_iter().collect();
    let missing = unlicensed(&libs);
    ensure!(
        missing.is_empty(),
        "bundled and named by no licence in xtask/src/common/licenses.rs: {}; read their licences, add them to the table, then package again",
        missing.join(", ")
    );
    let sources = Sources {
        llama_cpp: layout.llama_clone.clone(),
        rocm: (!section.hip_path.is_empty()).then(|| PathBuf::from(&section.hip_path)),
        cuda: (!section.cuda_path.is_empty()).then(|| PathBuf::from(&section.cuda_path)),
        ..Default::default()
    };
    let dir = root.join("usr/share/private-ai/licenses").join(name);
    fs::create_dir_all(&dir)?;
    fs::copy(sources.llama_cpp.join("LICENSE"), dir.join("llama.cpp.txt"))
        .context("llama.cpp's LICENSE")?;
    let mut lines = vec!["llama.cpp.txt: llama.cpp's own libraries".to_string()];
    for lib in &libs {
        // llama.cpp's own libraries are named by llama.cpp.txt; every other one has an origin, checked above.
        let Some(origin) = licenses::origin(lib) else {
            continue;
        };
        let (from, file) = sources
            .locate(origin)
            .filter(|(from, _)| from.is_file())
            .with_context(|| {
                format!("{lib} is bundled but its licence was not found ({origin:?})")
            })?;
        fs::copy(&from, dir.join(&file)).with_context(|| format!("copying {}", from.display()))?;
        lines.push(format!("{file}: {lib}"));
    }
    for (file, folders) in licenses::stage_third_party(&dir, &layout.clone)? {
        lines.push(format!("{file}: {folders}, compiled into the engines"));
    }
    lines.sort();
    fs::write(dir.join("README.txt"), lines.join("\n") + "\n")?;
    normalise(&dir)
}

/// The warning for a package file GitHub would refuse as a release asset (2 GiB or more).
fn size_warning(file: &Path, bytes: u64) -> Option<String> {
    const GIB: u64 = 1 << 30;
    (bytes >= 2 * GIB).then(|| {
        format!(
            "{} is {:.2} GiB: GitHub takes release assets under 2 GiB only",
            file.display(),
            bytes as f64 / GIB as f64
        )
    })
}

#[cfg(test)]
#[path = "package_strata_tests.rs"]
mod tests;

/// The license field of the rpm: MIT (Strata and llama.cpp) and the terms of each licence text staged.
fn rpm_license(root: &Path, name: &str) -> Result<String> {
    let readme = root
        .join("usr/share/private-ai/licenses")
        .join(name)
        .join("README.txt");
    // A package that bundles no library has no licence folder: its field is Strata's MIT alone, as
    // llama.cpp's packages without a library.
    let Ok(text) = fs::read_to_string(&readme) else {
        return Ok("MIT".to_string());
    };
    let mut parts: Vec<&str> = vec!["MIT"];
    for file in text.lines().filter_map(|l| l.split(':').next()) {
        if let Some(part) = licenses::spdx(file) {
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
    }
    Ok(parts.join(" AND "))
}

/// The Depends a backend package gets from what its ELF files link, with the bundled libraries private. The
/// fixed list stands in when dpkg-shlibdeps is missing or gives no answer, as the framework's packages do.
fn shlibdeps(root: &Path, backend: Backend, work: &Path, held: Option<&Path>) -> Result<String> {
    let tree = root.join("opt/strata").join(backend_name(backend));
    let files = walk(&tree);
    // The Terminal's own Python names a library by a path dpkg-shlibdeps cannot
    // resolve, and one such file stops the whole scan.
    let terminal = tree.join("terminal");
    let elves: Vec<String> = files
        .iter()
        .filter(|p| !p.starts_with(&terminal) && is_elf(p))
        .map(|p| format!("-e{}", p.display()))
        .collect();
    // The links into the runtime lead nowhere in the staged tree: the scan finds
    // those libraries in the runtime's unpacked payload.
    let linked = held.map(|held| walk(&held.join("lib"))).unwrap_or_default();
    let libdirs: BTreeSet<String> = files
        .iter()
        .chain(&linked)
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().contains(".so"))
        })
        .filter_map(|p| p.parent())
        .map(|d| format!("-l{}", d.display()))
        .collect();
    let mut scanned = String::new();
    if which("dpkg-shlibdeps").is_some() && !elves.is_empty() {
        let shlib = work.join("shlibdeps");
        fs::create_dir_all(shlib.join("debian"))?;
        fs::write(
            shlib.join("debian/control"),
            "Source: strata\n\nPackage: strata\nArchitecture: any\n",
        )?;
        if let Some(out) = output(
            cmd("dpkg-shlibdeps")
                .current_dir(&shlib)
                .args(["-O", "--ignore-missing-info"])
                .args(&libdirs)
                .args(&elves),
        ) {
            if let Some(line) = out.lines().find_map(|l| l.strip_prefix("shlibs:Depends=")) {
                scanned = line.to_string();
            }
        }
    }
    if scanned.is_empty() {
        // The fixed list below would hide a scan that no longer follows the links.
        ensure!(
            held.is_none(),
            "dpkg-shlibdeps gave no answer for the hip package"
        );
        ui::warn("dpkg-shlibdeps gave no answer; using the fixed Depends list");
        scanned = "libc6, libstdc++6, libgcc-s1".to_string();
    }
    Ok(scanned)
}

/// Every regular file under `dir`, symlinks not followed.
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => todo.push(p),
                Ok(t) if t.is_file() => out.push(p),
                _ => {}
            }
        }
    }
    out.sort();
    out
}

/// Every symlink under `dir`, not followed.
fn walk_links(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => todo.push(e.path()),
                Ok(t) if t.is_symlink() => out.push(e.path()),
                _ => {}
            }
        }
    }
    out
}

/// Whether a file starts with the ELF magic.
fn is_elf(p: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 4];
    fs::File::open(p)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok()
        && magic == *b"\x7fELF"
}

/// The `Depends` line: the package's own requirement, then what the scan found.
fn join_depends(depends: &str, scanned: &str) -> String {
    match (depends.is_empty(), scanned.is_empty()) {
        (true, _) => scanned.to_string(),
        (false, true) => depends.to_string(),
        (false, false) => format!("{depends}, {scanned}"),
    }
}

/// The maintainer of the packages: PRIVATE_AI_MAINTAINER, else the repo's git identity, as the framework's.
fn maintainer() -> String {
    match std::env::var("PRIVATE_AI_MAINTAINER") {
        Ok(m) if !m.is_empty() => m,
        _ => {
            let git = |key: &str| {
                output(
                    cmd("git")
                        .current_dir(util::repo_root())
                        .args(["config", key]),
                )
                .unwrap_or_default()
            };
            let m = format!("{} <{}>", git("user.name"), git("user.email"));
            if m == " <>" {
                format!("{CORE} <nobody@localhost>")
            } else {
                m
            }
        }
    }
}

/// The short description and the long one of a package.
fn description(pkg: &str, backend: Backend, info: &BuildInfo) -> (String, String) {
    if pkg == CORE {
        return (
            "Strata servers: the systemd unit, target and state folder".to_string(),
            format!(
                "The units that run Strata servers under the manager (strata@.service, one per\n\
                 instance) and the target they are ordered before. Strata {} is installed by the\n\
                 backend packages.",
                info.tag
            ),
        );
    }
    let (kind, libraries) = match backend {
        Backend::Hip => (
            "HIP, AMD",
            "the ROCm libraries it loads in the private-ai-rocm package",
        ),
        Backend::Cuda => ("CUDA, NVIDIA", "the cuBLAS libraries it loads, bundled"),
    };
    (
        format!("Strata inference engine ({kind}) with its Terminal"),
        format!(
            "Strata {} (engine {}) built for {}\n\
             against {}, its Terminal (Python server with OpenAI and Anthropic APIs, own CPython)\n\
             and {libraries}: only the GPU driver has to be installed.",
            info.tag, info.engine_version, info.targets, info.dist
        ),
    )
}

/// One package's inputs to the .rpm build.
struct Build<'a> {
    root: &'a Path,
    pkg: &'a str,
    backend: Backend,
    version: &'a str,
    release: &'a str,
    work: &'a Path,
    file: &'a Path,
    summary: &'a str,
    long: &'a str,
}

/// The .rpm of one package. Version and Release are the two parts of the `+pai` version, as llama.cpp's rpm.
fn build_rpm(b: &Build) -> Result<()> {
    ui::head(format!("Building the .rpm of {}...", b.pkg));
    let (rpm_version, rpm_release) = b.version.split_once('+').unwrap_or((b.version, "1"));
    let tree = b.root.join("opt/strata").join(backend_name(b.backend));
    let excludes = if b.pkg == CORE {
        String::new()
    } else {
        // The engine's own libraries and Terminal are not requirements of the system, nor provided by it.
        let dir = backend_name(b.backend);
        format!(
            "%global __provides_exclude_from ^/opt/strata/{dir}/.*$\n\
             %global __requires_exclude_from ^/opt/strata/{dir}/terminal/.*$\n\
             %global __requires_exclude ^(({})\\.so|/opt/strata/{dir}/)\n",
            private_stems(&tree)
        )
    };
    let lines = match unpacked_dist(b.work) {
        _ if b.pkg == CORE => rpm_relations(None, b.version, b.release),
        Some(dist) => rpm_runtime_relations(b.backend, b.version, b.release, &dist),
        None => rpm_relations(Some(b.backend), b.version, b.release),
    };
    let relations: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let spec = format!(
        "Name:           {pkg}\n\
         Version:        {rpm_version}\n\
         Release:        {rpm_release}\n\
         Summary:        {summary}\n\
         License:        {license}\n\
         {relations}\
         \n\
         %global debug_package %{{nil}}\n\
         %global __strip /bin/true\n\
         %global __os_install_post %{{nil}}\n\
         %global _build_id_links none\n\
         %global _binary_payload w6T0.xzdio\n\
         {excludes}\
         \n\
         %description\n\
         {long}\n\
         \n\
         %install\n\
         cp -a '{root}/.' %{{buildroot}}/\n\
         \n\
         %post\n\
         {post}\n\
         \n\
         %files\n\
         {files}",
        pkg = b.pkg,
        relations = relations,
        summary = b.summary,
        license = rpm_license(b.root, b.pkg)?,
        long = b.long,
        root = b.root.display(),
        post = postinst(b.pkg),
        files = rpm_files(b.root, b.pkg, b.backend),
    );
    let spec_path = b.work.join(format!("{}.spec", b.pkg));
    fs::write(&spec_path, spec)?;
    let file_name = b
        .file
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    run_cmd(
        cmd("rpmbuild")
            .args(["-bb", "--quiet", "--target", RPM_ARCH])
            .arg("--define")
            .arg(format!("_topdir {}", b.work.join("rpmbuild").display()))
            .arg("--define")
            .arg(format!("_dbpath {}", b.work.join("rpmdb").display()))
            .arg("--define")
            .arg(format!(
                "_rpmdir {}",
                b.file.parent().unwrap_or(Path::new(".")).display()
            ))
            .arg("--define")
            .arg(format!("_rpmfilename {file_name}"))
            .arg(&spec_path),
    )
    .context("rpmbuild")
}

/// The bundled libraries' stems (`libcublas.so.13` gives `libcublas`), regex-escaped and joined by `|`.
fn private_stems(tree: &Path) -> String {
    // The links into the runtime count: the system does not provide them either.
    let mut files = walk(tree);
    files.extend(walk_links(tree));
    let stems: BTreeSet<String> = files
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| n.contains(".so"))
        .filter_map(|n| n.split(".so").next().map(str::to_string))
        .map(|stem| stem.chars().flat_map(regex_escape).collect())
        .collect();
    stems.into_iter().collect::<Vec<_>>().join("|")
}

/// `c`, with a backslash before it when a regular expression reads it as syntax.
fn regex_escape(c: char) -> Vec<char> {
    if "\\.+*?()[]{}|^$".contains(c) {
        vec!['\\', c]
    } else {
        vec![c]
    }
}

/// The `%files` lines of a package: each payload folder or file, and the texts, by their paths. Only what the
/// package holds, since rpmbuild stops at a line with no match.
fn rpm_files(root: &Path, pkg: &str, backend: Backend) -> String {
    let mut paths: Vec<String> = Vec::new();
    if pkg == CORE {
        paths.extend(core_texts("").into_iter().map(|(rel, _)| rel));
    } else {
        let dir = backend_name(backend);
        for part in ["engine", "shapes", ".kpack", "terminal", "bin/strata"] {
            paths.push(format!("opt/strata/{dir}/{part}"));
        }
        paths.push(format!("usr/share/doc/{pkg}"));
        paths.push(format!("usr/share/private-ai/licenses/{pkg}"));
        paths.push(format!("usr/share/private-ai/strata/versions/{pkg}"));
    }
    paths
        .into_iter()
        .filter(|rel| fs::symlink_metadata(root.join(rel)).is_ok())
        .map(|rel| format!("/{rel}\n"))
        .collect()
}

/// One package's inputs to the .deb build.
struct Deb<'a> {
    root: &'a Path,
    pkg: &'a str,
    version: &'a str,
    maintainer: &'a str,
    file: &'a Path,
    summary: &'a str,
    long: &'a str,
    depends: &'a str,
    breaks: Option<&'a str>,
}

/// The .deb of one package: its control file, the maintainer script and the archive.
fn build_deb(d: &Deb) -> Result<()> {
    ui::head(format!("Building the .deb of {}...", d.pkg));
    let installed_size = output(cmd("du").args(["-sk", "--exclude=DEBIAN"]).arg(d.root))
        .and_then(|s| s.split_whitespace().next().map(str::to_string))
        .unwrap_or_default();
    let mut control = format!(
        "Package: {}\nVersion: {}\nArchitecture: {DEB_ARCH}\nMaintainer: {}\nInstalled-Size: {installed_size}\n",
        d.pkg, d.version, d.maintainer
    );
    if !d.depends.is_empty() {
        control.push_str(&format!("Depends: {}\n", d.depends));
    }
    if let Some(breaks) = d.breaks {
        control.push_str(&format!("Breaks: {breaks}\n"));
    }
    control.push_str(&format!(
        "Section: utils\nPriority: optional\nDescription: {}\n",
        d.summary
    ));
    for line in d.long.lines() {
        control.push_str(&format!(" {line}\n"));
    }
    let debian = d.root.join("DEBIAN");
    fs::create_dir_all(&debian)?;
    fs::write(debian.join("control"), control)?;
    let script = debian.join("postinst");
    fs::write(&script, postinst(d.pkg))?;
    set_mode(&script, 0o755)?;
    // xz, slower than zstd but smaller: GitHub limits the size of a release asset.
    let status = cmd("dpkg-deb")
        .args(["--root-owner-group", "-Zxz", "-z6", "--build"])
        .arg(d.root)
        .arg(d.file)
        .stdout(std::process::Stdio::null())
        .status()?;
    util::remove_all(&debian)?;
    if !status.success() {
        bail!("dpkg-deb failed ({status})");
    }
    Ok(())
}

/// Sets the modes of a staged tree as a package carries them: folders 0755, files without group or other
/// write.
fn normalise(root: &Path) -> Result<()> {
    let mut todo = vec![root.to_path_buf()];
    while let Some(d) = todo.pop() {
        set_mode(&d, 0o755)?;
        for e in fs::read_dir(&d)?.flatten() {
            let p = e.path();
            let kind = e.file_type()?;
            if kind.is_dir() {
                todo.push(p);
            } else if kind.is_file() {
                let mode = fs::metadata(&p)?.permissions().mode();
                set_mode(&p, mode & !0o022)?;
            }
        }
    }
    Ok(())
}
