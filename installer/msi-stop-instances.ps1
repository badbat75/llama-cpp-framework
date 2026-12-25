# Custom action of llama.cpp's MSI (llama.cpp.wxs, StopInstances): before a
# repair, a change of components, the old half of an upgrade or the removal a
# downgrade makes (KEEPINSTANCES=1) replaces or removes llama.cpp's files,
# record the instance services llama.cpp_<id> that are running or starting,
# then stop them, so that msi-start-instances.ps1 starts the same ones once
# the files are in place, or back after a failure. The services themselves
# stay: only a real uninstall deletes them (msi-remove-instances.ps1). xtask
# package embeds this file as a -EncodedCommand, so it runs under the target
# machine's Windows PowerShell 5.1: keep it 5.1-safe and ASCII-only. It takes
# no arguments.
#
# Deferred, as LocalSystem (stopping a service takes it). Only the services
# named llama.cpp_*; the framework's own services are its MSI's. The record
# is left, and fresh, whether or not an instance runs: by its time the manager
# knows that llama.cpp's files are being replaced and starts no engine
# (engine_sync.rs, upgrading). With none running, the names an earlier run
# left (an install that failed after it) are kept and only the file's time
# changes; with no such file, an empty one is made. Never fails the
# installation: every error is swallowed, and the exit code is 0.

# Windows' folders from Windows itself, not from the environment: the same first
# lines in every msi-*.ps1. The drive first: the known folder is built from it.
$env:SystemDrive = [Environment]::SystemDirectory.Substring(0, 2)
$env:Path = [Environment]::SystemDirectory
$env:PSModulePath = "$PSHOME\Modules"
$env:PSModuleAnalysisCachePath = 'NUL'   # no cache file
function Get-MachineData { [Environment]::GetFolderPath('CommonApplicationData') }

$ErrorActionPreference = 'SilentlyContinue'
$ProgressPreference = 'SilentlyContinue'   # no CLIXML progress records in the MSI log
try {
    $record = Join-Path (Get-MachineData) 'llama.cpp\instances.running'
    if (Test-Path -LiteralPath $record) {
        (Get-Item -LiteralPath $record -Force).LastWriteTime = Get-Date
    } else {
        New-Item -Path $record -ItemType File | Out-Null
    }
    # Look until two looks in a row find nothing active: an instance the
    # manager is restarting is stopped for up to 250 ms before it starts again.
    # One seen running or starting at any look is recorded, before its stop;
    # one only seen stopping was stopped by somebody, and stays down. All are
    # asked before any is waited for, a starting one once it runs: it takes no
    # stop before. One that runs is asked at every look: a stop may fail, or
    # the instance be started again. The bound is past the 270 s a stop that
    # saves its slots may take.
    $names = @()
    $stopping = $false
    $quiet = 0
    $deadline = (Get-Date).AddSeconds(300)
    while ((Get-Date) -lt $deadline) {
        $busy = @(Get-Service -Name 'llama.cpp_*' -ErrorAction SilentlyContinue |
            Where-Object { $_.Status -ne 'Stopped' })
        if ($busy.Count -eq 0) {
            $quiet += 1
            if ($quiet -ge 2) { break }
        } else {
            $quiet = 0
            $stopping = $true
        }
        $new = @($busy | Where-Object { 'Running', 'StartPending' -contains $_.Status -and $names -notcontains $_.Name })
        if ($new.Count -gt 0) {
            $names += @($new | ForEach-Object { $_.Name })
            Set-Content -LiteralPath $record -Value $names -Encoding ASCII
        }
        foreach ($s in $busy) {
            if ($s.Status -eq 'Running') {
                try { Stop-Service -Name $s.Name -Force -NoWait -ErrorAction SilentlyContinue } catch { }
            }
        }
        Start-Sleep -Milliseconds 500
    }
    # An engine with a model on the GPUs outlives its stopped service while
    # Windows frees them, its libraries still in use: wait until every file of
    # bin\ opens for writing. Only a file in use (IOException) is waited for.
    if ($stopping) {
        $bin = Join-Path (Get-ItemProperty -Path 'HKLM:\Software\llama.cpp').InstallDir 'bin'
        $deadline = (Get-Date).AddSeconds(30)
        foreach ($f in @(Get-ChildItem -Path "$bin\*" -Include '*.dll', '*.exe')) {
            while ((Get-Date) -lt $deadline) {
                try { [IO.File]::Open($f.FullName, 'Open', 'ReadWrite', 'None').Close(); break }
                catch { if ($_.Exception.InnerException -isnot [IO.IOException]) { break } }
                Start-Sleep -Milliseconds 100
            }
        }
    }
} catch { }
exit 0
