//! `installer/msi-check-data-roots.ps1` (`ARCHITECTURE.md`, "Machine folders
//! made before ours (DG)", points 2 and 3): SYSTEM uses a root under
//! `%ProgramData%`, where every user may add folders, only when SYSTEM or the
//! Administrators own it and nobody else may change it. When the MSIs run it is
//! not here.

use super::engine_lifecycle::ps_code;
use super::two_installers::{by_id, engine_text};
use super::*;

pub(super) const SCRIPT: &str = "installer/msi-check-data-roots.ps1";
/// The WiX variables that embed the script: the check, and the deletion behind
/// the removal page's checkbox.
pub(super) const CHECK: &str = "CheckDataRootsCmd";
pub(super) const DELETE: &str = "DeleteDataCmd";

/// The script as the MSI built from `wxs` embeds it in the variable `name`.
pub(super) fn var(wxs: &str, name: &str) -> String {
    crate::common::msi::data_roots_vars(wxs, &read(SCRIPT))
        .into_iter()
        .find(|(k, _)| *k == name)
        .unwrap_or_else(|| panic!("{wxs} embeds no {name}"))
        .1
}

/// A root the script makes has the DACL the MSI then sets, and SYSTEM as its
/// owner. `ps_code` refuses what is not ASCII, which Windows PowerShell 5.1
/// would misread.
#[test]
fn dg1_a_root_the_script_makes_has_the_dacl_of_the_installers() {
    let code = ps_code(SCRIPT);
    for (wxs, component) in [
        (engine_text(), "EngineDataRoot"),
        (read(WXS), "MachineDataRoot"),
    ] {
        let doc = Document::parse(&wxs).expect("the .wxs is XML");
        let folder = children(by_id(&doc, "Component", component), "CreateFolder")[0];
        let dacl = children(folder, "PermissionEx")[0]
            .attribute("Sddl")
            .expect("Sddl");
        assert!(code.contains(dacl), "{component}: no {dacl}: {code}");
    }
    assert!(code.contains("O:SY"), "{code}");
}

/// The script RUN by Windows PowerShell 5.1, over scratch folders in place of
/// `%ProgramData%`.
#[cfg(windows)]
mod run {
    use super::*;
    use crate::common::msi::tests::two_installers::ENGINE_WXS;
    use crate::common::msi::{data_roots_script, STRATA_WXS};
    use std::process::Command;

    /// How the script asks who runs it. Only SYSTEM is, in an installation, so
    /// the harness puts its own answer in this expression's place.
    const IS_SYSTEM: &str = "[Security.Principal.WindowsIdentity]::GetCurrent().IsSystem";

