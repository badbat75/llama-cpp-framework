# Custom action of Strata's MSI (strata.wxs, StartInstances): once Strata's
# files are in place (a first install, a repair, a change of components, the
# new half of an upgrade), start again the instance services that
# msi-strata-stop-instances.ps1 recorded, then delete the record. Nothing
# recorded, nothing started. The package phase embeds this file as a
# -EncodedCommand, so it runs under the target machine's Windows PowerShell
# 5.1: keep it 5.1-safe and ASCII-only. It takes no arguments.
#
# Deferred, as LocalSystem. Only names starting with strata_ are started,
# whatever else the file holds. Never fails the installation: every error is
# swallowed, and the exit code is 0.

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
    $data = Join-Path (Get-MachineData) 'private-ai\strata'
    $record = Join-Path $data 'instances.running'
    if (Test-Path -LiteralPath $record) {
        $names = @(Get-Content -LiteralPath $record -ErrorAction SilentlyContinue |
            ForEach-Object { $_.Trim() } |
            Where-Object { $_.StartsWith('strata_') })
        foreach ($n in $names) {
            try { Start-Service -Name $n -ErrorAction SilentlyContinue } catch { }
        }
        Remove-Item -LiteralPath $record -Force -ErrorAction SilentlyContinue
    }
} catch { }
exit 0
