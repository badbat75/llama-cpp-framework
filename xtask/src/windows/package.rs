//! Package phase on Windows (cargo run -p xtask -- package [llama|framework]):
//! two MSIs, each staged on its own under build\windows\staging\: llama.cpp's
//! (the llama.cpp build, the GPU runtimes the backends load, copied out of the
//! dists, and its defaults) and the framework's (pai, pai-manager, pai-bff),
//! built into .\dist\ with the WiX Toolset pinned in
//! installer\wix-toolset.psd1 and validated. installer\AGENTS.md says what
//! each MSI does with its tree.

use super::build_llama::load_build_env;
use super::WinConfig;
use crate::common::dlopened;
use crate::common::licenses;
use crate::common::llvm_openmp;
use crate::common::msi;
use crate::common::ui;
use crate::common::util::{self, cmd, gfx_arch, run as run_cmd};
use crate::common::vc_runtime;
use crate::common::version;
use crate::common::versions_share;
use crate::common::windows_imports::{self, is_pe};
use crate::Product;
use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Instant;

const GIB: u64 = 1 << 30;

/// The staging tree of the engine's GPU backend `sdk`, beside the engine's.
fn backend_stage(stage: &Path, sdk: &str) -> PathBuf {
    let mut name = stage.file_name().unwrap_or_default().to_os_string();
    name.push(format!("-{sdk}"));
    stage.with_file_name(name)
}

/// Moves the files of each GPU backend out of `stage` into its own tree, and
/// returns the `.wxs` defines naming the trees made. Refuses a file left with
/// the engine, or with another backend, that imports a backend's: it could
/// not load where the user leaves that backend out.
fn split_backends(
    stage: &Path,
    files: &[PathBuf],
    bundled: &BTreeMap<&str, Vec<String>>,
) -> Result<Vec<(&'static str, String)>> {
    let mut owners = Vec::new();
    for f in files {
        let rel = f.strip_prefix(stage)?;
        owners.push((f, rel, msi::backend_of(&rel.to_string_lossy(), bundled)));
    }
    let library_owner: BTreeMap<String, &str> = owners
        .iter()
        .filter_map(|(f, _, o)| Some((name_of(f).to_ascii_lowercase(), (*o)?)))
        .collect();
    for (f, rel, owner) in owners.iter().filter(|(f, ..)| is_pe(f)) {
        let image = pe_image_size(f)?;
        if !msi::windows_loads_image(image) {
            bail!(
                "{} is an image of {image} bytes: Windows does not load one this large (error 193), and llama.cpp would start without that backend. Options: fewer HIP targets (GpuTargets), or --offload-compress missing from the build (xtask/cmake/windows.toml)",
                rel.display()
            );
        }
        for import in pe_imports(f)? {
            let needs = library_owner.get(&import.to_ascii_lowercase()).copied();
            if needs.is_some() && needs != *owner {
                bail!(
                    "{} is installed with {} but imports {import}, installed with {}: it could not load without that component",
                    rel.display(),
                    owner.unwrap_or("llama.cpp"),
                    needs.unwrap_or_default()
                );
            }
        }
    }
    let mut made = BTreeSet::new();
    for (f, rel, owner) in owners {
        let Some(sdk) = owner else { continue };
        let to = backend_stage(stage, sdk).join(rel);
        std::fs::create_dir_all(to.parent().context("a staged file has a folder")?)?;
        std::fs::rename(f, &to).with_context(|| format!("moving {}", f.display()))?;
        made.insert(sdk);
    }
    Ok(msi::BACKENDS
        .iter()
        .filter(|(sdk, ..)| made.contains(sdk))
        .map(|(sdk, _, _, var)| (*var, backend_stage(stage, sdk).display().to_string()))
        .collect())
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Every file under `dir`, recursively, hidden ones included.
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// The files directly in `dir`.
fn files_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect()
        })
        .unwrap_or_default()
}

/// Is there a file in `dir` named `<prefix>*<suffix>` (case ignored, as
/// Windows does)?
fn any_like(dir: &Path, prefix: &str, suffix: &str) -> bool {
    let (p, s) = (prefix.to_ascii_lowercase(), suffix.to_ascii_lowercase());
    files_in(dir).iter().any(|f| {
        let n = name_of(f).to_ascii_lowercase();
        n.len() >= p.len() + s.len() && n.starts_with(&p) && n.ends_with(&s)
    })
}

/// Copies a file or a directory tree into `dest_dir`, under its own name.
fn copy_into(src: &Path, dest_dir: &Path) -> Result<()> {
    let dest = dest_dir.join(src.file_name().unwrap_or_default());
    if src.is_dir() {
        std::fs::create_dir_all(&dest)?;
        for e in std::fs::read_dir(src)?.flatten() {
            copy_into(&e.path(), &dest)?;
        }
    } else {
        std::fs::copy(src, &dest)
            .with_context(|| format!("copying {} to {}", src.display(), dest.display()))?;
    }
    Ok(())
}

