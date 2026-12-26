# Custom action of our MSIs: refuse the install when a folder of ours under
# %ProgramData%, where every user may add folders, is not in the hands of
# SYSTEM or the Administrators (ARCHITECTURE.md, "Machine folders made before
# ours (DG)"). It judges and never repairs: what such a folder holds is for an
# administrator to look at. xtask fills in the roots
# (xtask\src\common\msi.rs, data_roots_vars) and embeds the script as a
# -EncodedCommand, so it runs under the target machine's Windows PowerShell
# 5.1: keep it 5.1-safe and ASCII-only. It takes no arguments.
#
# It runs twice: early as the installing user, who may be unable to read a
# fixed folder (left to the second run), then deferred as SYSTEM, which also
# makes a missing root. Unlike the other scripts a failure here ends the
# install: any error is an exit code that is not 0.
#
# With a folder to delete filled in too, it is the deletion behind the removal
# page's checkbox, as SYSTEM: the same judgement, no root made, and the folder
# goes only when nothing is refused. An uninstall is never refused, so data
# that is kept is said in the log, with exit code 0.
#
# Nothing of the environment is trusted: it may be the installing user's. So
# the native calls are declared in memory: Add-Type compiles through files in
# the temporary folder.

# Windows' folders from Windows itself, not from the environment: the same first
# lines in every msi-*.ps1. The drive first: the known folder is built from it.
# The tests put their own Get-MachineData in place of this one.
$env:SystemDrive = [Environment]::SystemDirectory.Substring(0, 2)
$env:Path = [Environment]::SystemDirectory
$env:PSModulePath = "$PSHOME\Modules"
$env:PSModuleAnalysisCachePath = 'NUL'   # no cache file
function Get-MachineData { [Environment]::GetFolderPath('CommonApplicationData') }

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # no CLIXML progress records in the MSI log

$roots = '{ROOTS}'
$delete = '{DELETE}'   # empty: only the check
# The folders the installers and the manager make in each root.
$fixed = @{
    'llama.cpp'  = 'config', 'logs', 'models', 'state'
    'private-ai' = 'config', 'logs', 'models', 'observer', 'web', 'gateway', 'strata'
}
$trusted = 'S-1-5-18', 'S-1-5-32-544'   # SYSTEM, Administrators
$readOnly = 0x1200a9                    # read and execute
$system = [Security.Principal.WindowsIdentity]::GetCurrent().IsSystem

# The tests put their own New-Root and Read-Folder in place of these two, which
# with Get-MachineData (above) alone reach the machine.

# Owner and rights in the one call that makes the folder, so it never has the
# rights %ProgramData% hands down. One that is there is left as it is.
function New-Root([string]$Path) {
    $security = New-Object Security.AccessControl.DirectorySecurity
    $security.SetSecurityDescriptorSddlForm('O:SYG:SYD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)')
    [void][IO.Directory]::CreateDirectory($Path, $security)
}

# The Win32 attributes and the security descriptor (owner and DACL) of the
# folder itself, not of what a link names; nothing when it is missing. Both
# from one handle: read by path twice, its owner could swap it in between.
function Read-Folder([string]$Path) {
    $native = Get-Native
    # READ_CONTROL and FILE_READ_ATTRIBUTES; shared with everybody; OPEN_EXISTING;
    # FILE_FLAG_BACKUP_SEMANTICS (a folder) and FILE_FLAG_OPEN_REPARSE_POINT.
    $handle = $native::CreateFileW($Path, 0x20080, 7, [IntPtr]::Zero, 3, 0x2200000, [IntPtr]::Zero)
    $code = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
    try {
        if ($handle.IsInvalid) {
            if (2, 3 -contains $code) { return }   # no such file, no such path
            throw (New-Object ComponentModel.Win32Exception $code)
        }
        # BY_HANDLE_FILE_INFORMATION, which begins with the attributes.
        $information = New-Object byte[] 52
        if (-not $native::GetFileInformationByHandle($handle, $information)) {
            throw (New-Object ComponentModel.Win32Exception ([Runtime.InteropServices.Marshal]::GetLastWin32Error()))
        }
        # Room for the largest one: an ACL's size is a 16-bit number.
        $descriptor = New-Object byte[] 0x20000
        $needed = New-Object byte[] 4
        # OWNER_SECURITY_INFORMATION and DACL_SECURITY_INFORMATION.
        if (-not $native::GetKernelObjectSecurity($handle, 5, $descriptor, $descriptor.Length, $needed)) {
            throw (New-Object ComponentModel.Win32Exception ([Runtime.InteropServices.Marshal]::GetLastWin32Error()))
        }
        [pscustomobject]@{ Attributes = [BitConverter]::ToInt32($information, 0); Descriptor = $descriptor }
    } finally { $handle.Dispose() }
}

