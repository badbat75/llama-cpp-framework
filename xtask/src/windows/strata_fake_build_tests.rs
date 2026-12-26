//! `installer/ci/strata_fake_build.ps1` (S10f11): the stand-in build the CI's Strata MSI is
//! packaged from. Here because it reads the config and a program's imports as `package strata`
//! does: what the script lays is put through the package's own steps, all but WiX.

use super::package::{pe_image_size, pe_imports};
use super::WinConfig;
use crate::common::dists::Dists;
use crate::common::licenses::{strata_installer_page, Sources};
use crate::common::llvm_openmp;
use crate::common::strata::{layout, StrataSection, HIP_ARCHS};
use crate::common::strata_msi::{
    builds, check_images, defines, files_under, licences, stage_backend, stage_core, Libraries,
    Package,
};
use crate::common::strata_package::{check_clone, package_name, package_version, CORE};
use crate::common::util::repo_root;
use crate::common::windows_imports::is_pe;
use crate::Backend;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A new folder for the run, removed when the test ends.
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        // Git's objects are read-only.
        let _ = crate::common::util::remove_all(&self.0);
    }
}

/// The builds, the dists and the config the script leaves are what `package strata` takes, with
/// no card, no SDK and no git identity, as on the runner after `configure --minimal`.
#[test]
fn s10f11_the_strata_fake_build_script_run_leaves_what_our_packaging_takes() {
    let script = repo_root().join("installer/ci/strata_fake_build.ps1");
    assert!(script.is_file(), "there is no {}", script.display());
    let dir = Scratch(std::env::temp_dir().join(format!("xtask-s10f11-{}", std::process::id())));
    let dir = &dir.0;
    let (root, dist_root) = (dir.join("build"), dir.join("dists"));
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&dist_root).unwrap();

    let terminal = dir.join("terminal");
    write(&terminal.join("serve/server.py"), "the real server");
    write(&terminal.join("bin/strata.cmd"), "@rem");
    write(&terminal.join("python/version.txt"), "3");

    // What `configure --minimal` records: no ROCm dist, the card families as anywhere.
    let config = dir.join("config-build.psd1");
    let minimal = WinConfig {
        dist_root: dist_root.display().to_string(),
        minimal: true,
        strata: Some(StrataSection {
            gpu_targets: HIP_ARCHS.into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    fs::write(&config, minimal.text()).unwrap();

    let out = Command::new("pwsh")
        .args(["-NoProfile", "-NonInteractive"])
        .args(["-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-BuildRoot")
        .arg(&root)
        .arg("-Config")
        .arg(&config)
        .arg("-Terminal")
        .arg(&terminal)
        .env("GIT_CONFIG_GLOBAL", "NUL")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("pwsh");
    let said = String::from_utf8_lossy(&out.stdout);
    let failed = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}{failed}");

    let cfg = WinConfig::from_text(&fs::read_to_string(&config).unwrap());
    assert_eq!(cfg.dist_root, dist_root.display().to_string());
    assert!(cfg.minimal, "the config lost what configure recorded");
    let hip = PathBuf::from(cfg.strata_part(Backend::Hip).unwrap().hip_path);
    assert!(hip.starts_with(&dist_root), "{}", hip.display());
    let dists = Dists::resolve(Some(&dist_root), None).unwrap();
    let cuda = dists.find_cuda().expect("a CUDA dist the package finds");

    let found = builds(&root, None).unwrap();
    assert_eq!(found.len(), 2, "both backends");
    let empty = dir.join("no-redist");
    fs::create_dir_all(&empty).unwrap();
    let pin = llvm_openmp::pinned().unwrap();
    let mut trees = Vec::new();
    for (backend, info) in &found {
        check_clone(&layout(&root, *backend).clone, info).unwrap();
        let unpacked = dir.join("unpacked").join(package_name(*backend));
        fs::create_dir_all(&unpacked).unwrap();
        let system = std::env::var_os("SystemRoot").unwrap();
        let tar = Command::new(Path::new(&system).join(r"System32\tar.exe"))
            .arg("-xf")
            .arg(&info.terminal_archive)
            .arg("-C")
            .arg(&unpacked)
            .status()
            .unwrap();
        assert!(tar.success(), "{}", info.terminal_archive.display());
        let held: Vec<PathBuf> = fs::read_dir(&unpacked)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert!(
            held.len() == 1 && held[0].is_dir(),
            "the Terminal's zip holds one folder: {held:?}"
        );
        let libraries = Libraries {
            dist: match backend {
                Backend::Hip => &hip,
                Backend::Cuda => &cuda,
            },
            redist: &empty,
            openmp: &empty,
            openmp_pin: &pin,
        };
        let tree = dir.join("staging").join(package_name(*backend));
        stage_backend(&tree, *backend, info, &held[0], &libraries, pe_imports).unwrap();
        trees.push((*backend, tree));
    }

    let llama = dir.join("llama.cpp");
    write(&llama.join("LICENSE"), "MIT");
    let sources = Sources {
        llama_cpp: llama,
        rocm: Some(hip.clone()),
        cuda: Some(cuda.clone()),
        ..Default::default()
    };
    let tag = &found[0].1.tag;
    let version = package_version(tag).unwrap();
    let core = dir.join("staging").join(CORE);
    let clone = layout(&root, Backend::Hip).clone;
    let entries = stage_core(&core, &version, &trees, &sources, &clone).unwrap();
    let license_rtf = dir.join("license.rtf");
    strata_installer_page(&licences(&core), &entries).unwrap();
    let package = Package {
        tag,
        framework: "9.9.9",
        core: &core,
        trees: &trees,
        license_rtf: &license_rtf,
        payload: 1,
    };
    defines(&package, str::to_string).unwrap();
    let mut images = Vec::new();
    for (_, tree) in &trees {
        for file in files_under(tree).unwrap() {
            if is_pe(&file) {
                images.push((file.clone(), pe_image_size(&file).unwrap()));
            }
        }
    }
    check_images(&images).unwrap();

    // What strata_instance.ps1 asks of the installed tree.
    let hip_tree = trees[0].1.join("hip");
    assert!(hip_tree.join("engine/strata.exe").is_file());
    let record = fs::read_to_string(hip_tree.join("engine/BUILD.json")).unwrap();
    let record: serde_json::Value = serde_json::from_str(&record).unwrap();
    assert!(
        record["lib_dirs"].to_string().contains("rocm/bin"),
        "{record}"
    );
    let server = fs::read_to_string(hip_tree.join("terminal/current/serve/server.py")).unwrap();
    let fake = fs::read_to_string(repo_root().join("installer/ci/strata_fake_server.py")).unwrap();
    assert_eq!(server, fake, "the Terminal does not run the fake server");
}