fn size_mib(dir: &Path) -> u64 {
    walk(dir)
        .iter()
        .filter_map(|f| std::fs::metadata(f).ok())
        .map(|m| m.len())
        .sum::<u64>()
        / (1 << 20)
}

/// The OpenSSL DLL names a binary mentions (`libcrypto-N-x64.dll`,
/// `libssl-N-x64.dll`), read from its raw bytes in chunks: ggml-hip.dll alone
/// is huge. The search for the prefix gates the match, so only the few chunks
/// that could hold a name are looked at; the overlap carried between chunks is
/// longer than any name, so one straddling a boundary is still seen.
fn openssl_imports(path: &Path) -> Result<BTreeSet<String>> {
    const OVERLAP: usize = 64;
    let mut found = BTreeSet::new();
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 4 << 20];
    let mut chunk: Vec<u8> = Vec::new();
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        chunk.extend_from_slice(&buf[..n]);
        for prefix in [&b"libcrypto-"[..], &b"libssl-"[..]] {
            let mut i = 0;
            while let Some(pos) = find(&chunk[i..], prefix) {
                let start = i + pos;
                if let Some(name) = openssl_name_at(&chunk[start..], prefix.len()) {
                    found.insert(name);
                }
                i = start + 1;
            }
        }
        let keep = chunk.len().min(OVERLAP);
        chunk.drain(..chunk.len() - keep);
    }
    Ok(found)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// `(?:libcrypto|libssl)-\d+-x64\.dll` at the start of `s`.
fn openssl_name_at(s: &[u8], prefix_len: usize) -> Option<String> {
    let digits = s[prefix_len..]
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .count();
    if digits == 0 {
        return None;
    }
    let end = prefix_len + digits;
    let tail = b"-x64.dll";
    (s.len() >= end + tail.len() && &s[end..end + tail.len()] == tail)
        .then(|| String::from_utf8_lossy(&s[..end + tail.len()]).into_owned())
}

/// `SizeOfImage` of a PE image: what the Windows loader maps, not the file's
/// size.
pub(super) fn pe_image_size(path: &Path) -> Result<u32> {
    let mut f = std::fs::File::open(path)?;
    let mut read_u32 = |off: u64| -> Result<u32> {
        let mut b = [0u8; 4];
        f.seek(SeekFrom::Start(off))?;
        f.read_exact(&mut b)?;
        Ok(u32::from_le_bytes(b))
    };
    let pe = read_u32(0x3C)? as u64;
    read_u32(pe + 24 + 56)
}

/// The DLL names a PE32+ image imports, normal and delay-load. A table that
/// cannot be read is an error naming the file, never "imports nothing".
pub(super) fn pe_imports(path: &Path) -> Result<Vec<String>> {
    read_pe_imports(path).with_context(|| format!("reading what {} imports", path.display()))
}

/// Read from the import directories. Headers only: ggml-hip.dll is huge.
fn read_pe_imports(path: &Path) -> Result<Vec<String>> {
    let mut f = std::fs::File::open(path)?;
    let mut rd = |off: u64, n: usize| -> Result<Vec<u8>> {
        f.seek(SeekFrom::Start(off))?;
        let mut b = vec![0u8; n];
        f.read_exact(&mut b)?;
        Ok(b)
    };
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);

    let pe = u32_at(&rd(0x3C, 4)?, 0) as u64;
    let coff = rd(pe, 24)?;
    let section_count = u16_at(&coff, 6) as u64;
    let opt_size = u16_at(&coff, 20) as u64;
    let opt = pe + 24;
    let opt_hdr = rd(opt, opt_size as usize)?;
    if !opt_hdr.starts_with(&0x20Bu16.to_le_bytes()) {
        bail!("not a 64-bit image (PE32+)");
    }
    // (VirtualSize, VirtualAddress, SizeOfRawData, PointerToRawData)
    let mut sections = Vec::new();
    for i in 0..section_count {
        let s = rd(opt + opt_size + 40 * i + 8, 16)?;
        sections.push((
            u32_at(&s, 0) as u64,
            u32_at(&s, 4) as u64,
            u32_at(&s, 8) as u64,
            u32_at(&s, 12) as u64,
        ));
    }
    let to_offset = |rva: u64| {
        sections
            .iter()
            .find(|(vsize, vaddr, raw, _)| rva >= *vaddr && rva < vaddr + (*vsize).max(*raw))
            .map(|(_, vaddr, _, ptr)| rva - vaddr + ptr)
            .context("its import table points outside the file's sections")
    };

    let mut names = Vec::new();
    // Data directory 1 = imports (20-byte descriptors, name RVA at +12),
    // 13 = delay imports (32-byte descriptors, name RVA at +4); each table
    // ends at a descriptor with no name.
    for (index, size, name_at) in [(1u64, 20u64, 12u64), (13, 32, 4)] {
        let dir_off = 112 + 8 * index as usize;
        if dir_off + 4 > opt_hdr.len() {
            continue;
        }
        let rva = u32_at(&opt_hdr, dir_off) as u64;
        if rva == 0 {
            continue;
        }
        let table = to_offset(rva)?;
        for i in 0.. {
            let name_rva = u32_at(&rd(table + size * i + name_at, 4)?, 0) as u64;
            if name_rva == 0 {
                break;
            }
            let mut name = Vec::new();
            let mut at = to_offset(name_rva)?;
            loop {
                let b = rd(at, 1)?[0];
                if b == 0 {
                    break;
                }
                name.push(b);
                at += 1;
            }
            names.push(String::from_utf8_lossy(&name).into_owned());
        }
    }
    Ok(names)
}

