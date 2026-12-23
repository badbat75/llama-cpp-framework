# The node's models folder saved through the installed framework (ARCHITECTURE.md "NS6w",
# slice NS6w-2), as a fresh member of pai. No engine and no model: a few bytes of a file stand in.
# `pai` does what it has a command for; pipe_call.py sends the refusals, whose replies carry the
# key and its values. One PASS or FAIL line per expectation; exit 1 when one fails, after
# cleaning up.
#
#   models_folder.ps1 -Python <a self-contained Python folder> -Logs <folder for the call logs>
param(
  [Parameter(Mandatory)][string]$Python,
  [Parameter(Mandatory)][string]$Logs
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

$root = "$env:ProgramData\ci-ns6w"
$folder = "$root\folder"
$link = "$root\link"
$work = "$root\work"
$repo = "$folder\models\ci-ns6w\repo"
$default = "$env:ProgramData\private-ai\models"
$ini = "$env:ProgramData\private-ai\config\manager.ini"
$pool = "$env:ProgramData\llama.cpp\config\models.ini"
$user = 'ci-ns6w-user'
$id = 'c9a0f1e3'
$cred = $null
$pai = $null

# A program run as the CI user (a fresh logon, so the manager reads the group pai from its token),
# bounded: its exit code and what it printed.
function Invoke-AsUser([string]$Exe, [string[]]$Arguments, [int]$Seconds = 120) {
  $out = "$Logs\ci-ns6w-call.log"
  $err = "$Logs\ci-ns6w-call-err.log"
  $p = Start-Process $Exe -Credential $cred -WorkingDirectory "$env:SystemRoot\System32" -PassThru -WindowStyle Hidden -ArgumentList $Arguments -RedirectStandardOutput $out -RedirectStandardError $err
  $null = $p.Handle
  if (-not $p.WaitForExit($Seconds * 1000)) {
    $p.Kill($true)
    throw "$Exe $Arguments did not end in $Seconds s"
  }
  @{ Code = $p.ExitCode; Out = "$(Get-Content -LiteralPath $out -Raw)"; Err = "$(Get-Content -LiteralPath $err -Raw)" }
}

# One request on the manager's pipe, as the CI user: the reply, with `ok` or `error`.
function Invoke-Manager([hashtable]$Request) {
  $text = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes(($Request | ConvertTo-Json -Compress -Depth 5)))
  $r = Invoke-AsUser "$work\python\python.exe" '-I', '-B', "`"$work\pipe_call.py`"", $text
  if ($r.Code -ne 0) { throw "$($Request.method): the pipe call exited $($r.Code): $($r.Err)" }
  $r.Out | ConvertFrom-Json
}

function Get-IniHash { if (Test-Path -LiteralPath $ini) { (Get-FileHash -LiteralPath $ini -Algorithm SHA256).Hash } else { 'no file' } }
function Get-ModelsDirLines { @(Get-Content -LiteralPath $ini -ErrorAction SilentlyContinue | Where-Object { $_ -match '^\s*ModelsDir\s*=' }) }

# A save that must be refused: the reply begins with the key and its first values, manager.ini keeps
# its bytes.
function Assert-Refused([string]$Name, [string]$Value, [string]$Key, [string]$Named) {
  $hash = Get-IniHash
  $current = "$(Get-ModelsDirLines | Select-Object -First 1)" -replace '^\s*ModelsDir\s*=\s*', ''
  $reply = Invoke-Manager @{ method = 'SetNodeSetting'; key = 'node.models-dir'; value = $Value; expected = $current }
  $message = "$($reply.error.message)"
  $ok = $message.StartsWith("$Key$([char]0x1F)$Named", [StringComparison]::OrdinalIgnoreCase)
  Expect $Name $ok "$Value answered $($reply | ConvertTo-Json -Compress -Depth 5), expected $Key naming $Named"
  Expect "${Name}: manager.ini keeps its bytes" ((Get-IniHash) -eq $hash) $ini
}

try {
  $pai = Join-Path (Get-ItemProperty 'HKLM:\Software\private-ai').InstallDir 'bin\pai.exe'
  Expect 'no models folder is set before' (-not (Get-ModelsDirLines)) "$(Get-ModelsDirLines)" -Fatal
  New-Item -ItemType Directory -Force $repo, $work, $Logs | Out-Null
  Set-Content -LiteralPath "$repo\ci.gguf" -Value 'gguf' -NoNewline
  Copy-Item -Recurse -Force $Python "$work\python"
  Copy-Item "$PSScriptRoot\pipe_call.py" "$work\pipe_call.py"
  $secret = 'Aa1!' + [guid]::NewGuid().ToString('N')
  New-LocalUser -Name $user -Password (ConvertTo-SecureString $secret -AsPlainText -Force) | Out-Null
  Add-LocalGroupMember -Group pai -Member $user
  $cred = [Management.Automation.PSCredential]::new($user, (ConvertTo-SecureString $secret -AsPlainText -Force))

  # ProgramData gives Users a read that the services hold too: the folder starts without it.
  icacls $folder /inheritance:r /grant:r '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-18:(OI)(CI)F'
  if ($LASTEXITCODE -ne 0) { throw "icacls exited $LASTEXITCODE" }
  cmd /c mklink /J $link $folder
  if ($LASTEXITCODE -ne 0) { throw "mklink /J exited $LASTEXITCODE" }
  Assert-Refused 'no grant, no save' $folder 'node-models-dir-services-no-read' $folder

  icacls $folder /grant '*S-1-5-80-0:(OI)(CI)M'
  if ($LASTEXITCODE -ne 0) { throw "icacls exited $LASTEXITCODE" }
  $sddl = (Get-Acl -LiteralPath $folder).Sddl
  Assert-Refused 'a junction is refused' $link 'node-models-dir-link' "$link$([char]0x1F)$folder"
  Assert-Refused 'a folder below a junction is refused' "$link\models" 'node-models-dir-link' "$link\models$([char]0x1F)$folder\models"
  $share = '\\localhost\c$\' + $folder.Substring(3)
  Assert-Refused 'a share is refused' $share 'node-models-dir-not-local' $share

  $r = Invoke-AsUser $pai 'node', 'set', 'models-dir', "`"$folder`""
  Expect 'pai saves the folder' ($r.Code -eq 0) "exit $($r.Code): $($r.Out.Trim()) $($r.Err.Trim())" -Fatal
  Expect 'manager.ini names it' ("$(Get-ModelsDirLines)".Contains($folder)) "$(Get-ModelsDirLines)"
  $files = (Invoke-Manager @{ method = 'ModelFiles' }).ok
  Expect 'its model is listed' ($files.dir -ieq $folder -and @($files.files.path) -icontains "$repo\ci.gguf") "$($files | ConvertTo-Json -Compress -Depth 5)"

  Add-Content -LiteralPath $pool -Value "`r`n[$id]`r`nmodel = $repo\ci.gguf"
  $r = Invoke-AsUser $pai 'model-profile', 'delete', $id, '--delete-files', 'all'
  Expect 'pai deletes the profile with its file' ($r.Code -eq 0) "exit $($r.Code): $($r.Out.Trim()) $($r.Err.Trim())"
  # The user cannot look into the folder: what was done with the file is what pai says of it.
  Expect 'pai says what it did with the file' ($r.Out.Contains("$repo\ci.gguf") -or $r.Err.Contains("$repo\ci.gguf")) "pai printed: $($r.Out.Trim()) $($r.Err.Trim())"
  Expect 'the file there is deleted' (-not (Test-Path -LiteralPath "$repo\ci.gguf")) "$repo\ci.gguf; pai printed: $($r.Out.Trim()) $($r.Err.Trim())"
  Expect 'the folder keeps its models subfolder' (Test-Path -LiteralPath "$folder\models") "$folder\models"
  $after = (Get-Acl -LiteralPath $folder).Sddl
  Expect 'the manager sets no rights on the folder' ($after -ceq $sddl) "before $sddl, after $after"

  $r = Invoke-AsUser $pai 'node', 'set', 'models-dir', '""'
  Expect 'the blank value is saved' ($r.Code -eq 0) "exit $($r.Code): $($r.Out.Trim()) $($r.Err.Trim())"
  Expect 'the line is gone' (-not (Get-ModelsDirLines)) "$(Get-ModelsDirLines)"
  $files = (Invoke-Manager @{ method = 'ModelFiles' }).ok
  Expect 'the default folder applies again' ($files.dir -ieq $default) "$($files.dir)"
} finally {
  if ($cred -and $pai -and (Get-ModelsDirLines)) {
    try { $null = Invoke-AsUser $pai 'node', 'set', 'models-dir', '""' } catch { Write-Warning "the models folder was not unset: $_" }
  }
  Remove-LocalUser -Name $user -ErrorAction SilentlyContinue
  if (Test-Path -LiteralPath $link) { cmd /c rmdir $link }
  Remove-Item -Recurse -Force -LiteralPath $root -ErrorAction SilentlyContinue
}

if ($script:failed) {
  Write-Host "failed: $($script:failed -join '; ')"
  exit 1
}
exit 0
