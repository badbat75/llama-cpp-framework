//! The scripts the MSIs run take Windows' folders from Windows itself, not from
//! their environment, which may be the installing user's. They do it in the same
//! first lines: all the code before `$ErrorActionPreference`.

use super::data_roots_wxs::{encoded_length, ENCODED_LIMIT};
use super::engine_lifecycle::ps_code;
use super::{read, repo};

/// Every script an MSI runs, from the repo root.
fn scripts() -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(repo().join("installer"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("msi-") && n.ends_with(".ps1"))
        .map(|n| format!("installer/{n}"))
        .collect();
    found.sort();
    assert_eq!(found.len(), 8, "{found:?}");
    found
}

/// The first lines of a script and the rest of its code.
fn split(script: &str) -> (String, String) {
    let code = ps_code(script);
    let at = code
        .find("$ErrorActionPreference = ")
        .unwrap_or_else(|| panic!("{script}: no $ErrorActionPreference"));
    (code[..at].to_string(), code[at..].to_string())
}

#[test]
fn dg6_the_scripts_start_with_the_same_lines_and_read_no_variable_after_them() {
    let scripts = scripts();
    let (first, _) = split("installer/msi-check-data-roots.ps1");
    assert!(first.contains("function Get-MachineData"), "{first}");
    let mut wrong = Vec::new();
    for script in &scripts {
        let (head, rest) = split(script);
        if head != first {
            wrong.push(format!("{script}: other first lines: {head:?}"));
        }
        if rest.to_lowercase().contains("$env:") {
            wrong.push(format!("{script}: reads the environment"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The texts filled in for each MSI are measured in `data_roots_wxs.rs`.
#[test]
fn dg6_every_script_fits_in_a_command_line() {
    for script in scripts() {
        let encoded = encoded_length(&read(&script));
        assert!(encoded < ENCODED_LIMIT, "{script}: {encoded} characters");
    }
}

/// The first lines alone, with the variables naming another place: what follows
/// them in a script stops services and processes, and is run on fakes in
/// `instance_scripts.rs` and `data_roots.rs`.
#[cfg(windows)]
#[test]
fn dg6_each_script_run_with_another_environment_finds_windows_folders() {
    use std::process::Command;

    // PSModuleAnalysisCachePath: a file PowerShell reads at the first command of
    // a module, and writes; NUL is Microsoft's way to have none.
    const ELSEWHERE: [(&str, &str); 7] = [
        ("SystemDrive", "X:"),
        ("ProgramData", r"X:\theirs"),
        ("ALLUSERSPROFILE", r"X:\theirs"),
        ("windir", r"X:\theirs"),
        ("Path", r"X:\theirs"),
        ("PSModulePath", r"X:\theirs"),
        ("PSModuleAnalysisCachePath", r"X:\theirs"),
    ];
    // The first lines may call no command: only then are they run.
    const RUN: &str = r#"
param([string]$Root)
$ErrorActionPreference = 'Stop'
foreach ($file in [IO.Directory]::GetFiles($Root, '*.txt')) {
  $text = [IO.File]::ReadAllText($file)
  $ast = [System.Management.Automation.Language.Parser]::ParseInput($text, [ref]$null, [ref]$null)
  $commands = $ast.FindAll({ $args[0] -is [System.Management.Automation.Language.CommandAst] }, $true)
  if ($commands) { throw "REFUSED, a command in the first lines: $commands" }
  $answer = & ([scriptblock]::Create($text + @'

function Get-Answer { "$env:SystemDrive|$(Get-MachineData)|$env:Path|$($env:PSModulePath -eq "$PSHOME\Modules")|$env:PSModuleAnalysisCachePath" }
Get-Answer
'@))
  "$([IO.Path]::GetFileNameWithoutExtension($file))|$answer"
  $env:SystemDrive = 'X:'
  $env:Path = $env:PSModulePath = $env:PSModuleAnalysisCachePath = 'X:\theirs'
}
"#;
    let root = std::env::temp_dir().join(format!("xtask-environment-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("run.ps1"), RUN).unwrap();
    let scripts = scripts();
    for script in &scripts {
        let name = script.rsplit('/').next().unwrap().replace(".ps1", ".txt");
        std::fs::write(root.join(name), split(script).0).unwrap();
    }
    let windows = std::env::var("SystemRoot").unwrap();
    let out = Command::new(format!(
        r"{windows}\System32\WindowsPowerShell\v1.0\powershell.exe"
    ))
    .args(["-NoProfile", "-NonInteractive"])
    .args(["-ExecutionPolicy", "Bypass", "-File"])
    .arg(root.join("run.ps1"))
    .arg("-Root")
    .arg(&root)
    .envs(ELSEWHERE)
    .output()
    .expect("powershell.exe");
    let _ = std::fs::remove_dir_all(&root);
    let said = String::from_utf8_lossy(&out.stdout).to_lowercase();
    let want: Vec<String> = scripts
        .iter()
        .map(|s| {
            let name = s.rsplit('/').next().unwrap().replace(".ps1", "");
            let drive = std::env::var("SystemDrive").unwrap();
            let data = std::env::var("ProgramData").unwrap();
            format!(r"{name}|{drive}|{data}|{windows}\system32|true|nul").to_lowercase()
        })
        .collect();
    assert_eq!(
        said.lines().collect::<Vec<_>>(),
        want,
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