    /// Runs `-Script` once for each line of `cases.txt` in `-Root`: the case's
    /// name, which is also the folder that is its `%ProgramData%`, whether SYSTEM
    /// runs it, then `<path>=<SDDL>` for the rights read there, tabs between.
    /// Prints each case's name, exit code and output.
    ///
    /// Three functions of the script reach the machine, and get a fake in their
    /// place, their own body kept as `<name>Real`:
    /// - `Get-MachineData`: the folder the roots are in. The environment names
    ///   another one.
    /// - `New-Root <path>`: makes a missing root as SYSTEM's, which an unelevated
    ///   test cannot; `<path>=gone` is one its maker took away at once.
    /// - `Read-Folder <path>`: nothing when it is missing, else `Attributes` (the
    ///   Win32 ones) and `Descriptor` (the bytes of the security descriptor), of
    ///   the link itself where there is one; throws when it cannot read them. A
    ///   path not named is SYSTEM's, with the rights of a root; `<path>=real` is
    ///   what the script's own function says, `<path>=unreadable` throws,
    ///   `<path>=unknown entry` has one that `GetAccessRules` leaves out,
    ///   `<path>=not yet there` is made right after the read, `<path>=vanishes`
    ///   is deleted right after it.
    ///
    /// `Remove-Data <path>`, which deletes a folder, is the script's own, really
    /// run, but only on a path of the case's.
    ///
    /// A path read twice in one run fails the test: it may be another folder the
    /// second time. So do the commands and types that read a path in any other way,
    /// or could reach outside the scratch folder.
    ///
    /// With `-Read` it prints instead what the script's own `Read-Folder` says of
    /// each path in `reads.txt`, then the script's own `Get-MachineData`.
    const HARNESS: &str = r#"
param([string]$Script, [string]$Root, [switch]$Read)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$known = 'Join-Path', 'New-Object', 'Out-Null', 'Where-Object', 'ForEach-Object', 'Write-Output'
$replaced = 'Get-MachineData', 'New-Root', 'Read-Folder'
$errors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile($Script, [ref]$null, [ref]$errors)
if ($errors) { throw "not valid for Windows PowerShell 5.1: $errors" }
$functions = @($ast.FindAll({ $args[0] -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true))
$known += $functions | ForEach-Object { $_.Name }
function Get-Within($Node) {
  for ($in = $Node.Parent; $in -and $in -isnot [System.Management.Automation.Language.FunctionDefinitionAst]; $in = $in.Parent) { }
  $in.Name
}
# KF3: the only two places that may read the registry or start a program. Both are
# replaced by fakes below, so the installed pai-manager is never started; anywhere
# else the two checks below refuse such a read or start.
$reaching = 'Get-FrameworkDir', 'Invoke-Manager'
foreach ($c in $ast.FindAll({ $args[0] -is [System.Management.Automation.Language.CommandAst] }, $true)) {
  if ($reaching -contains (Get-Within $c)) { continue }
  if ((Get-Within $c) -eq 'Remove-Data' -and "$c" -match '\\cmd\.exe" /d /c rd /s /q ') { continue }
  if ($known -notcontains $c.GetCommandName()) { throw "REFUSED, not known to be harmless: $c" }
  if ($c.GetCommandName() -eq 'New-Object' -and "$c" -notmatch 'Security\.|Reflection\.|InteropServices\.|SafeHandles\.|Win32Exception|byte\[\]') { throw "REFUSED, not known to be harmless: $c" }
}
$types = 'string|void|int|uint16|uint32|bool|byte|char|object|switch|ref|type|pscustomobject|IntPtr|ValueType|Enum|BitConverter|AppDomain|ComponentModel\.Win32Exception|' +
  'IO\.(FileAttributes|FileShare|FileMode|FileAccess|\w+Exception)|Security\.(AccessControl|Principal)\.\w+|Reflection\.(Emit\.)?\w+|Runtime\.InteropServices\.\w+'
foreach ($t in $ast.FindAll({ $args[0].TypeName -is [System.Management.Automation.Language.ITypeName] }, $true)) {
  $name = $t.TypeName.FullName
  if ($name -match "^(System\.)?($types)(\[\])?$" -or $name -like 'Microsoft.Win32.SafeHandles.*') { continue }
  # These reach the real machine: only where a fake takes their place.
  $in = Get-Within $t
  if ($reaching -contains $in) { continue }
  if ($name -match '^(System\.)?IO\.Directory$' -and 'New-Root', 'Remove-Data' -contains $in) { continue }
  if ($name -match '^(System\.)?Environment(\+SpecialFolder)?$' -and 'Get-MachineData', 'Remove-Data' -contains $in) { continue }
  # Only names a folder.
  if ("$($t.Parent)" -match '^\[(System\.)?Environment\]::SystemDirectory$') { continue }
  throw "REFUSED, not known to be harmless: $t"
}
foreach ($s in $ast.FindAll({ $args[0] -is [System.Management.Automation.Language.StringConstantExpressionAst] }, $true)) {
  if ($s.Value -match '\.dll$' -and 'kernel32.dll', 'advapi32.dll' -notcontains $s.Value) { throw "REFUSED, not known to be harmless: $s" }
}

# The script with its three functions renamed: a call by the old name finds the fake.
$text = [IO.File]::ReadAllText($Script)
foreach ($name in $replaced) {
  if (@($functions | Where-Object { $_.Name -eq $name }).Count -ne 1) { throw "the script has no function $name" }
  $text = $text -replace "(?m)^function $name\b", "function ${name}Real"
}
$text = $text -replace '(?m)^function Remove-Data\b', 'function Remove-DataReal'
foreach ($name in $reaching) { $text = $text -replace "(?m)^function $name\b", "function ${name}Real" }
# One the renaming missed, as an indented definition, would replace the fake.
$left = [System.Management.Automation.Language.Parser]::ParseInput($text, [ref]$null, [ref]$null)
foreach ($f in $left.FindAll({ $args[0] -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) {
  if ($reaching -contains $f.Name) { throw "REFUSED, not renamed: $($f.Name)" }
}
$Script = "$Root\renamed.ps1"
[IO.File]::WriteAllText($Script, $text)
if ($Read) {
  $ast = [System.Management.Automation.Language.Parser]::ParseInput($text, [ref]$null, [ref]$null)
  foreach ($f in $ast.FindAll({ $args[0] -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $false)) { Invoke-Expression $f.Extent.Text }
  foreach ($path in [IO.File]::ReadAllLines("$Root\reads.txt")) {
    $found = Read-FolderReal $path
    if ($null -eq $found) { 'missing'; continue }
    $raw = New-Object System.Security.AccessControl.RawSecurityDescriptor ([byte[]]$found.Descriptor), 0
    "$([int]$found.Attributes) $($raw.GetSddlForm('Owner, Access'))"
  }
  Get-MachineDataReal
  exit 0
}

# Global: in a function the script calls, $script: is that script's own scope.
function Get-MachineData {
  if ($global:fakeAcl['*'] -eq 'no machine folder') { throw 'no machine folder' }
  $global:fakeData
}
function New-Root([string]$Path) {
  if (-not $global:fakeSystem) { throw "made by the installing user: $Path" }
  $how = $global:fakeAcl[$Path.Substring($global:fakeData.Length + 1)]
  if ($how -eq 'not made') { throw "$Path cannot be made" }
  if ($how -ne 'gone') { [void][IO.Directory]::CreateDirectory($Path) }
}
# The script's own, once the path is known to be the case's.
function Remove-Data([string]$Path) {
  if (-not $Path.StartsWith("$($global:fakeData)\") -or $Path.Contains('..')) { throw "REFUSED, not of this case: $Path" }
  Remove-DataReal $Path
}
$global:faults = @()
# The case's `framework=` line: none (also when not given), ok, old (a manager
# without the verb), unstartable.
# relative, rooted and drive give an InstallDir that is not a full path.
function Get-FrameworkDir {
  $kind = $global:fakeAcl['framework']
  if ($kind -eq 'relative') { 'framework' }
  elseif ($kind -eq 'rooted') { '\framework' }
  elseif ($kind -eq 'drive') { 'X:framework' }
  elseif ($kind) { 'X:\framework' }
}
function Invoke-Manager([string]$Path) {
  $there = [IO.Directory]::Exists("$($global:fakeData)\private-ai\strata")
  [IO.File]::AppendAllText("$($global:fakeData).started", "$Path|$there`n")
  if ($global:fakeAcl['framework'] -eq 'unstartable') { throw 'The system cannot find the file specified.' }
  if ($global:fakeAcl['framework'] -eq 'old') { 2 } else { 0 }
}
function Read-Folder([string]$Path) {
  $relative = $Path.Substring($global:fakeData.Length + 1)
  if ($global:fakeRead -contains $relative) { $global:faults += "read twice: $Path" }
  $global:fakeRead += $relative
  $sddl = $global:fakeAcl[$relative]
  if ($sddl -eq 'real') { return Read-FolderReal $Path }
  if ($sddl -eq 'not yet there') { return }
  try { $attributes = [int][IO.File]::GetAttributes($Path) }
  catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] { return }
  if ($sddl -eq 'unreadable') { throw (New-Object System.UnauthorizedAccessException 'Attempted to perform an unauthorized operation.') }
  $ours = 'O:SYG:SYD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)'
  $vanishes = $sddl -eq 'vanishes'
  if (-not $sddl -or $vanishes) { $sddl = $ours }
  if ($sddl -eq 'unknown entry') {
    # No SDDL can hold it: full access for Users, of a type .NET has no class for.
    $raw = New-Object System.Security.AccessControl.RawSecurityDescriptor $ours
    $body = [byte[]](0xff, 1, 0x1f, 0, 1, 2, 0, 0, 0, 0, 0, 5, 0x20, 0, 0, 0, 0x21, 2, 0, 0)
    $type = [Enum]::ToObject([System.Security.AccessControl.AceType], 0x17)
    $raw.DiscretionaryAcl.InsertAce(3, (New-Object System.Security.AccessControl.CustomAce $type, 0, $body))
  } else { $raw = New-Object System.Security.AccessControl.RawSecurityDescriptor $sddl }
  $bytes = New-Object byte[] $raw.BinaryLength
  $raw.GetBinaryForm($bytes, 0)
  if ($vanishes) { [IO.Directory]::Delete($Path, $true) }
  [pscustomobject]@{ Attributes = $attributes; Descriptor = $bytes }
}
$modules = $env:PSModulePath
foreach ($line in [IO.File]::ReadAllLines("$Root\cases.txt")) {
  $name, $system, $acls = $line -split "`t"
  $global:fakeData = "$Root\$name"
  $global:fakeRead = @()
  $env:PSModulePath = 'X:\theirs'
  $global:fakeSystem = $system -eq 'True'
  $global:fakeAcl = @{}
  foreach ($acl in $acls) { $path, $sddl = $acl -split '=', 2; $global:fakeAcl[$path] = $sddl }
  $ErrorActionPreference = 'Continue'
  # As with -EncodedCommand, an error nobody catches ends the script with 1.
  try { $global:LASTEXITCODE = 0; $said = & $Script *>&1 | Out-String -Width 4096; $code = $LASTEXITCODE }
  catch { $said = "$_"; $code = 1 }
  $ErrorActionPreference = 'Stop'
  if ($env:PSModulePath -ne "$PSHOME\Modules") { $global:faults += "modules from $env:PSModulePath" }
  $env:PSModulePath = $modules
  "=== $name $code"
  $said
}
if ($global:faults) { throw ($global:faults | Select-Object -Unique | Out-String) }
"#;

    const ROOTS: [&str; 2] = ["private-ai", "llama.cpp"];
    /// The folders the installers and the manager make in the roots.
    const FIXED: [&str; 11] = [
        r"llama.cpp\config",
        r"llama.cpp\logs",
        r"llama.cpp\models",
        r"llama.cpp\state",
        r"private-ai\config",
        r"private-ai\logs",
        r"private-ai\models",
        r"private-ai\observer",
        r"private-ai\web",
        r"private-ai\gateway",
        r"private-ai\strata",
    ];
    const OURS: &str = "PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)";
    /// An account of no machine, so its name is its SID.
    const USER: &str = "S-1-5-21-1-2-3-1001";

    fn owned_by_user(path: &str) -> String {
        format!("{path}=O:{USER}G:SYD:{OURS}")
    }

    /// A scratch folder with a `%ProgramData%` for each case, deleted when dropped.
    struct Cases {
        root: PathBuf,
        lines: Vec<String>,
    }

    impl Drop for Cases {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    impl Cases {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("xtask-roots-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Self {
                root,
                lines: Vec::new(),
            }
        }

        /// A case whose `%ProgramData%` holds `folders`; answers its path.
        fn add(&mut self, folders: &[&str], system: bool, acls: &[String]) -> PathBuf {
            let name = format!("case{}", self.lines.len());
            let data = self.root.join(&name);
            std::fs::create_dir(&data).unwrap();
            for folder in folders {
                std::fs::create_dir_all(data.join(folder)).unwrap();
            }
            self.lines
                .push(format!("{name}\t{system}\t{}", acls.join("\t")));
            data
        }

        /// Runs the script for `roots` over every case; the exit code and output of
        /// each.
        fn run(&self, roots: &[&str]) -> Vec<(i32, String)> {
            self.run_text(&data_roots_script(&read(SCRIPT), roots))
        }

        /// The same for `script`, already filled in.
        fn run_text(&self, script: &str) -> Vec<(i32, String)> {
            std::fs::write(self.root.join("cases.txt"), self.lines.join("\r\n")).unwrap();
            let said = self.harness(script, &[]);
            let ran: Vec<_> = said
                .split("=== ")
                .skip(1)
                .map(|case| {
                    let (head, text) = case.split_once('\n').unwrap();
                    let code = head.trim().rsplit(' ').next().unwrap().parse().unwrap();
                    (code, text.trim().to_string())
                })
                .collect();
            assert_eq!(ran.len(), self.lines.len(), "{said}");
            ran
        }

        /// What [`HARNESS`] prints.
        fn harness(&self, script: &str, more: &[&str]) -> String {
            let script = script.replace(IS_SYSTEM, "$global:fakeSystem");
            std::fs::write(self.root.join("script.ps1"), script).unwrap();
            std::fs::write(self.root.join("harness.ps1"), HARNESS).unwrap();
            let out = Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive"])
                .args(["-ExecutionPolicy", "Bypass", "-File"])
                .arg(self.root.join("harness.ps1"))
                .arg("-Script")
                .arg(self.root.join("script.ps1"))
                .arg("-Root")
                .arg(&self.root)
                .args(more)
                .env("ProgramData", r"X:\theirs")
                // PowerShell 7's, when cargo runs from it, holds modules 5.1 cannot load.
                .env_remove("PSModulePath")
                .output()
                .expect("powershell.exe");
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(
                out.status.success(),
                "{said}{}",
                String::from_utf8_lossy(&out.stderr)
            );
            said.into_owned()
        }
    }

    /// What the fake `Invoke-Manager` was asked to start for the case `data`:
    /// `<path>|<whether Strata's folder was still there>`, one a line.
    fn started(data: &Path) -> String {
        std::fs::read_to_string(format!("{}.started", data.display())).unwrap_or_default()
    }

    /// KF3: whatever the framework's manager does, the deletion goes on to `rd`.
    #[test]
    fn kf3_the_deletion_script_run_goes_on_to_rd_whatever_the_manager_does() {
        let (wxs, root, folder, _) = DELETIONS[1];
        let mut cases = Cases::new("kf3-rd");
        let kinds = ["none", "ok", "old", "unstartable"];
        let data: Vec<PathBuf> = kinds
            .iter()
            .map(|kind| {
                let framework = (*kind != "none").then(|| format!("framework={kind}"));
                cases.add(&[root, folder], true, framework.as_slice())
            })
            .collect();

        let ran = cases.run_text(&var(wxs, DELETE));
        for ((kind, data), (code, said)) in kinds.iter().zip(&data).zip(&ran) {
            assert_eq!(*code, 0, "{kind}: {said}");
            assert!(!data.join(folder).exists(), "{kind}: not deleted: {said}");
            let started = started(data);
            if *kind == "none" {
                assert_eq!(started, "", "{kind}");
            } else {
                assert!(
                    started.ends_with("pai-manager.exe|True\n") && started.lines().count() == 1,
                    "{kind}: {started:?}"
                );
            }
        }
    }

    /// KF3: a manager that failed and an `rd` that fails still leave the "Kept" line.
    #[test]
    fn kf3_the_deletion_script_run_keeps_the_kept_line_when_rd_fails() {
        use std::os::windows::fs::OpenOptionsExt;
        let (wxs, root, folder, _) = DELETIONS[1];
        let mut cases = Cases::new("kf3-held");
        let data = cases.add(&[root, folder], true, &["framework=old".to_string()]);
        let file = data.join(folder).join("held.txt");
        std::fs::write(&file, "data").unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap();

        let ran = cases.run_text(&var(wxs, DELETE));
        drop(held);
        let (code, said) = &ran[0];
        assert_ne!(started(&data), "", "the manager was not tried: {said}");
        assert_eq!(*code, 0, "{said}");
        let kept = format!("Kept: {}", data.join(folder).display());
        assert!(said.contains(&kept), "no {kept:?}: {said}");
    }

    /// KF3: the guard of these runs. A script that starts a program outside
    /// `Invoke-Manager`, which the harness fakes, is refused before it runs.
    #[test]
    #[should_panic(expected = "REFUSED")]
    fn kf3_the_harness_refuses_a_script_that_starts_the_manager_itself() {
        let cases = Cases::new("kf3-guard");
        let script = var(STRATA_WXS, DELETE);
        let start = "\n& 'X:\\framework\\pai-manager.exe' open-strata-state\n";
        cases.run_text(&format!("{start}{script}"));
    }

    /// KF3: only Strata's deletion opens Strata's state. The second run, of a copy
    /// of the script without that condition, shows that this one would see it.
    #[test]
    fn kf3_another_product_s_deletion_starts_nothing() {
        let (wxs, root, folder, _) = DELETIONS[0];
        let guarded = var(wxs, DELETE);
        let guard = r"if ($delete -eq 'private-ai\strata') { Open-StrataState }";
        assert!(guarded.contains(guard), "no guard to take away");
        let unguarded = guarded.replace(guard, "Open-StrataState");
        for (name, script, starts) in [("kf3-other", guarded, 0), ("kf3-bare", unguarded, 1)] {
            let mut cases = Cases::new(name);
            let data = cases.add(&[root, folder], true, &["framework=ok".to_string()]);
            let ran = cases.run_text(&script);
            assert_eq!(ran[0].0, 0, "{name}: {ran:#?}");
            assert!(!data.join(folder).exists(), "{name}: not deleted: {ran:#?}");
            assert_eq!(started(&data).lines().count(), starts, "{name}: {ran:#?}");
        }
    }

    /// KF3: SYSTEM starts no program found through an `InstallDir` that is not a
    /// full path.
    #[test]
    fn kf3_an_install_dir_that_is_not_a_full_path_starts_nothing_and_is_said() {
        let (wxs, root, folder, _) = DELETIONS[1];
        let mut cases = Cases::new("kf3-relative");
        let kinds = ["relative", "rooted", "drive"];
        let data: Vec<PathBuf> = kinds
            .iter()
            .map(|kind| cases.add(&[root, folder], true, &[format!("framework={kind}")]))
            .collect();

        let ran = cases.run_text(&var(wxs, DELETE));
        for ((kind, data), (code, said)) in kinds.iter().zip(&data).zip(&ran) {
            assert_eq!(*code, 0, "{kind}: {said}");
            assert!(!data.join(folder).exists(), "{kind}: not deleted: {said}");
            assert_eq!(started(data), "", "{kind}");
            assert!(
                said.contains("state folder was not opened"),
                "{kind}: {said}"
            );
        }
    }

    /// KF3: a function of the reaching ones that the renaming missed would take
    /// the fake's place, so the harness does not run such a script.
    #[test]
    #[should_panic(expected = "REFUSED, not renamed")]
    fn kf3_the_harness_refuses_a_reaching_function_it_did_not_rename() {
        let cases = Cases::new("kf3-indented");
        let script = var(STRATA_WXS, DELETE);
        let again = "\n    function Invoke-Manager([string]$Path) { 0 }\n";
        cases.run_text(&format!("{again}{script}"));
    }

    fn junction(link: &Path, target: &Path) {
        let made = Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .args([link, target])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }

    #[test]
    fn dg1_the_data_roots_script_run_passes_good_roots_and_makes_none_unless_system() {
        let mut cases = Cases::new("good");
        let missing = cases.add(&[], false, &[]);
        let all: Vec<&str> = ROOTS.into_iter().chain(FIXED).collect();
        let deeper = r"private-ai\logs\deeper";
        let with_deeper: Vec<&str> = all.iter().copied().chain([deeper]).collect();
        // The rights in a fixed folder differ by design; what lies deeper is
        // not looked at.
        let good = [
            format!("private-ai=O:BAG:SYD:{OURS}"),
            format!(r"private-ai\models=O:BAG:SYD:{OURS}(A;OICI;0x1301bf;;;S-1-5-80-0)"),
            owned_by_user(deeper),
        ];
        cases.add(&with_deeper, false, &good);
        cases.add(&with_deeper, true, &good);
        // The installing user may not read it: the run as SYSTEM will.
        let hidden = r"llama.cpp\config=unreadable".to_string();
        cases.add(&all, false, &[hidden]);
        let made = cases.add(&[], true, &[]);

        let ran = cases.run(&ROOTS);
        assert!(ran.iter().all(|(code, _)| *code == 0), "{ran:#?}");
        let count = std::fs::read_dir(missing).unwrap().count();
        assert_eq!(count, 0, "made with this account as the owner");
        assert!(ROOTS.iter().all(|r| made.join(r).is_dir()), "not made");
    }

    /// Whatever goes wrong, the install ends: a `trap` or a `catch` that lets it
    /// go on would leave the roots unjudged.
    #[test]
    fn dg1_the_data_roots_script_run_fails_on_an_error_it_does_not_expect() {
        let mut cases = Cases::new("error");
        for system in [false, true] {
            cases.add(&ROOTS, system, &["*=no machine folder".to_string()]);
        }
        cases.add(&[], true, &["private-ai=not made".to_string()]);
        let mut unknown = Cases::new("unknown");
        for system in [false, true] {
            unknown.add(&["theirs"], system, &[]);
        }
        let mut ran = cases.run(&ROOTS);
        ran.extend(unknown.run(&["theirs"]));
        assert!(ran.iter().all(|(code, _)| *code != 0), "{ran:#?}");
    }

    /// One handle, opened on the folder itself: a link's own attributes and rights,
    /// not those of its target, whose rights hold an entry the link has not. And
    /// the machine's folder, whatever the environment says.
    #[test]
    fn dg1_the_data_roots_script_run_reads_a_link_itself_and_no_environment() {
        const REPARSE_POINT: u32 = 0x400;
        const DIRECTORY: u32 = 0x10;
        let cases = Cases::new("reads");
        let (link, target) = (cases.root.join("link"), cases.root.join("target"));
        std::fs::create_dir(&target).unwrap();
        // S-1-5-11, Authenticated Users: AU in SDDL.
        let marked = Command::new("icacls.exe")
            .arg(&target)
            .args(["/grant", "*S-1-5-11:(R)"])
            .output()
            .unwrap();
        assert!(marked.status.success(), "{marked:?}");
        junction(&link, &target);
        let paths = [&target, &link, &cases.root.join("nothing")];
        let paths = paths.map(|p| p.display().to_string()).join("\r\n");
        std::fs::write(cases.root.join("reads.txt"), paths).unwrap();

        let script = data_roots_script(&read(SCRIPT), &ROOTS);
        let said = cases.harness(&script, &["-Read"]);
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(lines.len(), 4, "{said}");
        let read = |line: &str| {
            let (attributes, sddl) = line.split_once(' ').expect("read");
            let attributes: u32 = attributes.parse().unwrap();
            assert!(sddl.starts_with("O:"), "no owner: {said}");
            let kind = attributes & (DIRECTORY | REPARSE_POINT);
            (kind, sddl.contains(";;;AU)"))
        };
        assert_eq!(read(lines[0]), (DIRECTORY, true), "the folder: {said}");
        let link_itself = (DIRECTORY | REPARSE_POINT, false);
        assert_eq!(read(lines[1]), link_itself, "the link: {said}");
        assert_eq!(lines[2], "missing");
        let drive = std::env::var("SystemDrive").unwrap();
        let machine = format!(r"{drive}\ProgramData").to_lowercase();
        assert_eq!(lines[3].to_lowercase(), machine);
    }

    #[test]
    fn dg1_the_data_roots_script_run_refuses_what_another_account_can_change() {
        let mut cases = Cases::new("bad");
        let mut bad = Vec::new();
        let mut add = |folder: &str, system, acls: &[String]| {
            let folders: Vec<&str> = ROOTS.into_iter().chain([folder]).collect();
            let data = cases.add(&folders, system, acls);
            bad.push((data.join(folder), acls.join(" ")));
            data
        };
        // The folder of the test's own account, as Windows describes it.
        let own = add("private-ai", false, &["private-ai=real".to_string()]);
        for folder in ROOTS.into_iter().chain(FIXED) {
            add(folder, false, &[owned_by_user(folder)]);
        }
        // Data, folders, attributes both kinds, deletion, DACL, owner; one that
        // only what is made there later gets; one to a service.
        for entry in [
            "(A;;0x2;;;BU)",
            "(A;;0x4;;;BU)",
            "(A;;0x10;;;BU)",
            "(A;;0x40;;;BU)",
            "(A;;0x100;;;BU)",
            "(A;;0x10000;;;BU)",
            "(A;;0x40000;;;BU)",
            "(A;;0x80000;;;BU)",
            "(A;;GW;;;BU)",
            "(A;OICIIO;GA;;;CO)",
            "(A;OICI;0x1301bf;;;S-1-5-80-0)",
            "(XA;OICI;FA;;;BU;(Member_of {SID(BU)}))",
        ] {
            let acl = format!("llama.cpp=O:SYG:SYD:{OURS}{entry}");
            add("llama.cpp", false, &[acl]);
        }
        // No DACL: everybody may do everything.
        let open = "llama.cpp=O:SYG:SYD:NO_ACCESS_CONTROL".to_string();
        add("llama.cpp", false, &[open]);
        add("llama.cpp", false, &["llama.cpp=unknown entry".to_string()]);
        add("llama.cpp", false, &["llama.cpp=unreadable".to_string()]);
        let hidden = r"llama.cpp\config";
        add(hidden, true, &[format!("{hidden}=unreadable")]);
        // A link whose owner and rights are good.
        for link in ["private-ai", r"private-ai\models"] {
            let data = add(link, false, &["link".to_string()]);
            let (link, target) = (data.join(link), data.join("target"));
            std::fs::rename(&link, &target).unwrap();
            junction(&link, &target);
        }
        // Taken away for the moment in which SYSTEM reads it.
        for root in ROOTS {
            let data = add(root, true, &[format!("{root}=gone")]);
            std::fs::remove_dir(data.join(root)).unwrap();
        }

        let ran = cases.run(&ROOTS);
        let passed: Vec<_> = bad
            .iter()
            .zip(&ran)
            .filter(|((folder, _), (code, said))| {
                *code == 0 || !said.contains(&folder.display().to_string())
            })
            .collect();
        assert!(passed.is_empty(), "not refused by name: {passed:#?}");

        // Folder (above), owner and remedy.
        let owner = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg("[Console]::OutputEncoding = [Text.Encoding]::UTF8; (Get-Acl $env:FOLDER).Owner")
            .env("FOLDER", own.join("private-ai"))
            .env_remove("PSModulePath")
            .output()
            .unwrap();
        let owner = String::from_utf8_lossy(&owner.stdout).trim().to_string();
        assert!(!owner.is_empty());
        for (said, owner) in [(&ran[0].1, owner.as_str()), (&ran[1].1, USER)] {
            assert!(said.contains(owner), "no owner {owner}: {said}");
            assert!(said.contains("SYSTEM"), "no remedy: {said}");
            assert!(said.to_lowercase().contains("rename"), "no remedy: {said}");
        }
    }

    /// llama.cpp's MSI looks at its own root alone.
    #[test]
    fn dg1_the_data_roots_script_run_judges_the_roots_it_is_given() {
        let mut cases = Cases::new("given");
        for root in ROOTS {
            cases.add(&ROOTS, false, &[owned_by_user(root)]);
        }
        let ran = cases.run(&["llama.cpp"]);
        let refused: Vec<bool> = ran.iter().map(|(code, _)| *code != 0).collect();
        assert_eq!(refused, [false, true], "{ran:#?}");
    }

    /// The removal page's checkbox: (`.wxs`, root judged, folder deleted, a fixed
    /// folder of the root's).
    const DELETIONS: [(&str, &str, &str, &str); 2] = [
        (ENGINE_WXS, "llama.cpp", "llama.cpp", r"llama.cpp\config"),
        (
            STRATA_WXS,
            "private-ai",
            r"private-ai\strata",
            r"private-ai\config",
        ),
    ];

    /// An uninstall is never refused, and a deletion through somebody else's
    /// folder cannot be undone.
    #[test]
    fn dg2_the_deletion_script_run_keeps_the_data_of_a_refused_root() {
        for (wxs, root, folder, fixed) in DELETIONS {
            let mut cases = Cases::new(&format!("keep-{root}"));
            let mut files = Vec::new();
            for refused in [root, fixed] {
                let acls = [owned_by_user(refused)];
                let data = cases.add(&[root, folder, fixed], true, &acls);
                files.push(data.join(folder).join("data.txt"));
                std::fs::write(files.last().unwrap(), "data").unwrap();
            }
            let ran = cases.run_text(&var(wxs, DELETE));
            for (file, (code, said)) in files.iter().zip(&ran) {
                assert!(file.is_file(), "{wxs}: deleted: {said}");
                assert_eq!(*code, 0, "{wxs}: {said}");
                assert!(said.contains(USER), "{wxs}: no reason: {said}");
            }
        }
    }

    /// As `rd /s /q` did: a read-only file goes too, and a link goes itself, not
    /// what it names. Strata's deletion leaves the framework's folders.
    #[test]
    fn dg2_the_deletion_script_run_deletes_a_good_folder_and_no_link_s_target() {
        for (wxs, root, folder, fixed) in DELETIONS {
            let mut cases = Cases::new(&format!("delete-{root}"));
            let missing = cases.add(&[], true, &[]);
            let data = cases.add(&[root, folder, fixed, "target"], true, &[]);
            let target = data.join("target").join("theirs.txt");
            std::fs::write(&target, "theirs").unwrap();
            junction(&data.join(folder).join("link"), &data.join("target"));
            let file = data.join(folder).join("read-only.txt");
            std::fs::write(&file, "data").unwrap();
            let mut rights = std::fs::metadata(&file).unwrap().permissions();
            rights.set_readonly(true);
            std::fs::set_permissions(&file, rights).unwrap();

            let ran = cases.run_text(&var(wxs, DELETE));
            assert!(ran.iter().all(|(code, _)| *code == 0), "{wxs}: {ran:#?}");
            assert!(!data.join(folder).exists(), "{wxs}: not deleted: {ran:#?}");
            assert!(target.is_file(), "{wxs}: deleted through the link");
            let kept = data.join(fixed).is_dir();
            assert_eq!(kept, root != folder, "{wxs}: {fixed}");
            let made = std::fs::read_dir(missing).unwrap().count();
            assert_eq!(made, 0, "{wxs}: a missing root made by an uninstall");
        }
    }

    /// A root missing when it is read is not judged: what is there afterwards is
    /// left alone. One that goes after the read leaves nothing to delete.
    #[test]
    fn dg2_the_deletion_script_run_deletes_only_a_root_it_has_read() {
        for (wxs, root, folder, _) in DELETIONS {
            let mut cases = Cases::new(&format!("unread-{root}"));
            let data = cases.add(&[root, folder], true, &[format!("{root}=not yet there")]);
            let file = data.join(folder).join("theirs.txt");
            std::fs::write(&file, "theirs").unwrap();
            cases.add(&[root, folder], true, &[format!("{root}=vanishes")]);

            let ran = cases.run_text(&var(wxs, DELETE));
            assert!(file.is_file(), "{wxs}: deleted unread: {ran:#?}");
            for (code, said) in &ran {
                assert_eq!((*code, said.as_str()), (0, ""), "{wxs}");
            }
        }
    }

    /// A file somebody holds open stays, and with it the folder: the person ticked
    /// the box, so the log says it.
    #[test]
    fn dg2_the_deletion_script_run_says_what_it_could_not_delete() {
        use std::os::windows::fs::OpenOptionsExt;
        let (wxs, root, folder, _) = DELETIONS[1];
        let mut cases = Cases::new("held");
        let data = cases.add(&[root, folder], true, &[]);
        let file = data.join(folder).join("held.txt");
        std::fs::write(&file, "data").unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap();

        let ran = cases.run_text(&var(wxs, DELETE));
        drop(held);
        let (code, said) = &ran[0];
        assert!(file.is_file(), "deleted while held");
        let kept = format!("Kept: {}", data.join(folder).display());
        assert!(said.contains(&kept), "no {kept:?}: {said}");
        assert_eq!(*code, 0, "{said}");
    }

    /// Without it no case above ran as SYSTEM, and the real one would answer.
    #[test]
    fn dg1_the_data_roots_script_asks_once_who_runs_it() {
        assert_eq!(ps_code(SCRIPT).matches(IS_SYSTEM).count(), 1);
    }

    /// `Get-Acl` comes from a module; `Add-Type` compiles through files in the
    /// temporary folder the environment names, which may be the installing
    /// user's. The variables: `environment.rs`.
    #[test]
    fn dg1_the_data_roots_script_trusts_nothing_of_the_environment() {
        let code = ps_code(SCRIPT);
        for command in ["Get-Acl", "Add-Type"] {
            assert!(!code.contains(command), "{command}: {code}");
        }
    }
}
