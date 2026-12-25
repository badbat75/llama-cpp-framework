# Custom action of llama.cpp's MSI (llama.cpp.wxs, StopInstances): before a
# repair, the old half of an upgrade or the removal a downgrade makes
# (KEEPINSTANCES=1) replaces or removes llama.cpp's files, record the instance
# services llama.cpp_<id> that are running, then stop them, so that
# msi-start-instances.ps1 starts the same ones once the files are in place.
# The services themselves stay: only a real uninstall deletes them
# (msi-remove-instances.ps1). xtask package embeds this file as a
# -EncodedCommand, so it runs under the target machine's Windows PowerShell
# 5.1: keep it 5.1-safe and ASCII-only. It takes no arguments.
#
# Deferred, as LocalSystem (stopping a service takes it). Only the services
# named llama.cpp_*; the framework's own services are its MSI's. The record
# is left, and fresh, whether or not an instance runs: by its time the manager
# knows that llama.cpp's files are being replaced and starts no engine
# (engine_sync.rs, upgrading). With none running, the names an earlier run
# left (an install that failed after it) are kept and only the file's time
# changes; with no such file, an empty one is made. Never fails the
# installation: every error is swallowed, and the exit code is 0.

$ErrorActionPreference = 'SilentlyContinue'
$ProgressPreference = 'SilentlyContinue'   # no CLIXML progress records in the MSI log
try {
    $record = Join-Path $env:ProgramData 'llama.cpp\instances.running'
    $running = @(Get-Service -Name 'llama.cpp_*' -ErrorAction SilentlyContinue |
        Where-Object { $_.Status -eq 'Running' })
    if ($running.Count -gt 0) {
        Set-Content -Path $record -Value @($running | ForEach-Object { $_.Name }) -Encoding ASCII
    } elseif (Test-Path -LiteralPath $record) {
        (Get-Item -LiteralPath $record -Force).LastWriteTime = Get-Date
    } else {
        New-Item -Path $record -ItemType File | Out-Null
    }
    foreach ($s in $running) {
        try { Stop-Service -Name $s.Name -Force -ErrorAction SilentlyContinue } catch { }
    }
    # An engine with a model on the GPUs outlives its stopped service while
    # Windows frees them, its libraries still in use: wait until every file of
    # bin\ opens for writing. Only a file in use (IOException) is waited for.
    if ($running.Count -gt 0) {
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
