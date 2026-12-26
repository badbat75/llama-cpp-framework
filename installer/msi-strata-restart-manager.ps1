# Custom action of Strata's MSI (strata.wxs, RestartManager): on a first install,
# restart the framework's manager when it runs, so that it makes and secures
# Strata's folders. A stopped one is left stopped, and without the framework there
# is nothing to restart. The package phase embeds this file as a
# -EncodedCommand, so it runs under the target machine's Windows PowerShell 5.1:
# keep it 5.1-safe and ASCII-only. It takes no arguments.
#
# Deferred, as LocalSystem. Never fails the installation: every error is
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
    Get-Service -Name private-ai-manager -ErrorAction SilentlyContinue |
        Where-Object { $_.Status -eq 'Running' } |
        Restart-Service -ErrorAction SilentlyContinue
} catch { }
exit 0
