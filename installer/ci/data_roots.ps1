# The check of the machine folders, through the real installers and the installed manager
# (ARCHITECTURE.md, "Machine folders made before ours (DG)", point 5, slice DG4). Run elevated, one
# phase per step of the workflow, each where the runner is in the state it needs:
#
#   first        nothing installed: the engine's first install over a root another account made
#   installed    both just installed: who owns the folders, what a standard account can add
#   refused      both installed: repairs, an upgrade and the manager's start over a refused root
#   uninstall    nothing installed, the trees still there: the framework's first install, the
#                uninstalls and the deletion over refused roots; it leaves no product and no tree
#   environment  what a program started as SYSTEM through the installers' starter has in its
#                environment
#
#   data_roots.ps1 -Phase <phase> -Logs <folder> [-Engine <llama.cpp's MSI>]
#                  [-Framework <the framework's MSI; for `refused`, another build than the installed one>]
#                  [-Starter <pai_msi.dll as the job built it; for `environment`>]
#
# One PASS or FAIL line per expectation; exit 1 when one fails, after taking back what it changed.
param(
  [Parameter(Mandatory)][ValidateSet('first', 'installed', 'refused', 'uninstall', 'environment')][string]$Phase,
  [Parameter(Mandatory)][string]$Logs,
  [string]$Engine,
  [string]$Framework,
  [string]$Starter
)
$ErrorActionPreference = 'Stop'

$script:failed = @()
function Expect([string]$Name, [bool]$Ok, [string]$Detail, [switch]$Fatal) {
  Write-Host "$(if ($Ok) { 'PASS' } else { 'FAIL' }) ${Name}: $Detail"
  if (-not $Ok) {
    $script:failed += $Name
    if ($Fatal) { throw "cannot go on after: $Name" }
  }
}

# Polls $Probe until it answers something true or $Seconds pass; its last answer.
function Wait-For([scriptblock]$Probe, [int]$Seconds) {
  $until = (Get-Date).AddSeconds($Seconds)
  do {
    $answer = try { & $Probe } catch { $null }
    if ($answer) { return $answer }
    Start-Sleep -Milliseconds 500
  } while ((Get-Date) -lt $until)
  return $answer
}

$engineRoot = "$env:ProgramData\llama.cpp"
$frameworkRoot = "$env:ProgramData\private-ai"
$fixed = @{
  $engineRoot    = 'config', 'logs', 'models', 'state'
  $frameworkRoot = 'config', 'logs', 'models', 'observer', 'web', 'gateway', 'strata'
}
$trusted = 'S-1-5-18', 'S-1-5-32-544'   # SYSTEM, Administrators
$work = "$env:ProgramData\ci-data-roots"
$user = 'ci-roots-user'
$markers = @('CI_PROBE_USER')
$recorded = @{}
$cred = $null

# --- the standard account

# A command line of cmd.exe as the account, in a fresh logon, bounded: its exit code.
function Invoke-AsAccount([string]$Command) {
  $p = Start-Process "$env:SystemRoot\System32\cmd.exe" -Credential $cred -WorkingDirectory "$env:SystemRoot\System32" -PassThru -WindowStyle Hidden -ArgumentList '/d', '/c', $Command
  $null = $p.Handle
  if (-not $p.WaitForExit(60000)) {
    $p.Kill($true)
    throw "the account's '$Command' did not end in 60 s"
  }
  $p.ExitCode
}

# The folder $Path made by the account, with a file in it.
function New-AccountFolder([string]$Path) {
  $code = Invoke-AsAccount "mkdir $Path\config && echo held>$Path\config\held.txt"
  $owner = Get-Owner $Path
  Expect "the account makes $Path" ($code -eq 0 -and $owner -eq $accountSid -and (Test-Path "$Path\config\held.txt")) "exit $code, owner $owner" -Fatal
}

# What the account can add to the folder $Path: a file, a folder, both or nothing.
function Get-Addable([string]$Path) {
  $file = "$Path\ci-added.txt"
  $folder = "$Path\ci-added"
  $null = Invoke-AsAccount "echo x>$file"
  $null = Invoke-AsAccount "mkdir $folder"
  $added = @($file, $folder | Where-Object { Test-Path -LiteralPath $_ })
  if ($added) { Remove-Item -Recurse -Force -LiteralPath $added }
  @($added | ForEach-Object { Split-Path -Leaf $_ }) -join ', '
}