/// Base64 of the UTF-16LE text, what powershell.exe -EncodedCommand decodes.
fn encoded_command(text: &str) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                out.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn read_script(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
}

/// The custom actions' script as an -EncodedCommand value: no script file to
/// extract at install time, no quoting of a script body.
fn script_command(path: &Path) -> Result<String> {
    Ok(text_command(&read_script(path)?))
}

/// The same for a script's text. Comment-only and blank lines are dropped to
/// keep the command line short.
pub(super) fn text_command(text: &str) -> String {
    let body: Vec<&str> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !(t.is_empty() || t.starts_with('#'))
        })
        .collect();
    encoded_command(&body.join("\n"))
}

/// The WiX Toolset that builds the MSIs.
pub(super) struct Wix {
    exe: PathBuf,
    /// The extensions as wix takes them, `<name>/<version>`.
    extensions: Vec<String>,
}

/// WiX, checked BEFORE staging: a missing tool or an unaccepted EULA costs
/// seconds, not a staging run. Resolution: --wix, then the configured one,
/// then PATH and the dotnet tools directory. Adds an extension it lacks.
pub(super) fn ready_wix(cfg: &WinConfig, wix_arg: Option<PathBuf>) -> Result<Wix> {
    let pin = super::wix_pin()?;
    let exe = [wix_arg, Some(PathBuf::from(&cfg.wix_exe)).filter(|p| !p.as_os_str().is_empty()), super::find_wix()]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
        .with_context(|| {
            format!(
                "WiX Toolset not found. Run scripts\\00-install-prerequisites.ps1 (it installs WiX {} as a dotnet tool), then cargo run -p xtask -- configure.",
                pin.version
            )
        })?;
    let version =
        super::wix_version(&exe).with_context(|| format!("{} --version failed", exe.display()))?;
    if version != pin.version {
        ui::warn(format!(
            "WiX {version} at {} is not the pinned {} (installer\\wix-toolset.psd1)",
            exe.display(),
            pin.version
        ));
    }
    // Any command but --version doubles as the EULA check (v7+: WIX7015 until
    // `wix eula accept wix7`); this never accepts it on the user's behalf.
    let list = cmd(&exe).args(["extension", "list", "-g"]).output()?;
    let list_text = format!(
        "{}{}",
        String::from_utf8_lossy(&list.stdout),
        String::from_utf8_lossy(&list.stderr)
    );
    let list_text = match msi::wix_extension_list(list.status.success(), &list_text) {
        msi::WixExtensionList::Listed(text) => text,
        msi::WixExtensionList::EulaNeeded => bail!(
            "WiX {version} needs its EULA accepted once per user before it builds anything. Read it (https://opensourcemaintenancefee.org), then run: wix eula accept {}",
            pin.eula_id
        ),
        msi::WixExtensionList::Failed(text) => {
            bail!("wix extension list failed: {}", text.trim())
        }
    };
    let mut extensions = Vec::new();
    for ext in &pin.extensions {
        let want = format!("{ext} {version}");
        let present = list_text.lines().any(|l| {
            l.starts_with(&want)
                && !l[want.len()..]
                    .chars()
                    .next()
                    .map(|c| c.is_alphanumeric() || c == '_')
                    .unwrap_or(false)
        });
        let extension = format!("{ext}/{version}");
        if !present {
            ui::warn(format!("Adding WiX extension {extension}..."));
            run_cmd(cmd(&exe).args(["extension", "add", "-g", &extension]))?;
        }
        extensions.push(extension);
    }
    ui::head(format!("WiX:               {version} ({})", exe.display()));
    Ok(Wix { exe, extensions })
}