# The three Windows functions Read-Folder calls, as a type made in memory.
function Get-Native {
    $assembly = [AppDomain]::CurrentDomain.DefineDynamicAssembly((New-Object Reflection.AssemblyName 'DataRoots'), 'Run')
    $type = $assembly.DefineDynamicModule('DataRoots').DefineType('Native', 'Public')
    $import = [Runtime.InteropServices.DllImportAttribute]
    $fields = [Reflection.FieldInfo[]]@($import.GetField('SetLastError'), $import.GetField('PreserveSig'), $import.GetField('CharSet'))
    $values = [object[]]@($true, $true, [Runtime.InteropServices.CharSet]::Unicode)
    $file = [Microsoft.Win32.SafeHandles.SafeFileHandle]
    foreach ($call in @(
            @('kernel32.dll', 'CreateFileW', $file, @([string], [uint32], [uint32], [IntPtr], [uint32], [uint32], [IntPtr])),
            @('kernel32.dll', 'GetFileInformationByHandle', [bool], @($file, [byte[]])),
            @('advapi32.dll', 'GetKernelObjectSecurity', [bool], @($file, [uint32], [byte[]], [uint32], [byte[]])))) {
        $dll, $name, $returns, $takes = $call
        $method = $type.DefineMethod($name, 'Public, Static', $returns, [type[]]$takes)
        for ($i = 0; $i -lt $takes.Count; $i++) {
            if ($takes[$i] -eq [byte[]]) { [void]$method.DefineParameter($i + 1, 'Out', $null) }
        }
        $method.SetCustomAttribute((New-Object Reflection.Emit.CustomAttributeBuilder $import.GetConstructor([type[]]@([string])), ([object[]]@($dll)), $fields, $values))
    }
    $type.CreateType()
}

# rd takes read-only files too, and of a link the link itself, not its target.
function Remove-Data([string]$Path) {
    if (-not [IO.Directory]::Exists($Path)) { return }
    # What rd says names the file it could not delete: it must not end the script.
    $ErrorActionPreference = 'Continue'
    & "$([Environment]::SystemDirectory)\cmd.exe" /d /c rd /s /q "$Path"
    if ([IO.Directory]::Exists($Path)) {
        Write-Output "Kept: $Path could not be deleted, or not all of it: the error above says why. An administrator must close the program that uses it, or restart the computer, then delete it by hand."
    }
}

# The framework's folder, from the 64-bit view of its own key; nothing when
# it is not installed. With Invoke-Manager, which the tests replace too.
function Get-FrameworkDir {
    $hklm = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', 'Registry64')
    $key = $hklm.OpenSubKey('Software\private-ai')
    if ($key) { $key.GetValue('InstallDir') }
}

# The manager's exit code; what it says goes to the log.
function Invoke-Manager([string]$Path) {
    $ErrorActionPreference = 'Continue'
    & $Path open-strata-state | Out-Host
    $LASTEXITCODE
}

