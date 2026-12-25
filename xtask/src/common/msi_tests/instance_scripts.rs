//! The two scripts that stop and start the instances around a replacement of
//! llama.cpp's files, RUN by Windows PowerShell and judged by what they leave.
//! The record `instances.running` is also the manager's only sign that the
//! engine's files are being replaced (`engine_sync.rs`, `upgrading`), so it
//! must be there, and fresh, with no instance running too.
//!
//! No real service, registry key or engine file is touched: [`HARNESS`] gives
//! the script functions in place of the cmdlets that reach them, and refuses
//! to run a script that holds a command or a type it does not know.

use super::repo;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

const STOP: &str = "installer/msi-stop-instances.ps1";
const START: &str = "installer/msi-start-instances.ps1";

/// Runs `-Script` with `%ProgramData%` at `-Root`, where `calls.log` gets a
/// line for each service stopped (with the record as it was then) or started.
/// A command the script may need is added to `$harmless` only if it reaches
/// nothing outside the paths it is given.
const HARNESS: &str = r#"
param([string]$Script, [string]$Root)
$ErrorActionPreference = 'Stop'
if ($env:ProgramData -ne $Root) { throw "ProgramData is $env:ProgramData, not $Root" }

$faked = 'Get-Service', 'Stop-Service', 'Start-Service', 'Get-ItemProperty'
$harmless = 'Join-Path', 'Test-Path', 'Get-Item', 'New-Item', 'Remove-Item', 'Get-ChildItem',
  'Get-Content', 'Set-Content', 'Add-Content', 'Clear-Content', 'Out-File', 'Out-Null',
  'Where-Object', 'ForEach-Object', 'Get-Date', 'Start-Sleep'
$ast = [System.Management.Automation.Language.Parser]::ParseFile($Script, [ref]$null, [ref]$null)
foreach ($c in $ast.FindAll({ $args[0] -is [System.Management.Automation.Language.CommandAst] }, $true)) {
  if (($faked + $harmless) -notcontains $c.GetCommandName()) { throw "REFUSED, not known to be harmless: $c" }
}
foreach ($t in $ast.FindAll({ $args[0].TypeName -is [System.Management.Automation.Language.ITypeName] }, $true)) {
  if ($t.TypeName.FullName -notmatch '^(System\.)?(IO\.\w+|DateTime|String|string|void)$') { throw "REFUSED, not known to be harmless: $t" }
}

# Global: in a function the script calls, $script: is that script's own scope.
$global:fakeRunning = @($env:FAKE_RUNNING -split ',' | Where-Object { $_ })
$global:fakeRoot = $Root
function Write-Call([string]$Line) { [IO.File]::AppendAllText("$global:fakeRoot\calls.log", "$Line`r`n") }
function Get-Service {
  [CmdletBinding()] param([string[]]$Name)
  [pscustomobject]@{ Name = 'llama.cpp_stopped'; Status = 'Stopped' }
  foreach ($n in $global:fakeRunning) { [pscustomobject]@{ Name = $n; Status = 'Running' } }
}
function Stop-Service {
  [CmdletBinding()] param([Parameter(ValueFromPipelineByPropertyName)][string]$Name, [switch]$Force)
  process {
    $record = "$global:fakeRoot\llama.cpp\instances.running"
    $held = if ([IO.File]::Exists($record)) { [IO.File]::ReadAllLines($record) -join ',' } else { 'no record' }
    Write-Call "stop $Name, recorded: $held"
  }
}
function Start-Service {
  [CmdletBinding()] param([Parameter(ValueFromPipelineByPropertyName)][string]$Name)
  process { Write-Call "start $Name" }
}
# The install folder the script reads from the registry: an empty one.
function Get-ItemProperty { [pscustomobject]@{ InstallDir = "$global:fakeRoot\engine" } }
foreach ($name in $faked) {
  if ((Get-Command $name).CommandType -ne 'Function') { throw "REFUSED, $name is the real one" }
}

& $Script
exit $LASTEXITCODE
"#;