/// Builds `out_file` from `wxs` and validates it; `obj` is the folder of the
/// intermediates, removed at the end. `check_size` refuses, by the MSI's name
/// and bytes, one that is too large. Returns the bytes.
pub(super) fn build_msi(
    wix: &Wix,
    wxs: &Path,
    obj: &Path,
    defines: &[(&str, String)],
    out_file: &Path,
    check_size: impl Fn(&str, u64) -> Result<()>,
) -> Result<u64> {
    // The .wixpdb (debug symbols of the package) goes with the
    // intermediates, not beside the .msi in dist\.
    let mut c = cmd(&wix.exe);
    c.args(["build", "-arch", "x64", "-intermediatefolder"])
        .arg(obj)
        .arg("-pdb")
        .arg(obj.join("package.wixpdb"))
        .arg("-o")
        .arg(out_file);
    for ext in &wix.extensions {
        c.arg("-ext").arg(ext);
    }
    // In a response file: the scripts together are longer than a command
    // line may be.
    std::fs::create_dir_all(obj)?;
    let response = obj.join("defines.rsp");
    std::fs::write(&response, msi::wix_defines(defines)?)?;
    c.arg(format!("@{}", response.display())).arg(wxs);

    util::remove_all(out_file)?;
    let t = Instant::now();
    run_cmd(&mut c)?;
    let secs = t.elapsed().as_secs();
    ui::dim(format!("wix build: {:02}:{:02}", secs / 60, secs % 60));

    // The package must stay ONE file (embedded cabinets): fail rather than
    // publish what cannot upload.
    let bytes = std::fs::metadata(out_file)?.len();
    check_size(&name_of(out_file), bytes)?;

    // ICE validation; the suppressed ICEs, and why, are in installer\AGENTS.md.
    ui::head("Validating the MSI (ICE)...");
    run_cmd(
        cmd(&wix.exe)
            .args(["msi", "validate", "-sice", "ICE61"])
            .arg(out_file),
    )?;
    let _ = util::remove_all(obj);
    Ok(bytes)
}

/// Builds the installers' starter (`msi::starter_build`) and checks that it
/// loads where nothing is installed yet: the path of the DLL.
pub(super) fn build_starter(build_root: &Path) -> Result<PathBuf> {
    let build = msi::starter_build(build_root);
    ui::head("Building the installers' starter...");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    run_cmd(
        cmd(cargo)
            .current_dir(util::repo_root())
            .args(&build.args)
            .envs(build.env),
    )?;
    windows_imports::check(&[(PathBuf::from(msi::STARTER_DLL), pe_imports(&build.dll)?)])?;
    Ok(build.dll)
}

