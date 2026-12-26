//! The scripts that stop, start and remove an engine's instances around a
//! replacement of its files, llama.cpp's two and Strata's three, RUN by
//! Windows PowerShell and judged by what they leave. The record
//! `instances.running` is also the manager's only sign that the engine's files
//! are being replaced (`engine_sync.rs`, `upgrading`), so it must be there, and
//! fresh, with no instance running too.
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
const REMOVE: &str = "installer/msi-remove-instances.ps1";
const STRATA_STOP: &str = "installer/msi-strata-stop-instances.ps1";
const STRATA_START: &str = "installer/msi-strata-start-instances.ps1";
const STRATA_REMOVE: &str = "installer/msi-strata-remove-instances.ps1";
const STRATA_RESTART: &str = "installer/msi-strata-restart-manager.ps1";

/// Runs `-Script` with the machine's data folder at `-Root`: the script's own
/// `Get-MachineData`, which asks Windows for it, is renamed in a copy of the
/// text, and the harness's answers in its place. The variables that name the
/// folder name another place. In `-Root`, `calls.log` gets a line for each thing done to a service: `stop` (waited for) or `ask` (told to
/// stop, not waited for), each with the record as it was then, `stopped` (an
/// asked one, seen by a later `Get-Service`), `start`, `delete`; and `released`
/// when the held file is let go. `waited.log` gets the seconds slept: no sleep
/// is real, each moves the clock 10 s on. `left.log` gets the services not
/// stopped at the end. A command the script may need is
/// added to `$harmless` only if it reaches nothing outside the paths it is
/// given.
///
/// The environment: `FAKE_RUNNING` the running services, or `<name>:<status>`
/// for one that begins `StartPending` or `StopPending`, or `<name>:Restart` for
/// one that is stopping and that the manager starts again once more than 250 ms
/// were slept after it stopped; `FAKE_STUCK` one that never leaves a pending
/// state, `FAKE_BROKEN` one on which every call fails, `FAKE_FAILS_ONCE` one
/// whose first stop fails, `FAKE_BACK_ONCE` one that runs again before the look
/// that follows its first stop, `FAKE_HELD` a file
/// of the install in use until the third sleep after the last stop (the wait for
/// the services may itself sleep after it), `FAKE_RECORD` and
/// `FAKE_KEY` the engine's record and registry key.
const HARNESS: &str = r#"
param([string]$Script, [string]$Root)
$ErrorActionPreference = 'Stop'
if ($env:ProgramData -ne 'X:\theirs') { throw "ProgramData is $env:ProgramData" }

$faked = 'Get-Service', 'Stop-Service', 'Start-Service', 'Restart-Service', 'Get-ItemProperty', 'sc.exe', 'Get-Date', 'Start-Sleep'
$harmless = 'Join-Path', 'Test-Path', 'Get-Item', 'New-Item', 'Remove-Item', 'Get-ChildItem',
  'Get-Content', 'Set-Content', 'Add-Content', 'Clear-Content', 'Out-File', 'Out-Null',
  'Where-Object', 'ForEach-Object'
$ast = [System.Management.Automation.Language.Parser]::ParseFile($Script, [ref]$null, [ref]$null)
foreach ($c in $ast.FindAll({ $args[0] -is [System.Management.Automation.Language.CommandAst] }, $true)) {
  if (($faked + $harmless + 'Get-MachineData') -notcontains $c.GetCommandName()) { throw "REFUSED, not known to be harmless: $c" }
}
foreach ($t in $ast.FindAll({ $args[0].TypeName -is [System.Management.Automation.Language.ITypeName] }, $true)) {
  # These two members only name a folder.
  if ("$($t.Parent)" -match '^\[(System\.)?Environment\]::(SystemDirectory$|GetFolderPath\()') { continue }
  if ($t.TypeName.FullName -notmatch '^(System\.)?(IO\.\w+|String|string|void)$') { throw "REFUSED, not known to be harmless: $t" }
}
$text = [IO.File]::ReadAllText($Script)
$own = [regex]'(?m)^function Get-MachineData\b'
if ($own.Matches($text).Count -ne 1) { throw 'the script has no function Get-MachineData' }
$Script = "$Root\renamed.ps1"
[IO.File]::WriteAllText($Script, $own.Replace($text, 'function Get-MachineDataReal'))
function Get-MachineData { $global:fakeRoot }

