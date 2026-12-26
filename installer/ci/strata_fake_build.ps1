# A stand-in for `xtask build strata`, both backends, for CI only (ARCHITECTURE.md section (12),
# slice S10f11): no card, no SDK and no compile of Strata, so that the real `xtask package strata`
# makes a real MSI. Every engine program is one small stand-in, the Terminal is the given one with
# strata_fake_server.py as its server, the dists hold only what the package reads of them, and the
# config records the ROCm one (put the config back afterwards: `package pai` reads it too).
#
#   strata_fake_build.ps1 -BuildRoot <build root> -Config <config-build.psd1> -Terminal <the extracted Terminal zip>
param(
  [Parameter(Mandatory)][string]$BuildRoot,
  [Parameter(Mandatory)][string]$Config,
  [Parameter(Mandatory)][string]$Terminal
)
$ErrorActionPreference = 'Stop'

function Write-Text([string]$Path, [string]$Text) {
  New-Item -ItemType Directory -Force (Split-Path $Path) | Out-Null
  Set-Content -LiteralPath $Path -Value $Text -NoNewline
}
function Copy-To([string]$From, [string]$To) {
  New-Item -ItemType Directory -Force (Split-Path $To) | Out-Null
  Copy-Item -LiteralPath $From $To
}
function Invoke-Native([string]$Exe, [string[]]$Arguments) {
  & $Exe @Arguments | Write-Host
  if ($LASTEXITCODE -ne 0) { throw "$Exe $Arguments exited $LASTEXITCODE" }
}
function Get-Recorded([string]$Text, [string]$Key) {
  $found = [regex]::Match($Text, "(?m)^\s*$Key\s*=\s*'((?:[^']|'')*)'")
  if (-not $found.Success -or -not $found.Groups[1].Value) { throw "$Config records no $Key" }
  $found.Groups[1].Value.Replace("''", "'")
}

$BuildRoot = (Resolve-Path -LiteralPath $BuildRoot).Path
$Terminal = (Resolve-Path -LiteralPath $Terminal).Path
$text = Get-Content -LiteralPath $Config -Raw
$distRoot = Get-Recorded $text 'DistRoot'
$targets = Get-Recorded $text 'StrataGpuTargets'

$strata = Join-Path $BuildRoot 'strata'
if (Test-Path -LiteralPath $strata) { throw "$strata is there already: a real build is never overwritten" }
$work = Join-Path $strata 'fake'
$version = '0.0.1'

# The stand-in: a real program, which the package reads the imports of, linked so that it needs
# nothing but Windows' own libraries.
$stub = Join-Path $work 'stub.exe'
Write-Text "$work\stub.rs" 'fn main() { eprintln!("a CI stand-in, not an engine"); std::process::exit(1); }'
Invoke-Native rustc '--edition', '2021', '-C', 'target-feature=+crt-static', '-o', $stub, "$work\stub.rs"

# The dists, of a version no real one has.
$hipDist = Join-Path $distRoot 'TheRock\0.0.0\windows'
$cudaDist = Join-Path $distRoot 'CUDA\0.0.0\windows'
foreach ($library in 'amdhip64_7.dll', 'amd_comgr_3.dll') { Copy-To $stub "$hipDist\bin\$library" }
Write-Text "$hipDist\share\doc\amd_comgr\LICENSE.txt" 'CI stand-in'
foreach ($file in 'bin\rocblas\library\ci.dat', 'bin\hipblaslt\library\ci.dat', '.kpack\blas_lib_ci.kpack') {
  Write-Text "$hipDist\$file" 'CI stand-in'
}
foreach ($file in '.cuda-version', 'LICENSE', 'bin\nvcc.exe', 'lib\x64\cudart_static.lib', 'lib\x64\cublas.lib') {
  Write-Text "$cudaDist\$file" 'CI stand-in'
}

