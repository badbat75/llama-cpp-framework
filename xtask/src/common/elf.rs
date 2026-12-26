//! The checks on Linux programs and libraries, on `readelf` texts, so they run on
//! either OS (ARCHITECTURE.md (12), "S13", point 3).

// Nothing calls these until S13f and S13g build Linux's Strata with them.
#![allow(dead_code)]

use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The base system's libraries, on every Linux, containers included.
const BASE: &[&str] = &[
    "ld-linux-x86-64.so.2",
    "libc.so.6",
    "libm.so.6",
    "libdl.so.2",
    "libpthread.so.0",
    "librt.so.1",
    "libutil.so.1",
    "libresolv.so.2",
    "libgcc_s.so.1",
    "libstdc++.so.6",
];

/// How the names of the GPU driver's libraries, and of glibc's NSS modules, start.
/// `libhsa-runtime64` is not one: the package carries it.
const DRIVER: &[&str] = &[
    "libnss_",
    "libcuda.so",
    "libnvidia-",
    "libnvcuvid.so",
    "libze_intel_gpu.so",
    "libze_loader.so",
    "libigdrcl.so",
    "libOpenCL.so",
    "libvulkan.so",
    "libGLX",
    "libEGL",
    "libamdgpu",
    "libdrm.so",
    "libdrm_amdgpu.so",
];

/// A library found in one of the folders searched.
pub struct Library {
    pub path: PathBuf,
    /// Its `readelf -dW` text.
    pub dynamic: String,
}

/// The libraries to put beside `programs` (name, `readelf -dW` text), by name:
/// their `NEEDED` walked to the end, plus `opened`, the ones loaded by name. The
/// base system's and the driver's are left out; any other name `find` does not
/// have is an error.
pub fn closure(
    programs: &[(&str, &str)],
    opened: &[&str],
    find: &mut dyn FnMut(&str) -> Result<Option<Library>>,
) -> Result<BTreeMap<String, PathBuf>> {
    let mut wanted: Vec<(String, String)> = Vec::new();
    for (program, dynamic) in programs {
        for name in needed(program, dynamic)? {
            wanted.push((name, program.to_string()));
        }
    }
    for name in opened {
        wanted.push((name.to_string(), "a program that opens it".to_string()));
    }
    let mut found = BTreeMap::new();
    while let Some((name, by)) = wanted.pop() {
        if BASE.contains(&name.as_str())
            || DRIVER.iter().any(|start| name.starts_with(start))
            || found.contains_key(&name)
        {
            continue;
        }
        let library = find(&name)?
            .with_context(|| format!("no library {name}, needed by {by}, in the folders"))?;
        for next in needed(&name, &library.dynamic)? {
            wanted.push((next, name.clone()));
        }
        found.insert(name, library.path);
    }
    Ok(found)
}

/// The `NEEDED` names of a `readelf -dW` text.
fn needed(file: &str, dynamic: &str) -> Result<Vec<String>> {
    check_dynamic(file, dynamic)?;
    Ok(entries(dynamic, "(NEEDED)").map(str::to_string).collect())
}

/// Refuses a text that is not `readelf -dW`'s of a file with a dynamic section.
fn check_dynamic(file: &str, dynamic: &str) -> Result<()> {
    ensure!(
        dynamic.contains("Dynamic section at offset"),
        "{file}: no dynamic section in its readelf text"
    );
    Ok(())
}

/// The bracketed value of each line of `dynamic` with this tag.
fn entries<'a>(dynamic: &'a str, tag: &'a str) -> impl Iterator<Item = &'a str> {
    dynamic
        .lines()
        .filter(move |line| line.contains(tag))
        .filter_map(|line| line.split_once('[')?.1.rsplit_once(']'))
        .map(|(value, _)| value)
}

/// Refuses `file` unless the RUNPATH in its `readelf -dW` text is `$ORIGIN` alone,
/// and any RPATH beside it too.
pub fn check_runpath(file: &str, dynamic: &str) -> Result<()> {
    if let Some(path) = entries(dynamic, "(RPATH)").find(|path| *path != "$ORIGIN") {
        bail!("{file}: its RPATH is [{path}], not $ORIGIN alone");
    }
    match entries(dynamic, "(RUNPATH)").next() {
        Some("$ORIGIN") => Ok(()),
        Some(path) => bail!("{file}: its RUNPATH is [{path}], not $ORIGIN alone"),
        None => bail!("{file}: no RUNPATH, it must be $ORIGIN"),
    }
}

/// Refuses a split program that links `librccl` or imports `hipMemcpy(3D)?Peer*`:
/// its `readelf -dW` and `readelf --dyn-syms -W` texts.
pub fn check_split(file: &str, dynamic: &str, symbols: &str) -> Result<()> {
    if let Some(name) = needed(file, dynamic)?
        .iter()
        .find(|name| name.starts_with("librccl"))
    {
        bail!("{file}: a split program links {name}");
    }
    ensure!(
        symbols.contains("Symbol table '.dynsym'"),
        "{file}: no dynamic symbols in its readelf text"
    );
    let peer = symbols
        .lines()
        .filter(|line| line.split_whitespace().any(|word| word == "UND"))
        .flat_map(str::split_whitespace)
        .find(|word| word.starts_with("hipMemcpyPeer") || word.starts_with("hipMemcpy3DPeer"));
    if let Some(name) = peer {
        bail!("{file}: a split program imports {name}");
    }
    Ok(())
}

/// Refuses `file` unless its `readelf -lW` text shows a stack that is not executable.
pub fn check_stack(file: &str, segments: &str) -> Result<()> {
    // Type, offset, two addresses, two sizes, the flags, the alignment.
    let flags = segments
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .find(|words| words.first() == Some(&"GNU_STACK"))
        .and_then(|words| words.get(6).copied());
    ensure!(
        flags == Some("RW"),
        "{file}: its stack is executable, or no GNU_STACK header says it is not"
    );
    Ok(())
}

#[cfg(test)]
#[path = "elf_tests.rs"]
mod tests;
