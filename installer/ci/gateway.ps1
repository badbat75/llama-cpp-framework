# The gateway of the installed framework (ARCHITECTURE.md "The gateway on Windows (GW8)", slice
# GW8g): installed off, switched on and off by a member of pai, its log and rights, its firewall
# rule, and the switch kept by a repair and by an upgrade. Run elevated. One PASS or FAIL line per
# expectation; exit 1 when one fails. It ends with the gateway off, on localhost, with no key of
# its own.
#
#   gateway.ps1 -Upgrade <another build of the framework's MSI> -Logs <folder> [-Member <credential>]
#
# -Member: a member of pai whose commands are run in a fresh logon; without it, the caller's.
param(
  [Parameter(Mandatory)][string]$Upgrade,
  [Parameter(Mandatory)][string]$Logs,
  [pscredential]$Member
)
$ErrorActionPreference = 'Stop'

$script:failed = @()
function Expect([string]$Name, [scriptblock]$Body) {
  try { Write-Host "PASS ${Name}: $(& $Body)" }
  catch { $script:failed += $Name; Write-Host "FAIL ${Name}: $($_.Exception.Message)" }
}

$service = 'private-ai-gateway'
$rule = 'Private AI gateway'
$url = 'http://127.0.0.1:23600/v1/models'
$data = "$env:ProgramData\private-ai"
$pai = Join-Path (Get-ItemProperty 'HKLM:\Software\private-ai').InstallDir 'bin\pai.exe'

# `pai` as the member of pai, bounded: what it printed on stdout.
function Invoke-Pai([string[]]$Arguments) {
  $out = "$Logs\ci-gateway-call.log"
  $err = "$Logs\ci-gateway-call-err.log"
  $as = if ($Member) { @{ Credential = $Member } } else { @{} }
  $p = Start-Process $pai @as -WorkingDirectory "$env:SystemRoot\System32" -PassThru -WindowStyle Hidden -ArgumentList $Arguments -RedirectStandardOutput $out -RedirectStandardError $err
  $null = $p.Handle
  if (-not $p.WaitForExit(60000)) { $p.Kill($true); throw "pai $Arguments did not end in 60 s" }
  $text = "$(Get-Content -LiteralPath $out -Raw)".Trim()
  Remove-Item -LiteralPath $out
  if ($p.ExitCode) { throw "pai $Arguments exited $($p.ExitCode): $(Get-Content -LiteralPath $err -Raw)" }
  $text
}

# Waits until $Body answers $Want, 30 s at most.
function Wait-For([string]$What, [string]$Want, [scriptblock]$Body) {
  $deadline = (Get-Date).AddSeconds(30)
  while ($true) {
    $now = "$(& $Body)"
    if ($now -eq $Want) { return "$What $now" }
    if ((Get-Date) -gt $deadline) { throw "$What is '$now', expected '$Want'" }
    Start-Sleep -Milliseconds 500
  }
}

