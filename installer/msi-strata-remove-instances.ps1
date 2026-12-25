# Custom action of Strata's MSI (strata.wxs, RemoveInstanceServices): on an
# uninstall that is not the old half of an upgrade, stop and delete the
# instance services strata_<id>, which pai-manager creates at run time, so
# Windows Installer does not know them. A script, not the framework's manager:
# Strata does not require the framework, so its manager may be absent. The
# package phase embeds this file as a -EncodedCommand, so it runs under the
# target machine's Windows PowerShell 5.1: keep it 5.1-safe and ASCII-only. It
# takes no arguments.
#
# Deferred, as LocalSystem (deleting a service takes it). Only the services
# named strata_*. Never fails the uninstall: every error is swallowed, and the
# exit code is 0.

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
    $services = @(Get-Service -Name 'strata_*' -ErrorAction SilentlyContinue)
    # The stop and the two waits of msi-strata-stop-instances.ps1, for its
    # reasons: a file in use here would be deleted only at the next restart.
    # Not its second look: a deleted service is not started again.
    $stopping = $false
    $deadline = (Get-Date).AddSeconds(360)
    while ((Get-Date) -lt $deadline) {
        $busy = @(Get-Service -Name 'strata_*' -ErrorAction SilentlyContinue |
            Where-Object { $_.Status -ne 'Stopped' })
        if ($busy.Count -eq 0) { break }
        $stopping = $true
        foreach ($s in $busy) {
            if ($s.Status -eq 'Running') {
                try { Stop-Service -Name $s.Name -Force -NoWait -ErrorAction SilentlyContinue } catch { }
            }
        }
        Start-Sleep -Milliseconds 500
    }
    foreach ($s in $services) {
        try { & sc.exe delete $s.Name | Out-Null } catch { }
    }
    if ($stopping) {
        $install = (Get-ItemProperty -Path 'HKLM:\Software\strata').InstallDir
        $deadline = (Get-Date).AddSeconds(30)
        foreach ($backend in 'hip', 'cuda') {
            foreach ($part in 'engine', 'shapes', 'terminal') {
                $dir = Join-Path $install "$backend\$part"
                $files = @(Get-ChildItem -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue |
                    Where-Object { '.exe', '.dll', '.pyd' -contains $_.Extension })
                foreach ($f in $files) {
                    while ((Get-Date) -lt $deadline) {
                        try { [IO.File]::Open($f.FullName, 'Open', 'ReadWrite', 'None').Close(); break }
                        catch { if ($_.Exception.InnerException -isnot [IO.IOException]) { break } }
                        Start-Sleep -Milliseconds 100
                    }
                }
            }
        }
    }
} catch { }
exit 0
