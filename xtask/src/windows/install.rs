//! Install phase on Windows (cargo run -p xtask -- install): installs the
//! newest MSI of llama.cpp the package phase left in .\dist\, then the newest
//! of the framework, then the newest of Strata with both backends (only what
//! is there; or the files given, at most one of each, the engine first), each
//! with msiexec, basic UI: a progress bar and the UAC prompt the per-machine
//! package needs (/qn would show none and fail unelevated). A one-backend
//! Strata MSI is taken only when `--backend` or the file names it. A first
//! install, an upgrade and a same-version repackage are one command, the MSI's
//! MajorUpgrade (AllowSameVersionUpgrades). A downgrade, which the MSI
//! refuses, removes the installed version of that product first (basic UI,
//! so the framework's user data under %LOCALAPPDATA%\private-ai and the
//! engine's %ProgramData%\llama.cpp are kept: installer\AGENTS.md; the
//! engine's and Strata's with KEEPINSTANCES=1, so their instance services
//! stay).
//!
//! Running programs need no check here: the package's StopProcesses custom
//! action stops the configurator and llama-server before files are replaced.
//! A first install takes every feature, an upgrade the installed ones (a
//! one-backend Strata MSI its own backend), into the recorded InstallDir (or
//! the default directory); for another choice run the .msi itself, with its
//! full UI.

use crate::common::msi;
use crate::common::ui;
use crate::common::util::{self, cmd, output};
use crate::{Backend, Product};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