pub fn run(product: Option<Product>, keep_staging: bool, wix_arg: Option<PathBuf>) -> Result<()> {
    let (cfg, dists) = load_build_env()?; // cmake --install needs the VS env
    let repo = util::repo_root();

    // ── Versions ────────────────────────────────────────────────────────
    // The framework's MSI requires llama.cpp at the release it was built
    // against, so both need a release checkout, or a build number, whose
    // release is the newest reachable from it: an MSI version holds no ref,
    // so only the file name carries it.
    let framework_version = version::framework()?;
    let (release, build_ref) = version::llama_build_and_ref(Path::new(&cfg.llama_cpp_dir))?;
    let llama_version = msi::product_version(&release)?;
    let llama_build = match build_ref {
        Some(r) => format!("{release}+{r}"),
        None => release,
    };

    // Architecture token for the package name (native 64-bit build).
    let is_arm = ["PROCESSOR_ARCHITEW6432", "PROCESSOR_ARCHITECTURE"]
        .iter()
        .find_map(|v| std::env::var(v).ok())
        .map(|a| a.eq_ignore_ascii_case("ARM64"))
        .unwrap_or(false);
    let arch = if is_arm { "arm64" } else { "x64" };

    ui::head(format!("Framework version: {framework_version}"));
    ui::head(format!("llama.cpp release: {llama_build}"));
    ui::head(format!("Architecture:      {arch}"));

    let wix = ready_wix(&cfg, wix_arg)?;

    let build_root = util::build_root();
    let out_dir = repo.join("dist");
    std::fs::create_dir_all(&out_dir)?;
    let starter = build_starter(&build_root)?;

    for product in msi::products(product) {
        let stage = msi::staging_dir(&build_root, product);
        let stage_bin = stage.join("bin");
        util::remove_all(&stage)?;
        std::fs::create_dir_all(&stage_bin)?;

        // ── Stage the product ───────────────────────────────────────────
        let mut defines: Vec<(&str, String)> = Vec::new();
        let mut hip_root = None;
        // What the bundling takes from each dist, by label (llama.cpp's MSI).
        let mut bundled: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (sdk, ..) in msi::BACKENDS {
            util::remove_all(&backend_stage(&stage, sdk))?;
        }
        if product == Product::Llama {
            let build_dir = build_root.join("llama.cpp-cmake");
            ui::head("Staging llama.cpp binaries...");
            run_cmd(
                cmd("cmake")
                    .arg("--install")
                    .arg(&build_dir)
                    .arg("--prefix")
                    .arg(&stage),
            )?;

            // llama.cpp's own test harnesses (test-*.exe): unit tests, not
            // part of an installed engine. The C headers go too: the installer does not ship them, and the
            // MSI harvests the staging tree whole.
            let tests: Vec<PathBuf> = files_in(&stage_bin)
                .into_iter()
                .filter(|p| {
                    let n = name_of(p).to_ascii_lowercase();
                    n.starts_with("test") && n.ends_with(".exe")
                })
                .collect();
            if !tests.is_empty() {
                let bytes: u64 = tests
                    .iter()
                    .filter_map(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len())
                    .sum();
                for t in &tests {
                    std::fs::remove_file(t)?;
                }
                ui::dim(format!(
                    "Pruned {} llama.cpp test binaries ({:.1} MB)",
                    tests.len(),
                    bytes as f64 / (1 << 20) as f64
                ));
            }
            util::remove_all(&stage.join("include"))?;

            // ── The OpenSSL runtime next to llama-server.exe ────────────────────
            // llama-server links OpenSSL dynamically; on a machine without OpenSSL
            // it fails at load, so those DLLs ship in bin\ (the application dir wins
            // the DLL search order). The ABI-versioned names are read from EVERY
            // staged .exe and .dll, not a name pattern: llama.cpp moves its imports
            // between DLLs (llama-server.exe is a thin launcher of
            // llama-server-impl.dll since v0.2.0).
            let mut ssl_sources: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for bin in walk(&stage_bin).into_iter().filter(|p| is_pe(p)) {
                for name in openssl_imports(&bin)? {
                    ssl_sources.entry(name).or_default().push(name_of(&bin));
                }
            }
            if ssl_sources.is_empty() {
                bail!("No OpenSSL import names found in ANY staged binary: import scan broken or llama.cpp stopped linking OpenSSL; refusing to package a server that may not start on clean machines");
            }
            for (name, users) in &ssl_sources {
                let src = Path::new(&cfg.openssl_dir).join("bin").join(name);
                if !src.is_file() {
                    bail!(
                        "OpenSSL runtime {name} not found in {}\\bin, but {} imports it and would fail to load on machines without OpenSSL",
                        cfg.openssl_dir,
                        users.join(", ")
                    );
                }
                std::fs::copy(&src, stage_bin.join(name))?;
                ui::dim(format!(
                    "Staged {name} (OpenSSL runtime, imported by {})",
                    users.join(", ")
                ));
            }

            // ── Bundle the GPU runtimes ─────────────────────────────────────────
            // The import closure of the staged binaries, restricted to what
            // resolves inside a dist (ROCm, CUDA, Vulkan SDK with the loader the
            // prerequisites put in its Runtime\): the C++ and OpenMP runtimes come after
            // both products are staged, and what is left is Windows' own, checked there.
            // Flat in bin\, next to llama-server.exe, which
            // precedes System32 in the search order, so the bundled amdhip64_*.dll
            // also wins over the driver's copy and the dist's rocBLAS never runs
            // against the DRIVER's HIP runtime (the mix that aborts BF16/F16 models on
            // gfx1201 at the first prefill batch).
            hip_root = Some(PathBuf::from(&cfg.hip_path))
                .filter(|p| !cfg.hip_path.is_empty() && p.is_dir());
            let mut runtime_dirs: Vec<(&str, Vec<PathBuf>)> = Vec::new();
            if let Some(h) = &hip_root {
                runtime_dirs.push(("ROCm", vec![h.join("bin")]));
            }
            if let Some(c) = dists.find_cuda() {
                runtime_dirs.push(("CUDA", vec![c.join(r"bin\x64"), c.join("bin")]));
            }
            if let Some(v) = dists.find_vulkan() {
                runtime_dirs.push(("Vulkan", vec![v.join("Bin"), v.join("Runtime")]));
            }

            ui::head("Bundling the GPU runtimes...");
            let mut pending: VecDeque<PathBuf> = files_in(&stage_bin)
                .into_iter()
                .filter(|p| is_pe(p))
                .collect();
            while let Some(bin) = pending.pop_front() {
                for name in pe_imports(&bin)? {
                    let dest = stage_bin.join(&name);
                    if dest.exists() {
                        continue;
                    }
                    for (dist, dirs) in &runtime_dirs {
                        let Some(src) = dirs.iter().map(|d| d.join(&name)).find(|p| p.is_file())
                        else {
                            continue;
                        };
                        std::fs::copy(&src, &dest)?;
                        pending.push_back(dest);
                        bundled.entry(dist).or_default().push(name.clone());
                        break;
                    }
                }
            }

            // A backend whose runtime did not resolve would be dropped silently by
            // ggml on every machine that lacks the SDK, which is every machine but
            // this one.
            for (backend, prefix, suffix) in [
                ("ggml-hip.dll", "hipblas", ".dll"),
                ("ggml-cuda.dll", "cublas64_", ".dll"),
            ] {
                let runtime_present = if prefix == "hipblas" {
                    stage_bin.join("hipblas.dll").is_file()
                } else {
                    any_like(&stage_bin, prefix, suffix)
                };
                if stage_bin.join(backend).is_file() && !runtime_present {
                    bail!(
                        "{backend} is staged but {prefix}{} was not found in its dist under {}; refusing to package a backend that cannot load",
                        if prefix == "hipblas" { ".dll" } else { "*.dll" },
                        dists.root.display()
                    );
                }
            }
            // Not every machine has a loader of its own, whatever its driver: this one
            // resolved a stranger's copy through PATH, so the backend lived on that.
            if stage_bin.join("ggml-vulkan.dll").is_file()
                && !stage_bin.join("vulkan-1.dll").is_file()
            {
                bail!(
                    "ggml-vulkan.dll is staged but vulkan-1.dll was not found in the Runtime directory of a Vulkan SDK under {}; run scripts\\00-install-prerequisites.ps1, which puts it there",
                    dists.root.display()
                );
            }

            // What no import table shows, ROCm only:
            //   - amd_comgr*.dll: the HIP runtime asks for it by bare name at run
            //     time, and System32 holds the DRIVER's build (with a Ryzen iGPU
            //     visible that mix makes hipGetDeviceCount fail).
            //   - the profiler's attach family (rocprofiler-sdk*.dll): the
            //     register LoadLibrarys them at attach time
            //     (`ROCP_TOOL_ATTACH=1`), an import of no staged binary, so the
            //     walk above never stages them; they join beside the register
            //     with their own import closure.
            //   - the kernel stores: rocBLAS and hipBLASLt load their precompiled
            //     kernels per GPU architecture from rocblas\library and
            //     hipblaslt\library beside the DLLs, and the kpack archives sit in
            //     <dist>\.kpack, which is <bin>\..\.kpack here as there. Only the BLAS
            //     archives, and only the architectures this build targets; entries
            //     that name no architecture are shared and always copied.
            if let Some(hip) = hip_root
                .as_ref()
                .filter(|_| any_like(&stage_bin, "amdhip64_", ".dll"))
            {
                let hip_bin = hip.join("bin");
                for f in files_in(&hip_bin) {
                    let n = name_of(&f);
                    let l = n.to_ascii_lowercase();
                    if l.starts_with("amd_comgr") && l.ends_with(".dll") {
                        std::fs::copy(&f, stage_bin.join(&n))?;
                        bundled.entry("ROCm").or_default().push(n);
                    }
                }
                // All it adds is ROCm's: the attach family and what that imports.
                let before: BTreeSet<String> =
                    files_in(&stage_bin).iter().map(|p| name_of(p)).collect();
                dlopened::with_dlopened(&stage_bin, &hip_bin, pe_imports)?;
                for name in files_in(&stage_bin).iter().map(|p| name_of(p)) {
                    if !before.contains(&name) {
                        bundled.entry("ROCm").or_default().push(name);
                    }
                }
                let targets: BTreeSet<String> = cfg
                    .gpu_targets
                    .split(';')
                    .filter(|t| !t.is_empty())
                    .map(|t| t.to_ascii_lowercase())
                    .collect();
                let wanted = |name: &str| {
                    gfx_arch(name)
                        .map(|a| targets.contains(&a.to_ascii_lowercase()))
                        .unwrap_or(true)
                };
                for sub in [r"rocblas\library", r"hipblaslt\library"] {
                    let from = hip_bin.join(sub);
                    let Ok(rd) = std::fs::read_dir(&from) else {
                        continue;
                    };
                    let to = stage_bin.join(sub);
                    std::fs::create_dir_all(&to)?;
                    for e in rd.flatten() {
                        if wanted(&e.file_name().to_string_lossy()) {
                            copy_into(&e.path(), &to)?;
                        }
                    }
                    ui::dim(format!("  {sub}: {} MiB", size_mib(&to)));
                }
                let kpack = hip.join(".kpack");
                if kpack.is_dir() {
                    let to = stage.join(".kpack");
                    std::fs::create_dir_all(&to)?;
                    for f in files_in(&kpack) {
                        let n = name_of(&f);
                        if n.starts_with("blas_lib_") && n.ends_with(".kpack") && wanted(&n) {
                            std::fs::copy(&f, to.join(&n))?;
                        }
                    }
                    ui::dim(format!("  .kpack: {} MiB", size_mib(&to)));
                }
            }
            for (dist, _) in &runtime_dirs {
                let mut names = bundled.get(dist).cloned().unwrap_or_default();
                names.sort();
                let what = if names.is_empty() {
                    "nothing to bundle (its runtime is a system library)".to_string()
                } else {
                    names.join(", ")
                };
                ui::dim(format!("  {dist}: {what}"));
            }

            // The engine's defaults, read-only in share\defaults\: the MSI
            // copies each into %ProgramData%\llama.cpp\config\ when missing.
            let defaults = stage.join("share").join("defaults");
            std::fs::create_dir_all(&defaults)?;
            for (name, text) in msi::engine_defaults() {
                std::fs::write(defaults.join(name), text)?;
            }

            // The architectures the engine supports, in share\architectures.txt
            // (the MSI harvests share\**), where `llama_architectures_file_in`
            // reads them (LA1).
            crate::common::architectures::stage(
                &stage.join("share"),
                Path::new(&cfg.llama_cpp_dir),
            )?;

            // The installed versions, one file per engine and bundled runtime
            // in share\versions\, named as the Linux package: the web service
            // reads that folder (`pai_core::bff_cfg::versions_dir`,
            // `ARCHITECTURE.md` slice 13). A runtime is listed when the
            // bundling above took a library from its dist; its version is the
            // dist folder's name, empty when the dist sits outside the layout
            // (the reader answers no version for an empty file).
            let mut versions: Vec<(String, Option<String>)> = Vec::new();
            for (label, sdk, dist) in [
                ("ROCm", "rocm", hip_root.clone()),
                ("CUDA", "cuda", dists.find_cuda()),
                ("Vulkan", "vulkan", dists.find_vulkan()),
            ] {
                if !bundled.get(label).is_some_and(|names| !names.is_empty()) {
                    continue;
                }
                versions.push((
                    versions_share::runtime_package(sdk),
                    dist.as_deref().and_then(versions_share::dist_version),
                ));
            }
            let versions: Vec<(&str, Option<&str>)> = versions
                .iter()
                .map(|(package, version)| (package.as_str(), version.as_deref()))
                .collect();
            versions_share::stage(
                &stage.join("share").join("versions"),
                versions_share::ENGINE_NAME,
                &llama_version,
                &versions,
            )?;
            defines.extend([
                ("Version", llama_version.clone()),
                ("HasLib", (stage.join("lib").exists() as u8).to_string()),
                (
                    "HasKpack",
                    (stage.join(".kpack").exists() as u8).to_string(),
                ),
                (
                    "RemoveInstancesCmd",
                    script_command(&repo.join(r"installer\msi-remove-instances.ps1"))?,
                ),
                (
                    "StopInstancesCmd",
                    script_command(&repo.join(r"installer\msi-stop-instances.ps1"))?,
                ),
                (
                    "StartInstancesCmd",
                    script_command(&repo.join(r"installer\msi-start-instances.ps1"))?,
                ),
            ]);
        } else {
            crate::common::bench_share::stage(&stage.join("share").join("benchmarks"))?;
            crate::common::strings_share::stage(&stage.join("share").join("strings"))?;
            // ── The cargo workspace's executables ───────────────────────
            // Straight from cargo's release output, into bin\ where they are
            // installed: the staging tree is the installed tree, file for file.
            for exe in msi::CARGO_EXES {
                let built = build_root.join(r"cargo-target\release").join(exe);
                if !built.is_file() {
                    bail!(
                        "{exe} not found at {}. Run cargo run -p xtask -- build first.",
                        built.display()
                    );
                }
                std::fs::copy(&built, stage_bin.join(exe))?;
                ui::dim(format!("Staged {exe}"));
            }
            // The first install's bff.ini, a file of its own component
            // (installer\private-ai-framework.wxs): staged outside bin\ and share\.
            let config = stage.join("config");
            std::fs::create_dir_all(&config)?;
            std::fs::write(
                config.join("bff.ini"),
                format!(
                    "[Bff]\r\nBind = localhost\r\nPort = {}\r\n",
                    crate::common::INSTALL_LISTEN.port()
                ),
            )?;
            std::fs::write(config.join("gateway.ini"), msi::GATEWAY_INI)?;
            defines.extend([
                ("Version", framework_version.clone()),
                ("LlamaCppMin", llama_version.clone()),
                (
                    "StopProcessesCmd",
                    script_command(&repo.join(r"installer\msi-stop-processes.ps1"))?,
                ),
            ]);
        }

        // ── The C++ and OpenMP runtimes, then the guard ─────────────────
        // The clean Windows this installs on has neither. Whatever a staged
        // file still needs after this, and Windows does not have, stops here.
        let redist = vc_runtime::redist_dir(std::env::var_os("VCToolsRedistDir").as_deref())?;
        let openmp_pin = llvm_openmp::pinned()?;
        let openmp = (product == Product::Llama)
            .then(|| llvm_openmp::find(&dists.root, &openmp_pin))
            .transpose()?;
        windows_imports::bundle(
            &stage_bin,
            |name| match &openmp {
                Some(dir) if name.eq_ignore_ascii_case(llvm_openmp::DLL) => {
                    Some(dir.join(llvm_openmp::DLL))
                }
                _ => vc_runtime::find(&redist, name),
            },
            pe_imports,
        )?;
        // The copy, not the dist's file again: that one may change after `find`.
        llvm_openmp::check_staged(&stage_bin, &openmp_pin)?;
        let mut staged = Vec::new();
        for file in walk(&stage).into_iter().filter(|p| is_pe(p)) {
            staged.push((file.strip_prefix(&stage)?.to_path_buf(), pe_imports(&file)?));
        }
        windows_imports::check(&staged)?;

        // The icon (the Apps list entry, the Start Menu shortcut, the MSI's
        // own): generated, not checked in; regenerated here if it went missing.
        let resources = repo.join("resources");
        let ico = resources.join("llama.ico");
        if !ico.is_file() {
            ui::head("llama.ico missing: regenerating from the llama.cpp webui logo...");
            if !resources.join(r"node_modules\sharp-ico").is_dir() {
                let npm = util::which("npm")
                    .context("npm not found: node + npm generate resources\\llama.ico")?;
                run_cmd(cmd(npm).current_dir(&resources).args([
                    "install",
                    "--no-save",
                    "sharp",
                    "sharp-ico",
                ]))?;
            }
            run_cmd(
                cmd("node")
                    .current_dir(&resources)
                    .arg("generate-llama-ico.mjs"),
            )?;
        }
        std::fs::copy(&ico, stage_bin.join("llama.ico"))?;

        // ── Licences ────────────────────────────────────────────────────
        let sources = licenses::Sources {
            llama_cpp: PathBuf::from(&cfg.llama_cpp_dir),
            rocm: hip_root.clone(),
            cuda: dists.find_cuda(),
            openssl: (!cfg.openssl_dir.is_empty()).then(|| PathBuf::from(&cfg.openssl_dir)),
            ..Default::default()
        };
        let share = stage.join("share");
        // The starter is in the MSI's Binary table, not in the tree.
        let mut libraries = licenses::libraries_under(&stage);
        libraries.push(msi::STARTER_DLL.to_string());
        let entries = licenses::stage(
            &share,
            &libraries,
            &sources,
            product,
            licenses::product_ships_web_ui(product),
        )?;
        let read_text = |p: &Path| -> Result<String> {
            let bytes = std::fs::read(p).with_context(|| format!("reading {}", p.display()))?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        };
        // The page's own text is the product's licence: llama.cpp's LICENSE
        // for the engine's MSI, the repo's for the framework's.
        let own = if product == Product::Llama {
            read_text(&sources.llama_cpp.join("LICENSE"))?
        } else {
            read_text(&repo.join("LICENSE"))?
        };
        let bundles_cuda = entries.iter().any(|e| e.file == licenses::CUDA_EULA_FILE);
        let eula = if bundles_cuda {
            Some(read_text(
                &share.join("licenses").join(licenses::CUDA_EULA_FILE),
            )?)
        } else {
            None
        };
        // Beside the intermediates: it is shown by the installer, not installed.
        let license_rtf = stage.with_extension("license.rtf");
        std::fs::write(
            &license_rtf,
            licenses::installer_page(
                &entries,
                &own,
                eula.as_deref(),
                product,
                licenses::product_ships_web_ui(product),
            ),
        )?;

        // ── The MSI ─────────────────────────────────────────────────────
        // llama.cpp-v1.0.0-x64.msi and private-ai-framework-v2.99.1-x64.msi:
        // each named by its own version only.
        let installer =
            msi::file_name(product, &framework_version, &llama_build, arch, cfg.minimal);
        let out_file = out_dir.join(&installer);
        let wxs = repo.join(msi::wxs(product));
        let obj = stage.with_extension("wix-obj");

        let files = walk(&stage);
        let payload: u64 = files
            .iter()
            .filter_map(|f| std::fs::metadata(f).ok())
            .map(|m| m.len())
            .sum();
        defines.extend([
            ("StagingDir", stage.display().to_string()),
            ("EstimatedSizeKb", payload.div_ceil(1024).to_string()),
            ("LicenseRtf", license_rtf.display().to_string()),
            ("StarterDll", starter.display().to_string()),
        ]);
        let check = read_script(&repo.join(r"installer\msi-check-data-roots.ps1"))?;
        for (name, text) in msi::data_roots_vars(msi::wxs(product), &check) {
            defines.push((name, text_command(&text)));
        }
        if product == Product::Llama {
            // Last, so everything above saw one tree: each GPU backend moves
            // to a tree of its own, the one its feature installs.
            defines.extend(split_backends(&stage, &files, &bundled)?);
        }
        ui::head(format!(
            "Building {installer} ({:.2} GB of payload, {} files)...",
            payload as f64 / GIB as f64,
            files.len()
        ));
        let t = Instant::now();
        let msi_bytes = build_msi(&wix, &wxs, &obj, &defines, &out_file, |file, bytes| {
            let options = "fewer HIP targets (GpuTargets), a higher compression level, or splitting the ROCm kernel stores into a separate package";
            msi::check_size(file, bytes, options)
        })?;
        if !keep_staging {
            util::remove_all(&stage)?;
            for (sdk, ..) in msi::BACKENDS {
                util::remove_all(&backend_stage(&stage, sdk))?;
            }
        }
        let secs = t.elapsed().as_secs();
        ui::say("");
        ui::ok(format!(
            "Installer created: {} ({:.1} MB, {:02}:{:02})",
            out_file.display(),
            msi_bytes as f64 / (1 << 20) as f64,
            secs / 60,
            secs % 60
        ));
        ui::say("");
    }
    Ok(())
}

#[cfg(test)]
#[path = "built_msi_tests.rs"]
mod built_msi_tests;

#[cfg(test)]
#[path = "pe_imports_tests.rs"]
mod pe_imports_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_like_powershell() {
        // [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes('ab'))
        assert_eq!(encoded_command("ab"), "YQBiAA==");
        assert_eq!(encoded_command("abc"), "YQBiAGMA");
    }

    #[test]
    fn finds_openssl_names() {
        let s = b"libssl-3-x64.dll";
        assert_eq!(openssl_name_at(s, 7).as_deref(), Some("libssl-3-x64.dll"));
        assert_eq!(openssl_name_at(b"libssl--x64.dll", 7), None);
    }
}
