# Custom action of the MSI (private-ai-framework.wxs, StopProcesses): stop the
# configurator and pai before Windows Installer replaces or removes their
# files. xtask package embeds this file as a -EncodedCommand, so it runs
# under the target machine's Windows PowerShell 5.1: keep it 5.1-safe and
# ASCII-only. It takes no arguments and reads what it needs from the registry.
#
# Immediate, scheduled before InstallValidate: Windows Installer's own
# files-in-use check (the Restart Manager dialog) runs there, so a process
# stopped here never reaches it. Impersonated, which is what it needs: the
# configurator and pai run as the desktop user, who can stop them.
#
# The order matters. `pai control stop` is the GRACEFUL leg (an
# older install, without pai.exe, has the command in its configurator): it
# writes the conversation snapshot first (Server tab, Conversation
# snapshots), then stops llama-server. A plain kill would lose that snapshot.
# Whatever is still alive afterwards, an older install's GUI included, is killed.
#
# What is stopped: processes named pai / pai-config whose image lies under the
# installed bin\, plus those whose image path cannot be read (another user's,
# from a non-elevated context). Not by name alone: a process of the same name
# started from a build tree is not ours to stop. llama-server is not here: it
# is llama.cpp's, run by the instance services, which the SCM and llama.cpp's
# own MSI stop.
#
# Never fails the install: every error is swallowed, and the exit code is 0.
# What could not be stopped is left to Windows Installer's files-in-use
# handling.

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
    # Only the framework's own key: Software\llama.cpp is llama.cpp's MSI's,
    # and that MSI, installed first, removes a 2.4 install before this runs.
    $dir = (Get-ItemProperty -LiteralPath 'HKLM:\Software\private-ai').InstallDir
    if (-not $dir) { exit 0 }
    $bin = (Join-Path $dir 'bin').TrimEnd('\') + '\'
    $exe = Join-Path $bin 'pai.exe'
    if (-not (Test-Path -LiteralPath $exe)) { $exe = Join-Path $bin 'pai-config.exe' }

    function Get-Ours {
        Get-Process -Name 'pai', 'pai-config' -ErrorAction SilentlyContinue |
            Where-Object { -not $_.Path -or $_.Path.StartsWith($bin, [StringComparison]::OrdinalIgnoreCase) }
    }

    if (-not @(Get-Ours).Count) { exit 0 }

    if (Test-Path -LiteralPath $exe) {
        # The snapshot of a long conversation is several GiB of sequential IO:
        # give it minutes, not seconds, before falling back to the kill.
        $p = Start-Process -FilePath $exe -ArgumentList 'control', 'stop' -WindowStyle Hidden -PassThru
        if ($p -and -not $p.WaitForExit(300000)) { $p | Stop-Process -Force }
    }

    Get-Ours | Stop-Process -Force
} catch { }
exit 0