fn name(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// One REG_SZ value of a product's Apps entry, None when the entry or value
/// is absent.
fn reg_value(key: &str, value: &str) -> Option<String> {
    let text = output(cmd("reg").args(["query", key, "/v", value, "/reg:64"]))?;
    // "    <name>    REG_SZ    <data>"
    text.lines().find_map(|l| {
        let rest = l
            .trim()
            .strip_prefix(value)?
            .trim_start()
            .strip_prefix("REG_SZ")?;
        Some(rest.trim().to_string())
    })
}

/// msiexec, waited for; 0 and 3010 (success, restart required) succeed.
fn msiexec(args: &[String], log: &Path) -> Result<()> {
    let mut c = cmd("msiexec");
    c.args(args).arg("/norestart").arg("/l*v").arg(log);
    let status = c.status().context("cannot run msiexec")?;
    match status.code() {
        Some(0) => Ok(()),
        Some(3010) => {
            ui::warn("Windows asks for a restart to finish replacing files in use");
            Ok(())
        }
        Some(1602) => bail!("cancelled"),
        code => bail!(
            "msiexec failed (exit {}), see {}",
            code.map_or("none".into(), |c| c.to_string()),
            log.display()
        ),
    }
}

#[cfg(test)]
thread_local! {
    /// The folder a test of this thread reads in place of .\dist\.
    static TEST_DIST: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Where the packages are.
fn dist_dir() -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = TEST_DIST.with(|d| d.borrow().clone()) {
        return dir;
    }
    util::repo_root().join("dist")
}

pub fn run(dry_run: bool, product: Option<Product>, files: Vec<PathBuf>) -> Result<()> {
    let out_dir = dist_dir();
    let plan: Vec<PathBuf> = if files.is_empty() {
        msi::install_plan(&out_dir)
            .into_iter()
            .filter(|msi| {
                product
                    .is_none_or(|want| msi::msi_product(&name(msi)).is_some_and(|(p, _)| p == want))
            })
            .collect()
    } else {
        for f in &files {
            if !f.is_file() {
                bail!("not an .msi: {}", f.display());
            }
        }
        msi::files_plan(&files)?
            .iter()
            .map(|f| util::absolute(f))
            .collect()
    };
    // A bare install names the one-backend Strata files it leaves, unless
    // the full MSI it takes is as new.
    let mut left = Vec::new();
    if files.is_empty() && product.is_none() {
        let names: Vec<String> = plan.iter().map(|msi| name(msi)).collect();
        let full = names
            .iter()
            .find_map(|n| msi::strata_msi(n))
            .map(|(_, v)| v);
        for backend in [Backend::Hip, Backend::Cuda] {
            for msi in msi::strata_backend_plan(&out_dir, backend) {
                let file = name(&msi);
                let newer = msi::strata_msi(&file)
                    .is_some_and(|(_, v)| full.is_none_or(|f| util::vercmp(v, f).is_gt()));
                if newer {
                    let (flag, other) = flags(backend);
                    left.push(format!(
                        "{file} is not installed: cargo run -p xtask -- install strata --backend {flag} does, and removes the {other} backend where it is installed"
                    ));
                }
            }
        }
    }
    if plan.is_empty() {
        if !left.is_empty() {
            bail!("nothing installed: {}", left.join("\n"));
        }
        bail!(
            "nothing to install: no llama.cpp, private-ai-framework or strata .msi in {}. Run cargo run -p xtask -- package first.",
            out_dir.display()
        );
    }
    for line in left {
        ui::warn(line);
    }
    install_all(&plan, dry_run)
}

/// A backend as `--backend` names it, and the other one.
fn flags(backend: Backend) -> (&'static str, &'static str) {
    match backend {
        Backend::Hip => ("hip", "cuda"),
        Backend::Cuda => ("cuda", "hip"),
    }
}

/// `install strata`: the newest MSI with both backends, or the newest of `backend` alone.
pub fn run_strata(dry_run: bool, backend: Option<Backend>) -> Result<()> {
    let out_dir = dist_dir();
    let plan = match backend {
        Some(backend) => msi::strata_backend_plan(&out_dir, backend),
        None => msi::install_plan(&out_dir)
            .into_iter()
            .filter(|msi| msi::strata_msi(&name(msi)).is_some())
            .collect(),
    };
    if plan.is_empty() {
        let flag = match backend {
            None => "",
            Some(Backend::Hip) => " --backend hip",
            Some(Backend::Cuda) => " --backend cuda",
        };
        bail!(
            "nothing to install: no {} in {}. Run cargo run -p xtask -- package strata{flag} first.",
            msi::strata_file_name("<version>", backend, "x64"),
            out_dir.display()
        );
    }
    install_all(&plan, dry_run)
}

fn install_all(plan: &[PathBuf], dry_run: bool) -> Result<()> {
    let logs = util::build_root();
    std::fs::create_dir_all(&logs)?;
    for msi in plan {
        install(msi, dry_run, &logs)?;
    }
    if dry_run {
        ui::dim("(dry run: nothing installed)");
    }
    Ok(())
}

/// One MSI: a downgrade removes that product's installed version first.
fn install(msi: &Path, dry_run: bool, logs: &Path) -> Result<()> {
    let file = name(msi);
    // None is Strata.
    let product = msi::msi_product(&file);
    let (key, new_version) = match &product {
        Some((product, version)) => (msi::uninstall_key(*product), version.clone()),
        None => msi::apps_entry(&file).with_context(|| {
            format!(
                "{file} is not named as xtask package names an MSI ({})",
                msi::MSI_NAMES
            )
        })?,
    };
    let product = product.map(|(product, _)| product);
    let tag = match product {
        Some(Product::Llama) => "llama.cpp",
        Some(Product::Framework) => "private-ai-framework",
        None => "strata",
    };
    let old_version = reg_value(key, "DisplayVersion").unwrap_or_default();

    ui::head(format!("Package:   {file}"));
    ui::head(format!(
        "Installed: {}",
        if old_version.is_empty() {
            "none"
        } else {
            &old_version
        }
    ));

    if let Some((Some(backend), _)) = msi::strata_msi(&file) {
        let (own, other) = flags(backend);
        ui::warn(format!(
            "This MSI holds {own} alone: installing it removes the {other} backend where it is installed"
        ));
    }

    // ── Downgrade: the MSI refuses it, so the installed version goes first ──
    let uninstall = reg_value(key, "UninstallString").unwrap_or_default();
    let runs = match product {
        Some(product) => msi::runs_over(msi, &new_version, &old_version, &uninstall, |code| {
            msi::removal_args(product, code)
        })?,
        None => msi::install_runs(msi, &old_version, &uninstall)?,
    };
    // Two runs: the removal, then the install.
    if runs.len() > 1 {
        ui::warn(format!(
            "Downgrade: {tag} {old_version} is removed first (its data kept)"
        ));
        // The removal forgets the chosen features: the install takes the MSI's defaults.
        if let Some((backend, _)) = msi::strata_msi(&file) {
            let backends = match backend {
                None => "hip and cuda",
                Some(Backend::Hip) => "hip",
                Some(Backend::Cuda) => "cuda",
            };
            ui::warn(format!(
                "Backends installed: {backends}; for another choice run the .msi itself"
            ));
        }
    }

    for args in &runs {
        ui::head(format!(
            "Running: msiexec {} /norestart /l*v <log>",
            args.join(" ")
        ));
    }
    if dry_run {
        return Ok(());
    }
    for args in &runs {
        let step = match args.first().map(String::as_str) {
            Some("/x") => "uninstall",
            _ => "install",
        };
        msiexec(args, &logs.join(format!("msi-{step}-{tag}.log")))?;
    }

    let version = reg_value(key, "DisplayVersion").unwrap_or_default();
    if version != new_version {
        bail!(
            "the Apps entry of {tag} reports '{}', the package is {new_version}",
            if version.is_empty() {
                "nothing"
            } else {
                &version
            }
        );
    }
    ui::say("");
    ui::ok(format!("{tag} {new_version} installed"));
    ui::say("");
    Ok(())
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