# --- the folders

function Get-Owner([string]$Path) {
  (Get-Acl -LiteralPath $Path).GetOwner([Security.Principal.SecurityIdentifier]).Value
}

function Set-Owner([string]$Path, [string]$Sid) {
  $said = icacls $Path /setowner "*$Sid"
  if ($LASTEXITCODE -ne 0) { throw "icacls /setowner exited $LASTEXITCODE on ${Path}: $said" }
}

# Both roots, the folder alone, given to the account; how they were is recorded first.
function Set-AccountOwner {
  foreach ($root in $frameworkRoot, $engineRoot) {
    $acl = "$work\$(Split-Path -Leaf $root).acl"
    $said = icacls $root /save $acl
    if ($LASTEXITCODE -ne 0) { throw "icacls /save exited $LASTEXITCODE on ${root}: $said" }
    $script:recorded[$root] = @{ Owner = Get-Owner $root; Acl = $acl }
    Set-Owner $root $accountSid
  }
}

# The roots that are there, back to the recorded owner and DACL.
function Restore-Owners {
  foreach ($root in @($script:recorded.Keys)) {
    if (Test-Path -LiteralPath $root) {
      Set-Owner $root $script:recorded[$root].Owner
      $said = icacls (Split-Path $root) /restore $script:recorded[$root].Acl
      if ($LASTEXITCODE -ne 0) { throw "icacls /restore exited $LASTEXITCODE on ${root}: $said" }
    }
    $script:recorded.Remove($root)
  }
}

# Each file under the folders, with its hash.
function Get-Files([string[]]$Folders) {
  @(Get-ChildItem -LiteralPath $Folders -Recurse -Force -File |
      Get-FileHash -Algorithm SHA256 | ForEach-Object { "$($_.Hash) $($_.Path)" } | Sort-Object)
}

# A line for each file gone, changed or added between two listings of Get-Files.
function Get-Changes([string[]]$Before, [string[]]$Now) {
  $left = @{}
  foreach ($line in $Now) { $hash, $path = $line -split ' ', 2; $left[$path] = $hash }
  foreach ($line in $Before) {
    $hash, $path = $line -split ' ', 2
    if (-not $left.ContainsKey($path)) { "gone: $path" }
    elseif ($left[$path] -ne $hash) { "changed: $path" }
    $left.Remove($path)
  }
  foreach ($path in $left.Keys) { "added: $path" }
}

# --- the installers