/// A machine with `%ProgramData%` in a temporary folder, deleted when dropped.
struct Machine(PathBuf);

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Machine {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("xtask-instances-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("llama.cpp")).unwrap();
        std::fs::create_dir_all(root.join(r"engine\bin")).unwrap();
        std::fs::write(root.join("harness.ps1"), HARNESS).unwrap();
        Self(root)
    }

    fn record(&self) -> PathBuf {
        self.0.join(r"llama.cpp\instances.running")
    }

    /// The record an interrupted run left two hours ago: past the time the
    /// manager holds the engine for.
    fn leave_old_record(&self, text: &str) {
        std::fs::write(self.record(), text).unwrap();
        let file = std::fs::File::options()
            .write(true)
            .open(self.record())
            .unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(2 * 60 * 60))
            .unwrap();
    }

    /// Runs `script` with the instances `running`; answers the services it
    /// stopped or started, a line each.
    fn run(&self, script: &str, running: &str) -> Vec<String> {
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive"])
            .args(["-ExecutionPolicy", "Bypass", "-File"])
            .arg(self.0.join("harness.ps1"))
            .arg("-Script")
            .arg(repo().join(Path::new(script)))
            .arg("-Root")
            .arg(&self.0)
            .env("FAKE_RUNNING", running)
            .env("ProgramData", &self.0)
            // PowerShell 7's, when cargo runs from it, holds modules 5.1 cannot load.
            .env_remove("PSModulePath")
            .output()
            .expect("powershell.exe");
        assert!(
            out.status.success(),
            "{script}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        std::fs::read_to_string(self.0.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// The names in the record, which must be there and just written.
    fn fresh_record(&self) -> Vec<String> {
        let modified = std::fs::metadata(self.record())
            .expect("no record: the manager would start an engine from a half-replaced bin")
            .modified()
            .unwrap();
        let age = SystemTime::now()
            .duration_since(modified)
            .unwrap_or_default();
        assert!(
            age < Duration::from_secs(10 * 60),
            "the record is {age:?} old"
        );
        let text = std::fs::read_to_string(self.record()).unwrap();
        text.lines().map(str::to_string).collect()
    }
}

#[test]
fn the_stop_script_run_records_every_running_instance_before_the_first_stop() {
    let machine = Machine::new("running");
    let calls = machine.run(STOP, "llama.cpp_a,llama.cpp_b");
    assert_eq!(
        calls,
        [
            "stop llama.cpp_a, recorded: llama.cpp_a,llama.cpp_b",
            "stop llama.cpp_b, recorded: llama.cpp_a,llama.cpp_b",
        ]
    );
    assert_eq!(machine.fresh_record(), ["llama.cpp_a", "llama.cpp_b"]);
}

#[test]
fn the_stop_script_run_leaves_an_empty_record_when_no_instance_runs() {
    let machine = Machine::new("none");
    assert!(machine.run(STOP, "").is_empty());
    assert!(machine.fresh_record().is_empty());
}

#[test]
fn the_stop_script_run_keeps_and_refreshes_the_record_of_an_interrupted_run() {
    let machine = Machine::new("interrupted");
    machine.leave_old_record("llama.cpp_a\r\nllama.cpp_b\r\n");
    assert!(machine.run(STOP, "").is_empty());
    assert_eq!(machine.fresh_record(), ["llama.cpp_a", "llama.cpp_b"]);
}

#[test]
fn the_start_script_run_starts_only_the_recorded_instances_and_deletes_the_record() {
    let machine = Machine::new("start");
    std::fs::write(machine.record(), "llama.cpp_a\r\nother\r\n").unwrap();
    assert_eq!(machine.run(START, ""), ["start llama.cpp_a"]);
    assert!(!machine.record().exists());
}

#[test]
fn the_start_script_run_deletes_an_empty_record_and_starts_nothing() {
    let machine = Machine::new("start-empty");
    std::fs::write(machine.record(), "").unwrap();
    assert!(machine.run(START, "").is_empty());
    assert!(!machine.record().exists());
}
