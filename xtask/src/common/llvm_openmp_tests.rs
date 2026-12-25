use super::{check_staged, cmake_arg, find, moved, pin, Pin};
use crate::common::util::repo_root;
use std::path::{Path, PathBuf};

const FILES: [&str; 3] = ["libomp.dll", "libomp.lib", "omp.h"];

/// The SHA-256 of `abc`, what `lay` writes in every file.
const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

/// The pin of a 1.2.3 whose files are `lay`'s.
fn abc_pin() -> Pin {
    Pin {
        version: "1.2.3".into(),
        url: String::new(),
        sha256: String::new(),
        dll_sha256: ABC.into(),
        lib_sha256: ABC.into(),
    }
}

/// The three files of `version` under `root`.
fn lay(root: &Path, version: &str) -> PathBuf {
    let dir = root.join("LLVM-OpenMP").join(version).join("windows");
    std::fs::create_dir_all(&dir).unwrap();
    for file in FILES {
        std::fs::write(dir.join(file), "abc").unwrap();
    }
    dir
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo_root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn cl2_the_committed_pin_names_a_release_of_llvm_and_its_hash() {
    let pin = pin(&read("installer/llvm-openmp.psd1")).unwrap();
    assert!(
        pin.version.split('.').count() == 3
            && pin.version.split('.').all(|n| n.parse::<u32>().is_ok()),
        "{pin:?}"
    );
    let release = format!(
        "https://github.com/llvm/llvm-project/releases/download/llvmorg-{}/",
        pin.version
    );
    assert!(
        pin.url.starts_with(&release) && pin.url.ends_with(".tar.xz"),
        "{pin:?}"
    );
    for hash in [&pin.sha256, &pin.dll_sha256, &pin.lib_sha256] {
        let hex = |c: u8| matches!(c, b'0'..=b'9' | b'a'..=b'f');
        assert!(hash.len() == 64 && hash.bytes().all(hex), "{pin:?}");
    }
}

#[test]
fn cl2_a_pin_without_a_key_names_it() {
    let lines = [
        ("Version", "    Version = '1.2.3'\n"),
        ("Url", "    Url = 'https://example.org/a.tar.xz'\n"),
        ("Sha256", "    Sha256 = '00'\n"),
        ("DllSha256", "    DllSha256 = '01'\n"),
        ("LibSha256", "    LibSha256 = '02'\n"),
    ];
    for (key, line) in lines {
        let text: String = lines.iter().map(|(_, l)| *l).collect();
        let said = pin(&format!("@{{\n{}}}\n", text.replace(line, "")))
            .unwrap_err()
            .to_string();
        assert!(said.contains(key), "{said}");
    }
}

#[test]
fn cl2_an_empty_hash_in_the_pin_is_refused_and_named() {
    let whole = "@{
    Version = '1.2.3'
    Url = 'https://example.org/a.tar.xz'
    Sha256 = '00'
    DllSha256 = '01'
    LibSha256 = '02'
}";
    for (key, line) in [
        ("DllSha256", "DllSha256 = '01'"),
        ("LibSha256", "LibSha256 = '02'"),
    ] {
        let text = whole.replace(line, &format!("{key} = ''"));
        let said = pin(&text).expect_err(&format!("an empty {key} is taken"));
        assert!(said.to_string().contains(key), "{said}");
    }
}