function Get-Switch {
  $s = Get-CimInstance Win32_Service -Filter "Name='$service'"
  "$($s.StartMode) $($s.State)"
}
function Get-Answer([string]$Key) {
  $with = if ($Key) { @('-H', "Authorization: Bearer $Key") } else { @() }
  curl.exe -s -o NUL -w '%{http_code}' -m 5 @with $url
}
function Get-RulePorts {
  (Get-NetFirewallRule -DisplayName $rule -ErrorAction Ignore | Get-NetFirewallPortFilter).LocalPort -join ','
}
function Invoke-Msi([string]$Name, [string]$Switches) {
  $p = Start-Process msiexec.exe -Wait -PassThru -ArgumentList "$Switches /qn /norestart /l*v `"$Logs\ci-gateway-$Name.log`""
  if ($p.ExitCode) { throw "$Name exited $($p.ExitCode)" }
}
# The product installed now, repaired as `msiexec /f` does from its own cached package.
function Invoke-Repair([string]$Name) {
  $product = Get-ChildItem 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall' |
    Get-ItemProperty | Where-Object { $_.DisplayName -like 'Private AI Framework v*' -and $_.PSChildName -like '{*}' }
  if (@($product).Count -ne 1) { throw "$(@($product).Count) installed products" }
  Invoke-Msi $Name "/fomus $($product.PSChildName)"
}

Expect 'installed off, as its own account' {
  $s = Get-CimInstance Win32_Service -Filter "Name='$service'"
  if ($s.StartName -ne "NT SERVICE\$service") { throw "it runs as $($s.StartName)" }
  Wait-For 'the service' 'Manual Stopped' { Get-Switch }
}
Expect 'users read neither its settings nor its log' {
  foreach ($path in "$data\gateway", "$data\config\gateway.ini") {
    $names = (Get-Acl -LiteralPath $path).Access.IdentityReference.Value
    if ($names -contains 'BUILTIN\Users') { throw "$path names the users" }
  }
  'gateway\ and gateway.ini'
}

$id = $null
try {
  Expect 'pai gateway on' {
    $null = Invoke-Pai 'gateway', 'on'
    Wait-For 'the service' 'Auto Running' { Get-Switch }
  }
  Expect 'the models are listed' { Wait-For $url '200' { Get-Answer } }
  Expect 'once a key exists, a wrong one is refused' {
    $key = Invoke-Pai 'key', 'create', 'ci-gateway'
    if ($key -notmatch '^pai_([0-9a-f]{8})_[0-9a-f]{64}$') { throw 'no key was printed' }
    $script:id = $Matches[1]
    $null = Wait-For 'a wrong key' '401' { Get-Answer "pai_00000000_$('0' * 64)" }
    Wait-For 'the key' '200' { Get-Answer $key }
  }
  Expect 'the refused request is in its log' {
    $last = @(Get-Content -LiteralPath "$data\gateway\$service.log" | Where-Object { $_ -match '"status":401' })
    if (-not $last) { throw 'no line' }
    if ($last[-1] -notmatch '^\{"time":"\d{4}-') { throw "no time first: $($last[-1])" }
    "$($last.Count) lines"
  }
  Expect 'the firewall follows its bind' {
    $null = Invoke-Pai 'node', 'set', 'gateway-listen', '--bind', 'all', '--port', '23600'
    $null = Wait-For 'the open port' '23600' { Get-RulePorts }
    $null = Invoke-Pai 'node', 'set', 'gateway-listen', '--bind', 'localhost', '--port', '23600'
    Wait-For 'the closed port' '' { Get-RulePorts }
  }
  Expect 'a repair keeps it on' {
    Invoke-Repair 'repair-on'
    $null = Wait-For 'the service' 'Auto Running' { Get-Switch }
    Wait-For 'no key' '401' { Get-Answer }
  }
  Expect 'an upgrade keeps it on' {
    Invoke-Msi 'upgrade' "/i `"$Upgrade`""
    $null = Wait-For 'the service' 'Auto Running' { Get-Switch }
    Wait-For 'no key' '401' { Get-Answer }
  }
} finally {
  # Again: a failed wait for the open port skipped the reset above. First, so that the gateway is
  # never open beyond this machine without a key. Expect catches a failure: the next step runs.
  Expect 'its bind is back on localhost' {
    $null = Invoke-Pai 'node', 'set', 'gateway-listen', '--bind', 'localhost', '--port', '23600'
    Wait-For 'the closed port' '' { Get-RulePorts }
  }
  if ($id) { Expect 'the key is deleted' { Invoke-Pai 'key', 'delete', $id } }
  Expect 'pai gateway off' {
    $null = Invoke-Pai 'gateway', 'off'
    Wait-For 'the service' 'Manual Stopped' { Get-Switch }
  }
}
Expect 'a repair keeps it off' {
  Invoke-Repair 'repair-off'
  Wait-For 'the service' 'Manual Stopped' { Get-Switch }
}

if ($failed) { Write-Host "FAILED: $($failed -join '; ')"; exit 1 }
exit 0