# Global: in a function the script calls, $script: is that script's own scope.
$global:fakeRoot = $Root
$global:fakeSlept = 0
$global:fakeStatus = [ordered]@{ 'llama.cpp_stopped' = 'Stopped'; 'strata_stopped' = 'Stopped' }
$global:fakeRestart = @{}
foreach ($n in $env:FAKE_RUNNING -split ',') {
  if (-not $n) { continue }
  $service, $status = $n -split ':'
  if (-not $status) { $status = 'Running' }
  if ($status -eq 'Restart') { $global:fakeRestart[$service] = $true; $status = 'StopPending' }
  $global:fakeStatus[$service] = $status
}
$global:fakeSeen = @{}
$global:fakeAsleep = 0       # the milliseconds asked for, in all
$global:fakeStoppedAt = @{}  # that sum when a service stopped
$global:fakeQuiet = 0
$global:fakeHeld = $null
if ($env:FAKE_HELD) { $global:fakeHeld = [IO.File]::Open("$Root\engine\$env:FAKE_HELD", 'Open', 'Read', 'None') }
function Write-Call([string]$Line) { [IO.File]::AppendAllText("$global:fakeRoot\calls.log", "$Line`r`n") }
function Assert-Works([string]$Name) { if ($Name -eq $env:FAKE_BROKEN) { throw "$Name fails" } }
function Get-Held {
  $record = "$global:fakeRoot\$env:FAKE_RECORD"
  if ([IO.File]::Exists($record)) { [IO.File]::ReadAllLines($record) -join ',' } else { 'no record' }
}
function Set-Stopped([string]$Name) {
  $global:fakeStatus[$Name] = 'Stopped'
  $global:fakeStoppedAt[$Name] = $global:fakeAsleep
}
function Get-Service {
  [CmdletBinding()] param([string[]]$Name = '*')
  foreach ($n in @($global:fakeStatus.Keys)) {
    if (-not ($Name | Where-Object { $n -like $_ })) { continue }
    $status = $global:fakeStatus[$n]
    if ($status -like '*Pending' -and $n -ne $env:FAKE_STUCK) {
      # Seen pending once, there the next time.
      if (-not $global:fakeSeen[$n]) { $global:fakeSeen[$n] = $true }
      else {
        $global:fakeSeen[$n] = $false
        if ($status -eq 'StartPending') { $global:fakeStatus[$n] = 'Running' }
        else { Set-Stopped $n; Write-Call "stopped $n" }
      }
    } elseif ($status -eq 'Stopped' -and $global:fakeRestart[$n] -and
      $global:fakeAsleep - $global:fakeStoppedAt[$n] -gt 250) {
      $global:fakeRestart[$n] = $false
      $global:fakeSeen[$n] = $true
      $global:fakeStatus[$n] = 'StartPending'
    }
    [pscustomobject]@{ Name = $n; Status = $global:fakeStatus[$n] }
  }
}
$global:fakeStopped = @{}
# Whether this stop is the first of a service that runs again at once.
function Test-Back([string]$Name) {
  $first = -not $global:fakeStopped[$Name]
  $global:fakeStopped[$Name] = $true
  if ($first -and $Name -eq $env:FAKE_FAILS_ONCE) { throw "$Name fails once" }
  $first -and $Name -eq $env:FAKE_BACK_ONCE
}
function Request-Stop([string]$Name) {
  Assert-Works $Name
  if ($global:fakeStatus[$Name] -eq 'StartPending') { throw "$Name is starting: it takes no stop" }
  if ($global:fakeStatus[$Name] -eq 'Running') {
    $back = Test-Back $Name
    Write-Call "ask $Name, recorded: $(Get-Held)"
    if (-not $back) { $global:fakeStatus[$Name] = 'StopPending' }
  }
}
function Stop-Service {
  [CmdletBinding()] param([Parameter(ValueFromPipelineByPropertyName)][string[]]$Name, [switch]$Force, [switch]$NoWait)
  process {
    foreach ($n in $Name) {
      if ($NoWait) { Request-Stop $n; continue }
      Assert-Works $n
      if ($global:fakeStatus[$n] -eq 'StartPending') { throw "$n is starting: it takes no stop" }
      $back = Test-Back $n
      Write-Call "stop $n, recorded: $(Get-Held)"
      if (-not $back) { Set-Stopped $n }
    }
  }
}
function Start-Service {
  [CmdletBinding()] param([Parameter(ValueFromPipelineByPropertyName)][string]$Name)
  process { Assert-Works $Name; Write-Call "start $Name" }
}
function Restart-Service {
  [CmdletBinding()] param([Parameter(ValueFromPipelineByPropertyName)][string]$Name, [switch]$Force)
  process { Assert-Works $Name; Write-Call "restart $Name" }
}
function sc.exe {
  switch ($args[0]) {
    'stop' { Request-Stop $args[1] }
    'delete' { Assert-Works $args[1]; Write-Call "delete $($args[1])" }
    default { throw "sc.exe $args" }
  }
}
# The install folder the script reads from the engine's own registry key.
function Get-ItemProperty {
  [CmdletBinding()] param([string]$Path, [string]$LiteralPath, [string]$Name)
  if ("$Path$LiteralPath" -ne $env:FAKE_KEY) { throw "not the engine's key: $Path$LiteralPath" }
  [pscustomobject]@{ InstallDir = "$global:fakeRoot\engine\" }
}
function Get-Date { [DateTime]::Now.AddSeconds($global:fakeSlept) }
function Start-Sleep {
  [CmdletBinding()] param([int]$Seconds, [int]$Milliseconds)
  $global:fakeSlept += 10
  $global:fakeAsleep += 1000 * $Seconds + $Milliseconds
  if ($global:fakeSlept -gt 3600) { [Console]::Error.WriteLine('waits for ever'); [Environment]::Exit(97) }
  if (@($global:fakeStatus.Values) -ne 'Stopped') { $global:fakeQuiet = 0 } else { $global:fakeQuiet += 1 }
  if ($global:fakeHeld -and $global:fakeQuiet -ge 3) {
    $global:fakeHeld.Close()
    $global:fakeHeld = $null
    Write-Call 'released'
  }
}
foreach ($name in $faked) {
  if ((Get-Command $name).CommandType -ne 'Function') { throw "REFUSED, $name is the real one" }
}

& $Script
$code = $LASTEXITCODE
[IO.File]::WriteAllText("$Root\waited.log", "$global:fakeSlept")
$left = @($global:fakeStatus.Keys | Where-Object { $global:fakeStatus[$_] -ne 'Stopped' })
[IO.File]::WriteAllText("$Root\left.log", $left -join ',')
exit $code
"#;

/// What tells one engine's scripts from the other's.
#[derive(Clone, Copy)]
struct Engine {
    /// The record, under `%ProgramData%`.
    record: &'static str,
    /// The registry key that names the install folder.
    key: &'static str,
}

const LLAMA: Engine = Engine {
    record: r"llama.cpp\instances.running",
    key: r"HKLM:\Software\llama.cpp",
};
const STRATA: Engine = Engine {
    record: r"private-ai\strata\instances.running",
    key: r"HKLM:\Software\strata",
};

/// A machine with `%ProgramData%` in a temporary folder, deleted when dropped.
struct Machine {
    root: PathBuf,
    engine: Engine,
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Machine {
    fn new(engine: Engine, name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("xtask-instances-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(r"engine\bin")).unwrap();
        std::fs::write(root.join("harness.ps1"), HARNESS).unwrap();
        let machine = Self { root, engine };
        std::fs::create_dir_all(machine.data()).unwrap();
        machine
    }

    fn record(&self) -> PathBuf {
        self.root.join(self.engine.record)
    }

    /// The engine's folder under `%ProgramData%`.
    fn data(&self) -> PathBuf {
        self.record().parent().unwrap().to_path_buf()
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

    /// Runs `script` with the instances `running`; answers what it did to the
    /// services, a line each.
    fn run(&self, script: &str, running: &str) -> Vec<String> {
        self.run_with(script, running, &[])
    }

    fn run_with(&self, script: &str, running: &str, faults: &[(&str, &str)]) -> Vec<String> {
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive"])
            .args(["-ExecutionPolicy", "Bypass", "-File"])
            .arg(self.root.join("harness.ps1"))
            .arg("-Script")
            .arg(repo().join(Path::new(script)))
            .arg("-Root")
            .arg(&self.root)
            .env("FAKE_RUNNING", running)
            .env("FAKE_RECORD", self.engine.record)
            .env("FAKE_KEY", self.engine.key)
            .envs(faults.iter().copied())
            .env("ProgramData", r"X:\theirs")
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
        std::fs::read_to_string(self.root.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// The seconds the last run slept, by its own clock.
    fn waited(&self) -> u64 {
        let text = std::fs::read_to_string(self.root.join("waited.log")).unwrap();
        text.trim().parse().unwrap()
    }

    /// The names in the record, which must be there and just written.
    fn fresh_record(&self) -> Vec<String> {
        let modified = std::fs::metadata(self.record())
            .expect("no record: the manager would start an engine from half-replaced files")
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
    let machine = Machine::new(LLAMA, "running");
    let calls = machine.run(STOP, "llama.cpp_a,llama.cpp_b");
    // `stop` or `ask`: whether each stop is waited for is not pinned here.
    let recorded: Vec<_> = calls
        .iter()
        .filter_map(|c| c.split_once(", recorded: "))
        .map(|(call, record)| (call.split_once(' ').unwrap().1, record))
        .collect();
    let both = "llama.cpp_a,llama.cpp_b";
    assert_eq!(recorded, [("llama.cpp_a", both), ("llama.cpp_b", both)]);
    assert_eq!(machine.fresh_record(), ["llama.cpp_a", "llama.cpp_b"]);
}

#[test]
fn the_stop_script_run_leaves_an_empty_record_when_no_instance_runs() {
    let machine = Machine::new(LLAMA, "none");
    assert!(machine.run(STOP, "").is_empty());
    assert!(machine.fresh_record().is_empty());
}

#[test]
fn the_stop_script_run_keeps_and_refreshes_the_record_of_an_interrupted_run() {
    let machine = Machine::new(LLAMA, "interrupted");
    machine.leave_old_record("llama.cpp_a\r\nllama.cpp_b\r\n");
    assert!(machine.run(STOP, "").is_empty());
    assert_eq!(machine.fresh_record(), ["llama.cpp_a", "llama.cpp_b"]);
}

/// Past the 270 s a clean stop that saves its slots may take, and not for ever.
#[test]
fn the_stop_script_run_waits_five_minutes_for_an_instance_that_does_not_stop() {
    let machine = Machine::new(LLAMA, "stuck");
    machine.run_with(STOP, "llama.cpp_a", &[("FAKE_STUCK", "llama.cpp_a")]);
    let waited = machine.waited();
    assert!((270..=340).contains(&waited), "waited {waited} s");
}

/// As Strata's below.
#[test]
fn the_stop_script_run_waits_until_its_programs_can_be_replaced() {
    for held in [r"bin\llama-server.exe", r"bin\ggml-base.dll"] {
        let machine = Machine::new(LLAMA, "held");
        std::fs::write(machine.root.join("engine").join(held), "").unwrap();
        let calls = machine.run_with(STOP, "llama.cpp_a", &[("FAKE_HELD", held)]);
        assert_eq!(
            calls.last().map(String::as_str),
            Some("released"),
            "{held}: {calls:?}"
        );
    }
}

#[test]
fn the_start_script_run_starts_only_the_recorded_instances_and_deletes_the_record() {
    let machine = Machine::new(LLAMA, "start");
    std::fs::write(machine.record(), "llama.cpp_a\r\nother\r\n").unwrap();
    assert_eq!(machine.run(START, ""), ["start llama.cpp_a"]);
    assert!(!machine.record().exists());
}

#[test]
fn the_start_script_run_deletes_an_empty_record_and_starts_nothing() {
    let machine = Machine::new(LLAMA, "start-empty");
    std::fs::write(machine.record(), "").unwrap();
    assert!(machine.run(START, "").is_empty());
    assert!(!machine.record().exists());
}

// ── Both engines' stop, an instance between two states ──────────────────

/// Runs each engine's stop script with `services` (`@` stands for the prefix of
/// its services) and answers, for each, the calls and the names recorded at the
/// end, with `@` again.
fn stop_both(name: &str, services: &str, stuck: &str) -> [(Vec<String>, Vec<String>); 2] {
    [
        (LLAMA, STOP, "llama.cpp_"),
        (STRATA, STRATA_STOP, "strata_"),
    ]
    .map(|(engine, script, prefix)| {
        let machine = Machine::new(engine, &format!("{name}-{prefix}"));
        let stuck = stuck.replace('@', prefix);
        let services = services.replace('@', prefix);
        let calls = machine.run_with(script, &services, &[("FAKE_STUCK", &stuck)]);
        let short = |lines: Vec<String>| -> Vec<String> {
            lines.iter().map(|l| l.replace(prefix, "@")).collect()
        };
        (short(calls), short(machine.fresh_record()))
    })
}

/// The manager's restart: stopping, stopped for up to 250 ms, starting,
/// running. One look that finds nothing active may fall in the gap, which only
/// an instance alone shows; beside another, the record keeps both.
#[test]
fn each_stop_script_run_records_and_stops_an_instance_being_restarted() {
    let mut lost = Vec::new();
    for (name, services, names) in [
        ("restarted", "@b:Restart", "@b"),
        ("restarted-beside", "@a,@b:Restart", "@a,@b"),
    ] {
        for (calls, record) in stop_both(name, services, "") {
            let recorded = format!(" @b, recorded: {names}");
            if !calls.iter().any(|c| c.ends_with(&recorded)) || record.join(",") != names {
                lost.push((services, calls, record));
            }
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}

/// Stuck there, so that no later look sees it running.
#[test]
fn each_stop_script_run_records_an_instance_that_is_starting() {
    let records = stop_both("starting", "@a:StartPending", "@a").map(|(_, record)| record);
    assert_eq!(records, [["@a"], ["@a"]]);
}

/// Somebody stopped it: it is waited for, and stays down afterwards.
#[test]
fn each_stop_script_run_waits_for_an_instance_that_is_stopping_and_does_not_record_it() {
    let runs = stop_both("stopping", "@a:StopPending", "");
    let want = (vec!["stopped @a".to_string()], vec![]);
    assert_eq!(runs, [want.clone(), want]);
}

/// Else its files are replaced, or removed, under a running engine. A removal
/// deletes the service only once it has stopped.
#[test]
fn each_stop_and_remove_script_run_asks_again_an_instance_that_still_runs() {
    let mut failed = Vec::new();
    for (engine, script, service) in [
        (LLAMA, STOP, "llama.cpp_a"),
        (LLAMA, REMOVE, "llama.cpp_a"),
        (STRATA, STRATA_STOP, "strata_a"),
        (STRATA, STRATA_REMOVE, "strata_a"),
    ] {
        for (status, fault) in [
            ("Running", "FAKE_BACK_ONCE"),
            ("Running", "FAKE_FAILS_ONCE"),
            ("StartPending", ""),
        ] {
            let machine = Machine::new(engine, "asked-again");
            let faults = [(fault, service)];
            let faults = if fault.is_empty() { &[][..] } else { &faults };
            let calls = machine.run_with(script, &format!("{service}:{status}"), faults);
            let left = std::fs::read_to_string(machine.root.join("left.log")).unwrap();
            let last = calls.iter().rfind(|c| c.contains(service));
            let deleted_last = last.is_some_and(|c| *c == format!("delete {service}"));
            let removes = script == REMOVE || script == STRATA_REMOVE;
            if !left.is_empty() || removes != deleted_last {
                failed.push((script, status, fault, calls));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// `run` itself refuses a wait with no end.
#[test]
fn the_remove_script_run_deletes_the_others_when_an_instance_does_not_stop() {
    let machine = Machine::new(LLAMA, "remove-broken");
    let broken = [("FAKE_BROKEN", "llama.cpp_a")];
    let calls = machine.run_with(REMOVE, "llama.cpp_a,llama.cpp_b", &broken);
    assert!(calls.iter().any(|c| c == "delete llama.cpp_b"), "{calls:?}");
}

// ── Strata's (S10f7) ────────────────────────────────────────────────────

/// Every stop asked for before the first is waited for: one clean stop can
/// take most of the time there is.
#[test]
fn s10f7_strata_s_stop_records_then_stops_its_instances_all_together() {
    let machine = Machine::new(STRATA, "strata-running");
    let calls = machine.run(STRATA_STOP, "strata_a,llama.cpp_a,strata_b");
    assert_eq!(
        calls,
        [
            "ask strata_a, recorded: strata_a,strata_b",
            "ask strata_b, recorded: strata_a,strata_b",
            "stopped strata_a",
            "stopped strata_b",
        ]
    );
    assert_eq!(machine.fresh_record(), ["strata_a", "strata_b"]);
}

/// The folder's rights are the manager's to set: without it there is no
/// instance, and the script makes neither the folder nor the record.
#[test]
fn s10f7_strata_s_stop_leaves_an_empty_record_only_in_a_folder_that_is_there() {
    let machine = Machine::new(STRATA, "strata-none");
    assert!(machine.run(STRATA_STOP, "").is_empty());
    assert!(machine.fresh_record().is_empty());
    std::fs::remove_dir_all(machine.data()).unwrap();
    assert!(machine.run(STRATA_STOP, "").is_empty());
    assert!(!machine.data().exists());
}

#[test]
fn s10f7_strata_s_stop_keeps_and_refreshes_the_record_of_an_interrupted_run() {
    let machine = Machine::new(STRATA, "strata-interrupted");
    machine.leave_old_record("strata_a\r\nstrata_b\r\n");
    assert!(machine.run(STRATA_STOP, "").is_empty());
    assert_eq!(machine.fresh_record(), ["strata_a", "strata_b"]);
}

/// Past the 345 s a clean stop may take, and not for ever.
#[test]
fn s10f7_strata_s_stop_waits_six_minutes_for_an_instance_that_does_not_stop() {
    let machine = Machine::new(STRATA, "strata-stuck");
    machine.run_with(STRATA_STOP, "strata_a", &[("FAKE_STUCK", "strata_a")]);
    let waited = machine.waited();
    assert!((345..=400).contains(&waited), "waited {waited} s");
}

/// An engine outlives its stopped service while Windows frees the GPUs: the
/// programs and libraries of all three folders are waited for.
#[test]
fn s10f7_strata_s_stop_waits_until_its_programs_can_be_replaced() {
    for (n, held) in [
        r"hip\engine\strata.exe",
        r"hip\engine\rocm\bin\hipblas.dll",
        r"cuda\shapes\hy4\engine\strata-hy4.exe",
        r"cuda\terminal\current\python\python.exe",
    ]
    .iter()
    .enumerate()
    {
        let machine = Machine::new(STRATA, &format!("strata-held-{n}"));
        let file = machine.root.join("engine").join(held);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "").unwrap();
        let calls = machine.run_with(STRATA_STOP, "strata_a", &[("FAKE_HELD", held)]);
        assert_eq!(
            calls.last().map(String::as_str),
            Some("released"),
            "{held}: {calls:?}"
        );
    }
}

#[test]
fn s10f7_strata_s_start_starts_only_its_recorded_instances_and_deletes_the_record() {
    let machine = Machine::new(STRATA, "strata-start");
    std::fs::write(machine.record(), "strata_a\r\nllama.cpp_a\r\nother\r\n").unwrap();
    assert_eq!(machine.run(STRATA_START, ""), ["start strata_a"]);
    assert!(!machine.record().exists());
}

/// The uninstall: every service of Strata's, the stopped ones too, deleted
/// once stopped; none of llama.cpp's touched.
#[test]
fn s10f7_strata_s_remove_deletes_every_service_of_strata_and_no_other() {
    let machine = Machine::new(STRATA, "strata-remove");
    let calls = machine.run(STRATA_REMOVE, "strata_a,llama.cpp_a");
    let at = |line: &str| {
        calls
            .iter()
            .position(|c| c == line)
            .unwrap_or_else(|| panic!("no {line:?}: {calls:?}"))
    };
    assert!(at("stopped strata_a") < at("delete strata_a"), "{calls:?}");
    at("delete strata_stopped");
    assert!(!calls.iter().any(|c| c.contains("llama.cpp")), "{calls:?}");
}

/// `run` itself refuses an exit code other than 0: a manager that does not come
/// back never fails the install.
#[test]
fn dg8_the_restart_script_run_restarts_only_a_running_manager() {
    let manager = "private-ai-manager";
    let run = |running: &str, broken: &str| {
        let machine = Machine::new(STRATA, "strata-restart");
        machine.run_with(STRATA_RESTART, running, &[("FAKE_BROKEN", broken)])
    };
    let others = "strata_a,private-ai-bff";
    assert_eq!(
        run(&format!("{others},{manager}"), ""),
        ["restart private-ai-manager"]
    );
    assert!(run(&format!("{others},{manager}:Stopped"), "").is_empty());
    assert!(run(others, "").is_empty());
    assert!(run(manager, manager).is_empty());
}

/// `run` itself refuses an exit code other than 0.
#[test]
fn s10f7_one_strata_service_that_fails_stops_neither_the_others_nor_the_install() {
    for (script, want) in [
        (STRATA_STOP, "ask strata_b, recorded: strata_a,strata_b"),
        (STRATA_START, "start strata_b"),
        (STRATA_REMOVE, "delete strata_b"),
    ] {
        let machine = Machine::new(STRATA, "strata-broken");
        std::fs::write(machine.record(), "strata_a\r\nstrata_b\r\n").unwrap();
        let broken = [("FAKE_BROKEN", "strata_a")];
        let calls = machine.run_with(script, "strata_a,strata_b", &broken);
        assert!(calls.iter().any(|c| c == want), "{script}: {calls:?}");
    }
}