# A Strata engine closes its state folder to all but its account: the manager
# opens it, so that rd can delete it. No failure stops the deletion.
function Open-StrataState {
    try {
        $dir = Get-FrameworkDir
        if (-not $dir) { return }
        # As SYSTEM, a relative one would name a program in whatever folder this is.
        if ($dir -notmatch '^[A-Za-z]:\\') {
            Write-Output "Strata's state folder was not opened: the framework's InstallDir is not a full path: $dir"
            return
        }
        $code = Invoke-Manager "$($dir.TrimEnd('\'))\bin\pai-manager.exe"
        if ($code -ne 0) { Write-Output "Strata's state folder was not opened: the manager answered $code." }
    } catch {
        Write-Output "Strata's state folder was not opened: $($_.Exception.Message)"
    }
}

# Why the folder is refused; nothing when it is good, or missing and not wanted
# ($missing then says so of a root).
function Get-Fault([string]$Path, [bool]$IsRoot) {
    try {
        $found = Read-Folder $Path
        if ($null -ne $found) { $raw = New-Object Security.AccessControl.RawSecurityDescriptor ([byte[]]$found.Descriptor), 0 }
    } catch {
        if ($IsRoot -or $system) { return "cannot be read, its owner is unknown ($($_.Exception.Message))" }
        return
    }
    if ($null -eq $found) {
        # Somebody took it away for this moment, and can put it back.
        if ($IsRoot -and $system -and -not $delete) { return 'is missing, though it was just made' }
        if ($IsRoot) { $script:missing = $true }
        return
    }
    if (-not ($found.Attributes -band [IO.FileAttributes]::Directory) -or ($found.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        return 'is a link or a file, not a folder'
    }
    $owner = $raw.Owner
    $name = "$owner"
    try { $name = "$($owner.Translate([Security.Principal.NTAccount])) ($owner)" } catch { }
    if ($trusted -notcontains "$owner") { return "belongs to $name" }
    if (-not $IsRoot) { return }
    if ($null -eq $raw.DiscretionaryAcl) { return "belongs to $name, but everyone may change it (it has no DACL)" }
    foreach ($ace in $raw.DiscretionaryAcl) {
        if ($ace -isnot [Security.AccessControl.CommonAce] -or 'AccessAllowed', 'AccessDenied' -notcontains $ace.AceQualifier) {
            return "belongs to $name, but its rights hold an entry of an unknown type ($($ace.AceType))"
        }
        if ($ace.AceQualifier -eq 'AccessAllowed' -and $trusted -notcontains "$($ace.SecurityIdentifier)" -and
            ($ace.AccessMask -band -bnot $readOnly)) {
            return "belongs to $name, but $($ace.SecurityIdentifier) may change it"
        }
    }
}

$refused = $false
$missing = $false
$data = Get-MachineData
foreach ($root in $roots) {
    if (-not $fixed[$root]) { throw "not a root of ours: $root" }
    $path = Join-Path $data $root
    if ($system -and -not $delete) { New-Root $path }
    $folders = @($path) + @($fixed[$root] | ForEach-Object { Join-Path $path $_ })
    foreach ($folder in $folders) {
        $fault = Get-Fault $folder ($folder -eq $path)
        if ($delete -and $missing) { break }   # nothing was judged, so nothing is deleted
        if (-not $fault) { continue }
        $refused = $true
        if ($delete) {
            Write-Output "Kept: $(Join-Path $data $delete) is not deleted, because the folder $folder $fault. An administrator must look at what it holds, then delete it by hand."
        } else {
            Write-Output "Refused: the folder $folder $fault. Only SYSTEM or the Administrators may own it, and nobody else may change it. An administrator must look at what it holds, then either rename it (the installation makes a new one) or give it, contents included, to SYSTEM with inheritance off, and install again. To keep models on another disk, set the node's ModelsDir instead of a link."
        }
        if ($folder -eq $path) { break }
    }
}
if ($delete) {
    if (-not $refused -and -not $missing) {
        if ($delete -eq 'private-ai\strata') { Open-StrataState }
        Remove-Data (Join-Path $data $delete)
    }
    exit 0
}
if ($refused) { exit 1 }
exit 0