#[test]
fn cl2_a_missing_file_of_the_pinned_version_is_named() {
    let root = std::env::temp_dir().join(format!("xtask-openmp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // A newer version beside it, complete, is not the pinned one.
    lay(&root, "1.2.4");
    let dir = lay(&root, "1.2.3");
    let whole = find(&root, &abc_pin());
    let without = FILES.map(|file| {
        std::fs::remove_file(dir.join(file)).unwrap();
        let said = find(&root, &abc_pin()).map_err(|e| e.to_string());
        std::fs::write(dir.join(file), "abc").unwrap();
        said
    });
    std::fs::remove_dir_all(&root).unwrap();

    assert_eq!(whole.unwrap(), dir);
    for (file, said) in FILES.iter().zip(without) {
        let said = said.expect_err("a dist without one of its files is taken");
        assert!(said.contains(file) && said.contains("1.2.3"), "{said}");
    }
}

/// Any user can write the dist folder: what goes into the MSI is known by its hash.
#[test]
fn cl2_a_swapped_file_is_refused_and_named() {
    let root = std::env::temp_dir().join(format!("xtask-openmp-swap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = lay(&root, "1.2.3");
    let swapped = ["libomp.dll", "libomp.lib"].map(|file| {
        std::fs::write(dir.join(file), "abd").unwrap();
        let said = find(&root, &abc_pin()).map_err(|e| e.to_string());
        std::fs::write(dir.join(file), "abc").unwrap();
        (file, said)
    });
    std::fs::remove_dir_all(&root).unwrap();

    for (file, said) in swapped {
        let said = said.expect_err(&format!("a swapped {file} is taken"));
        assert!(
            said.contains(file) && said.contains("00-install-prerequisites.ps1"),
            "{said}"
        );
    }
}

/// The staged copy is what enters the MSI, wherever it came from.
#[test]
fn cl2_a_staged_runtime_that_is_not_the_pinned_one_is_refused() {
    let bin = std::env::temp_dir().join(format!("xtask-openmp-staged-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&bin);
    std::fs::create_dir_all(&bin).unwrap();
    let missing = check_staged(&bin, &abc_pin());
    std::fs::write(bin.join("libomp.dll"), "abc").unwrap();
    let pinned = check_staged(&bin, &abc_pin());
    std::fs::write(bin.join("libomp.dll"), "abd").unwrap();
    let swapped = check_staged(&bin, &abc_pin());
    std::fs::remove_dir_all(&bin).unwrap();

    missing.expect("a missing one is the import guard's to refuse");
    pinned.expect("the pinned one is refused");
    let said = swapped.expect_err("a swapped one is taken").to_string();
    assert!(said.contains("libomp.dll"), "{said}");
}

/// The package phase packages on Windows alone, so it is read as text.
#[test]
fn cl2_the_package_checks_the_staged_runtime_after_the_bundle() {
    let code = read("xtask/src/windows/package.rs");
    let bundle = code.find("windows_imports::bundle(").expect("the bundle");
    assert!(
        code[bundle..].contains("llvm_openmp::check_staged("),
        "windows/package.rs: the staged runtime is not checked after the bundle"
    );
}

/// Runs `steps` after the script's own `Install-LlvmOpenmp`, in a folder of its own. The
/// download is a fake that copies a small archive and counts itself; tar is Windows' own.
/// `Say <name>` runs the function and prints `<name>|<downloads>|<dll>|<lib>|<what it returned>`.
#[cfg(windows)]
fn install_llvm_openmp(name: &str, steps: &str) -> Vec<String> {
    const BEFORE: &str = r#"
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$env:TEMP = $root
$distRoot = Join-Path $root 'dists'
$laid = Join-Path $distRoot 'LLVM-OpenMP\1.2.3\windows'
New-Item -ItemType Directory "$root\src\llvm\bin", "$root\src\llvm\lib", "$root\src\llvm\include" | Out-Null
Set-Content "$root\src\llvm\bin\libomp.dll" 'dll' -NoNewline
Set-Content "$root\src\llvm\lib\libomp.lib" 'lib' -NoNewline
Set-Content "$root\src\llvm\include\omp.h" 'header' -NoNewline
& "$env:SystemRoot\System32\tar.exe" -cf "$root\llvm.tar" -C "$root\src" llvm
if ($LASTEXITCODE -ne 0) { throw 'no archive' }
function Hash($path) { (Get-FileHash $path -Algorithm SHA256).Hash.ToLowerInvariant() }
$openmpPin = @{
    Version = '1.2.3'; Url = 'https://example.invalid/llvm.tar.xz'
    Sha256 = Hash "$root\llvm.tar"
    DllSha256 = Hash "$root\src\llvm\bin\libomp.dll"
    LibSha256 = Hash "$root\src\llvm\lib\libomp.lib"
}
function curl.exe {
    $script:downloads++
    Copy-Item "$root\llvm.tar" $args[[array]::IndexOf($args, '-o') + 1]
    $global:LASTEXITCODE = 0
}
function Read-Laid($file) {
    if (Test-Path "$laid\$file") { Get-Content "$laid\$file" -Raw } else { 'none' }
}
function Say($name) {
    $script:downloads = 0
    $said = Install-LlvmOpenmp
    "$name|$script:downloads|$(Read-Laid 'libomp.dll')|$(Read-Laid 'libomp.lib')|$said"
}
"#;
    let script = read("scripts/00-install-prerequisites.ps1");
    let start = script.find("function Install-LlvmOpenmp").unwrap();
    let len = script[start..].find("\n}").unwrap() + 2;
    let function = &script[start..start + len];

    let root = std::env::temp_dir().join(format!("xtask-openmp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let harness = root.join("harness.ps1");
    std::fs::write(&harness, format!("{BEFORE}\n{function}\n{steps}\n")).unwrap();
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive"])
        .args(["-ExecutionPolicy", "Bypass", "-File"])
        .arg(&harness)
        // PowerShell 7's, when cargo runs from it, holds modules 5.1 cannot load.
        .env_remove("PSModulePath")
        .output()
        .expect("powershell.exe");
    std::fs::remove_dir_all(&root).unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let said = text.lines().filter(|l| l.contains('|'));
    said.map(str::to_string).collect()
}

#[cfg(windows)]
#[test]
fn cl2_the_prerequisites_script_run_takes_only_the_pinned_archive() {
    let said = install_llvm_openmp(
        "archive",
        "$good = $openmpPin.Sha256
$openmpPin.Sha256 = '0' * 64
Say 'another'
$openmpPin.Sha256 = $good
Say 'pinned'",
    );
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].starts_with("another|1|none|none|sha256 mismatch"),
        "{said:?}"
    );
    assert_eq!(said[1], "pinned|1|dll|lib|");
}

/// Files already there are kept, without a download, only while their hashes are the pin's.
#[cfg(windows)]
#[test]
fn cl2_the_prerequisites_script_run_lays_a_swapped_file_again() {
    let said = install_llvm_openmp(
        "swapped",
        r#"$null = Install-LlvmOpenmp
Say 'whole'
Set-Content "$laid\libomp.dll" 'evil' -NoNewline
Say 'dll'
Set-Content "$laid\libomp.lib" 'evil' -NoNewline
Say 'lib'"#,
    );
    assert_eq!(
        said,
        ["whole|0|dll|lib|", "dll|1|dll|lib|", "lib|1|dll|lib|"]
    );
}

#[test]
fn cl2_cmake_is_given_the_import_library() {
    assert_eq!(
        cmake_arg(Path::new("D:/dists/LLVM-OpenMP/1.2.3/windows")),
        "-DOpenMP_libomp_LIBRARY:FILEPATH=D:/dists/LLVM-OpenMP/1.2.3/windows/libomp.lib"
    );
}

#[test]
fn cl2_a_cache_that_names_another_runtime_is_stale() {
    let dir = Path::new("D:/dists/LLVM-OpenMP/1.2.3/windows");
    for other in [
        "D:/dists/LLVM-OpenMP/1.2.2/windows/libomp.lib",
        "C:/Program Files/Microsoft Visual Studio/18/Community/VC/Tools/MSVC/14.52.37025/lib/x64/libomp.lib",
    ] {
        assert!(moved(other, dir), "{other}");
    }
    for same in ["", r"d:\dists\LLVM-OpenMP\1.2.3\windows\libomp.lib"] {
        assert!(!moved(same, dir), "{same:?}");
    }
}

/// The build phase builds on Windows alone, so its use of the above is read as text.
#[test]
fn cl2_the_windows_build_links_the_pinned_runtime() {
    let code = read("xtask/src/windows/build_llama.rs");
    let mut at = 0;
    for step in [
        "llvm_openmp::find(",
        "\"OpenMP_libomp_LIBRARY\"",
        "llvm_openmp::moved(",
        "util::remove_all(&build_dir)",
        "llvm_openmp::cmake_arg(",
        "ui::head(\"Configuring...\")",
    ] {
        at += code[at..]
            .find(step)
            .unwrap_or_else(|| panic!("windows/build_llama.rs: no `{step}` in its place"));
    }
}

/// The prerequisites script lays the pinned files down, `-Minimal` included: that build's CPU
/// half needs them too. Nothing is taken out of an archive whose hash is not the pin's.
#[test]
fn cl2_the_prerequisites_script_installs_the_pinned_runtime() {
    let script = read("scripts/00-install-prerequisites.ps1");
    assert!(script.contains(r"installer\llvm-openmp.psd1"), "no pin");
    let start = script
        .find("function Install-LlvmOpenmp")
        .expect("no function Install-LlvmOpenmp");
    let len = script[start..].find("\n}").expect("it closes");
    let body = &script[start..start + len];
    let mut at = 0;
    for step in ["curl.exe", "Get-FileHash", ".Sha256", "return", "tar.exe"] {
        at += body[at..]
            .find(step)
            .unwrap_or_else(|| panic!("Install-LlvmOpenmp: no `{step}` in its place"));
    }
    for file in FILES {
        assert!(body.contains(file), "Install-LlvmOpenmp lays no {file}");
    }
    // Called at the script's own level, or under a condition that is not -Minimal's.
    let mut open: Vec<&str> = Vec::new();
    let mut calls = 0;
    for line in script[start + len..].lines().skip(2) {
        let code = line.trim();
        if code.starts_with('#') {
            continue;
        }
        if code.starts_with('}') {
            open.pop();
        }
        if code.contains("Install-LlvmOpenmp") {
            calls += 1;
            assert!(
                !open
                    .iter()
                    .chain([&code])
                    .any(|l| l.contains("-not $Minimal")),
                "-Minimal skips it: {code}"
            );
        }
        if code.ends_with('{') {
            open.push(code);
        }
    }
    assert_eq!(calls, 1, "the calls of Install-LlvmOpenmp");
}
