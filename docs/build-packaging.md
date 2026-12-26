---
title: Packaging and install
type: reference
updated: 2026-12-25
---

# Packaging and install

What `xtask package` puts in the two MSIs and in each `.deb` and `.rpm`, and how `xtask install` lays
the packages down. The `.pkg` files are on [the macOS page](build-macos.md). The MSIs' own authoring is in
[installer\AGENTS.md](../installer/AGENTS.md), and the phases and what breaks are in
[Build pipeline](build-pipeline.md).

## Packaging

**What a machine installs is self-contained: the target needs the GPU drivers and little else.** On
Windows it needs nothing else: the MSIs carry the Microsoft C++ runtime too. Each OS stages into `staging/` under the build root
([the build dir](build-compiling.md#configure-phase)), and the staged tree is the installed tree.

**Windows ships two MSIs, Linux eight packages per format and macOS four, so a machine can leave out
the runtime of a GPU it does not have (Linux).** On Linux and Windows
the engine, llama.cpp, is packaged apart from the framework, under its own name and version
(R12 in `PLAN.md`): on Windows llama.cpp's own MSI holds the engine and all its GPU runtimes,
and the framework's MSI requires it. Strata's packages come from their own phase, below ([Linux](#the-strata-packages-linux), [Windows](#stratas-msi-windows)). On macOS too (only the minimal build has run, in CI: [Building on macOS](build-macos.md)) the engine and
its Vulkan runtime install into `/opt/llama.cpp`, the framework into `/opt/private-ai`. On Linux and macOS
`xtask/src/common/components.rs` splits the staged tree by path, so no file lands in two packages or
in none; on Windows each product has its own staging tree. The engine's configuration follows: the
instance files are in `/etc/llama.cpp/` on Linux and `%ProgramData%\llama.cpp\config\` on Windows,
and per user on macOS.

| OS | Package | File in `dist/` |
| --- | --- | --- |
| Windows | The framework's MSI | `private-ai-framework-v<framework>-x64.msi` (`arm64` on an ARM build) |
| Windows | llama.cpp's MSI, with its GPU runtimes | `llama.cpp-v<release>-x64.msi` (no `+pai<N>`; `arm64` on an ARM build) |
| Linux | The framework: `cli`, `bff`, `core`, `gateway` | `private-ai-framework-<package>-v<framework>-amd64.deb`, `-x86_64.rpm` (`arm64`, `aarch64` on ARM) |
| Linux | The engine, `llama.cpp` | `llama.cpp-v<release>+pai<N>-amd64.deb`, `-x86_64.rpm` (the same on ARM) |
| Linux | Its GPU runtimes, [below](#the-gpu-runtime-packages): `private-ai-rocm-<dist>` (Strata's too), `private-ai-cuda-<dist>`, `private-ai-vulkan-<dist>` | `private-ai-<sdk>-<dist>-v<n>-amd64.deb`, `-x86_64.rpm` (CUDA's `<n>` carries NCCL, `v1+nccl.<nccl>`) |
| macOS | The engine `llama.cpp` and `llama.cpp-vulkan`; the framework's `config`, `cli`, `core` | `llama.cpp-v<release>-arm64.pkg`, `llama.cpp-vulkan-v<sdk version>-arm64.pkg`, `private-ai-framework-<package>-v<framework>-arm64.pkg`: [the macOS page](build-macos.md) |

For example, `private-ai-framework-core-v2.99.1-amd64.deb`, `llama.cpp-v<release>+pai<N>-amd64.deb`,
`private-ai-rocm-10.2.0-v1-amd64.deb`, `private-ai-framework-v2.99.1-x64.msi`, `llama.cpp-v1.0.0-x64.msi`. Release 2.4 and
earlier named them `llama-cpp-framework-*`: the new packages upgrade those in place (below, per format).
A [minimal build](build-compiling.md#the-minimal-build) (Windows and macOS, CI only) names the engine's
file `llama.cpp-v<release>-minimal-<arch>.msi` or `.pkg` and is never a release asset.

- `<framework>` is the `[workspace.package]` version of the root `Cargo.toml`, one for the
  `pai-*` crates: every framework binary is versioned together.
- `<release>` is `git describe --tags` of the clone, which prefers the annotated release tag over
  the nightly on the same commit. macOS refuses a clone not on an exact `vX.Y.Z` release, Windows
  one beyond an MSI ProductVersion (255.255.65535). Linux and Windows accept a clone at an exact
  `bNNNN` build number too: the base stays the newest release reachable from it. On Linux the engine's
  name and version carry the ref after the counter, `llama.cpp-v<release>+pai<N>+<ref>-amd64.deb`,
  `1:<release>+pai<N>+<ref>` (e.g. `1:1.2.0+pai4+b13550`); on Windows only the file name does,
  `llama.cpp-v<release>+<ref>-x64.msi`, since an MSI version holds no ref: the Apps entry shows the
  release. A clone past a release with no exact tag is refused on every OS.
- `<N>` is our build revision of that release, `LLAMA_CPP_REVISION` in `components.rs`, raised
  for any change that is not llama.cpp's code on the same release (the patches, the build options,
  the package's scripts or files) and back to 1 at every new llama.cpp release (user, 2026-11-14).
- `<dist>` (Linux) and `<sdk version>` (macOS) are the version of the SDK in the dist layout. An SDK
  outside the layout takes the framework's version. `<n>` is the runtime package's revision, `1`
  (`rocm_package.rs` `REVISION`), raised when its files change for the same dist.

**Every OS ships the benchmark method read-only** in `share/benchmarks/`: each `standard-<X.Y>.ini`,
`standard.versions`, and the prompts with their images. `bench_share.rs` stages it, and on Linux and
macOS it is in the `cli` package.

**Every OS ships the framework's text read-only** in `share/strings/`: `cli.toml`, the text every
program prints (`pai`, `pai-manager`, `pai-bff`); it is the only file in `crates/core/strings/`.
`strings_share.rs` stages every `*.toml` of that folder; on Linux and macOS `cli.toml` is in the
`core` package (on Linux every other framework package requires it; a `.pkg` requires nothing).

**llama.cpp's test harnesses are pruned on every OS.** On Linux every staged executable lands in
`/usr/bin`, and on macOS each gets a command link, so shipping them would drop generically named
`test-*` commands into every shell; on Windows they are unit tests no installed engine needs. cmake stages every
executable with an `install()` rule, so count them from the staging tree, not the build directory.

**Which runtime libraries is never a list.** It is the closure of what the staged binaries link,
restricted to what resolves inside a dist. Everything else stays a system library, except on Windows:
there the C++ and OpenMP runtimes ship too, and an import nobody provides
[stops the package](#the-msis-windows).

**Every package carries its licences.** Each MSI holds its own in `share\licenses\` beside `bin\`. On Linux
each package holds its own `/usr/share/private-ai/licenses/<package>/`, and on macOS its own
`share/licenses/<package>/` in its prefix (`/opt/llama.cpp` or `/opt/private-ai`), since no two packages can own one file (the directory is
named by the component: `llama/` for the `llama.cpp` package). `licenses.rs` (`xtask/src/common/`) stages them:

- This project's licence, llama.cpp's and what llama.cpp's own `licenses/` holds, and a text for
  every bundled library.
- **The web UI's four own texts** (its two Atkinson Hyperlegible fonts, its Lucide icon set, the React
  it is built on) are staged **only in the package that ships the web UI**: the `bff` package on Linux
  (`component_ships_web_ui`) and the framework's MSI on Windows (`product_ships_web_ui`, the product that
  holds `pai-bff.exe`); llama.cpp's packages and MSI carry none of them, and no macOS package does (the
  flag there is a literal `false`: by the code, the macOS staging of this change has not been built).
  `README.txt` names them only where they are staged, and llama.cpp's MSI licence page names none.
- `README.txt` says which text covers which library. llama.cpp's own libraries are covered by its
  licence.
- **The table in `licenses.rs` decides which licence a library has; nothing is guessed.** The package
  is refused when a bundled library (any `.dll`, `.dylib`, `.so` or `.so.*` under the staged tree) is
  not named there, or when its text cannot be found. A new library in a dist is read before it ships.
- A text comes from the dist when it has one, so it matches the bundled version: ROCm's
  `share\doc\<name>\LICENSE*`, CUDA's `LICENSE`, OpenSSL's `license.txt`. Otherwise it comes from
  `installer/licenses/`, whose README says where each was taken from: the Vulkan loader is Apache
  2.0 there on every OS, since it is Khronos' open-source loader code, whatever package carries it.
- NVIDIA's terms are not an open-source licence. They install as `NVIDIA-CUDA-EULA.txt`, and
  `ggml-cuda` needs them too, since it links NVIDIA's static runtime: on Linux both `llama.cpp` and
  `private-ai-cuda-<dist>` carry them.

### The MSIs (Windows)

**Windows ships two installers: llama.cpp's own MSI and the framework's, which requires it** (Strata's, not released yet, is [below](#stratas-msi-windows))**.** Both
went green in CI run 43651545466 (2026-11-14): built with the minimal engine, installed by `xtask
install`, their services and web service checked, repaired and uninstalled, every msiexec silent. The latest green run, 47098350644 on af830ae6, also ran the re-key of the profile ids and instances (M7, M8) and the models folder's rights, through both repairs and the uninstall. CI
does not cover the GPU runtimes and backends, a desktop session or any dialog, a model run or
an upgrade from an older version. Beyond that run, the `.wxs` files are checked as XML by xtask's tests,
their custom-action conditions evaluated over install, repair, upgrade, uninstall and downgrade, and
the Rust is type-checked only, except the re-key that run 47027759709 ran. The authoring, the services, the
ACLs and the test plan are in [installer\AGENTS.md](../installer/AGENTS.md).

| | llama.cpp's MSI | The framework's MSI |
| --- | --- | --- |
| Holds | llama.cpp's executables and DLLs, the ggml backends, the GPU runtimes, OpenSSL, the C++ and OpenMP runtimes, the read-only defaults, the installed versions in `share\versions\` | `pai.exe`, `pai-manager.exe`, `pai-bff.exe`, `pai-gateway.exe`, the C++ runtime, the benchmark method, the strings |
| Version | The llama.cpp release | The framework version |
| Installs to | `%ProgramFiles%\llama.cpp\` (choosable), registered in `HKLM\Software\llama.cpp` | `%ProgramFiles%\private-ai\` (choosable), registered in `HKLM\Software\private-ai` |
| Machine data | `%ProgramData%\llama.cpp\{config,logs,models,state}` | `%ProgramData%\private-ai\config\` (`bff.ini`: written by a first install, `gateway.ini`: whenever it is missing; [the ports](../crates/README.md#default-tcp-ports)) |
| Services | None; stops and restarts the running instances around a repair or upgrade, deletes the instance services on uninstall | `private-ai-manager`, `private-ai-observer`, `private-ai-bff`, `private-ai-gateway` (installed off) |
| Options | None | PATH entry for `bin\`, Start Menu shortcut |

**`xtask package [llama|framework]` checks WiX first, then stages, builds into `dist/` and validates
each product** (default: both, llama.cpp's first). The check costs seconds, not a staging run: tool
found, EULA accepted, extensions present (added when missing). Both need the llama.cpp clone on a
release: the framework's MSI records that release as the oldest engine it installs over.

- WiX resolves as `--wix <wix.exe>`, then the recorded `WixExe`, then PATH and the dotnet tools
  directory.
- A non-pinned version gets a warning. WiX 6.0.2 built the single MSI before the split without the
  v7 EULA.
- `wix msi validate` runs the ICEs on each, with ICE61 suppressed.
- It refuses a package of 2 GiB or more, GitHub's asset limit.
- Measured on the single MSI before the split, not repeated: on the 2.8 GB staging tree, a 1.16 GiB
  MSI in 2 to 3.5 minutes of `wix build`, plus about 40 s of validation. Nearly all of it is
  llama.cpp's MSI's now.

**Staging** puts each product in its own tree, `build\windows\staging\llama\` and
`staging\framework\`, which is exactly what its MSI installs, so an administrative image (`msiexec
/a`) compares 1:1 with it. Last, each GPU backend of llama.cpp's moves to a tree of its own beside
it (`staging\llama-rocm\`, `llama-cuda\`, `llama-vulkan\`: the backend's library, the runtime
bundled for it, its version file, ROCm's kernel stores; `msi::backend_of`), the one its component
installs: the image then compares with the four together. A file that imports a library of a backend
it is not installed with is refused, since it could not load where the user leaves that backend out.
llama.cpp's uses `cmake --install`, then removes `test*.exe` and
`include\`, which never shipped, writes the defaults into `share\defaults\` and the versions into
`share\versions\` (`versions_share::stage`: `llama.cpp` and one `llama.cpp-<sdk>` per runtime the
staging took a library from, each holding its version on one line, empty for an SDK outside the dist
layout; the web service reads that folder,
[crates/bff/README.md](../crates/bff/README.md#the-node)) and `share\architectures.txt`, the llama.cpp
architectures the build knows (`common/architectures.rs`)). The framework's gets
`pai.exe`, `pai-manager.exe`, `pai-bff.exe` and `pai-gateway.exe` from cargo's release output
(`msi::CARGO_EXES`) and `share\benchmarks\` and `share\strings\`. Both get `llama.ico` in `bin\`, and
a missing icon is regenerated here. Filtering happens in staging and not in the `.wxs`, which harvests
each tree whole, but for `pai-manager.exe`, `pai-bff.exe` and `pai-gateway.exe`, each the key path of the component that
installs its service, `pai.exe`, a component three features share, and `share\benchmarks\`, which goes
with the command line.

**The components are chosen in the installer**, with a checkbox each, all ticked by default, where
Linux and macOS have separate packages:

| MSI | Always installed | A checkbox each |
| --- | --- | --- |
| llama.cpp's | llama.cpp and its CPU backend | AMD ROCm, NVIDIA CUDA, Vulkan |
| The framework's | The manager service | Command line (`pai`), with the PATH entry; web UI, with the Start Menu shortcut and the desktop icon; gateway, installed switched off |

A silent install takes everything, or what `ADDLOCAL` names (`ADDLOCAL=VulkanFeature`; the required part always comes with it). The
features and the page: [installer/AGENTS.md](../installer/AGENTS.md).

| Bundled into llama.cpp's `bin\` | How |
| --- | --- |
| OpenSSL `libcrypto-N-x64.dll`, `libssl-N-x64.dll` | Names scanned from every staged binary, copied from `OpenSSLDir\bin` |
| GPU runtimes | Import closure, restricted to the ROCm dist's `bin\`, the CUDA dist's `bin\x64` or `bin`, the Vulkan SDK's `Bin\`, and its `Runtime\` for `vulkan-1.dll` |
| `amd_comgr*.dll` | By name from the ROCm dist: no import table shows it |
| `rocprofiler-sdk*.dll` (the profiler's attach family) | By name from the ROCm dist, beside the register: the register LoadLibrarys them at attach time (`ROCP_TOOL_ATTACH=1`), no import table shows them |
| `rocblas\library`, `hipblaslt\library` (`.kpack\blas_lib_*` beside `bin\`) | For the architectures in `GpuTargets` only, plus whatever names no architecture |
| LLVM's OpenMP runtime, `libomp.dll` | Import closure, from the [pinned copy](build-prerequisites.md#windows-prerequisites) in the dist root |
| The Microsoft C++ runtime (the framework's `bin\` too) | Import closure, from the `x64` folder of Visual Studio's redist (`VCToolsRedistDir`), never from `debug_nonredist` |

The GPU runtimes add about 1.6 GB on top of the binaries. It refuses a `ggml-hip.dll` without
`hipblas.dll`, a `ggml-cuda.dll` without `cublas64_*.dll`, or a `ggml-vulkan.dll` without
`vulkan-1.dll`, since ggml would silently drop that backend on every other machine.

**The Vulkan loader is bundled, because a driver does not guarantee one.** A machine can have the
GPU driver and no `vulkan-1.dll` in System32. The SDK ships no loader of its own, only the import
lib and the runtime installer `Helpers\VulkanRT.exe`, and LunarG no longer publishes the standalone
runtime archive the SDK's version used to ship, so the prerequisites script copies the DLL out of
System32, where that installer leaves it, into `<DistRoot>\VulkanSDK\<version>\windows\Runtime\`.
The DLL must pass Authenticode (`O=LunarG, Inc.`): a driver's own loader, signed by the vendor, is
not bundled, and an SDK already installed gets it on the next run. Staging copies the DLL through
the import closure, and its licence is the vendored Apache 2.0 of the loader's own code, the same
`vulkan-loader.txt` Linux's `libvulkan.so.1` carries.

**Each MSI shows a licence page** (WixUI `LicenseAgreementDlg`, with the accept checkbox) between the
welcome page and the components page. `xtask package` writes its text beside the product's staging tree
(`build\windows\staging\<product>.license.rtf`, not installed): which text covers what, the product's
own licence in full (the framework's MSI opens with the GNU AGPL v3 or later, llama.cpp's with llama.cpp's
MIT), and, in llama.cpp's, NVIDIA's terms in full. A silent or basic-UI install does not show it.

**The framework's MSI refuses to install without llama.cpp at the release it was built against or
newer.** Windows Installer conditions compare no versions, so it finds the engine by llama.cpp's
UpgradeCode with a minimum version and fails a launch condition without it. The minimum is the
release alone (`LlamaCppMin`, `msi::product_version`): Windows Installer's version has no build
revision, so an engine of that release built before the instance record (`+pai1` and earlier) passes
the check; the Linux packages do pin the revision, the `.deb` and `.rpm` lines below. Each MSI
upgrades on its own (`MajorUpgrade`, same-version repackages allowed, downgrades refused): a newer
llama.cpp needs no framework rebuild.

**llama.cpp's MSI ships its defaults and copies them into `%ProgramData%\llama.cpp\config\` only
when missing**, never over a file, on install, repair and upgrade alike, and leaves them on uninstall
(`NeverOverwrite`, `Permanent`). They are `crates/core/defaults/windows/`: a `server@default.ini`
holding only `[Server]` (the manager resolves the folders), an empty `models.ini`, the instance
profile pool `instance-profiles.ini` with one `[default]` section naming `ServerProfile = default`,
and `instances.ini`, the instance record: one `[default]` section with `InstanceProfile = default`
and the address it listens on, `Hostname = localhost` and `Port = 23620` (an existing record keeps its port: [the ports](../crates/README.md#default-tcp-ports)). The record and the pool copy
as a set: the server file and the pool only when `instances.ini` is missing, so an installed record is never left
without the pool the data model reads (IP8, c828957d: `installer/llama.cpp.wxs`'s
`LLAMA_INSTANCE_RECORD_FOUND` AppSearch). As on Linux the manager reads the server file with pai's
defaults for every other key and rewrites it in pai's template at its first write. The instance
`default` therefore exists from the engine's install, until the manager's first start re-keys it (the migration's re-key, M8: installed on the Linux node 2026-12-03, on a real Windows machine 2026-12-24).

**The framework's MSI installs the `private-ai-manager` service.** It is `pai-manager.exe serve` as
LocalSystem, started at boot and restarted after a failure; it runs each instance as its own
service, `llama.cpp_<id>`, under the virtual account `NT SERVICE\llama.cpp_<id>` (created with the
manual start type; automatic once "start llama-server when the system starts" is on (the web UI's
switch, `pai server boot on`), and the SCM then starts it at boot: the manager starts none itself), and
serves `pai` and the web service over `\\.\pipe\private-ai-manager`. The instance runs the llama-server of llama.cpp's install, found
through `HKLM\Software\llama.cpp` `InstallDir` (a tree build's own wins). `%ProgramData%\llama.cpp\`
holds `config\` (the instances' server and model profile files, which users reach only through the
manager), `logs\` (each instance's `llama-server@<id>.log`), `models\` and `state\`, each folder with a
protected DACL. An instance whose server profile (`server@<profile>.ini`, the one its record names) leaves `StateDir` unset uses
`state\<id>` there (the state root with the instance's id, `launch::instance_command`), not the profile of the account it
runs under, and runs in `state\`. The node's models folder is `manager.ini`'s `[Node] ModelsDir` when set, else
`%ProgramData%\private-ai\models` (a profile's `ModelsDir` is not read under the manager, F5). No save writes either one
when the user has not set it, and a Hugging Face download or a model profile save writes no `ModelsDir`
(`server_cfg::seeds_models_dir`; the same on Linux). A removal, a repair or the old half of an upgrade of the framework runs `pai-manager
uninstall-services` to delete the instances' services, which the manager creates at run time and
Windows Installer does not know; the new manager recreates them, their start at boot as it was (`installer/AGENTS.md`).

**The framework's MSI installs the web service `private-ai-bff`:** `pai-bff.exe service`, started at
boot, as the virtual account `NT SERVICE\private-ai-bff`, restarted 5 s after a failure. The SCM stops
it before its files are replaced or removed and deletes it on uninstall; the process stopper leaves
it alone. It reads `%ProgramData%\private-ai\config\bff.ini` through the read `NT SERVICE\ALL
SERVICES` has on that folder, and writes its log in `%ProgramData%\private-ai\web\`, which no user reads.

**It installs the gateway `private-ai-gateway` switched off:** `pai-gateway.exe service`, on demand, as
the virtual account `NT SERVICE\private-ai-gateway`, a component with its own checkbox. `pai gateway on|off`
and the web UI switch it, and an upgrade or a repair keeps the switch as it was. Its settings are
`%ProgramData%\private-ai\config\gateway.ini`, laid down once and never overwritten; its log is in
`%ProgramData%\private-ai\gateway\`, which no user reads (`installer/AGENTS.md`).

**It installs the observer `private-ai-observer` with the manager:** `pai-manager.exe observer`, started
at boot, as the virtual account `NT SERVICE\private-ai-observer`, restarted 5 s after a failure. It keeps
the machine's usage history in `%ProgramData%\private-ai\observer\`, a folder no other service and no
user reads, kept by an uninstall (`installer/AGENTS.md`).

**llama.cpp's MSI keeps the running instances across a repair and an upgrade.** Before its files are
replaced (the old package, in an upgrade) a script writes the running `llama.cpp_*` services to
`%ProgramData%\llama.cpp\instances.running` and stops them; once the new files are in place another
starts those again and deletes the file. A stopped instance stays stopped.

**Uninstalling llama.cpp's MSI deletes the instance services and asks about its configuration.** A
script deletes every `llama.cpp_*` service on an uninstall, not on an upgrade, a repair or with
`KEEPINSTANCES=1`, which only `xtask install`'s downgrade passes; the engine does not require the
framework, so the framework's manager may be absent. The removal page offers to delete
`%ProgramData%\llama.cpp\` with a checkbox, cleared by default; a silent or basic-UI uninstall, and
every upgrade, keeps it.

**An MSI refuses a machine data folder that is a link, or that another account owns or can change**,
and the deletion above keeps it. What to do then:
[README.md](../README.md#when-an-install-is-refused-over-a-data-folder); how the check works:
[installer/AGENTS.md](../installer/AGENTS.md).

**Release 2.4 is removed by llama.cpp's MSI:** 2.4 (`llama-cpp-framework`, the framework's
UpgradeCode) installed into `Program Files\llama.cpp\` and registered `HKLM\Software\llama.cpp`, both
the engine's now, so llama.cpp's MSI removes a framework install below 2.99.0 first. The framework's
MSI no longer carries over a 2.4 install folder: it installs into `Program Files\private-ai\` unless a
2.99+ install recorded another. Its guard against a non-MSI install checks the `Uninstall\llama.cpp`
and `Uninstall\private-ai` entries, which llama.cpp's MSI-written entry passes (llama.cpp's MSI has
the same guard on `Uninstall\llama.cpp`, which 2.4's MSI-written entry passes), and `StopProcesses`
reads only `HKLM\Software\private-ai`. Details and the test step:
[installer\AGENTS.md](../installer/AGENTS.md).

**Only Windows' own libraries and the GPU drivers stay external.** `xtask package` refuses either
product when a staged `.exe` or `.dll` imports a library that is neither staged nor on the written list
in `xtask/src/common/windows_imports.rs`, naming the library and who imports it. The list does not ask
System32, where a build machine has Visual Studio's files too. Visual Studio's own OpenMP runtime,
`libomp140.x86_64.dll`, may not be shipped, so llama.cpp links LLVM's
([OpenMP](build-compiling.md#windows)). cudart is static. The load-order reasons are in [installer\AGENTS.md](../installer/AGENTS.md).

<details>
<summary>Why the OpenSSL scan works the way it does</summary>

The DLLs are normal imports. Without them, the server fails at load on a machine with no OpenSSL.
The app directory wins the DLL search order, so they go in `bin\`.

- Names are scanned from the binaries, because the ABI number moves.
- Every staged `.exe` and `.dll` is scanned, never a name pattern. llama.cpp tools are thin
  launchers plus impl DLLs: `llama-server.exe` imports `llama-server-impl.dll`, which carries the
  OpenSSL imports. A name-based scan breaks on the next rename.
- Do not copy `*.dll` wholesale. Most of `OpenSSLDir\bin` is providers: `legacy`, `p_test`,
  `p_ossltest`, `p_minimal`.
- The scan reads 4 MB chunks with a 64-byte overlap, because `ggml-hip.dll` is about 1 GB. A search
  for the prefix gates the match.
- No OpenSSL import found in any binary fails the package, since the scan or the link has broken.

</details>

### The `.deb` and `.rpm` (Linux)

**`xtask package` builds eight packages per format from one staged tree (with a HIP backend), about 4.7 GiB
installed with all of them** (the sum of the `.deb`s' `Installed-Size`, framework 2.99.7, 2026-12-23).
`--deb` or `--rpm` builds one format. `xtask package llama` packages the engine and its three runtimes
alone, `xtask package framework` the framework's four alone; the other product's files in
`dist/` are left as they are (four framework and five engine packages per format, eighteen in all). It
checks first what the product needs and refuses without it: the engine `llama-server` in
`llama.cpp-cmake/bin/`, the framework `pai`, `pai-manager` and `pai-bff` in
`cargo-target/release/`. It also refuses, for the framework, a built `pai --version` that
differs from the root `Cargo.toml`'s (a bump without a rebuild), and, for either, a llama.cpp clone not
on an exact tag: not a `vX.Y.Z` release, and on Linux not a `bNNNN` build number either (at one, the
base is the newest release reachable from it, and the engine package carries the ref, above): the
framework needs the clone only for that tag, the minimum engine version it requires.

**The framework's executables are staged from `cargo-target/release/`, only stripped.** They link
nothing of llama.cpp, so they get no RUNPATH and no library closure; the copy of `pai`
beside `llama-server` is the build tree's, not the package's. Checked on 2026-11-14: the `-cli`
`.deb`'s `pai` runs with no RUNPATH and no missing library. llama.cpp's own files are stripped and get the
RUNPATH described below.

| Package | Holds | Version | `.deb` / `.rpm` |
| --- | --- | --- | --- |
| `private-ai-framework-cli` | `pai` (the command line), the benchmark method; no graphics library | `<framework>` | not measured |
| `private-ai-framework-bff` | `pai-bff` (the web service), `private-ai-bff.service` and the sysusers entry of its user; a first install writes `/etc/private-ai/bff.ini` with `127.0.0.1:23601` (a removal keeps it, `dpkg --purge` removes it, the `.rpm` keeps it on erase) | `<framework>` | not measured |
| `private-ai-framework-gateway` | `pai-gateway` (`/usr/libexec/private-ai/`), `private-ai-gateway.service`, the sysusers.d entry of its user `private-ai-gateway`, and the conffile `/etc/private-ai/gateway.ini` (`Listen`, `Source`); requires no other framework package | `<framework>` | not measured |
| `private-ai-framework-core` | `pai-manager`, `private-ai-manager.service`, the D-Bus and polkit policies, the polkit rule, the sysusers entry for `private-ai`, `pai` and `pai-automation`, the observer's `private-ai-observer.socket`, `private-ai-observer.service` and sysusers entry `private-ai-observer.conf`, the tmpfiles.d entry `private-ai.conf` (the home and the models folder), the PAM service `/etc/pam.d/private-ai`, `cli.toml`, the manager's maintainer scripts | `<framework>` | not measured |
| `llama.cpp` | llama.cpp's executables and libraries, the ggml backends (`libggml-hip.so`, `libggml-cuda.so`, `libggml-vulkan.so`), libomp, a folder link into each GPU runtime, the version files, the instance unit `llama.cpp@.service`, the static `llama.cpp.target` with the `multi-user.target.wants` link that pulls it in, and the scripts that stop and restart the instances; nothing else of the framework | `1:<release>+pai<N>`, `1:1.2.0+pai7` | 286 / 367 MiB |
| `private-ai-rocm-<dist>` | The ROCm libraries with RCCL, the kernel stores, and the `hiprtc` pair only Strata loads | `<n>`, `1` | 851 / 940 MiB |
| `private-ai-cuda-<dist>` | The CUDA libraries and NCCL | `<n>+nccl.<nccl>`, `1+nccl.2.32.6` | 579 / 590 MiB |
| `private-ai-vulkan-<dist>` | The Vulkan loader | `<n>`, `1` | 2 / 2 MiB |

The gateway's package is **shipped disabled**: install and upgrade start nothing (an upgrade restarts it only while it runs), and removal disables and stops it. Its `gateway.ini` is declared a conffile in `DEBIAN/conffiles`, so a removal that keeps conffiles (`dpkg -r`, not `--purge`; dpkg's rule, not run here) leaves the file, and the manager still reads its `Listen` to keep that address from its instances and the web service (`check_binding`). The `.rpm` declares it `%config(noreplace)`; its removal was not run. The unit's `RuntimeDirectory=private-ai-gateway` makes `/run/private-ai-gateway/`, where the gateway opens its admin socket for the bff (`crates\README.md`, "The gateway"). How to use it: [crates\README.md](../crates/README.md#the-gateway-pai-gateway-linux).

The `llama.cpp` and runtime sizes are of the files built on 2026-12-23 (llama.cpp `b13550`), rounded up
to the MiB. The framework's packages have not been entered here.

Designed for `PLAN.md` step 14, not built ([ARCHITECTURE.md](../ARCHITECTURE.md) part 2): `-core` will also ship
the director's unit `private-ai-director.service`, disabled, and its user `private-ai-director`, the director
being a role of `pai-manager` with no package of its own (accepted 2026-11-22); and, also accepted, the manager's own
user `private-ai-manager` and a privileged helper `pai-manager helper` with its socket.

**The engine carries its own version, the framework packages only the framework's.** `llama.cpp` is
`1:<release>+pai<N>`: the epoch `1:` because Ubuntu 26.04 ships its own `llama.cpp` at `8681+dfsg-1`,
which apt would otherwise rank above `1.0.0` (the epoch is compared first), and `+pai<N>` our build
revision (`components::LLAMA_CPP_REVISION`, raised when anything but llama.cpp's code changes on the
same release, back to 1 at every new release), plus `+<ref>` after the counter when the clone's HEAD
is an exact `bNNNN` tag (`components::llama_cpp_version` is `llama_cpp_min` plus the ref; Linux only,
the MSI version takes no `+`). The `.rpm` spells it Epoch `1`, Version `<release>`, Release `pai<N>`,
the ref riding the Release (`pai<N>+<ref>`); every other `.rpm` has Release `1` and no epoch. The
engine's version is at the same time the minimum the framework packages accept (`llama_cpp_min`,
which never carries the ref and ranks below the ref version in both formats), so the framework pins
its build revision: a newer llama.cpp release installs without a framework rebuild, an engine of an
earlier revision of the same release is refused, it lacks what the framework was built against.
`xtask install` compares the epochs and reads an rpm's version with `%{EVR}`.

#### The GPU runtime packages

**A runtime package holds only the external SDK's libraries, so it changes with the SDK, not with
llama.cpp.** Each is `private-ai-<sdk>-<dist>`, with its files under
`/usr/lib/private-ai/<sdk>/<dist>/` (`lib/`, and ROCm's `.kpack/`). The dist is in the name, so runtimes of
two dists install side by side and each engine moves on its own. Each carries the licence texts of its
libraries and names its own system dependencies, so it installs without llama.cpp.

- **`llama.cpp` reaches them through three folder links**, `/usr/lib/private-ai/lib/{rocm,cuda,vulkan}` ->
  `../<sdk>/<dist>`, which name the runtimes it was built with, and its RUNPATH (below).
- **[`strata-hip`](#the-strata-packages-linux) links into the ROCm one file by file.** Each file is compared
  before it becomes a link: one that differs by more than its RUNPATH stops the packaging.
- **ROCm and CUDA are optional, Vulkan is required.** A backend whose runtime is missing is skipped at
  start, with only a log line.
- **The version files** `llama.cpp-{rocm,cuda,vulkan}` ship in `llama.cpp`, so they say what it was built
  with. The reader leaves out a backend whose folder link dangles (`pai_core::versions::installed`), so the
  node page lists only installed runtimes.

**The relations:**

| Relation | `.deb` | `.rpm` |
| --- | --- | --- |
| `config` needs `cli` and `core`; `cli` and `bff` need `core`; each at exactly its version | `Depends` `(= <version>)` | `Requires` `= <version>` |
| `config`, `cli` and `core` need the engine at least at the release they were built against, at our build revision; `bff` does not run it | `Depends: llama.cpp (>= 1:<release>+pai<N>)` | `Requires: llama.cpp >= 1:<release>-pai<N>` (rpm reads a relation's value as an epoch-version-release, so a `+` never appears in one) |
| `llama.cpp` needs the Vulkan runtime it was built with | `Depends: private-ai-vulkan-<dist> (>= <n>)` | `Requires: private-ai-vulkan-<dist> >= <n>` |
| `llama.cpp` asks for the ROCm and CUDA runtimes it was built with | `Recommends: private-ai-rocm-<dist> (>= <n>), private-ai-cuda-<dist> (>= <n>+nccl.<nccl>)` | `Recommends`, `>=` |
| `llama.cpp` keeps out the distribution's package of the same commands | `Conflicts: llama.cpp-tools` (Ubuntu) | `Conflicts: llama-cpp` (Fedora) |
| `llama.cpp` keeps out a framework core with no `wait-ready`, the command its instance unit's `ExecStartPost=` runs, below the framework's workspace version (the unit carries no `-` prefix, so that pair would fail every start); it still requires nothing of the framework, the unit's `ConditionFileIsExecutable=` skipping the command where there is no manager | `Breaks: private-ai-framework-core (<< <framework>)` | `Conflicts: private-ai-framework-core < <framework>` |
| `llama.cpp` replaces `llama-cpp-framework`, the single package of the releases up to 2.2.0 | `Conflicts`, `Replaces` | `Obsoletes` `<= 2.2.0` |
| `llama.cpp` replaces `llama-cpp-framework-llama` of releases 2.3 and 2.4 and stands in for it | `Conflicts`, `Replaces`, `Provides` `(= <version>)` | `Obsoletes` `< 2.4.1`, `Provides` `= <EVR>` |
| `llama.cpp` takes out the GPU library packages: `llama.cpp-{rocm,cuda,vulkan}` (engines up to `+pai5`) and 2.4's `llama-cpp-framework-{rocm,cuda,vulkan}` | `Conflicts`, `Replaces` | `Obsoletes`, unversioned |

The runtime packages declare no relation to any other package of ours. rpm matches an unversioned
`Obsoletes` against every version of a name, so rpmbuild warns about it; dpkg warns about no such thing.
Against the 2.4 `llama` package, `< 2.4.1` catches every `2.4.0+llama.cpp.<tag>` (rpm orders it above 2.4.0,
below 2.4.1).

**Checked on a real install** (Ubuntu 26.04, 2026-11-14, the `.deb` files of 2.99.1 with llama.cpp
`1:1.0.0+pai1`, reported by the user): the eight packages of that build (the framework's four, `config`
among them) installed over 2.4.0 and removed its five packages; the users `private-ai` and `private-ai-bff` were created, `private-ai-manager` and
`private-ai-bff` were active and no `llama-server` was started; `pai --version` printed `2.99.1`; polkit
refused `nobody` the manager's `Stop`, `WriteFile` and `ReadFile` of `server@default.ini` with
`NotAuthorized` (under the earlier `auth_admin_keep` policy, with no rules file and no group `pai`: not repeated since); the bff answered `/api/version`, `/api/instances` with `[]` and 200, and 503
`unavailable` with the manager stopped. The `.rpm` files have not been installed.

On the same install, the same day, with the instance's start at boot (reported by the user):
`pai server boot on` left `systemctl is-enabled llama.cpp@default` at `enabled` and created the link in
`multi-user.target.wants/`, `pai server boot off` left it `disabled`, and the Settings toggle matched
systemd both ways. Reinstalling at the same version after `llama.cpp@.service` moved from `core` to
`llama.cpp` needed a one-off `dpkg --force-overwrite`, since the installed `core` of that version still owned the
file. Only pre-release builds of one version hit it; no fix is planned. The stop and restart of the services by the scripts (below) were checked in
xtask's tests with a fake `systemctl`, then once on this install, the same day, by an upgrade to the
packages that move the instance files to `/etc/llama.cpp/` (reported by the user; the user's files
had been copied there by hand beforehand): it stopped `llama.cpp@default` (14:25:15), replaced the
files and started it again (14:25:21), reading `/etc/llama.cpp/presets.ini`; `/run/llama.cpp.instances`
was gone afterwards, the shipped defaults had not overwritten the user's files, and the bff listed
`default` active. A first install with no file in `/etc/llama.cpp/`, a removal and a purge have not
been run for real.

| Path | Package | Holds |
| --- | --- | --- |
| `/usr/bin/` | `llama.cpp`; `pai` in `cli` | llama.cpp's executables and `pai`, the real files |
| `/usr/libexec/private-ai/` | `core`; `pai-bff` in `bff` | `pai-manager` and `pai-bff`, which the units call by full path |
| `/usr/lib/private-ai/` | `llama.cpp` | llama.cpp's libraries (`libllama`, `libmtmd`) and the ggml backends, a private directory, never a system library directory |
| `/usr/lib/private-ai/lib/` | `llama.cpp` | The folder links `rocm`, `cuda`, `vulkan` into the runtimes, and `llvm/lib/libomp.so` |
| `/usr/lib/private-ai/<sdk>/<dist>/` | `private-ai-<sdk>-<dist>` | The runtime's `lib/`; ROCm's also `.kpack/`, hipBLASLt's `blas_lib_*` and RCCL's `rccl_lib_*` archives (ROCm looks in `<libdir>/../.kpack`) |
| `/usr/share/private-ai/benchmarks/` | `cli` | The benchmark method |
| `/usr/share/private-ai/strings/` | `core` | `cli.toml`, the text every program prints |
| `/usr/share/private-ai/llama.cpp/` | `llama.cpp` | The defaults `server@default.ini`, an empty `models.ini`, the instance profile pool `instance-profiles.ini` and the instance record `instances.ini`, copied into `/etc/llama.cpp/` when missing (the server file and the pool only while the record is missing) |
| `/usr/share/private-ai/llama.cpp/versions/` | `llama.cpp` | One file each for `llama.cpp`, `llama.cpp-cuda`, `llama.cpp-rocm` and `llama.cpp-vulkan` (names of files, not packages), holding on one line the engine's version or the SDK version it was built with (empty for an SDK outside the dist layout, which is no version). The web service reads the folder for `GET /api/node` ([crates/bff/README.md](../crates/bff/README.md#the-node)) |
| `/usr/share/private-ai/llama.cpp/architectures.txt` | `llama.cpp` | The architectures the engine knows, one `general.architecture` name per line in the file order of `LLM_ARCH_NAMES` in the clone's `src/llama-arch.cpp`, `(unknown)` dropped, `clip` kept (an mmproj GGUF reports it). Written by `xtask package llama.cpp` (`common/architectures.rs`); the reason for the `+pai4` engine revision. Nothing reads it yet: the manager's reader is planned (`PLAN.md` step 35, LA3). Windows: `share\architectures.txt` under llama.cpp's `InstallDir`; macOS: `/opt/llama.cpp/share/architectures.txt` |
| `/usr/share/private-ai/licenses/<component>/` | Each its own (`llama/` for `llama.cpp`) | The licence texts and their `README.txt` (a runtime's in `<sdk>-<dist>/`) |
| `/usr/share/` | each package | `doc/<package>/copyright`, the copyright file |
| `/usr/lib/systemd/system/`, `/usr/lib/sysusers.d/`, `/usr/share/dbus-1/system.d/`, `/usr/share/polkit-1/actions/`, `/usr/share/polkit-1/rules.d/`, `/etc/pam.d/` | `core`; `llama.cpp@.service`, `llama.cpp.target` and its `multi-user.target.wants/` symlink in `llama.cpp`; `private-ai-bff.service` and `private-ai-bff.conf` in `bff` | The services' system files, below |

**Each package's `copyright` and `Homepage` (rpm `URL`) name its own source.** The framework's
packages carry this project's GNU AGPL v3 or later and repository, their `copyright` holding the AGPL
text with llama.cpp's MIT following; `llama.cpp` carries llama.cpp's own MIT licence
and its upstream, `https://github.com/ggml-org/llama.cpp`; a runtime's describes the SDK libraries it
redistributes, each under its own licence, with this project's repository as `Homepage`.

**Staging skips `cmake --install` and places each file of the build's `bin/` by name** (`place` in
`xtask/src/linux/package.rs`): a `lib*.so*` in `/usr/lib/private-ai`, every other executable in
`/usr/bin`, library symlinks kept as symlinks. A versioned library that no link in `bin/` points at,
left over from an earlier release, is not staged. `pai-manager` and `pai-bff` come from cargo's target dir.
`paths::llama_bin` finds `llama-server` beside `pai` in `/usr/bin`, and from `pai-manager` in
`/usr/libexec/private-ai` through `../../bin`; `paths::installed_share_dir` finds the data in
`/usr/share/private-ai` from `/usr/bin` and from `/usr/libexec/private-ai` alike
(`paths::installed_share_candidates`), so the services print texts, not bare string keys. The rpm `%files` owns no system directory, and the private libraries stay out
of `Provides`.

**ggml finds its backends through `GGML_BACKEND_DIR=/usr/lib/private-ai`** (`xtask/cmake/linux.toml`),
which ggml searches before the executable's directory and the working directory
(`ggml_backend_load_best` in `ggml/src/ggml-backend-reg.cpp`). So while the `llama.cpp` package is installed,
a `llama-server` built in the tree loads the installed backends, not its own; with nothing installed
there, it finds its own beside it.

**The runtimes are the `ldd` closure of the staged files**, restricted to the ROCm, CUDA and NCCL
dists and the Vulkan SDK's loader directory. Each lands under its soname with symlinks dereferenced.

- `libcuda.so.1` is the NVIDIA driver's and stays out.
- If the system loader answered for Vulkan, the SDK's `libvulkan.so.1` is taken by name.
- A `libggml-hip.so` without `libhipblas.so.*`, or a `libggml-cuda.so` without `libcublas.so.*`, is
  refused.
- `libamd_comgr.so.3` is a plain `DT_NEEDED` of `libamdhip64.so.7`, so the closure carries it.
- `librccl.so.1` and its dependencies arrive through the same closure.
- A RUNPATH precedes the system library directories, so no system ROCm can get mixed in, short of
  `LD_LIBRARY_PATH`.

**The ROCm part mirrors the dist's `lib/` layout** (`lib/`, `lib/llvm/lib/`,
`lib/rocm_sysdeps/lib/`, `lib/rocblas/library/`, `lib/hipblaslt/library/`). AMD's libraries find
each other and their kernel files through `$ORIGIN`-relative RUNPATHs and paths, so a mirrored tree
needs no patching of anything AMD shipped. That tree becomes
`private-ai-rocm-<dist>`. `libomp.so` comes along in the `llama.cpp` package, not the ROCm runtime,
because ggml-base itself links the dist's OpenMP runtime.

CUDA (`libcudart`, `libcublas`, `libcublasLt`, about 575 MiB), NCCL and the Vulkan loader go flat
into `lib/` of their runtime's folder.

**Kernel data, which `ldd` cannot show, is copied only for `gpu_targets`,** files or per-arch
directories alike, plus whatever names no architecture.

| Store | Packaged | Whole dist |
| --- | --- | --- |
| `lib/rocblas/library` | 359 MiB | 810 MiB |
| `lib/hipblaslt/library` | 467 MiB | 2198 MiB |
| `.kpack` | 91 MiB | 2258 MiB |

**RUNPATH is rewritten with `patchelf` on llama.cpp's ELF files staged in `/usr/bin` and
`/usr/lib/private-ai` only** (the runtimes keep AMD's, the framework's executables get none), after `strip --strip-unneeded` and never before, since stripping a
patched file can drop the section patchelf appended. The value is absolute:
`/usr/lib/private-ai`, then under `/usr/lib/private-ai/lib/` the folders `llvm/lib`, `rocm/lib`, `cuda/lib`
and `vulkan/lib`. `LD_LIBRARY_PATH`
still wins over RUNPATH. That no file is opened under the dists or the build tree was checked by hand
(extracting the `.deb`, `strace` of a generation per backend, not recorded) with a `$ORIGIN`-relative
RUNPATH; it has not been repeated with the absolute one.

**The one config file shipped is `core`'s PAM service (below); `llama.cpp` ships its defaults.** The server profile files
(`server@<profile>.ini`, named by the `ServerProfile` of an instance profile's section of the pool; the profile's id is generated, `server@<8 hex digits>.ini`, once the manager's re-key of the profile ids has run, M7, installed on the Linux node 2026-12-03, on a real Windows machine 2026-12-24), the model profile pool
(`models.ini`), the model profile tags (`model-tags.ini`, MT1, written by the manager only), the instance profile pool (`instance-profiles.ini`) and the instance record (`instances.ini`,
which instance profile each instance runs and the address it listens on) are the
engine's, in `/etc/llama.cpp/`
(`paths::engine_config_dir`), which only the manager writes; the framework's own (`bff.ini`) are in
`/etc/private-ai/`. systemd creates both at the manager's start (`ConfigurationDirectory=`).
`llama.cpp` holds, read-only in `/usr/share/private-ai/llama.cpp/`, `server@default.ini`, an
empty `models.ini`, the instance profile pool `instance-profiles.ini` with one `[default]` section
naming `ServerProfile = default`, and `instances.ini` with one `[default]` section naming
`InstanceProfile = default` and the address `Hostname = localhost` and `Port = 23620` (an existing record keeps its port). The server file
holds starting values only, and on Linux no key at all: a `[Server]` section with no `ModelsDir`
(F4b). An instance whose `ModelsDir` is unset uses the folder of `manager.ini`'s `[Node] ModelsDir` when that names one, else `/var/lib/private-ai/models` (`crates\README.md`, "Through the manager").
The file sets no `StateDir`, so each instance keeps its
snapshots in a folder of its own, `paths::instance_state_dir()` with the instance's id, the folder
the launch fills in and creates when the snapshot toggle is on (`slot_state::ensure_dir`, before
the spawn). The format belongs to the framework, so a change of pai's template does not touch the
engine package.
The manager reads it with pai's defaults for every other key and rewrites it in pai's full template
at its first write (`server_cfg.rs` tests, which also check that the manager accepts it). Its scripts copy each into `/etc/llama.cpp/` only
when it is missing, never over a file, so an upgrade leaves what the user or the manager wrote and
dpkg asks nothing: `server@default.ini` 0640 `root:private-ai` when that group exists, else 0644,
`models.ini`, `instances.ini` and `instance-profiles.ini` 0644, none of them holding a secret. The
record and the pool go as a pair: the server file and the pool are copied only when `instances.ini` is missing, because a
pool alone hands the manager's migration a written `[default]` with no entries, and `migrate_model`
keeps a profile already written while it strips the moved keys out of `models.ini`, so `default`'s
placement keys would be lost (IP8, c828957d, `ARCHITECTURE.md`). Under `dpkg`'s chroot the files are
copied under `$DPKG_ROOT`, the server file 0644 there, the host's groups not asked for. The
instance `default` therefore exists from the first install, named by the record, until the manager's first start re-keys it (M8: installed on the Linux node 2026-12-03, on a real Windows machine 2026-12-24). No file is moved
from `/etc/private-ai/`: there is no migration between the pre-release layouts. `pai` keeps `settings.ini` per
user in `${XDG_CONFIG_HOME:-~/.config}/private-ai/` (`paths::config_dir`) and moves release 2.4's
`~/.config/llama.cpp/` and `~/.local/share/llama.cpp/` there at its first start
([Migration from 2.4](../crates/README.md#migration-from-24)).

**The services' system files are in `core`, beside `pai-manager`, the instance unit and the target in `llama.cpp`, and the web service's unit and user in `bff`** (`xtask/src/linux/system_files.rs`,
installed 0644, overwritten on every upgrade, the PAM service apart; local changes go in a drop-in, `systemctl edit`):

| File | What it does |
| --- | --- |
| `/usr/lib/systemd/system/private-ai-manager.service` | `pai-manager serve` as root, `Type=dbus` on `org.privateai.Manager1`, `HOME=/var/lib/private-ai` so a blank `ModelsDir` means the same as for the instances, `ConfigurationDirectory=private-ai llama.cpp` (mode 0755), `Restart=on-failure`, enabled for `multi-user.target` |
| `/usr/lib/systemd/system/llama.cpp@.service` | `pai-manager run-instance %i` as user `private-ai` (supplementary groups `render`, `video`), `StateDirectory=` for the data root under its home `/var/lib/private-ai` (the home is the core's tmpfiles.d line), `Restart=on-abnormal`, `ConditionFileIsExecutable=/usr/libexec/private-ai/pai-manager` (without the framework it does not run: the engine does not require it), `Before=llama.cpp.target` (below), `ExecStartPost=/usr/libexec/private-ai/pai-manager wait-ready %i`: the start job ends only when that command exits, and systemd counts it for the `Before=`/`After=` ordering (systemd.service(5)), so the instance goes `active`, and a unit ordered after it starts, only once its router answers `GET /health` with 200. The command re-reads `$MAINPID`'s command line every 2 s, asks nothing while the main process is still `run-instance` (the unit is `Type=exec`), then polls that launch's `--host` (loopback for a `0.0.0.0` or `::` bind) and `--port` (llama-server's default when the launch left it out); it exits 0 on the first 200 and non-zero at its 10-minute deadline, which fails the start, `TimeoutStartSec=11min` being the backstop behind it (a systemd start timeout is abnormal, and `Restart=on-abnormal` would restart a load that is only slow). `systemctl status` reads `activating (start-post)` while the router loads. Ready is the router listening, not its models loaded: the router answers before its children hold their VRAM, the trade-off accepted (`ARCHITECTURE.md` "An instance is started once its router answers"). The command has no `-` prefix, so a core with no `wait-ready` is kept out by the package's `Breaks:`/`Conflicts:` (above); `[Install] WantedBy=multi-user.target`, so an instance starts at boot once enabled, which no package does (the web UI's "start llama-server when the system starts" switch and `pai server boot on`, through the manager's `SetBootEnabled`); its output goes to journald |
| `/usr/lib/systemd/system/llama.cpp.target` (`llama.cpp`) | The one name every instance is ordered `Before=`, for another unit to order itself after the servers (`After=` takes no globs). Static: no `[Install]`, it is pulled into the boot transaction by the `usr/lib/systemd/system/multi-user.target.wants/llama.cpp.target` symlink the package ships, the way systemd's own static units are, so nothing enables it and it starts nothing; no `PartOf=`, so stopping or restarting the target leaves the instances, which the manager starts and stops one by one |
| `/usr/share/dbus-1/system.d/org.privateai.Manager1.conf` | Only root owns the name; anyone may call it. The manager checks permissions on guarded calls |
| `/usr/share/polkit-1/actions/org.privateai.manager.policy` | For `org.privateai.manager.control`: `yes` in active local sessions, `auth_admin` otherwise. For `org.privateai.manager.configure` and `org.privateai.manager.tune`: `no` in all sessions unless a rule grants access |
| `/usr/share/polkit-1/rules.d/50-private-ai.rules` | Grants direct manager actions by group without regard to session, with an explicit denial for the `private-ai` service account (see below) |
| `/usr/lib/sysusers.d/private-ai.conf` | The system user `private-ai`, home `/var/lib/private-ai`, in `render` and `video`; the groups `pai` and `pai-automation`, created empty |
| `/usr/lib/systemd/system/private-ai-observer.socket` | `/run/private-ai-observer.sock`, owner `private-ai-observer`, group `private-ai-bff`, mode 0660: only root and the bff connect; enabled for `sockets.target` |
| `/usr/lib/systemd/system/private-ai-observer.service` | `pai-manager observer` (the log reader and usage sampler, [crates/README.md](../crates/README.md#the-observer-pai-manager-observer-linux)), `Type=exec`, as the static user `private-ai-observer` with the supplementary group `systemd-journal`, hardened (`ProtectSystem=strict`, `ProtectHome=yes`, `PrivateTmp=yes`, `PrivateDevices=yes`, `PrivateNetwork=yes`, only `AF_UNIX`, `NoNewPrivileges=yes`, `MemoryMax=256M`, `TasksMax=64`), its store in `StateDirectory=private-ai-observer` (0700); `Restart=always`, `RestartSec=2`, `StartLimitIntervalSec=0`: it always runs, whatever the manager does; enabled for `multi-user.target` |
| `/usr/lib/sysusers.d/private-ai-observer.conf` | The system user `private-ai-observer`, with no home, no shell and no group but its own; also the group `private-ai-bff`, so the socket has its group on a core installed before or without the bff |
| `/usr/lib/tmpfiles.d/private-ai.conf` | The service user's home `/var/lib/private-ai` (`:0751`: created 0751, others may traverse it, not list it; an existing home keeps its mode, and the core's postinst and `%post` only add the traverse bit with `chmod o+x`, ARCHITECTURE.md "The home's mode") and the models folder `/var/lib/private-ai/models` (2775, `private-ai:pai`, default ACL `d:group:pai:rwx`), created at install by the core's `.deb` postinst and `.rpm` `%post` (`systemd-tmpfiles --create`, then the `chmod o+x` on the home). Nothing uses the folder yet unless `manager.ini` or a refused value names it. The three lines were checked with systemd 259 in a scratch folder, not on an installed node |
| `/etc/pam.d/private-ai` | The PAM service the manager's `Authenticate` checks a web sign-in with (`auth` then `account`): the `.deb` `@include common-auth` and `common-account`, the `.rpm` `include system-auth` for both (without the file PAM falls back to `other`, which on Fedora denies everything). A conffile (`DEBIAN/conffiles`, rpm `%config(noreplace)`): an upgrade keeps a local edit |
| `/usr/lib/systemd/system/private-ai-bff.service` (`bff`) | `pai-bff`, `Type=exec`, as the static user and group `private-ai-bff`, hardened (`ProtectSystem=strict`, `ProtectHome=yes`, `PrivateTmp=yes`, `RemoveIPC=yes`, `NoNewPrivileges=yes`, `RestrictSUIDSGID=yes`), with no capability, no device, the kernel and cgroups out of reach and only `AF_UNIX`, `AF_INET`, `AF_INET6` and `AF_NETLINK` sockets (`getifaddrs`, for the bind choice); `Wants=` the manager and the observer's service and `After=` the manager and the observer's socket, so a missing or stopped one ends no session; it reads `/etc/private-ai/bff.ini` and writes nothing; `Restart=on-failure`, enabled for `multi-user.target` |
| `/usr/lib/sysusers.d/private-ai-bff.conf` (`bff`) | The system user `private-ai-bff`, with no home and no shell |

**Another unit orders itself after the servers with `After=llama.cpp.target` and no `Wants=`**: the
package's link puts the target in the boot transaction, and at boot it is reached once every enabled
instance's start has ended, the `ExecStartPost=` included. What it does not give: an instance started by
hand after boot is not waited for by a unit already started, and a disabled instance is not in the boot
transaction. Checked on this machine 2026-11-25 (reported by the user, commit `a721790`): reinstalling
`llama.cpp` restarted `llama.cpp@default`, which stood `activating (start-post)` from 18:22:07 to
18:22:11, 4 s, before going active; `systemctl list-dependencies --after llama.cpp.target` listed
`llama.cpp@default.service`, `systemctl is-enabled llama.cpp@default` still read `enabled`, and
`dpkg-deb -c` shows the wants link as a symlink. The `.rpm` has never been installed: its `Conflicts`
and its target are pinned by xtask's tests only (`rs2_*` in `xtask/src/linux/package.rs` and
`system_files.rs`).

**The Linux package rule grants `pai` members `configure` and `tune` without a polkit agent or
an extra password.** `configure` covers server profile writes and changes to start at boot; `tune`
covers model profile writes and selected instance profile operations. `pai-automation` grants
`control` and `tune`, not `configure`. The rule denies the `private-ai` service account all three
direct actions even if it is in both groups. For other callers without `pai-automation`, `control`
falls through to the unchanged defaults and can still require authentication over SSH. The rule
does not handle unrelated action IDs.

Add a user to `pai` with

    sudo usermod -aG pai <user>

(`-a` appends to the supplementary groups, `-G` names them; without `-a` the user leaves every group
not listed: usermod(8)), then log in again so the user's processes carry the group (`id` shows it).
The web UI still requires a PAM password and `pai` membership to sign in. The manager accepts
guarded `As` calls only from the bff service account for a current `pai` member, with no polkit
fallback. See [the manager contract](../crates/README.md#through-the-manager-linux-windows).
The rule above is from `polkit_rules()` in `xtask/src/linux/system_files.rs`; it does not report a
deployment or an SSH validation.

**The bff runs as a static user, not a `DynamicUser=`:** it calls the manager on the system bus, and
dbus-daemon drops a dynamic user's connection at `Hello`. On Ubuntu 26.04 (dbus-daemon 1.16.2) a
`DynamicUser=yes` bff answered `/api/instances` with 503; the reproduction and the upstream reports
are in the unit's test in `system_files.rs`. The sandbox `DynamicUser=` implied is written out instead.

Their texts (the unit descriptions, the polkit descriptions and messages) are read in place by systemd
and polkit, so they are literal in the code, not in the strings files.

**The maintainer scripts are `core`'s, `llama.cpp`'s and `bff`'s**, in debhelper's form for the `.deb`
(`postinst`, `prerm`, `postrm`) and Fedora's systemd macros written out for the `.rpm` (`%pre`, `%post`,
`%preun`, `%postun`, `%posttrans`). **Each package stops the services it holds before its files are
replaced, on upgrade as on removal, and an upgrade starts again what was running.** The `.deb` stops in
`prerm` (`upgrade`, `remove`, `deconfigure`; not under `DPKG_ROOT`), the `.rpm` on an upgrade in the new
package's `%pre`, since rpm runs the old package's `%preun` only after the new files are in place
(rpm-scriptlets(7), EXECUTION ORDER).

| When | `core`: the manager | `llama.cpp`: the instances |
| --- | --- | --- |
| Install | `systemd-sysusers private-ai.conf` and `systemd-tmpfiles --create private-ai.conf`, enable the manager, `daemon-reload`, reload the bus policies, start the manager (the `.rpm` in `%posttrans`, once the old package's files are gone) | Copy the missing defaults into `/etc/llama.cpp/` (the `.rpm` in `%posttrans`); `daemon-reload`; no instance is enabled or started |
| Upgrade | Stop the manager; afterwards the same as an install, the manager restarted (the `.rpm` only while it is enabled) | Record the active `llama.cpp@*` units in `/run/llama.cpp.instances` and stop them; afterwards copy the missing defaults, `daemon-reload`, start each recorded unit, delete the record |
| Removal | Stop the manager; `daemon-reload` (the `.rpm` also disables it, and on the last erase removes `/etc/private-ai/hf.ini`, `hf-token` and `gateway-keys.ini`) | Stop every instance; `daemon-reload`, delete the record; `/etc/llama.cpp/` is kept. The `.rpm` also disables each instance linked in `/etc/systemd/system/multi-user.target.wants/` (on the last erase only, not on an upgrade); the `.deb` keeps the enablement, as Debian does for a package's own units |
| Purge (`.deb`) | Forget the manager's enablement state; `/var/lib/private-ai` is kept, and `/etc/private-ai` is kept except the Hugging Face account's `hf.ini` and `hf-token` (`system_files.rs`, M5h, ab5ceca5) and the gateway's `gateway-keys.ini`, which go | Remove `/etc/llama.cpp/` and the instances' `multi-user.target.wants/llama.cpp@*.service` links, which deb-systemd-helper does not know since the manager made them |

`core`'s scripts treat the observer's socket and service as the manager's unit: their user
created (`systemd-sysusers private-ai-observer.conf`), enabled on install, stopped before an upgrade (the
`.rpm` stops the service only) and on removal, started again after an upgrade, disabled on the
`.rpm`'s last erase, their enablement state forgotten on the `.deb`'s purge. Two consequences, from
LV3b's review and read from the scripts and the unit, not run: **an `.rpm` upgrade enables both
units again** (its `%post` enables each unless masked), so an administrator who wants the observer
off masks it, `sudo systemctl mask private-ai-observer.service private-ai-observer.socket`; `disable`
alone holds only on the `.deb`, whose postinst enables a unit again only when it was never disabled.
And **starting the bff starts a manager an administrator disabled**: `Wants=` pulls a unit in
whether or not it is enabled (systemd.unit(5)); only a masked manager stays down.

`core`'s scripts never touch the instances, and none enables one: an instance starts at boot only once
the user enables it. `bff`'s scripts do the same as `core`'s for `private-ai-bff.service` alone:
`systemd-sysusers private-ai-bff.conf`, then enable and start it on install, stop it before an upgrade
and restart it after (the `.rpm` in `%posttrans`, while it is enabled), stop it on removal (the `.rpm`
also disables it), and forget its enablement state on purge. Under `DPKG_ROOT` (a chroot install)
`llama.cpp`'s copy of the defaults and its purge stay inside the root, and the copy asks the host for
no group, so the server file is copied 0644 there. These scripts run in xtask's tests in a sandbox with a fake `systemctl`, the
chroot install included.

The `.deb` `Depends` on `systemd | systemd-standalone-sysusers | systemd-sysusers` for those scripts;
the `.rpm` of `core` and of `bff` `Requires(pre)`, `(post)`, `(preun)`, `(postun)` and `(posttrans)` systemd (`llama.cpp`'s the same but `(post)`, a scriptlet it does not have), and `core`'s takes weak dependencies on the `render` and `video` groups, which the sysusers `m` lines
create when missing.

<details>
<summary>Dependencies, payload and metadata</summary>

**`.deb` `Depends`** come from `dpkg-shlibdeps` over each package's staged ELF files, with the library
directories of every package given as private paths, so a library another package carries asks for nothing.
`libvulkan1` is dropped because the loader is bundled.

- `libggml-cuda.so` and the `libcu*` files are left out of the scan. They link the driver's
  `libcuda.so.1`, which no Debian package provides, and `dpkg-shlibdeps` fails on a library it
  cannot find.
- A fixed list is the fallback when `dpkg-shlibdeps` answers nothing: `libc6, libstdc++6, libgcc-s1,
  libssl3t64 | libssl3`, for every package but the runtimes. It names no font, X or Wayland library:
  the desktop tool that needed them is packaged by nothing, and a test pins that none of
  `libfontconfig1`, `libfreetype6` and `libxkbcommon` appears in a framework package's `Depends`
  (`no_fixed_deb_depends_names_the_gui_libraries`). A runtime asks for nothing it does not bring along.
- `Recommends`, `Breaks` and `Conflicts` name only packages: the runtimes of the engine, `core` for the command line and the web service, the engine's
  `Breaks` of a `core` older than the framework, and `core`'s `Conflicts` with
  `private-ai-framework-config`, the desktop tool's package of releases up to 2.99.0. Nothing
  Recommends a graphics library any more.

**`.rpm`** keeps rpm's automatic scan.

- `__requires_exclude` covers every library of those packages, and `libcuda`.
- Those libraries are excluded from `Provides` too.
- `rpmbuild` runs against a throwaway `_dbpath`, since a Debian host has no rpm database.

**Payload and modes.** The payload is zstd in both formats, because xz takes many minutes on 3 GiB
of GPU kernels. Modes are normalized to 755 and 644, because the repo drive may hand out
group-writable ones.

**Icon.** It is the largest PNG frame of `resources/llama.ico`, cut out of the container by xtask,
so no image tool is needed.

**Licence metadata.** The `.rpm` `License:` field is computed from what each package bundles, headed by
the licence of the product whose package it is: `AGPL-3.0-or-later` for a framework package, llama.cpp's
`MIT` for the engine's and the runtimes', which carry no framework text at all. The `bff`'s, the only
package with the web UI's texts and no bundled library, is `AGPL-3.0-or-later AND MIT AND OFL-1.1 AND ISC`
(the two fonts are SIL OFL 1.1, Lucide ISC, React MIT); every other package adds its own libraries after
those, with `LicenseRef-NVIDIA-CUDA-EULA` for NVIDIA's terms.
`usr/share/doc/<pkg>/copyright` includes that package's `share/licenses/<package>/README.txt` and points to the directory.

**Maintainer.** `PRIVATE_AI_MAINTAINER` sets it, else git's `user.name` and `user.email`.

</details>

### The Strata packages (Linux)

**`xtask package strata --backend hip|cuda` builds two packages per format beside the eight, from the last
`xtask build strata` of that backend (the [Strata build](build-compiling.md#strata-engine-build)).** They are not
in `xtask package` with no product, and `xtask package llama.cpp` or `pai` leave them alone. Both `.deb` and `.rpm` are
written to `dist/` as `strata-v0.2.40+pai3-<arch>` and `strata-hip-v0.2.40+pai3-<arch>` (the tag's version, `+pai`
and the packaging's number, `strata_package.rs` `REVISION`: 4 since `patches/strata/`, not yet packaged; the `+pai3` names and sizes below are the last build's).

| Package | Holds | Relations |
| --- | --- | --- |
| `strata` | The core: `strata@.service` (`ExecStart=pai-manager run-instance strata %i`, `ManagedOOMPreference=avoid`, `Restart=on-abnormal`), `strata.target` with its `multi-user.target.wants/` link, the tmpfiles line that creates `/etc/strata` (0755 root), the version file `/usr/share/private-ai/strata/versions/strata` | No dependency. `Breaks: private-ai-framework-core (<< <framework version>)` (the `.rpm` `Conflicts`): the version being packaged, 2.99.7 in the 0.2.40 `.deb`, not the first release that runs Strata (open in `PLAN.md`) |
| `strata-hip` | `/opt/strata/hip/`: `engine/` (the engine and its licences, `engine/licenses/`), `shapes/` (`hy4`, `inkling2`, `q4_lite`, `nemochonk`), `.kpack/`, `terminal/<version>` with a `current` link, `bin/strata` (a link into the Terminal), the version file `strata-hip`, the licences under `/usr/share/private-ai/licenses/strata-hip/` | `strata (= same version)` (`.rpm`: `Requires strata = <version>-pai<N>`), `private-ai-rocm-<dist> (>= <n>)`, then the libraries of the ELF files |
| `strata-cuda` | `/opt/strata/cuda/`: the engine (cuBLAS), `terminal/`, `bin/strata`, its version file and licences | As `strata-hip`. **Not built**: `--backend cuda` has not run on Linux |

**`strata-hip`'s ROCm libraries, kernel files and `.kpack` archives are links into
[the ROCm runtime](#the-gpu-runtime-packages)** (7885 in the 0.2.40+pai3 `.deb`); of the engine's libraries
only `libomp.so` is its own, and equal files left under `engine/` and `shapes/` are hard links. Packaging a hip
build, `.rpm` included, needs the runtime's `.deb` in `dist/` (`xtask package llama.cpp` makes it, also with
`--rpm`) and `patchelf`. It stops on a library that differs from the runtime's by more than its RUNPATH or is
missing from it, and when llama.cpp's `gpu_targets` do not cover Strata's.

Its `Depends` come from `dpkg-shlibdeps`: in 0.2.40+pai3, `libc6 (>= 2.43), libgcc-s1 (>= 12),
libstdc++6 (>= 13.1)` beside the core and the runtime. The Terminal is a vendored Python
runtime: it carries its own licence texts in its tree (`terminal/current/python/lib/python3.12/LICENSE.txt` and the
`*.dist-info` licences), which the package's copyright names. The licence check of the engine and the shapes is
`licenses.rs`'s, with `libgomp` added with GCC's runtime library exception ([the licence table](../installer/licenses/README.md)).

**Nothing starts at install.** The core's maintainer script only reloads systemd, and the backend's does nothing. An
instance is started by hand, through the manager, once its run exists (S6).

**Payload.** Strata's packages are xz (`-Zxz -z6`, the `.rpm` `w6T0.xzdio`), for GitHub's release asset limit of
2,147,483,648 bytes; a package at or over it is still built, with a warning (`xtask/src/linux/package_strata.rs`).

**What has run.** `xtask package strata --backend hip` on this machine (v0.2.40, engine 0.1.92), sizes of the
`strata-hip` files in `dist/`:

| `strata-hip` | `.deb` bytes | `.rpm` bytes |
| --- | --- | --- |
| 0.2.38 `+pai1`, its own copies | 2,097,901,772 | 2,096,562,315 |
| 0.2.38 `+pai2`, hard links within the package | 945,310,232 | 945,775,271 |
| 0.2.38 `+pai3`, links into the shared runtime | 250,303,024 | 253,675,719 |
| 0.2.40 `+pai3`, links into the shared runtime | 253,958,512 | 257,485,303 |

The 0.2.40+pai3 `.deb`s were installed beside `private-ai-rocm-10.2.0` (`dpkg -l`, 2026-12-23), and 0.2.41+pai1 in their place on 2026-12-24. On 0.2.38+pai3
Swift on Strata and NemoChonk both loaded ROCm from the shared folder with no GPU page fault; on 0.2.40+pai3
Swift passed the long prompts below (both 2026-12-23, by hand, not in bench.db; NemoChonk was not tried on 0.2.40).
No `+pai3` `.rpm` was installed.

**NemoChonk on this node** (2026-12-21, read by hand from the engine log, the journal and the live Strata configuration, not in bench.db). `pai strata import`
created instance `609b1812` (`:23623`) from the local Ultra and Vision packs and the separate `tokenizer/` directory. The live model profile records
`temperature = 1.0`, `top-p = 1.0` and `min-p = 0.005`; it has no `reasoning-effort` key, while the start journal reports reasoning effort `high` for requests that
name none. The instance profile has `max-context = 131072`, `gpu = 0,1` and `vision = gpu`. The live server profile has `Parallel = 4`,
`AnswerRoom = on` and `ReasoningCloseRetry = on`.

The manager's Strata launch (`strata_instance_launch`, `crates/manager/src/manager.rs`) sets `ROCM_KPACK_PATH` to
`install.join(&server.backend)`, the backend's install root. NemoChonk started through this launch; its engine log has no
kpack line, so the loader's finer search semantics remain unverified.

It sets no R9700 mode: a `hip` Strata runs in Strata's default, "fast" from 0.2.37. If long prompts hang, set
`STRATA_R9700_Q4_EXACT=1` in a drop-in of the instance's unit (`systemctl edit`), which the engine inherits; the test
behind the default is in [strata.md](strata.md).

With Swift stopped, the engine was ready in 15.2 s and printed `PLAN: context 0.78 + trunk 4.33 + state 1.29 (kv_max 1.25) + scratch 0.57 + experts 19.32 (pool 6206) = 28.56 GiB of budget 28.93 GiB`.
The printed total is quoted verbatim; the displayed components add to 26.29 GiB, not 28.56 GiB, so no recomputed sum is claimed. The vision
encoder used 1.68 GiB on GPU. Experts POOL had 6176 hot slots (19.56 GiB VRAM, 42.17 GiB pinned RAM), and GPU use was 29.58 GiB of 31.86 GiB.
The journal records `done: 63 tokens in 1 s (68.7 tok/s)`; the gateway on `:8580` recorded successful NemoChonk completions
through `strata-609b1812`.

**The two instances do not fit the two R9700s together.** With Swift running (the earlier check recorded 33.4 of 34.2 GiB VRAM per card), `vision gpu`
failed `vision load: CUDA: out of memory at cudaMalloc(p, bytes)`; `vision cpu` planned 5.87 GiB against the 1.32 GiB budget and failed
`cudaMalloc 768.00 MiB`. The Q8_0 then Q4_0 auto-selection lines at 128K are in that failed `vision cpu` log; the successful log says
`KV cache: plain allocation`. Both instance records remain. At the unit check on 2026-12-21, NemoChonk was `failed`, Swift was `inactive`, and the
gateway was `active`.

Still open under 13c NM: NM4 web UI support of the shape; NM6, to leave host RAM for parked conversations rather than pin
it for experts; deferred DMTP5, `nemochonk_vision_ram_gib` and `--vision-mode auto`; scan and the fit estimate are out of
this slice ([PLAN.md](../PLAN.md), 13c).

```sh
cargo run -p xtask -- package strata --backend hip        # both formats
cargo run -p xtask -- install strata --backend hip --dry-run
```

### Strata's MSI (Windows)

**`xtask package strata` makes one MSI of the last hip and cuda builds, `strata-v<tag>+pai<N>-x64.msi`.** Made from both
real builds on 2026-12-26 (4.13 GB of payload, 1470 MB, five minutes) and installed on one real machine that day (34 s); the CUDA engine has only answered `--version` on Windows. What it installs and how:
[installer\AGENTS.md](../installer/AGENTS.md#stratas-msi).

- **Install**: `xtask install strata` needs no `--backend` and takes the last-written full MSI of `dist/`, as a bare `xtask install`
  does after the other two. `install strata --backend hip|cuda` takes the last-written one-backend MSI and no other, and stops
  when there is none. A downgrade removes first, with `KEEPINSTANCES=1`, and installs the MSI's default backends, which it prints.
  A one-backend MSI is installed with its own feature selected (`ADDLOCAL`), which removes the other backend where it is installed, and the
  run says so. A bare `xtask install` names a one-backend file it does not take, unless the full MSI it takes is as new.
  Run only as `--dry-run`, never on an installed machine.
- **One backend alone**: `--backend hip|cuda` writes `strata-hip-v...` or `strata-cuda-v...`, for tests. It is the same
  product, so installing it over the full one removes the other backend.
- **Version**: Windows Installer compares three numbers, so the tag's fourth goes into the third: `v0.2.44` is `0.2.4400`,
  `v0.2.36.1` is `0.2.3601`. The Apps entry shows `0.2.44+pai1`.
- **Libraries**: the ROCm or CUDA libraries and kernels, the C++ runtime and LLVM's OpenMP runtime are inside. ROCm is
  there once, in `hip\engine\rocm\`; the HIP runtime sits beside the programs of every folder, so the driver's is not taken.
- **It refuses** a missing or incomplete build, two builds of different Strata commits, a Strata clone not at the
  build's commit, a dist of another version than the build's, a program that imports a library neither the package nor
  Windows has, a program too large for Windows to load, and an MSI of 2 GiB or more.

**Licences, on both OSes**: the packages carry the licence and notice files of every folder of Strata's
`engine/third_party/`, whose code is compiled into the engines (`licenses.rs` `stage_third_party`). A folder with neither
file, or with a notice that holds no licence text and does not name the MIT licence, stops the package.

## Install

**`xtask install` covers first install, upgrade, same-version reinstall and downgrade with one
command.** On Windows it takes the last-written MSI of llama.cpp in `dist/`, then the last-written
of the framework, then the last-written of Strata with both backends (only those there), or the files
given, at most one of each, in that order. On
Linux and macOS it takes the last-written file of each package, or only the files given. On Linux, with
no file given, the GPU runtimes are those the picked `llama.cpp` depends on or recommends: a missing one
stops the install, and so does an engine that still names `llama.cpp-<sdk>` (`+pai5` and before), which
would be installed with no GPU library. Neither check applies to files given by name: name them to leave
out the runtime of a GPU the machine does not have. `--dry-run` prints the commands.

| | Windows | Linux | macOS |
| --- | --- | --- | --- |
| Command | `msiexec /i <msi> /qb /norestart /l*v <log>`, per MSI, llama.cpp's first | Package manager, see below | `sudo installer -pkg <pkg> -target /`, per package, the engine's first |
| Downgrade | Removes the installed version first: `msiexec /x {ProductCode} /qb`, llama.cpp's and Strata's with `KEEPINSTANCES=1` | Package manager's own | Laid down over it |
| Running programs | The framework's `StopProcesses` action stops `pai` and the `pai-config` an older install left; llama.cpp's MSI stops and restarts its running instances, and leaves a hand-started llama-server to the files-in-use dialog | A llama-server outside the services is refused (`--force` overrides) | A program from `/opt/llama.cpp/bin` or `/opt/private-ai/bin` is refused (`--force` overrides) |
| Success check | `DisplayVersion` matches the package | `/usr/bin/pai --version`, when `cli` is among the files | `/opt/private-ai/bin/pai --version`, when `cli` is among the files |

**Windows.**

- Basic UI, not `/qn`: the package is per-machine, and only a UI level that can show the UAC prompt
  elevates from an unelevated shell.
- A first install takes every component, an upgrade the ones installed, in the `InstallDir` an
  earlier install recorded, or the default. For another choice, run the `.msi` itself.
- An upgrade and a same-version repackage are each MSI's own `MajorUpgrade`.
- Each MSI refuses a downgrade, hence the removal of that product first. The ProductCode comes from
  its Apps entry's `UninstallString`, and basic UI keeps the user data and `%ProgramData%\llama.cpp\`.
  The engine's removal passes `KEEPINSTANCES=1`: the instance services stay, the running ones are
  recorded and stopped, and the older release starts them again once installed.
- Success reads `DisplayVersion` of the product's Apps entry, `HKLM\...\Uninstall\llama.cpp` or
  `Uninstall\private-ai`. Exit 3010 (restart required) counts as success with a warning.
- The logs are `build\windows\msi-install-<product>.log` and `msi-uninstall-<product>.log`
  (`llama.cpp`, `private-ai-framework`).
- A first install of both has run, in CI (run 43651545466); the upgrade, reinstall and downgrade
  paths are type-checked only.

**Linux.**

| Format | Command |
| --- | --- |
| `.deb` | `apt-get install -y --reinstall --allow-downgrades`, every file in one transaction |
| `.rpm` with dnf | `dnf install`, `downgrade` and `reinstall`, one command per action, the rising versions first |
| `.rpm` with zypper | `zypper --non-interactive install --force --allow-unsigned-rpm`, every file in one transaction |
| `.rpm` otherwise | `rpm -Uvh --replacepkgs --oldpackage`, every file in one transaction |

- `xtask install strata --backend hip|cuda` installs the newest `strata` and `strata-<backend>` of `dist/` with the same
  command (`apt-get` for a `.deb`), plus the ROCm runtime `strata-hip` depends on. A bare `xtask install` leaves Strata out: checked with `--dry-run`.
- For a `.deb`, each GPU runtime installed is then marked automatic (`apt-mark auto`), so `apt autoremove`
  takes it once nothing needs it. The ROCm runtime also comes along with `strata-hip`.
- The format comes from `ID` and `ID_LIKE` in `/etc/os-release`, and the package managers on PATH
  only second, since a Debian build host has `rpm` too.
- A running llama-server is refused because rocBLAS and hipBLASLt load their kernel files lazily: a
  server outliving the upgrade would read the new kernels with the old libraries. Only a
  `llama-server` outside the framework's services counts, one run from `/usr/bin` or mapping a file
  of `/usr/lib/private-ai` (`/proc/<pid>/cmdline`, `/proc/<pid>/maps`). A process in the cgroup of a
  system unit `llama.cpp@*.service` or `private-ai-*.service` under `/system.slice/`
  (`/proc/<pid>/cgroup`) is a service, which its package's scripts stop and start again. Any other
  program (a `pai bench run`, a `llama-bench`) is ignored without a message.
- It warns when a package is older than what its own product built: each framework package than its
  executable in `cargo-target/release/` (`cli` `pai`, `bff` `pai-bff`, `core` `pai-manager`), the engine than `llama.cpp-cmake/bin/llama-server` (`is_stale` in
  `xtask/src/linux/install.rs`). A runtime gets none: it comes out of an SDK, which the build does not
  change.
- `sudo` is added when not root, here and on macOS.

**Upgrading from 2.99.8 or earlier (`llama.cpp-<sdk>` packages).** Give apt or dnf the engine and its
runtime files in one command: `llama.cpp` alone is refused, for want of the Vulkan runtime. apt removes the
old runtimes before the old engine's `prerm` stops the instances, so upgrade with no request in flight (seen
with stand-in packages, `ARCHITECTURE.md`). On this node the upgrade from 2.99.8 was one apt transaction
(2026-12-23): the three old packages were removed, Strata 0.2.40+pai3 was left as it was, and the running
embedding engine loaded the ROCm and Vulkan backends, ROCm's libraries from
`/usr/lib/private-ai/rocm/10.2.0` (its process maps). NemoChonk and Strata, loaded after
it, take ROCm's libraries from the same folder; NemoChonk wrote 72.28 tokens per second, against 72.31 to 72.37 that
morning on 2.99.8's packages (the same request, one run at a time, not in bench.db). CUDA cannot be tried on this node (no NVIDIA card). The `.rpm` files have not been installed.

**Going back to 2.99.8** is one command with that release's engine, its three runtime packages and its
framework, with no request in flight. 2.99.9's `core` needs an engine at `+pai6` (`+pai7` when built since 2026-12-24), so the framework goes back
too. Add the `private-ai-rocm` file if that package is no longer installed.

```sh
sudo apt-get install --allow-downgrades ./llama.cpp-v<release>+pai5*.deb ./llama.cpp-{rocm,cuda,vulkan}-v*.deb \
    ./private-ai-framework-{cli,bff,core,gateway}-v2.99.8-amd64.deb
```

Do not use the new `xtask install` for it. The command was tried with stand-in packages on a scratch root,
not with the real ones. The two new runtimes stay, unused, until `apt autoremove`. On Fedora going back was
never tried, and dnf may refuse it because of the `Obsoletes`.

**Going back before the instance profile data model.** The manager's start migrates the engine's
files once, backing up each file it changes as `<name>.2.99.0` before writing anything
(`ensure_backup`, `BACKUP_SUFFIX` in `crates/manager/src/manager/service.rs`, each written once):
`instances.ini` and `models.ini` with the text the start writes, the retired `assignments.ini` and
`models.ini.disabled` with their own bytes, and those two then removed. A plain downgrade of the
framework's `.deb`s leaves the new files and the rendered `launch@<id>.ini` in place, so the way back
is: stop the instances, copy each `<name>.2.99.0` back over `<name>`, remove `instance-profiles.ini`
and every `launch@<id>.ini`, install the previous framework `.deb`s (the `.deb` command above allows a
downgrade), start the instances. From `ARCHITECTURE.md` (IP9); not run on a machine.

A lost `instances.ini` after the re-key is a different case, accepted rather than restored by that way: its recovery is in `ARCHITECTURE.md`, the re-key amendment, bullet "A lost `instances.ini`".