function Invoke-Msi([string]$Name, [string]$Switches) {
  (Start-Process msiexec.exe -Wait -PassThru -ArgumentList "$Switches /qn /norestart /l*v `"$(Get-MsiLog $Name)`"").ExitCode
}
function Get-MsiLog([string]$Name) { "$Logs\ci-roots-$Name.log" }

# Why the run $Name was not the refusal of $Roots; nothing when it was. 1603 is any fatal error:
# the check's own message, with the folder, tells it apart.
function Get-RefusalFault([string]$Name, [int]$Code, [string[]]$Roots) {
  if ($Code -ne 1603) { return "$Name exited $Code, expected 1603" }
  foreach ($root in $Roots) {
    if (-not (Select-String -LiteralPath (Get-MsiLog $Name) -SimpleMatch "Refused: the folder $root " -Quiet)) {
      return "the log of $Name does not refuse $root"
    }
  }
}

# What a product left on the machine: its key, its programs, its services.
function Get-Installed([string]$Name, [string]$Services) {
  @(
    "HKLM:\Software\$Name", "$env:ProgramFiles\$Name" | Where-Object { Test-Path -LiteralPath $_ }
    (Get-Service $Services -ErrorAction SilentlyContinue).Name
  ) -join ', '
}

function Get-ProductCode([string]$DisplayName) {
  $product = @(Get-ChildItem 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall' |
      Get-ItemProperty | Where-Object { $_.DisplayName -like $DisplayName -and $_.PSChildName -like '{*}' })
  if ($product.Count -ne 1) { throw "$($product.Count) installed products are $DisplayName" }
  $product[0].PSChildName
}
function Get-FrameworkState {
  $pai = Join-Path (Get-ItemProperty 'HKLM:\Software\private-ai').InstallDir 'bin\pai.exe'
  "$(& $pai --version) $(Get-ProductCode 'Private AI Framework v*'), the manager's process $((Get-Manager).ProcessId)"
}
function Get-Web {
  (Invoke-WebRequest 'http://127.0.0.1:23601/' -SkipHttpErrorCheck -NoProxy -TimeoutSec 5).StatusCode
}

# --- the manager

function Get-Manager { Get-CimInstance Win32_Service -Filter "Name='private-ai-manager'" }

# The manager once it stays up: it says Running before it has checked the folders.
function Wait-Manager([int]$Seconds) {
  Wait-For {
    $first = Get-Manager
    if ($first.State -eq 'Running') {
      Start-Sleep -Seconds 6
      $then = Get-Manager
      if ($then.State -eq 'Running' -and $then.ProcessId -eq $first.ProcessId) { $then }
    }
  } $Seconds
}

# The longest time, in seconds, one process of the manager was seen Running during $Seconds.
function Get-LongestRun([int]$Seconds) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  $process = 0
  $since = 0.0
  $longest = 0.0
  while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
    $now = Get-Manager
    $at = $clock.Elapsed.TotalSeconds
    if ($now.State -ne 'Running') { $process = 0 }
    elseif ($now.ProcessId -ne $process) { $process = $now.ProcessId; $since = $at }
    else { $longest = [Math]::Max($longest, $at - $since) }
    Start-Sleep -Milliseconds 250
  }
  [Math]::Round($longest, 1)
}

# --- the deletion behind the removal page's checkbox, whose page a silent run does not show: the
# installer's script, filled in as msi::data_roots_vars does for llama.cpp's MSI, run as SYSTEM.
function Invoke-Deletion {
  $text = Get-Content -LiteralPath "$PSScriptRoot\..\msi-check-data-roots.ps1" -Raw
  $text = $text.Replace("'{ROOTS}'", "'llama.cpp'").Replace("'{DELETE}'", "'llama.cpp'")
  Set-Content -LiteralPath "$work\delete.ps1" -Value $text -Encoding ascii
  Set-Content -LiteralPath "$work\run.ps1" -Encoding ascii -Value @'
& "$PSScriptRoot\delete.ps1" *> "$PSScriptRoot\delete.log"
$code = $LASTEXITCODE
Set-Content "$PSScriptRoot\delete.done" "$code $([Security.Principal.WindowsIdentity]::GetCurrent().User)"
'@
  Remove-Item "$work\delete.log", "$work\delete.done" -ErrorAction SilentlyContinue
  $action = New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$work\run.ps1`""
  Register-ScheduledTask -TaskName 'ci-data-roots' -Action $action -User 'SYSTEM' -RunLevel Highest -Force | Out-Null
  try {
    Start-ScheduledTask -TaskName 'ci-data-roots'
    $done = Wait-For { Get-Content -LiteralPath "$work\delete.done" -ErrorAction SilentlyContinue } 120
  } finally { Unregister-ScheduledTask -TaskName 'ci-data-roots' -Confirm:$false }
  if ("$done" -ne '0 S-1-5-18') { throw "the deletion ended with '$done', expected exit code 0 as SYSTEM" }
  "$(Get-Content -LiteralPath "$work\delete.log" -Raw -ErrorAction SilentlyContinue)"
}

# --- the environment probe

# The names the starter gives a program: the list in its source, their one place.
function Get-ProbeNames([string[]]$Source) {
  $list = ((($Source -join "`n") -split 'Some\(vec!\[')[1] -split '\]\)')[0]
  [regex]::Matches($list, '\(\s*"(\w+)"\s*,') | ForEach-Object { $_.Groups[1].Value }
}

# The answers of the probe's actions in the lines of its log, by `system` and `quiet`. Each is
# between two lines of its own, taken whole: the log holds the commands too. Only the numbered
# lines are read: the installer writes its own among them. A number skipped, or a line so long
# that findstr cuts it and drops the next, is a loss.
function Get-ProbeAnswers([string[]]$Log) {
  $answers = @{}
  $who = $null
  foreach ($line in $Log) {
    # WixQuietExec writes its name before each line.
    $text = ($line -replace '^WixQuietExec(64)?:  ', '').TrimEnd()
    if ($text -match '^ci-probe (system|quiet) begin$') {
      $who = $Matches[1]
      $answers[$who] = @{ Ended = $false; Sid = ''; Variables = @{}; Count = 0; Lost = $false }
    } elseif ($who) {
      if ($text -eq "ci-probe $who end") { $answers[$who].Ended = $true; $who = $null }
      elseif ($text -match '^(\d+):(.*)$') {
        $said = $Matches[2]
        if ([int]$Matches[1] -ne (++$answers[$who].Count) -or $said.Length -ge 8000) { $answers[$who].Lost = $true }
        if ($said -match '^"[^"]*","(S-1-[\d-]+)"$') { $answers[$who].Sid = $Matches[1] }
        elseif ($said -match '^([^=]+)=(.*)$') { $answers[$who].Variables[$Matches[1]] = $Matches[2] }
      }
    }
  }
  $answers
}

# Which markers came through WixQuietExec: printed, never a verdict.
function Get-ProbeNote([string[]]$Log) {
  $quiet = (Get-ProbeAnswers $Log)['quiet']
  $has = @($markers | Where-Object { $quiet.Ended -and $quiet.Variables.ContainsKey($_) }) -join ', '
  "through WixQuietExec: $(if (-not $quiet.Ended) { 'no answer' } elseif ($has) { $has } else { 'none' })"
}

# What is wrong in the starter's answer: nothing when SYSTEM's program has the variables of $Names,
# each folder Windows' own. $Folders: Windows', the machine's data folder, Program Files.
function Get-ProbeFault([string[]]$Log, [string[]]$Names, [string[]]$Folders) {
  $system = (Get-ProbeAnswers $Log)['system']
  if (-not $system.Ended) { return 'the probe proves nothing: no whole answer of the system action' }
  if ($system.Sid -ne 'S-1-5-18') { return "the probe proves nothing: the system action ran as '$($system.Sid)'" }
  $windows, $data, $programs = $Folders
  $allowed = @{
    SystemDrive = $windows.Split('\')[0]; SystemRoot = $windows; windir = $windows
    ComSpec = "$windows\System32\cmd.exe"; Path = "$windows\System32"
    PSModulePath = "$windows\System32\WindowsPowerShell\v1.0\Modules"
    TEMP = "$windows\SystemTemp", "$windows\Temp"; TMP = "$windows\SystemTemp", "$windows\Temp"
    ProgramData = $data; ALLUSERSPROFILE = $data; ProgramFiles = $programs
  }
  $has = $system.Variables
  # cmd.exe adds PROMPT itself.
  $faults = @(
    if ($system.Lost) { 'lines are lost or cut' }
    $has.Keys | Where-Object { $_ -ne 'PROMPT' -and $Names -notcontains $_ } | ForEach-Object { "a name too many: $_" }
    $Names | Where-Object { -not $has.ContainsKey($_) } | ForEach-Object { "a name is missing: $_" }
    $Names | Where-Object { $has.ContainsKey($_) -and $allowed.ContainsKey($_) -and $allowed[$_] -notcontains $has[$_] } |
      ForEach-Object { "not Windows' own folder: $_" }
  )
  $faults -join '; '
}

function Remove-Marker {
  [Environment]::SetEnvironmentVariable($markers[0], $null, 'User')
}

# --- the phases

function Test-First {
  Expect 'no root on the runner yet' (-not (Test-Path $engineRoot) -and -not (Test-Path $frameworkRoot)) "$engineRoot, $frameworkRoot" -Fatal

  New-AccountFolder $engineRoot
  $held = Get-Files $engineRoot
  $code = Invoke-Msi 'first-made' "/i `"$Engine`""
  $fault = Get-RefusalFault 'first-made' $code $engineRoot
  $left = Get-Installed 'llama.cpp' 'llama.cpp_*'
  $changes = Get-Changes $held (Get-Files $engineRoot)
  $owner = Get-Owner $engineRoot
  Expect 'a root another account made refuses the first install' (-not $fault -and -not $left -and -not $changes -and $owner -eq $accountSid) "$fault; installed: '$left'; files: '$($changes -join ', ')'; owner $owner"
  Remove-Item -Recurse -Force -LiteralPath $engineRoot

  $target = "$env:ProgramData\ci-data-roots-target"
  New-AccountFolder $target
  $code = Invoke-AsAccount "mklink /J $engineRoot $target"
  Expect 'the account makes the link' ($code -eq 0 -and (Get-Item -LiteralPath $engineRoot -Force).LinkType -eq 'Junction') "exit $code" -Fatal
  $held = Get-Files $target
  $code = Invoke-Msi 'first-link' "/i `"$Engine`""
  $fault = Get-RefusalFault 'first-link' $code $engineRoot
  $left = Get-Installed 'llama.cpp' 'llama.cpp_*'
  $changes = Get-Changes $held (Get-Files $target)
  $link = (Get-Item -LiteralPath $engineRoot -Force).LinkType
  Expect 'a root that is a link refuses the first install' (-not $fault -and -not $left -and -not $changes -and $link -eq 'Junction') "$fault; installed: '$left'; files: '$($changes -join ', ')'; the root is a '$link'"
  # The link itself, then its target.
  cmd /c rmdir $engineRoot
  Remove-Item -Recurse -Force -LiteralPath $target
  Expect 'no root is left on the runner' (-not (Test-Path $engineRoot) -and -not (Test-Path $frameworkRoot) -and -not (Test-Path $target)) "$engineRoot, $frameworkRoot, $target"
}

function Test-Installed {
  $owners = foreach ($root in $frameworkRoot, $engineRoot) {
    foreach ($folder in @($root) + @($fixed[$root] | ForEach-Object { "$root\$_" })) {
      if ($folder -eq $root -or (Test-Path -LiteralPath $folder)) { [pscustomobject]@{ Folder = $folder; Owner = Get-Owner $folder } }
    }
  }
  $others = @($owners | Where-Object { $_.Owner -notin $trusted })
  Expect 'SYSTEM or the Administrators own the roots and their folders' (-not $others) (($owners | ForEach-Object { "$($_.Folder) $($_.Owner)" }) -join ', ')

  # The control, where users may add: without it a logon that fails would pass.
  $control = Get-Addable $work
  Expect 'the account can add where it may' ($control -eq 'ci-added.txt, ci-added') "${work}: '$control'" -Fatal
  $added = foreach ($root in $frameworkRoot, $engineRoot) { Get-Addable $root }
  Expect 'a standard account can add nothing to the roots' (-not ($added -join '')) "$frameworkRoot '$($added[0])', $engineRoot '$($added[1])'"
}

function Test-Refused {
  $before = Get-FrameworkState
  $code = Get-ProductCode 'Private AI Framework v*'
  $engineCode = Get-ProductCode 'llama.cpp v*'
  Set-AccountOwner

  # By product code: the file in dist\ is another build.
  $faults = @(
    Get-RefusalFault 'refused-repair-framework' (Invoke-Msi 'refused-repair-framework' "/fomus $code") $frameworkRoot, $engineRoot
    Get-RefusalFault 'refused-repair-engine' (Invoke-Msi 'refused-repair-engine' "/fomus $engineCode") $engineRoot
  )
  Expect 'a repair is refused' (-not $faults) "the framework's and the engine's; $($faults -join '; ')"
  $fault = Get-RefusalFault 'refused-upgrade' (Invoke-Msi 'refused-upgrade' "/i `"$Framework`"") $frameworkRoot, $engineRoot
  Expect 'an upgrade is refused' (-not $fault) "the framework's; $fault"
  $after = Get-FrameworkState
  $web = Wait-For { Get-Web } 10
  Expect 'the installed release still answers' ($after -eq $before -and $web -eq 200) "the web UI answers $web; before: $before; after: $after"

  $from = Get-Date
  $said = 'it reported no failure'
  try { Restart-Service private-ai-manager -Force } catch { $said = "$_" }
  # Over several of the SCM's restarts, 5 s apart.
  $longest = Get-LongestRun 20
  $events = @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Service Control Manager'; StartTime = $from } -ErrorAction SilentlyContinue)
  Expect 'the manager does not run over a refused root' ($longest -lt 3) "one process ran $longest s at most in 20 s; the restart: $said; $($events.Count) events of the SCM"
  Restore-Owners
  $manager = Wait-Manager 90
  Expect 'handed back, the manager starts by itself' ([bool]$manager) "the service is $((Get-Manager).State)"

  $exit = Invoke-Msi 'upgrade' "/i `"$Framework`""
  $new = Get-ProductCode 'Private AI Framework v*'
  $manager = Wait-Manager 60
  $web = Wait-For { if ((Get-Web) -eq 200) { 200 } } 30
  $gateway = Get-CimInstance Win32_Service -Filter "Name='private-ai-gateway'"
  Expect 'handed back, the upgrade passes' ($exit -eq 0 -and $new -ne $code -and [bool]$manager -and $web -eq 200) "exit $exit, product $code before, $new after, the manager is $((Get-Manager).State), the web UI answers $web"
  Expect 'the gateway stays off' ($gateway.StartMode -eq 'Manual' -and $gateway.State -eq 'Stopped') "$($gateway.StartMode) $($gateway.State)"
}

function Test-Uninstall {
  $exit = Invoke-Msi 'install-engine' "/i `"$Engine`""
  Expect 'the engine installs over its own tree' ($exit -eq 0) "exit $exit" -Fatal

  Remove-Item -Recurse -Force -LiteralPath $frameworkRoot
  New-AccountFolder $frameworkRoot
  $held = Get-Files $frameworkRoot
  $code = Invoke-Msi 'first-framework' "/i `"$Framework`""
  $fault = Get-RefusalFault 'first-framework' $code $frameworkRoot
  $left = Get-Installed 'private-ai' 'private-ai-*'
  $changes = Get-Changes $held (Get-Files $frameworkRoot)
  Expect 'a root another account made refuses the framework' (-not $fault -and -not $left -and -not $changes) "$fault; installed: '$left'; files: '$($changes -join ', ')'"
  Remove-Item -Recurse -Force -LiteralPath $frameworkRoot
  $exit = Invoke-Msi 'install-framework' "/i `"$Framework`""
  $manager = Wait-Manager 60
  Expect 'the framework installs once it is gone' ($exit -eq 0 -and [bool]$manager) "exit $exit, the manager is $((Get-Manager).State)" -Fatal
  # The manager makes the services of the instances its record names. The framework's uninstall
  # records the automatic ones, and writes nothing when the record names them already.
  $instance = @(Wait-For { (Get-Service 'llama.cpp_*').Name } 30 | Where-Object { $_ })
  $record = "$engineRoot\config\instances.boot"
  $booting = @(if (Test-Path -LiteralPath $record) { Get-Content -LiteralPath $record })
  Expect 'there is one instance, not in the boot record' ($instance.Count -eq 1 -and $booting -notcontains $instance[0]) "services '$($instance -join ', ')', the record names '$($booting -join ', ')'" -Fatal
  Set-Service -Name $instance[0] -StartupType Automatic

  Set-AccountOwner
  # The logs change until the services' processes end, just after the services say Stopped.
  $running = @(Get-CimInstance Win32_Service |
      Where-Object { ($_.Name -like 'private-ai-*' -or $_.Name -like 'llama.cpp_*') -and $_.ProcessId } | ForEach-Object { $_.ProcessId })
  Stop-Service 'private-ai-*', 'llama.cpp_*' -Force
  $null = Wait-For { -not (Get-Process | Where-Object { $_.Id -in $running }) } 30
  $alive = @(Get-Process | Where-Object { $_.Id -in $running } | ForEach-Object { "$($_.Name) ($($_.Id))" })
  Expect 'the processes of the services have ended' ($running.Count -gt 0 -and -not $alive) "$($running.Count) were running; left: '$($alive -join ', ')'" -Fatal
  $roots = $frameworkRoot, $engineRoot
  $held = Get-Files $roots
  $first = Invoke-Msi 'uninstall-framework' "/x `"$Framework`""
  # Before the engine's uninstall, which would take a service left behind.
  $still = @(Get-Service 'llama.cpp_*').Name
  Expect 'the framework takes the service of the instance away' (-not $still) "left: '$($still -join ', ')'"
  $second =Invoke-Msi 'uninstall-engine' "/x `"$Engine`""
  $left = @((Get-Installed 'private-ai' 'private-ai-*'), (Get-Installed 'llama.cpp' 'llama.cpp_*') | Where-Object { $_ }) -join ', '
  Expect 'an uninstall over refused roots goes through' ($first -eq 0 -and $second -eq 0 -and -not $left) "exit $first and $second; left: '$left'"
  $changes = Get-Changes $held (Get-Files $roots)
  Expect 'an uninstall over refused roots keeps what they hold' ($held.Count -gt 0 -and -not $changes) "$($held.Count) files; '$($changes -join ', ')'"

  $held = Get-Files $engineRoot
  $said = Invoke-Deletion
  $changes = if (Test-Path -LiteralPath $engineRoot) { Get-Changes $held (Get-Files $engineRoot) } else { 'the root is gone' }
  Expect 'the deletion as SYSTEM keeps a refused root' ($said.Contains("Kept: $engineRoot is not deleted") -and -not $changes) "files: '$($changes -join ', ')'; it said: $said"
  Restore-Owners
  $said = Invoke-Deletion
  Expect 'the deletion as SYSTEM deletes a good root' (-not (Test-Path -LiteralPath $engineRoot)) "${engineRoot}; it said: '$said'"
  Remove-Item -Recurse -Force -LiteralPath $frameworkRoot
}

function Test-Environment {
  $version = (Import-PowerShellDataFile "$PSScriptRoot\..\wix-toolset.psd1").Version
  $msi = "$work\environment_probe.msi"
  wix build -arch x64 -ext "WixToolset.Util.wixext/$version" -d StarterDll=$Starter -intermediatefolder "$work\obj" -pdbtype none -o $msi "$PSScriptRoot\environment_probe.wxs" | Write-Host
  if ($LASTEXITCODE -ne 0) { throw "wix build of the probe exited $LASTEXITCODE" }
  # A persistent variable of the installing user: it must not reach SYSTEM.
  [Environment]::SetEnvironmentVariable($markers[0], 'ci', 'User')
  $exit = Invoke-Msi 'environment' "/i `"$msi`""
  Remove-Marker
  $removed = Invoke-Msi 'environment-uninstall' "/x `"$msi`""
  # The log holds the whole environment: only what was found is printed.
  $log = Get-Content -LiteralPath (Get-MsiLog 'environment')
  Get-ProbeNote $log | Write-Host
  $names = @(Get-ProbeNames (Get-Content -LiteralPath "$PSScriptRoot\..\..\crates\msi\src\lib.rs"))
  $folders = 'Windows', 'CommonApplicationData', 'ProgramFiles' | ForEach-Object { [Environment]::GetFolderPath($_) }
  $fault = Get-ProbeFault $log $names $folders
  Expect 'SYSTEM gets the variables we wrote alone' ($exit -eq 0 -and $names.Count -gt 0 -and -not $fault) "the probe exited $exit; $($names.Count) names; found: '$fault'"
  Expect 'the probe is uninstalled' ($removed -eq 0) "exit $removed"
}

try {
  New-Item -ItemType Directory -Force $work, $Logs | Out-Null
  $secret = ConvertTo-SecureString ('Aa1!' + [guid]::NewGuid().ToString('N')) -AsPlainText -Force
  # In no group: neither an administrator nor a member of pai.
  $accountSid = (New-LocalUser -Name $user -Password $secret).SID.Value
  $cred = [Management.Automation.PSCredential]::new($user, $secret)
  switch ($Phase) {
    'first' { Test-First }
    'installed' { Test-Installed }
    'refused' { Test-Refused }
    'uninstall' { Test-Uninstall }
    'environment' { Test-Environment }
  }
} catch {
  $script:failed += 'the script'
  Write-Host "FAIL the script: $_ ($($_.InvocationInfo.PositionMessage))"
} finally {
  # Diagnostics first; then the machine as it was, each step whatever the one before did.
  $ErrorActionPreference = 'Continue'
  if ($script:failed.Count) {
    Get-Service 'private-ai-*', 'llama.cpp_*' -ErrorAction SilentlyContinue | Format-Table Name, Status, StartType -AutoSize | Out-Host
    Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Service Control Manager' } -MaxEvents 30 -ErrorAction SilentlyContinue |
      Format-List TimeCreated, Id, Message | Out-Host
    Get-Content -LiteralPath "$frameworkRoot\logs\private-ai-manager.log" -Tail 60 -ErrorAction SilentlyContinue | Out-Host
  }
  try { Restore-Owners } catch { $script:failed += 'the owners are restored'; Write-Host "FAIL the owners are restored: $_" }
  Remove-Marker
  Remove-LocalUser -Name $user -ErrorAction SilentlyContinue
  Remove-Item -Recurse -Force -LiteralPath $work -ErrorAction Continue
}
if ($script:failed.Count) {
  Write-Host "$($script:failed.Count) expectation(s) not met: $($script:failed -join '; ')"
  exit 1
}
exit 0