# The clone both backends share: what the package takes its licences from, at a commit of its own.
$source = Join-Path $strata 'source'
Write-Text "$source\LICENSE" 'CI stand-in'
Write-Text "$source\tools\packaging\notices\strata-static-components.txt" 'CI stand-in'
Write-Text "$source\tools\packaging\nemochonk\NOTICE-nemochonk.txt" 'CI stand-in'
New-Item -ItemType Directory -Force "$source\engine\third_party" | Out-Null
Invoke-Native git '-C', $source, 'init', '--quiet'
Invoke-Native git '-C', $source, 'add', '.'
Invoke-Native git '-C', $source, '-c', 'user.name=ci', '-c', 'user.email=ci@localhost', '-c', 'commit.gpgsign=false', 'commit', '--quiet', '-m', 'CI stand-in'
$commit = "$(git -C $source rev-parse HEAD)".Trim()
if ($LASTEXITCODE -ne 0) { throw "git rev-parse exited $LASTEXITCODE" }

# The Terminal's zip, of one folder: the given one is left as it is.
$packed = Join-Path $work 'terminal\strata-terminal'
New-Item -ItemType Directory -Force $packed | Out-Null
Copy-Item -Recurse -Force "$Terminal\*" $packed
Remove-Item -Recurse -Force -LiteralPath "$packed\serve"
Write-Text "$packed\serve\__init__.py" ''
Copy-To "$PSScriptRoot\strata_fake_server.py" "$packed\serve\server.py"
$zip = Join-Path $work 'terminal.zip'
Invoke-Native "$env:SystemRoot\System32\tar.exe" '-a', '-c', '-f', $zip, '-C', "$work\terminal", 'strata-terminal'

foreach ($backend in 'hip', 'cuda') {
  $root = Join-Path $strata $backend
  $stage = Join-Path $root 'engine\stage'
  $shapes = Join-Path $root 'engine\shapes'
  $programs = @("$stage\strata.exe", "$stage\strata-vision.exe")
  $records = [ordered]@{}
  if ($backend -eq 'hip') {
    $folder = @{}
    foreach ($shape in 'hy4', 'inkling2', 'q4_lite', 'nemochonk') {
      $folder[$shape] = "$shapes\$shape\engine\$version-windows-x86_64-hip"
      $records["$($folder[$shape])\BUILD.json"] = @{ backend = 'hip'; version = $version }
    }
    $programs += "$stage\strata-device.exe", "$stage\strata-vision-hip.exe"
    $programs += 2, 3, 4 | ForEach-Object { "$stage\strata-split-$_-amd.exe" }
    $programs += "$($folder.hy4)\strata-hy4.exe", "$($folder.inkling2)\strata-inkling.exe", "$($folder.nemochonk)\strata-nemochonk.exe"
    $programs += 'strata.exe', 'strata-vision.exe', 'strata-vision-hip.exe' | ForEach-Object { "$($folder.q4_lite)\$_" }
    $records["$stage\BUILD.json"] = @{ backend = 'hip'; version = $version; lib_dirs = @('rocm/bin') }
    $dist = 'ROCm 0.0.0'
    $built = "HIP $targets"
  } else {
    $records["$stage\BUILD.json"] = @{ backend = 'cuda'; version = $version; ptx = $true }
    $dist = 'CUDA 0.0.0'
    $built = 'CUDA ci'
    $shapes = ''
  }
  foreach ($program in $programs) { Copy-To $stub $program }
  foreach ($record in $records.Keys) { Write-Text $record ($records[$record] | ConvertTo-Json -Compress) }
  Write-Text "$root\build-info.sh" (@(
      "BUILD_BACKEND='$backend'"
      "BUILD_STRATA_TAG='v$version'"
      "BUILD_STRATA_COMMIT='$commit'"
      "BUILD_ENGINE_VERSION='$version'"
      "BUILD_LLAMA_COMMIT='ci'"
      "BUILD_TARGETS='$built'"
      "BUILD_DIST='$dist'"
      "BUILD_ENGINE_DIR='$stage'"
      "BUILD_SHAPES_DIR='$shapes'"
      "BUILD_KPACK_DIR=''"
      "BUILD_TERMINAL_ARCHIVE='$zip'"
    ) -join "`n")
}

$line = "'$($hipDist.Replace("'", "''"))'"
$text = [regex]::Replace($text, "(?m)^(\s*HipPath\s*=\s*)[^\r\n]*", { param($m) $m.Groups[1].Value + $line })
if ((Get-Recorded $text 'HipPath') -ne $hipDist) { throw "$Config has no HipPath line to set" }
Set-Content -LiteralPath $Config -Value $text -NoNewline
Write-Host "Strata stand-in build $version of $commit in $strata"
exit 0
