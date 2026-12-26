# A Strata instance from nothing to nothing through the installed framework, on the tree Strata's
# MSI laid, then the MSI's own upgrade, repair, change and uninstall (ARCHITECTURE.md, "Strata as
# the second engine", section (12), slices S10e and S10f11; PLAN.md step 38). No engine, no model,
# no GPU: the MSI is of strata_fake_build.ps1, its Terminal's server is strata_fake_server.py.
# `pai` does what it has a command for; pipe_call.py sends the manager the verbs it has none for.
# One PASS or FAIL line per expectation; exit 1 when one fails, after cleaning up.
#
#   strata_instance.ps1 -Upgrade <the MSI of the same version built again> -Logs <folder for the logs>
param(
  [Parameter(Mandatory)][string]$Upgrade,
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

# The MSI writes InstallDir with its backslash, which the process filter below would never match.
$tree = "$((Get-ItemProperty 'HKLM:\Software\strata' -ErrorAction SilentlyContinue).InstallDir)".TrimEnd('\')
$work = "$env:ProgramData\ci-strata"
$data = "$env:ProgramData\private-ai\strata"
$key = 'HKLM:\Software\strata'
$user = 'ci-strata-user'
$probe = 'ci-strata-probe'
$id = $null
$cred = $null
$made = $false
$python = "$tree\hip\terminal\current\python\python.exe"

# A program run as the CI user (a fresh logon, so the manager reads the group pai from its token),
# bounded: its exit code and what it printed.
function Invoke-AsUser([string]$Exe, [string[]]$Arguments, [int]$Seconds = 120) {
  $out = "$Logs\ci-strata-call.log"
  $err = "$Logs\ci-strata-call-err.log"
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
  $r = Invoke-AsUser $python '-I', '-B', "`"$work\pipe_call.py`"", $text
  if ($r.Code -ne 0) { throw "$($Request.method): the pipe call exited $($r.Code): $($r.Err)" }
  $r.Out | ConvertFrom-Json
}

# A request that must be accepted: its value.
function Get-Accepted([string]$Name, [hashtable]$Request) {
  $reply = Invoke-Manager $Request
  $ok = $reply.PSObject.Properties.Name -contains 'ok'
  Expect $Name $ok "$($Request.method) answered $($reply | ConvertTo-Json -Compress -Depth 5)" -Fatal
  $reply.ok
}

# A request that must be refused, the refusal holding $Text.
function Assert-Refused([string]$Name, [hashtable]$Request, [string]$Text) {
  $reply = Invoke-Manager $Request
  Expect $Name ("$($reply.error.message)".Contains($Text)) "$($Request.method) answered $($reply | ConvertTo-Json -Compress -Depth 5), expected a refusal holding '$Text'"
}

function Invoke-Pai([string]$Name, [string[]]$Arguments) {
  $r = Invoke-AsUser $pai $Arguments
  Expect $Name ($r.Code -eq 0) "pai $Arguments exited $($r.Code): $($r.Out.Trim()) $($r.Err.Trim())" -Fatal
  $r.Out
}

# KF4: closed to all but the instance's account, so reading its rights is refused, or names it alone.
function Expect-Closed([string]$Name, [string]$Path) {
  $rights = try { @((Get-Acl -LiteralPath $Path).Access | ForEach-Object { $_.IdentityReference.Value }) -join ', ' } catch { 'refused' }
  Expect $Name ((Test-Path -LiteralPath $Path) -and ($rights -eq 'refused' -or $rights -eq "NT SERVICE\strata_$id")) "${Path}: $rights"
}

function Get-State { (Invoke-Manager @{ method = 'Status'; id = $id }).ok }
function Get-StrataService { Get-CimInstance Win32_Service -Filter "Name='strata_$id'" }
function Get-Health { Invoke-RestMethod "http://127.0.0.1:$port/health" -TimeoutSec 5 -NoProxy }
function Get-TreeProcesses {
  @(Get-CimInstance Win32_Process | Where-Object { "$($_.ExecutablePath)".StartsWith("$tree\", [StringComparison]::OrdinalIgnoreCase) })
}
function Test-PortRefused {
  $client = [Net.Sockets.TcpClient]::new()
  try { -not $client.ConnectAsync('127.0.0.1', $port).Wait(5000) } catch { $true } finally { $client.Dispose() }
}
function Get-LlamaServices {
  @(Get-CimInstance Win32_Service | Where-Object { $_.Name -like 'llama.cpp_*' } | Sort-Object Name |
      ForEach-Object { "$($_.Name)|$($_.StartMode)|$($_.StartName)|$($_.PathName)" }) -join "`n"
}
function Read-Shared([string]$Path) {
  $stream = [IO.FileStream]::new($Path, 'Open', 'Read', 'ReadWrite,Delete')
  try { [IO.StreamReader]::new($stream).ReadToEnd() } finally { $stream.Dispose() }
}

# The ProductCode of the Strata installed now, from our Apps entry; empty with none.
function Get-Product {
  $entry = Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\strata' -ErrorAction SilentlyContinue
  [regex]::Match("$($entry.QuietUninstallString)", '\{[0-9A-Fa-f-]{36}\}').Value
}

# A silent msiexec, bounded, its log where the job uploads. Exit 0 alone: a 3010 here would be a
# file the stop left in use.
function Invoke-Msi([string]$Name, [string]$Switches) {
  $p = Start-Process msiexec.exe -PassThru -ArgumentList "$Switches /qn /norestart /l*v `"$Logs\ci-strata-$Name.log`""
  $null = $p.Handle
  if (-not $p.WaitForExit(600000)) { $p.Kill(); throw "the msiexec of $Name did not end in 600 s" }
  Expect "msiexec: $Name" ($p.ExitCode -eq 0) "exit $($p.ExitCode), ci-strata-$Name.log" -Fatal
}

# The instance's address as a bind choice. Not `pai instance address`: the revision the manager
# wants is Strata's own record.
function Set-Bind([string]$Bind) {
  $record = (Get-Accepted "Strata's record is read" @{ method = 'ReadFile'; name = 'strata/instances.ini' }).text
  $null = Get-Accepted "the instance is bound to $Bind" @{ method = 'SetInstanceBind'; instance = $id; bind = $Bind; port = "$port"; dynamic = $false; revision = $record }
}

try {
  Expect 'Strata is installed, its record and tree' ((Test-Path $key) -and $tree -and (Test-Path -LiteralPath $tree)) "$key, '$tree'" -Fatal
  $pai = Join-Path (Get-ItemProperty 'HKLM:\Software\private-ai').InstallDir 'bin\pai.exe'
  $llama = Get-LlamaServices
  Expect 'llama.cpp has an instance service to compare' ([bool]$llama) "$llama" -Fatal
  $made = $true

  # The CI user, a member of pai, and what it runs: a tree only administrators write.
  $secret = 'Aa1!' + [guid]::NewGuid().ToString('N')
  New-LocalUser -Name $user -Password (ConvertTo-SecureString $secret -AsPlainText -Force) | Out-Null
  Add-LocalGroupMember -Group pai -Member $user
  $cred = [Management.Automation.PSCredential]::new($user, (ConvertTo-SecureString $secret -AsPlainText -Force))
  $current = "$tree\hip\terminal\current"
  New-Item -ItemType Directory -Force $work, $Logs | Out-Null
  Copy-Item "$PSScriptRoot\pipe_call.py" "$work\pipe_call.py"
  Expect 'the tree has its Python' (Test-Path -LiteralPath $python) $python -Fatal

  # The install restarted the manager, which makes the folders at its start.
  (Get-Service private-ai-manager).WaitForStatus('Running', '00:00:30')
  Start-Service private-ai-bff
  (Get-Service private-ai-bff).WaitForStatus('Running', '00:00:30')
  $folders = Wait-For { (Test-Path "$data\config") -and (Test-Path "$data\logs") -and (Test-Path "$data\state") } 60
  Expect 'the manager makes Strata''s folders' ([bool]$folders) "$data\{config,logs,state}" -Fatal

  # Server profile, model profile, instance profile, instance: both backends are installed.
  $server = Get-Accepted 'server profile created' @{ method = 'CreateServerProfileNamed'; engine = 'strata'; name = 'ci-strata'; from = '' }
  $serverFile = "strata/server@$server.ini"
  $null = Get-Accepted 'the installed backend is seen' @{ method = 'WriteFile'; name = $serverFile; contents = "[Server]`nName = ci-strata`nBackend = hip`nShutdownTimeout = 20`n"; keep_api_key = $false }
  $models = "$env:ProgramData\private-ai\models"
  $modelProfile = Get-Accepted 'model profile created' @{ method = 'CreateModelProfileInEngine'; engine = 'strata'; name = 'ci-mock'; from = ''; values = @{ pack = "$models\ci-strata\pack"; native = "$models\ci-strata\native.gguf" } }
  $instanceProfile = Get-Accepted 'instance profile created' @{ method = 'CreateInstanceProfileNamed'; name = 'ci-strata'; server_profile = $server; from = '' }
  $null = Get-Accepted 'the instance profile takes the model' @{ method = 'AddInstanceProfileShadow'; profile = $instanceProfile; original = $modelProfile; name = 'ci-mock'; from_profile = ''; from_entry = '' }
  $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
  $listener.Start()
  $port = $listener.LocalEndpoint.Port
  $listener.Stop()
  $created = Get-Accepted 'instance created' @{ method = 'CreateInstance'; engine = 'strata'; instance_profile = $instanceProfile; label = 'ci-strata'; hostname = ''; port = $port }
  $id = $created.id
  Expect 'the instance has an id and the port asked' ($id -match '^[0-9a-f]{8}$' -and $created.port -eq $port) "id '$id', port $($created.port)" -Fatal
  $list = Invoke-Pai 'pai lists the instances' 'instance', 'list'
  # `pai instance list` shows the label and the port, never the id.
  $row = "(?m)^\s*ci-strata\s.*\b$port\b"
  Expect 'pai shows the Strata instance' ($list -match $row) $list.Trim()

  # GW8a: `activating` until the engine's own port answers; another process's 200 is not it.
  Set-Content "$current\serve\ci-hold" '' -NoNewline
  New-Item -ItemType Directory -Force "$work\foreign" | Out-Null
  Set-Content "$work\foreign\health" '{"loaded": true}' -NoNewline
  $foreign = Start-Process $python -PassThru -WindowStyle Hidden -ArgumentList '-I', '-B', '-m', 'http.server', "$port", '--bind', '127.0.0.1', '--directory', "`"$work\foreign`""
  Expect 'the foreign listener answers' ([bool](Wait-For { Get-Health } 30)) "port $port" -Fatal
  $null = Invoke-Pai 'pai starts it, its port held' 'control', 'start', '--instance', $id
  $running = Wait-For { (Get-StrataService).State -eq 'Running' } 60
  # Several of the service's 2 s probes.
  $states = @(1..5 | ForEach-Object { Start-Sleep -Seconds 2; Get-State })
  Expect 'a foreign listener stays activating' ($running -and @($states | Where-Object { $_ -ne 'activating' }).Count -eq 0) "service running $([bool]$running), Status $($states -join ', ')"
  $null = Invoke-Pai 'pai stops it while it loads' 'control', 'stop', '--instance', $id
  $stopped = Wait-For { (Get-StrataService).State -eq 'Stopped' } 90
  $now = Get-State
  Expect 'a stop ends a loading instance' ($stopped -and $now -eq 'inactive') "service stopped $([bool]$stopped), Status '$now'"
  Stop-Process -Id $foreign.Id -Force
  $null = $foreign.WaitForExit(10000)
  Remove-Item -LiteralPath "$current\serve\ci-hold"

  # Start: its service, its account, /health.
  $null = Invoke-Pai 'pai starts it' 'control', 'start', '--instance', $id
  $health = Wait-For { Get-Health } 90
  Expect '/health answers' ($health.loaded -eq $true -and $health.model -eq 'ci-mock') "port $port answered $($health | ConvertTo-Json -Compress)" -Fatal
  $service = Get-StrataService
  Expect 'the service runs under its virtual account' ($service.State -eq 'Running' -and $service.StartName -eq "NT SERVICE\strata_$id") "strata_$id is $($service.State) as '$($service.StartName)'"
  Expect 'the service is run-instance strata' ($service.PathName.EndsWith("run-instance strata $id")) $service.PathName
  # GW8b: the service's child only launches; the listener is its child, with a child of its own.
  $server = Get-CimInstance Win32_Process -Filter "ProcessId=$($health.pid)"
  $launcher = Get-CimInstance Win32_Process -Filter "ProcessId=$($server.ParentProcessId)"
  $straggler = Get-CimInstance Win32_Process -Filter "ProcessId=$($health.straggler)"
  Expect 'the tree is a child with a child' ($launcher.ParentProcessId -eq $service.ProcessId -and $straggler.ParentProcessId -eq $health.pid) "service $($service.ProcessId), launcher $($launcher.ProcessId) (parent $($launcher.ParentProcessId)), server $($health.pid), straggler $($straggler.ProcessId) (parent $($straggler.ParentProcessId))"
  $owner = Invoke-CimMethod -InputObject $server -MethodName GetOwner
  Expect 'the server runs as the service''s account' ($owner.User -eq "strata_$id") "owner $($owner.Domain)\$($owner.User)"
  # The service marks itself ready at its next probe.
  Expect 'the manager says active' ([bool](Wait-For { (Get-State) -eq 'active' } 30)) 'Status'

  # What the launch wrote in the instance's own folder.
  $state = "$data\state\$id"
  $run = Get-Content -LiteralPath "$state\run@$id.json" -Raw | ConvertFrom-Json
  Expect 'the render names the tree''s engine' ($run.exe -eq "$tree\hip\engine\strata.exe") "exe '$($run.exe)'"
  Expect 'the render''s cwd has no extended prefix' ($run.cwd -eq $current) "cwd '$($run.cwd)'"
  Expect 'the render takes lib_dirs from BUILD.json' ("$($run.lib_dirs)" -match 'hip[\\/]engine[\\/]rocm[\\/]bin$') "lib_dirs '$($run.lib_dirs)'"

  # The folder is the instance's alone.
  $acl = Get-Acl -LiteralPath $state
  $who = @($acl.Access | ForEach-Object { $_.IdentityReference.Value } | Sort-Object -Unique)
  $wanted = @('BUILTIN\Administrators', 'NT AUTHORITY\SYSTEM', "NT SERVICE\strata_$id") | Sort-Object
  Expect 'state\<id> is protected and names three accounts' ($acl.AreAccessRulesProtected -and ($who -join ';') -eq ($wanted -join ';')) "protected $($acl.AreAccessRulesProtected): $($who -join ', ')"
  New-Item -ItemType Directory -Force "$work\probe" | Out-Null
  icacls "$work\probe" /grant '*S-1-1-0:(OI)(CI)M' | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "icacls exited $LASTEXITCODE on $work\probe" }
  # Another service account reads config\ (the control: the probe can read at all), not state\<id>.
  Set-Content "$work\probe\probe.cmd" @(
    "@type `"$data\config\instances.ini`" >nul 2>&1 && (echo read>`"$work\probe\config.txt`") || (echo denied>`"$work\probe\config.txt`")"
    "@type `"$state\run@$id.json`" >nul 2>&1 && (echo read>`"$work\probe\state.txt`") || (echo denied>`"$work\probe\state.txt`")"
  )
  sc.exe create $probe binPath= "$env:SystemRoot\System32\cmd.exe /c $work\probe\probe.cmd" obj= "NT SERVICE\$probe" start= demand | Write-Host
  if ($LASTEXITCODE -ne 0) { throw "sc create $probe exited $LASTEXITCODE" }
  # cmd.exe is no service: the start reports an error after the script has run.
  $p = Start-Process sc.exe -PassThru -WindowStyle Hidden -ArgumentList 'start', $probe
  if (-not $p.WaitForExit(60000)) { $p.Kill() }
  $null = Wait-For { Test-Path "$work\probe\state.txt" } 30
  $config = "$(Get-Content "$work\probe\config.txt" -ErrorAction SilentlyContinue)".Trim()
  $other = "$(Get-Content "$work\probe\state.txt" -ErrorAction SilentlyContinue)".Trim()
  Expect 'a second service account cannot read state\<id>' ($config -eq 'read' -and $other -eq 'denied') "config\instances.ini '$config', state\$id\run@$id.json '$other'"

  # The log, through the web service, signed in as the pai member.
  $login = @{ username = $user; password = $secret } | ConvertTo-Json -Compress
  $signed = Invoke-WebRequest 'http://127.0.0.1:23601/api/session' -Method Post -ContentType 'application/json' -Body $login -SessionVariable web -SkipHttpErrorCheck -NoProxy -TimeoutSec 60
  Expect 'the pai member signs in to the web UI' ($signed.StatusCode -eq 200) "$($signed.StatusCode) $($signed.Content)"
  if ($signed.StatusCode -eq 200) {
    $screen = Wait-For {
      $r = Invoke-WebRequest "http://127.0.0.1:23601/api/logs/instance/$id" -WebSession $web -SkipHttpErrorCheck -NoProxy -TimeoutSec 30
      if ($r.Content.Contains('[ci-fake] serving on')) { $r }
    } 30
    Expect 'the web UI shows the instance''s log' ([bool]$screen) "$($screen.StatusCode) $($screen.Content)"
  }
  $log = "$data\logs\strata@$id.log"
  $text = Read-Shared $log
  Expect 'the server got the launch''s arguments' ($text.Contains('--engine strata') -and $text.Contains('--owner-fd 0') -and $text.Contains('arguments it does not know: []')) (($text -split "`n" | Select-String 'ci-fake') -join ' / ')
  Expect 'its home is in the instance''s folder' (Test-Path "$state\home\ci-fake.txt") "$state\home\ci-fake.txt"
  Expect-Closed 'the engine closed home\Strata' "$state\home\Strata"

  # A manager restart keeps both engines' services and the running instance.
  Restart-Service private-ai-manager -Force
  (Get-Service private-ai-manager).WaitForStatus('Running', '00:00:30')
  Start-Service private-ai-bff
  $after = Wait-For { if ((Get-State) -eq 'active') { Get-Health } } 30
  Expect 'a manager restart keeps the instance running' ($after.pid -eq $health.pid) "server pid $($health.pid) before, $($after.pid) after"
  Expect 'a manager restart keeps llama.cpp''s services' ((Get-LlamaServices) -eq $llama) (Get-LlamaServices)

  # Restart: a new server, the old one's clean stop in the previous log.
  $null = Invoke-Pai 'pai restarts it' 'control', 'restart', '--instance', $id
  $script:states = @()
  $new = Wait-For { $s = Get-State; $script:states += $s; if ($s -eq 'active') { $h = Get-Health; if ($h.pid -ne $health.pid) { $h } } } 120
  Expect 'a restart never reads inactive' ($script:states -notcontains 'inactive' -and $script:states -notcontains 'deactivating') "Status $($script:states -join ', ')"
  Expect 'the restart brings a new server' ([bool]$new) "server pid $($health.pid) before, $($new.pid) after" -Fatal
  $previous = "$data\logs\strata@$id.previous.log"
  $text = Read-Shared $previous
  Expect 'the restart stopped the old server cleanly' ($text.Contains("the owner's pipe closed") -and $text.Contains('[strata] stopped')) $previous
  # KF4: the second start of the instance, over the folder the first one closed.
  $reopened = Wait-For { (Read-Shared $log).Contains('[ci-fake] closed home\Strata, found there') } 30
  Expect 'the second start found its folder closed and wrote in it' ([bool]$reopened) $log

  # GW8b: a second Restart while the first one's stop is under way.
  Set-Content "$current\serve\ci-slow-stop" '' -NoNewline
  $before = (Get-Health).pid
  $first = Invoke-AsUser $pai 'control', 'restart', '--instance', $id
  $second = Invoke-AsUser $pai 'control', 'restart', '--instance', $id
  $meanwhile = (Get-StrataService).State
  Expect 'the second restart meets the stop under way' ($meanwhile -eq 'Stop Pending') "the service was $meanwhile"
  $again = Wait-For { if ((Get-State) -eq 'active') { $h = Get-Health; if ($h.pid -ne $before) { $h } } } 120
  Expect 'two restarts in a row leave it running' ($first.Code -eq 0 -and $second.Code -eq 0 -and [bool]$again) "pai exited $($first.Code) and $($second.Code) ($($second.Err.Trim())), server pid $before before, $($again.pid) after"
  Remove-Item -LiteralPath "$current\serve\ci-slow-stop"
  if (-not $again) {
    $null = Invoke-Pai 'pai starts it again' 'control', 'start', '--instance', $id
    Expect 'it runs again' ([bool](Wait-For { (Get-State) -eq 'active' } 90)) 'Status' -Fatal
  }

  # Stop: on the pipe, nothing left.
  $asked = Get-Date
  $null = Invoke-Pai 'pai stops it' 'control', 'stop', '--instance', $id
  $stopped = Wait-For { (Get-StrataService).State -eq 'Stopped' } 90
  $seconds = [int]((Get-Date) - $asked).TotalSeconds
  $service = Get-StrataService
  Expect 'the service stops with exit code 0' ($stopped -and $service.ExitCode -eq 0) "$($service.State) after $seconds s, exit code $($service.ExitCode), specific $($service.ServiceSpecificExitCode)"
  $text = Read-Shared $log
  Expect 'the stop was the closed pipe' ($text.Contains("the owner's pipe closed") -and $text.Contains('[strata] stopped')) $log
  # ST1: the launch line first, with `at` and no stamp; every later line with its time, the
  # server's last ones of the stop included.
  $lines = @($text -split "`r?`n")
  if ($lines.Count -gt 1 -and $lines[-1] -eq '') { $lines = @($lines[0..($lines.Count - 2)]) }
  $first = try { $lines[0] | ConvertFrom-Json } catch { $null }
  Expect 'the log begins with the launch line' ($lines[0].StartsWith('{') -and $first.event -eq 'launch' -and $first.at -gt 0) "$($lines[0])"
  $stamp = '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{6}Z '
  $bare = @($lines | Select-Object -Skip 1 | Where-Object { $_ -notmatch $stamp })
  Expect 'every later line has its time' ($lines.Count -gt 1 -and $bare.Count -eq 0) "$($bare.Count) of $($lines.Count - 1) without: $($bare -join ' / ')"
  Expect 'the lines of the stop are there, with their time' (@($lines -match "$stamp\[strata\] stopped").Count -gt 0) $log
  # The stop waits for the copy of the output, 5 s at most.
  Expect 'the stop ends in time' ($seconds -lt 30) "$seconds s"
  $left = Get-TreeProcesses
  Expect 'no process left' ($left.Count -eq 0) "$(($left | ForEach-Object { "$($_.Name) ($($_.ProcessId))" }) -join ', ')"
  Expect 'the port is free' (Test-PortRefused) "port $port"
  $now = Get-State
  Expect 'the manager says inactive' ($now -eq 'inactive') "Status '$now'"

  # GW8h: one group, both marked: a request through the gateway stops one engine and starts the
  # other, and back. llama.cpp's model is no model: its engine answers the request with its error.
  $llamaRow = @((Get-Accepted 'the instances are listed' @{ method = 'ListInstances' }) | Where-Object { $_.engine -eq 'llama.cpp' })[0]
  $llamaId = $llamaRow.id
  $llamaRan = (Get-Service "llama.cpp_$llamaId").Status -eq 'Running'
  $ini = "$env:ProgramData\private-ai\config\gateway.ini"
  $iniBytes = [IO.File]::ReadAllBytes($ini)
  $gguf = "$models\ci-switch\ci.gguf"
  $original = $null
  $shared = [hashtable]::Synchronized(@{ End = $false })
  $sampler = $null
  function Send-Chat([string]$Model) {
    $body = "$work\chat.json"
    Set-Content -LiteralPath $body -NoNewline (@{ model = $Model; messages = @(@{ role = 'user'; content = 'hello' }) } | ConvertTo-Json -Compress -Depth 5)
    $answer = @(curl.exe -s -m 180 -w "`n%{http_code}" -H 'Content-Type: application/json' --data-binary "@$body" http://127.0.0.1:23600/v1/chat/completions)
    @{ Code = $answer[-1]; Body = $answer[0..($answer.Count - 2)] -join "`n" }
  }
  function Get-Engines { "llama.cpp $((Get-Service "llama.cpp_$llamaId").Status), Strata $((Get-Service "strata_$id").Status)" }
  try {
    # The manager reads the stay live: seconds, not its default.
    Add-Content -LiteralPath $ini 'SwitchStay = 5'
    New-Item -ItemType Directory -Force (Split-Path $gguf) | Out-Null
    Set-Content -LiteralPath $gguf 'not a model' -NoNewline
    $original = Get-Accepted 'llama.cpp''s model profile created' @{ method = 'CreateModelProfileInEngine'; engine = 'llama.cpp'; name = 'ci-switch'; from = ''; values = @{ model = $gguf } }
    $null = Get-Accepted 'llama.cpp''s instance profile takes it' @{ method = 'AddInstanceProfileShadow'; profile = $llamaRow.instance_profile; original = $original; name = 'ci-switch'; from_profile = ''; from_entry = '' }
    foreach ($member in $llamaId, $id) {
      $null = Invoke-Pai "$member joins the group" 'instance', 'group', $member, 'ci-turns'
      $null = Invoke-Pai "a request may start $member" 'instance', 'gateway-start', $member, 'on'
    }
    # Started on the profile as it is now, whether it ran before or not.
    $null = Invoke-Pai 'pai restarts llama.cpp' 'control', $(if ($llamaRan) { 'restart' } else { 'start' }), '--instance', $llamaId
    $active = Wait-For { (Invoke-Manager @{ method = 'Status'; id = $llamaId }).ok -eq 'active' } 90
    Expect 'llama.cpp is up before the switch' ([bool]$active) (Get-Engines) -Fatal
    $null = Invoke-Pai 'the gateway is switched on' 'gateway', 'on'

    # Both engines' processes, five times a second, until told to end.
    $sampler = Start-ThreadJob -ArgumentList $shared, $tree {
      param($shared, $tree)
      $seen = @{ Samples = 0; Both = 0; Llama = 0; Strata = 0 }
      while (-not $shared.End) {
        $llama = [bool](Get-Process llama-server -ErrorAction Ignore)
        $strata = [bool](Get-Process python -ErrorAction Ignore | Where-Object { "$($_.Path)".StartsWith("$tree\", [StringComparison]::OrdinalIgnoreCase) })
        $seen.Samples++
        if ($llama) { $seen.Llama++ }
        if ($strata) { $seen.Strata++ }
        if ($llama -and $strata) { $seen.Both++ }
        Start-Sleep -Milliseconds 200
      }
      $seen
    }
    $chat = Send-Chat 'ci-mock'
    $engines = Get-Engines
    Expect 'a request for Strata stops llama.cpp and is answered' ($chat.Code -eq '200' -and $chat.Body.Contains('ci-fake says hello') -and $engines -eq 'llama.cpp Stopped, Strata Running') "$engines, HTTP $($chat.Code): $($chat.Body)"
    $chat = Send-Chat 'ci-switch'
    $engines = Get-Engines
    # The engine's own refusal of the file, never one of the gateway's.
    $relayed = $chat.Code -ne '000' -and $chat.Body -notmatch '"(model_unavailable|model_not_found|engine_\w+)"'
    Expect 'a request for llama.cpp brings it back' ($relayed -and $engines -eq 'llama.cpp Running, Strata Stopped') "$engines, HTTP $($chat.Code): $($chat.Body)"
    $shared.End = $true
    $seen = $sampler | Receive-Job -Wait
    Expect 'the two engines are never up together' ($seen.Both -eq 0 -and $seen.Llama -gt 0 -and $seen.Strata -gt 0) "$($seen.Samples) samples: llama.cpp in $($seen.Llama), Strata in $($seen.Strata), both in $($seen.Both)"
  } finally {
    # The gateway off first, so no request starts an engine meanwhile. Each step runs whatever the
    # one before did: a failure is told, and the engines' own checks below find what is left.
    $shared.End = $true
    if ($sampler) { $sampler | Remove-Job -Force }
    $undo = @(
      , @('gateway', 'off')
      , @('control', 'stop', '--instance', $id)
      , @('instance', 'gateway-start', $llamaId, 'off')
      , @('instance', 'group', $llamaId)
      , @('instance', 'gateway-start', $id, 'off')
      , @('instance', 'group', $id)
    )
    if ($original) {
      $undo += , @('instance-profile', 'remove', $llamaRow.instance_profile, 'ci-switch')
      $undo += , @('model-profile', 'delete', $original)
    }
    $undo += , @('control', $(if ($llamaRan) { 'restart' } else { 'stop' }), '--instance', $llamaId)
    foreach ($arguments in $undo) {
      try {
        $r = Invoke-AsUser $pai $arguments
        Expect "undone: pai $arguments" ($r.Code -eq 0) "exit $($r.Code) $($r.Err.Trim())"
      } catch { Expect "undone: pai $arguments" $false "$_" }
    }
    [IO.File]::WriteAllBytes($ini, $iniBytes)
    Remove-Item -Recurse -Force -LiteralPath (Split-Path $gguf) -ErrorAction Continue
  }
  Expect 'Strata is stopped again' ([bool](Wait-For { (Get-State) -eq 'inactive' } 60)) (Get-Engines)

  # GW8b: a killed pai-manager takes the whole tree with it, the straggler too.
  $null = Invoke-Pai 'pai starts it to be killed' 'control', 'start', '--instance', $id
  $active = Wait-For { (Get-State) -eq 'active' } 90
  $service = Get-StrataService
  $tracked = Get-TreeProcesses
  Expect 'the tree is running before the kill' ($active -and $tracked.Count -eq 3) "$($tracked.Count) processes" -Fatal
  Stop-Process -Id $service.ProcessId -Force
  $gone = Wait-For { (Get-TreeProcesses).Count -eq 0 } 30
  Expect 'the tree dies with pai-manager' ([bool]$gone) "$((Get-TreeProcesses | ForEach-Object { "$($_.Name) ($($_.ProcessId))" }) -join ', ')"
  $stopped = Wait-For { (Get-StrataService).State -eq 'Stopped' } 30
  Expect 'the killed service reads stopped' ([bool]$stopped) "$((Get-StrataService).State)"

  # S10f11: the MSI's own life with the instance running. The same version built again is another
  # product (MajorUpgrade): it stops the instance, replaces the files and starts it again.
  $null = Invoke-Pai 'pai starts it for the upgrade' 'control', 'start', '--instance', $id
  Expect 'it is up before the upgrade' ([bool](Wait-For { (Get-State) -eq 'active' } 90)) 'Status' -Fatal
  $health = Get-Health
  $old = Get-Product
  Invoke-Msi 'upgrade' "/i `"$Upgrade`""
  $product = Get-Product
  Expect 'the upgrade installed another package' ($old -and $product -and $product -ne $old) "ProductCode '$old' before, '$product' after" -Fatal
  $new = Wait-For { $h = Get-Health; if ($h.pid -ne $health.pid) { $h } } 120
  Expect 'the upgrade keeps the instance running' ($new -and $new.pid -ne $health.pid) "server pid $($health.pid) before, $($new.pid) after" -Fatal

  Expect 'it is up before the repair' ([bool](Wait-For { (Get-State) -eq 'active' } 90)) 'Status' -Fatal
  $health = $new
  Invoke-Msi 'repair' "/fecmus $product"
  $new = Wait-For { $h = Get-Health; if ($h.pid -ne $health.pid) { $h } } 120
  Expect 'a repair keeps the instance running' ($new -and $new.pid -ne $health.pid) "server pid $($health.pid) before, $($new.pid) after" -Fatal

  # CUDA off and on again: what is not installed is refused.
  Expect 'it is up before the change' ([bool](Wait-For { (Get-State) -eq 'active' } 90)) 'Status' -Fatal
  $health = $new
  Invoke-Msi 'cuda-off' "/i $product REMOVE=CudaFeature"
  $new = Wait-For { $h = Get-Health; if ($h.pid -ne $health.pid) { $h } } 120
  Expect 'taking CUDA off keeps the instance running' ($new -and $new.pid -ne $health.pid) "server pid $($health.pid) before, $($new.pid) after" -Fatal
  Expect 'CUDA is taken off alone' (-not (Test-Path "$tree\cuda\engine\strata.exe") -and -not (Test-Path "$tree\cuda\terminal\current\python\python.exe") -and -not (Test-Path "$tree\share\versions\strata-cuda") -and (Test-Path "$tree\hip\engine\strata.exe") -and (Test-Path -LiteralPath $python)) $tree
  Assert-Refused 'a backend that is not installed is refused' @{ method = 'WriteFile'; name = $serverFile; contents = "[Server]`nName = ci-strata`nBackend = cuda`n"; keep_api_key = $false } "strata-backend-not-installed$([char]0x1F)cuda"
  Expect 'it is up with CUDA off' ([bool](Wait-For { (Get-State) -eq 'active' } 90)) 'Status' -Fatal
  $health = $new
  Invoke-Msi 'cuda-on' "/i $product ADDLOCAL=CudaFeature"
  $new = Wait-For { $h = Get-Health; if ($h.pid -ne $health.pid) { $h } } 120
  Expect 'putting CUDA back keeps the instance running' ($new -and $new.pid -ne $health.pid) "server pid $($health.pid) before, $($new.pid) after" -Fatal
  Expect 'CUDA is put back' ((Test-Path "$tree\cuda\engine\strata.exe") -and (Test-Path "$tree\cuda\terminal\current\python\python.exe") -and (Test-Path "$tree\share\versions\strata-cuda")) "$tree\cuda"
  Expect 'it is up with CUDA back' ([bool](Wait-For { (Get-State) -eq 'active' } 90)) 'Status' -Fatal
  $null = Invoke-Pai 'pai stops it to remove it' 'control', 'stop', '--instance', $id
  Expect 'it is stopped' ([bool](Wait-For { (Get-StrataService).State -eq 'Stopped' } 90)) "strata_$id" -Fatal

  # Remove: the service and the state go.
  $null = Get-Accepted 'instance removed' @{ method = 'RemoveInstance'; instance = $id }
  $gone = Wait-For { -not (Get-Service "strata_$id" -ErrorAction SilentlyContinue) } 30
  Expect 'the service is gone' ([bool]$gone) "strata_$id"
  Expect 'the state is gone' (-not (Test-Path -LiteralPath $state)) $state
  $list = Invoke-Pai 'pai lists the instances after' 'instance', 'list'
  Expect 'the record no longer names it' ($list -notmatch $row) $list.Trim()
  Expect 'llama.cpp''s services are untouched' ((Get-LlamaServices) -eq $llama) (Get-LlamaServices)

  # The uninstall with an instance standing and running, so that what it leaves means something.
  $created = Get-Accepted 'a second instance created' @{ method = 'CreateInstance'; engine = 'strata'; instance_profile = $instanceProfile; label = 'ci-strata'; hostname = ''; port = $port }
  $id = $created.id
  $null = Invoke-Pai 'pai starts the second instance' 'control', 'start', '--instance', $id
  Expect 'the second instance is up' ([bool](Wait-For { (Get-State) -eq 'active' } 90)) 'Status' -Fatal
  Expect-Closed 'the second instance closed home\Strata' "$data\state\$id\home\Strata"

  # FW2: bound beyond localhost for the firewall's rule alone, then localhost again; and once more
  # so that the uninstall has a rule to take.
  Set-Bind 'all'
  Expect 'the Strata rule of the firewall stands' ([bool](Wait-For { Get-NetFirewallRule -DisplayName 'Private AI Strata instances (HIP)' -ErrorAction Ignore } 60)) 'bound to all'
  Set-Bind 'localhost'
  Expect 'the rule goes with localhost again' ([bool](Wait-For { -not (Get-NetFirewallRule -DisplayName 'Private AI Strata instances (HIP)' -ErrorAction Ignore) } 60)) 'bound to localhost'
  Set-Bind 'all'
  Expect 'the Strata rule stands again, for the uninstall' ([bool](Wait-For { Get-NetFirewallRule -DisplayName 'Private AI Strata instances (HIP)' -ErrorAction Ignore } 60)) 'bound to all'
  Expect 'an instance service stands before the uninstall' ((Get-Service "strata_$id" -ErrorAction SilentlyContinue).Status -eq 'Running') "strata_$id"

  Invoke-Msi 'uninstall' "/x $product"
  $null = Wait-For { -not (Get-Service 'strata_*' -ErrorAction SilentlyContinue) } 60
  $left = @(
    Get-Service 'strata_*' -ErrorAction SilentlyContinue | ForEach-Object { "service $($_.Name)" }
    if (Test-Path $key) { $key }
    if (Test-Path 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\strata') { 'the Apps entry' }
    if (Test-Path $tree) { Get-ChildItem -LiteralPath $tree -Recurse -Force | Select-Object -First 20 -ExpandProperty FullName; $tree }
    if (Test-Path "$data\instances.running") { "$data\instances.running" }
    if (-not (Test-Path "$data\config")) { "no $data\config, which is kept" }
    Get-TreeProcesses | ForEach-Object { "process $($_.Name)" }
  )
  Expect 'the uninstall leaves no Strata' ($left.Count -eq 0) ($left -join ', ')
  Expect 'the uninstall takes the rule of the firewall' ([bool](Wait-For { -not (Get-NetFirewallRule -DisplayName 'Private AI Strata instances (HIP)' -ErrorAction Ignore) } 60)) 'the program is gone'
  Expect 'the uninstall leaves llama.cpp and the framework' ((Get-LlamaServices) -eq $llama -and (Get-Service private-ai-manager).Status -eq 'Running' -and (Test-Path 'HKLM:\Software\private-ai')) (Get-LlamaServices)

  # KF4: the data stays, the second instance's closed folder with it. Then the deletion behind the
  # removal page's checkbox, whose page a silent run does not show: the MSI's script, filled in as
  # msi::data_roots_vars does for Strata's, run as SYSTEM, while the framework is still installed.
  $closed = "$data\state\$id\home\Strata"
  Expect 'the silent uninstall keeps the closed folder' (Test-Path -LiteralPath $closed) $closed
  $text = Get-Content -LiteralPath "$PSScriptRoot\..\msi-check-data-roots.ps1" -Raw
  $text = $text.Replace("'{ROOTS}'", "'private-ai'").Replace("'{DELETE}'", "'private-ai\strata'")
  Set-Content -LiteralPath "$work\delete.ps1" -Value $text -Encoding ascii
  Set-Content -LiteralPath "$work\run.ps1" -Encoding ascii -Value @'
& "$PSScriptRoot\delete.ps1" *> "$PSScriptRoot\delete.log"
$code = $LASTEXITCODE
Set-Content "$PSScriptRoot\delete.done" "$code $([Security.Principal.WindowsIdentity]::GetCurrent().User)"
'@
  $action = New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$work\run.ps1`""
  Register-ScheduledTask -TaskName 'ci-strata-delete' -Action $action -User 'SYSTEM' -RunLevel Highest -Force | Out-Null
  try {
    Start-ScheduledTask -TaskName 'ci-strata-delete'
    $done = Wait-For { Get-Content -LiteralPath "$work\delete.done" -ErrorAction SilentlyContinue } 120
  } finally { Unregister-ScheduledTask -TaskName 'ci-strata-delete' -Confirm:$false }
  $said = "$(Get-Content -LiteralPath "$work\delete.log" -Raw -ErrorAction SilentlyContinue)"
  Expect 'the deletion ran as SYSTEM' ("$done" -eq '0 S-1-5-18') "ended with '$done'; it said: $said"
  Expect 'the deletion as SYSTEM leaves no strata folder' (-not (Test-Path -LiteralPath $data)) "${data}; it said: $said"
} catch {
  $script:failed += 'the script'
  Write-Host "FAIL the script: $_ ($($_.InvocationInfo.PositionMessage))"
} finally {
  # Diagnostics first, while the files are there; then the machine as it was.
  $ErrorActionPreference = 'Continue'
  if ($script:failed.Count) {
    foreach ($file in @(Get-ChildItem "$data\logs", "$env:ProgramData\private-ai\logs" -File -ErrorAction SilentlyContinue)) {
      Write-Host "--- $($file.FullName) (last 60 lines)"
      Get-Content -LiteralPath $file.FullName -Tail 60 -ErrorAction Continue
    }
    Write-Host '--- the service manager''s events'
    Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Service Control Manager' } -MaxEvents 30 -ErrorAction SilentlyContinue |
      Format-List TimeCreated, Id, Message
    Write-Host '--- services'
    Get-Service 'strata_*', 'llama.cpp_*', 'private-ai-*' -ErrorAction SilentlyContinue | Format-Table Name, Status, StartType -AutoSize
  }
  if ($made) {
    if (Get-Service $probe -ErrorAction SilentlyContinue) { sc.exe delete $probe | Write-Host }
    foreach ($service in @(Get-Service 'strata_*' -ErrorAction SilentlyContinue)) {
      Stop-Service $service.Name -Force -ErrorAction Continue
      sc.exe delete $service.Name | Write-Host
    }
    # A run that stopped before the uninstall: Strata goes, so that the later steps find none.
    $product = Get-Product
    if ($product) {
      try { Invoke-Msi 'cleanup' "/x $product" } catch { Write-Host "the cleanup's uninstall: $_" }
    }
    Remove-Item -Recurse -Force -LiteralPath 'HKLM:\Software\strata' -ErrorAction SilentlyContinue
    foreach ($process in Get-TreeProcesses) { Stop-Process -Id $process.ProcessId -Force -ErrorAction Continue }
    Remove-Item -Recurse -Force -LiteralPath $tree, $data, $work -ErrorAction SilentlyContinue
    Remove-LocalUser -Name $user -ErrorAction SilentlyContinue
    Restart-Service private-ai-manager -Force
    Start-Service private-ai-bff
  }
}
if (-not $script:failed.Count) {
  Expect 'the tree and the record are gone' (-not (Test-Path $key) -and -not (Test-Path $tree) -and -not (Test-Path $data)) "$key, $tree, $data"
}
if ($script:failed.Count) {
  Write-Host "$($script:failed.Count) expectation(s) not met: $($script:failed -join '; ')"
  exit 1
}
exit 0
