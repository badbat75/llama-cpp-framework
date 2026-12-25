use super::{bundle, check};
use crate::common::util::repo_root;
use std::path::{Path, PathBuf};

/// What the files of both MSIs import and neither holds, Windows' own part of
/// it: the import tables of the installed llama.cpp v1.2.0 (ROCm, CUDA, Vulkan)
/// and framework 2.99.9, read on 2026-12-25 (of the `api-ms-win-*` two), with `psapi`, which
/// LLVM's `libomp.dll` imports, an `ext-ms-win-*`, and `combase`, which
/// `pai-manager.exe` imports since for `CoTaskMemFree`.
const WINDOWS_TODAY: [&str; 24] = [
    "ADVAPI32.dll",
    "api-ms-win-core-synch-l1-2-0.dll",
    "api-ms-win-crt-runtime-l1-1-0.dll",
    "authz.dll",
    "bcryptprimitives.dll",
    "CFGMGR32.dll",
    "combase.dll",
    "CRYPT32.dll",
    "ext-ms-win-ntuser-window-l1-1-0.dll",
    "GDI32.dll",
    "iphlpapi.dll",
    "KERNEL32.dll",
    "netapi32.dll",
    "ntdll.dll",
    "ole32.dll",
    "OLEAUT32.dll",
    "PSAPI.DLL",
    "SETUPAPI.dll",
    "SHELL32.dll",
    "SHLWAPI.dll",
    "USER32.dll",
    "VERSION.dll",
    "WS2_32.dll",
    "kernel32.dll",
];

fn file(path: &str, imports: &[&str]) -> (PathBuf, Vec<String>) {
    (
        PathBuf::from(path),
        imports.iter().map(|i| i.to_string()).collect(),
    )
}

#[test]
fn cl1_an_import_nobody_brings_is_refused_with_the_file_that_asks_for_it() {
    // Visual Studio puts the first four in System32 of a build machine too.
    for missing in [
        "libomp140.x86_64.dll",
        "MSVCP140.dll",
        "VCRUNTIME140_1.dll",
        "VCOMP140.DLL",
        "MSVCP140D.dll",
        "ucrtbased.dll",
        "strange.dll",
    ] {
        let files = [
            file("bin/llama-server.exe", &["KERNEL32.dll", "ggml-base.dll"]),
            file("bin/ggml-base.dll", &["KERNEL32.dll", missing]),
        ];
        let said = check(&files)
            .err()
            .unwrap_or_else(|| panic!("{missing} is let through"))
            .to_string();
        assert!(
            said.contains(missing) && said.contains("ggml-base.dll"),
            "{said}"
        );
    }
}

#[test]
fn cl1_a_staged_library_is_found_whatever_its_case() {
    let files = [
        file("bin/ggml-base.dll", &["MSVCP140.dll", "libomp.dll"]),
        file("bin/msvcp140.dll", &["KERNEL32.dll"]),
        file("bin/libomp.dll", &["KERNEL32.dll", "PSAPI.DLL"]),
    ];
    check(&files).unwrap();
}

#[test]
fn cl1_the_windows_libraries_of_todays_packages_pass() {
    check(&[file("bin/all.dll", &WINDOWS_TODAY)]).unwrap();
}

/// The imports of the fixture's files, by name.
fn imports(path: &Path) -> anyhow::Result<Vec<String>> {
    let names: &[&str] = match path.file_name().unwrap().to_str().unwrap() {
        "ggml-base.dll" => &["KERNEL32.dll", "MSVCP140.dll", "other.dll"],
        "msvcp140.dll" | "MSVCP140.dll" => &["VCRUNTIME140_1.dll"],
        _ => &[],
    };
    Ok(names.iter().map(|n| n.to_string()).collect())
}

#[test]
fn cl2_bundle_brings_an_imported_library_and_what_it_imports_and_nothing_else() {
    let root = std::env::temp_dir().join(format!("xtask-bundle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (bin, from) = (root.join("bin"), root.join("from"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&from).unwrap();
    std::fs::write(bin.join("ggml-base.dll"), "staged").unwrap();
    std::fs::write(bin.join("other.dll"), "staged").unwrap();
    for name in [
        "msvcp140.dll",
        "vcruntime140_1.dll",
        "concrt140.dll",
        "other.dll",
    ] {
        std::fs::write(from.join(name), "source").unwrap();
    }
    let find = |name: &str| Some(from.join(name.to_ascii_lowercase())).filter(|p| p.is_file());
    bundle(&bin, find, imports).unwrap();

    let mut names: Vec<String> = std::fs::read_dir(&bin)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_lowercase())
        .collect();
    names.sort();
    let other = std::fs::read_to_string(bin.join("other.dll")).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(
        names,
        [
            "ggml-base.dll",
            "msvcp140.dll",
            "other.dll",
            "vcruntime140_1.dll"
        ]
    );
    assert_eq!(other, "staged", "a staged file was replaced");
}

/// The package phase builds on Windows alone, so its order is read as text: both products are
/// staged, then get their runtimes, which their licences and the check then see, before the
/// engine's tree is split.
#[test]
fn cl1_the_package_phase_brings_the_runtimes_then_checks_both_products() {
    let source = std::fs::read_to_string(repo_root().join("xtask/src/windows/package.rs")).unwrap();
    let code: String = source
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .map(|l| format!("{l}\n"))
        .collect();
    let after = |at: usize, step: &str| {
        at + code[at..]
            .find(step)
            .unwrap_or_else(|| panic!("windows/package.rs: no `{step}` in its place"))
    };
    let staged = after(0, "msi::CARGO_EXES");
    let bundled = after(staged, "windows_imports::bundle(");
    after(bundled, "licenses::libraries_under(&stage)");
    let checked = after(bundled, "windows_imports::check(");
    after(checked, "defines.extend(split_backends(");
}
