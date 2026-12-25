# Private AI Framework

> **Windows first**: the full pipeline (build, installer) targets Windows 10/11 and ends in two MSIs, llama.cpp's own and the framework's, which requires it (since that split installed, repaired and uninstalled silently in CI without the GPU backends, and installed with them on one real machine: [what ran there](installer/TEST-PLAN.md)). Linux ends in eight `.deb` and eight `.rpm` packages, the engine `llama.cpp` apart from the framework (see [Linux](#linux)), macOS on Apple Silicon in four `.pkg`, the engine's two and the framework's two (see [macOS](#macos), only the minimal Metal build run, in CI).

A build orchestrator, run with cargo (`cargo run -p xtask -- <phase>`, the crate in `xtask/`), that builds and packages [llama.cpp](https://github.com/ggerganov/llama.cpp) with multi-GPU backend support (CUDA, Vulkan, ROCm/HIP on Windows and Linux; Metal and Vulkan on macOS) and MSI packaging (WiX Toolset) on Windows. The chat UI built into `llama-server` is used as the frontend. `pai-bff`, a service with its own web UI (`fe/`), serving plain HTTP on the address its administrator set, ships as a service on Linux and Windows; its web UI is for administrators only, members of the group `pai`, and a visitor who has not signed in sees only the sign-in page: sign-in checks the password and the group through the manager (a wrong password is 401, a right one outside `pai` 403, an unreachable manager 503); behind it the instance page and the Model profiles page are served (the server file read and saved, Start, Stop, Restart, start at boot, the model profile list, plain, each row ending with a delete (no on/off switch since IP5, 0d855368), the bff acting as the signed-in user); a model profile page is served as well, read and saved, its cards the model's own keys (IP5 took the placement cards and the switch out), an About page with the framework's version and the operating system, and a Node info page with this host's name, OS, engine and GPU runtime versions and each GPU's drivers.

Beside llama.cpp it ships **`pai`**, the command line that writes `llama-server`'s `server.ini` and per-model `models.ini`, starts and stops the server, and benchmarks model profiles into a public SQLite database (`benchmarks/bench.db`) with a versioned method, so numbers from two machines compare like with like. On Linux and Windows the same settings are edited in the web UI; `pai web` opens it at the address the web service listens at.

**Read the guides at [badbat75.github.io/private-ai-framework](https://badbat75.github.io/private-ai-framework/)**: the measured per-card and per-model settings with interactive charts drawn from `bench.db`, linked citations and a page per cited benchmark campaign. The same guides are the Markdown files in [docs/](docs/README.md).

## Features

**Build and packaging** ([docs/build-pipeline.md](docs/build-pipeline.md))

- One cargo orchestrator for every OS: `cargo run -p xtask -- prereq | configure | build | package | install`; the only non-cargo step is the bootstrap that installs Rust and the system packages.
- Always the newest llama.cpp **release** tag (`vX.Y.Z`, never a `bNNNN` nightly; `--revision <ref>`, llama.cpp only, builds a ref you name instead), CMake + Ninja, sccache, the machine-independent CMake options in `xtask/cmake/*.toml` with a reason for each.
- Backends: CUDA, Vulkan and ROCm/HIP on Windows and Linux (RCCL/NCCL for `--split-mode tensor` on Linux); Metal and Vulkan through MoltenVK on Apple Silicon.
- GPU SDKs (ROCm TheRock, CUDA, Vulkan SDK) installed side by side as `<root>/<Name>/<Version>/<os>`, newest stable, the layout winning over the environment; no machine-wide SDK variables.
- Self-contained packages: two MSIs, llama.cpp's and the framework's (WiX, upgrades, downgrade refused, ICE-validated), split `.deb` and `.rpm` packages under `/usr`, split `.pkg` on macOS; the ROCm, CUDA and Vulkan runtimes the backends load are packaged too, so a target machine needs only the GPU driver.
- Out-of-tree llama.cpp patches in `patches/llama.cpp/`, applied on every build and reverted before the next checkout, each with its source, digest and the condition to drop it: a trimmed MTP draft vocabulary for Qwen3.5/3.8, the fix of the MTP draft graph's reallocations after an image, and an OAuth token for Hugging Face's listing (`0007`).

**Command line and web UI** ([crates/README.md](crates/README.md))

- `pai server|model-profile|instance-profile|instance|control|bench|config ...` reads and writes `server.ini` and the model profiles, starts, stops and restarts the server, and runs benchmarks; `--instance <id or name>` picks the instance they act on (refused on macOS); `pai web` opens the web UI at one address, read from the framework's `bff.ini` at each run: `[Bff] Bind` and `Port` resolved to a single address (`all` opens loopback, `localhost` opens `127.0.0.1`, interface names open the first IPv4 address of the first named interface that holds one, else loopback), or, in a file with no `Bind`, its `Listen` (a wildcard host mapped to loopback).
- Model profiles are sections of `models.ini`, each headed by its id (under the manager, an 8-hex id the manager draws, its name in the `display-name` key), read by `pai model-profile list|show`, deleted by `pai model-profile delete` (refused while an instance profile lists it); a Hugging Face download (`pai model-profile download`) takes llama.cpp's own downloader, lists the repo's quantizations first and creates the model profile for the file it fetches.
- The same content checks guard every write: `pai server set` refuses a mistyped value (a port outside 1..=65535, a negative `ModelsMax` in the file, a log level past 5) and writes nothing, as does the manager on a write through the web UI. `pai server set --models-max` with a negative value clears the key instead (0 stays unlimited).
- Conversation snapshots: each model's KV cache is saved on stop and pushed back after the next start, when the server profile's `SaveStateOnShutdown` is on (off by default). Under the manager the instance's service saves at its own stop and, at its own start, restores the dumps of the models its profile loads at startup (Linux; Windows is type-checked only; a real round trip ran on the CPU on Linux, 2026-12-03); `pai control start|restart` restore nothing there.
- Start llama-server when the system starts is the service manager's own state: `pai server boot on|off` (Linux, Windows), read and changed through the manager; a start-at-login entry left by an earlier install that ran `pai-config` is removed at the next `pai` start.
- The web UI (`fe/`, served by `pai-bff`) is for administrators, members of the group `pai`: behind sign-in, the overview, the instance page (read, save, Start, Stop, Restart, start at boot), the model profile list and page, the server profile pool, the instance profile pool with its per-model entries, About, and Node info.

**Benchmarks** ([benchmarks/README.md](benchmarks/README.md))

- Two engines: **live** (real `llama-server` requests, cold prefill every repetition, the model profile's drafter and sampler included) and **synthetic** (`llama-bench`, raw prefill and decode).
- Concurrency scenarios at the model profile's `parallel`: single, N prefills at once, N decodes at once, prefill and decode mixed.
- **Versioned specs** (`benchmarks/specs/standard-<X.Y>.ini`, every version installed beside the binaries and runnable; only their digests are compiled in): prompts pinned by sha256 (43k and 115k tokens of prose, and a coding-agent turn with tool definitions and tool results), temperature, repetitions, concurrency and per-pass overrides; every run records the spec, its version and digest, and anything changed from it is recorded as a derivation, never as the spec.
- A/B of one model profile key (`bench run --key ... --values ...`, or the tab's A/B field) with the key put back afterwards; an interrupted run leaves a marker with the value to restore.
- Every finished run in SQLite with the machine, the software stack (llama.cpp, ROCm, CUDA, Vulkan SDK), the model and every parameter; `bench query` to read it; absolute paths and secrets dropped on the way in, so the database can be public.
- A GPU lock every benchmark holds, plus a check that no other process has the GPUs open.

**Measured guides** ([site](https://badbat75.github.io/private-ai-framework/), [Markdown](docs/README.md)): the per-card settings for the Radeon AI PRO R9700 and the RTX 4070 SUPER, and per-model guides for Qwen3.8-Flash-Next and Qwen3.8-27B, each value citing the bench.db campaign it comes from.

## Prerequisites

- Windows 10/11
- [Visual Studio](https://visualstudio.microsoft.com/) with C++ workload
- [Git](https://git-scm.com/)

Installed/updated via winget by `scripts\00-install-prerequisites.ps1`:
- [PowerShell 7+](https://github.com/PowerShell/PowerShell)
- [OpenSSL](https://slproweb.com/products/Win32OpenSSL.html)
- [.NET SDK 10](https://dotnet.microsoft.com/) (hosts the WiX Toolset)
- [Node.js](https://nodejs.org/) LTS with npm: `xtask configure` and `xtask build` stop without it (the build makes the web UI in `fe\` and a missing `resources\llama.ico` with it)

Installed/updated from its GitHub release (winget lags upstream by days) into `%LOCALAPPDATA%\Programs\sccache`, also by `scripts\00-install-prerequisites.ps1`:
- [sccache](https://github.com/mozilla/sccache) (compiler cache for the C/C++ and HIP compiles)

Installed as a .NET global tool at the version pinned in `installer\wix-toolset.psd1`, with its UI and Util extensions, also by `scripts\00-install-prerequisites.ps1`:
- [WiX Toolset](https://wixtoolset.org/) 7 (builds the MSIs). WiX 7 asks each user to accept its EULA once before it builds anything (Open Source Maintenance Fee: organizations above USD 10,000 yearly revenue owe the fee); the scripts never accept it for you: read it, then run `wix eula accept wix7`.

GPU SDKs, installed/updated to their newest stable release by `scripts\00-install-prerequisites.ps1`, side by side as `<DistRoot>\<Name>\<Version>\windows` (e.g. `E:\TheRock\10.1.0\windows`):
- [AMD ROCm (TheRock dist)](https://rocm.docs.amd.com/) in `TheRock`
- [CUDA Toolkit](https://developer.nvidia.com/cuda-toolkit) in `CUDA` (assembled from NVIDIA's redist archives; no driver touched)
- [Vulkan SDK](https://vulkan.lunarg.com/) in `VulkanSDK`

LLVM's OpenMP runtime, which llama.cpp links and its MSI carries, goes to `LLVM-OpenMP` on the same layout, at the version pinned in `installer\llvm-openmp.psd1` (a download of about 900 MB, once).

`DistRoot` defaults to `E:\` (`installer\dist-sources.psd1`). Pass `-DistRoot <path>` to `scripts\00-install-prerequisites.ps1` and `--dist-root <path>` to `xtask configure`, or set `PRIVATE_AI_DIST_ROOT`, to keep them elsewhere; `xtask configure` records the root, so the later steps need nothing. The build takes its GPU SDKs from this layout only.

## Quick start

Every step is a cargo command from the repo root, except the first: the toolchain, Rust included, has to exist before cargo does.

```powershell
# 1. Install / update the toolchain (elevates via UAC as needed): winget packages,
#    Rust, sccache, WiX, the GPU SDKs. Re-run any time to upgrade them and check
#    llama.cpp for a newer release tag.
.\scripts\00-install-prerequisites.ps1

# 2. Auto-detect paths and generate config-build.psd1
cargo run -p xtask -- configure

# Or override the llama.cpp source clone location:
cargo run -p xtask -- configure --llama-cpp-dir "C:\path\to\my\llama.cpp"

# Or keep the SDKs on another drive (give the prerequisites script the same root as -DistRoot):
cargo run -p xtask -- configure --dist-root "D:\sdk"

# Or put every build artifact under another directory (Windows and Linux; macOS keeps the repo's build\):
cargo run -p xtask -- configure --build-dir "D:\build"

# 3. Build llama.cpp
cargo run -p xtask -- build

# 4. Produce the Windows installers in dist\: llama.cpp's MSI and the framework's (package llama|framework for one)
cargo run -p xtask -- package

# Before installing a build of main: the full suite, stopping at the first failure
cargo run -p xtask -- test

# 5. Install them on this machine, llama.cpp's first (UAC prompt; upgrade, repackage or downgrade alike)
cargo run -p xtask -- install
```

## Linux

Debian/Ubuntu: the same cargo phases end at a working `llama-server` with the CUDA, Vulkan and HIP backends and `pai` beside it, packaged as eight `.deb` and eight `.rpm` packages: the framework's four at the framework's version, the engine `llama.cpp` and its three GPU runtimes at their own.

```bash
# 1. First time only (no Rust yet): apt packages (sudo), Rust (rustup), then the dists.
scripts/00-install-prerequisites.sh

#    Afterwards, to update sccache and the newest stable ROCm/TheRock dist,
#    CUDA Toolkit, NCCL and Vulkan SDK:
cargo run -p xtask -- prereq

# 2. Auto-detect paths and generate build/linux/config-build.toml
cargo run -p xtask -- configure

# Or put every build artifact under another directory (Linux and Windows; the config file stays in build/<os>/):
cargo run -p xtask -- configure --build-dir /mnt/build

# 3. Build llama.cpp into the build root's llama.cpp-cmake/bin/ (build/linux/ by default), and pai, pai-manager and
#    pai-bff into the build root's cargo-target/release/
cargo run -p xtask -- build

# 4. Package: dist/private-ai-framework-{cli,bff,core}-v<version>-amd64.deb,
#    dist/llama.cpp-v<release>+pai<N>-amd64.deb, dist/private-ai-{rocm,cuda,vulkan}-<sdkVersion>-v<n>-amd64.deb,
#    and the same as -x86_64.rpm (llama.cpp must be on a release tag, or on Linux a bNNNN build number)
cargo run -p xtask -- package

# Before installing a build of main: the full suite, stopping at the first failure
cargo run -p xtask -- test

# 5. Install (or upgrade, or reinstall) the newest package of each component in dist/: the .deb
#    or the .rpm, as the distribution takes (sudo). Name the files to install only those.
cargo run -p xtask -- install
```

The packages (about 1.7 GiB in all, 4.7 GiB installed) are self-contained, so the target machine needs the GPU drivers and nothing else:

| Package | Holds | Version |
|---|---|---|
| `private-ai-framework-cli` | `pai`, the command line, and the benchmark method (requires `core` at the same version and `llama.cpp` at least) | framework |
| `private-ai-framework-bff` | `pai-bff`, the web service, its systemd unit and its user (requires `core` at the same version) | framework |
| `private-ai-framework-gateway` | `pai-gateway`, the OpenAI-compatible gateway, its systemd unit (shipped disabled) and its user (requires no other framework package) | framework |
| `private-ai-framework-core` | `pai-manager`, its systemd unit, the log observer's socket, unit and user, the D-Bus and polkit policies and rule, the service user, the empty groups `pai` and `pai-automation`, the PAM service of the web sign-in and the text every program prints (requires `llama.cpp` at least) | framework |
| `llama.cpp` | The engine: llama.cpp's programs and libraries, the ggml backends included, and its instance unit `llama.cpp@.service` (it runs only with the framework's `pai-manager` installed), with the static `llama.cpp.target` every instance is ordered before | `1:<release>+pai<N>`, `1:1.2.0+pai7` |
| `private-ai-rocm-<sdkVersion>` | The ROCm runtime libraries and kernel files, shared by llama.cpp and Strata | A counter |
| `private-ai-cuda-<sdkVersion>` | The CUDA and NCCL runtime libraries | A counter, with NCCL's version |
| `private-ai-vulkan-<sdkVersion>` | The Vulkan loader | A counter |

`llama.cpp` requires the Vulkan runtime it was built with and recommends the ROCm and CUDA ones; leave out the one the machine has no use for. A newer `llama.cpp` installs without rebuilding the framework, at its release and at the framework's build revision (both packages pin `+pai<N>`). A headless server installs `core`, `cli`, `llama.cpp` and its runtimes, adding `bff` where the web UI is served. `llama.cpp` replaces the packages of release 2.4 and earlier, `llama-cpp-framework`, `-llama` and the GPU runtimes, and the `llama.cpp-{rocm,cuda,vulkan}` packages of later builds ([going back](docs/build-packaging.md#install)); `core` takes out `private-ai-framework-config`, the configurator's package of 2.99.0 and earlier that no release builds any more; `llama.cpp` refuses to sit beside the distribution's own (`llama.cpp-tools` on Ubuntu, `llama-cpp` on Fedora). They install the executables in `/usr/bin/` (`llama-server`, `pai`, the other llama.cpp tools), the libraries in `/usr/lib/private-ai/` (the runtimes under `<sdk>/<version>/`), and, in `core`, the `private-ai-manager` service (enabled and started on install) that runs llama-server as the systemd instance `llama.cpp@default` of `llama.cpp`'s unit (logging to the journal: `journalctl -u llama.cpp@default`; started at boot only once enabled, `pai server boot on`), and, in `bff`, the `private-ai-bff` service that serves the web UI on `http://127.0.0.1:8590` (enabled and started on install, as the system user `private-ai-bff`). An upgrade or removal of a package first stops the services it holds (`llama.cpp` its running instances) and an upgrade starts again what was running.

`pai` and the web UI are the manager's clients: the server and model profile files are the service's, in `/etc/llama.cpp/` (filled at install from the defaults `llama.cpp` ships, the instance record `instances.ini` and the instance profile pool `instance-profiles.ini` among them, the pair only when missing, never over a file). The [Linux package rule](docs/build-packaging.md#the-deb-and-rpm-linux) grants `pai` members `configure` and `tune` without an agent or an extra password; web sign-in still requires a password. `settings.ini` stays per user in `~/.config/private-ai/` (benchmark runs in `~/.local/share/private-ai/`). At its first start `pai` moves there what release 2.4 kept under `~/.config/llama.cpp/` and `~/.local/share/llama.cpp/` ([details](crates/README.md#migration-from-24)) and offers to copy a per-user `server.ini` and model profiles to the service (`pai config import`; [details](crates/README.md#through-the-manager-linux-windows)). A backend whose GPU, driver or runtime package is missing is skipped at start.

The dists install side by side as `<root>/<version>/linux` under `/mnt/data` (`TheRock`, `CUDA`, `VulkanSDK`; for another mountpoint pass `--dist-root <path>` to `scripts/00-install-prerequisites.sh` and `xtask configure`, which records it, or set `PRIVATE_AI_DIST_ROOT`), about 27 GB in all, and nothing is added to the environment: the scripts find the newest of each on every run. Everything generated lives under `build/linux/`, apart from the Windows artifacts under `build/windows/`. Details: [docs/build-prerequisites.md](docs/build-prerequisites.md#dist-layout-and-root).

## macOS

Apple Silicon only, Metal and Vulkan (through MoltenVK). **Only the minimal Metal build has run**: built, installed and reinstalled in CI, never on a user's Mac; Vulkan and a model run have not run on a Mac.

```bash
# 1. First time only: checks the Xcode Command Line Tools, installs cmake, ninja and
#    node with Homebrew, Rust (rustup), then the Vulkan SDK (into ~/dists, no sudo).
scripts/00-install-prerequisites.sh
#    Afterwards: cargo run -p xtask -- prereq

# 2. to 5., as on Linux:
cargo run -p xtask -- configure
cargo run -p xtask -- build
cargo run -p xtask -- package    # four .pkg: llama.cpp and its Vulkan runtime, the framework's cli and core
cargo run -p xtask -- install    # sudo installer -pkg ... -target /, once per package, the engine's first
```

llama.cpp installs into `/opt/llama.cpp/` and the framework into `/opt/private-ai/`, with a symlink per executable in `/usr/local/bin/`; the packages are unsigned and not notarized, and a `.pkg` has no dependencies, so install all four (the Vulkan one is optional: without it Metal runs). Only the minimal Metal build has run, built, installed and reinstalled in CI, never on a user's Mac, and a release 2.4 install in `/opt/llama.cpp/` is not removed. Details: [docs/build-macos.md](docs/build-macos.md).

## Layout

All build artifacts live under the **build root**, in a per-OS directory: the repo's `build\` (`build\windows\`, `build/linux/`, `build/macos/`) when `xtask configure` recorded no other root (`--build-dir <path>` records one, Linux and Windows; macOS keeps the repo's), so a single `rm -rf` of the build root returns the repo to a clean state. The tree below is the default root.

```
<repo>/
├── build/
│   └── windows/
│       ├── .sccache/           ← sccache compile cache
│       ├── cargo-target/       ← cargo target dir of the Rust crates (the build root's: `xtask build` and `xtask test` write here)
│       ├── config-build.psd1   ← build-time config (generated by xtask configure)
│       ├── llama.cpp/          ← llama.cpp source clone (LlamaCppDir)
│       ├── llama.cpp-cmake/    ← cmake binary dir (out-of-source build)
│       └── staging/            ← the trees the MSIs install, llama/ and framework/ (xtask package, removed unless --keep-staging), and each one's WiX intermediates (transient)
├── dist/                    ← the finished installers (.msi)
├── installer/               ← the two MSI sources (.wxs + custom-action scripts), the WiX and LLVM OpenMP pins, dist-sources.psd1 (where external dists come from)
├── crates/                  ← the Rust crates: core/ (pai-core, shared), app/ (pai-app, the shared logic behind the command line), manager/ (pai-manager, the runtime service binary), cli/ (pai-cli: pai, the command line), bff/ (pai-bff, the web UI's service)
├── fe/                      ← the web UI pai-bff embeds (React + Vite, TypeScript), built by xtask build
├── patches/                 ← checked-in build workarounds (HIP clang runtime wrapper, per clang major)
├── resources/               ← icon generator (llama.ico is built on demand, gitignored)
├── scripts/                 ← helpers: 00-install-prerequisites (.ps1/.sh) and thin wrappers over the cargo phases
└── xtask/                   ← the build orchestrator (cargo run -p xtask -- <phase>): src/{common,linux,windows,macos}/, cmake/ (the llama.cpp CMake options: common.toml, <os>.toml)
```

## Configuration

Settings are split between build-time and runtime so the same scripts work both in-tree and from a system install.

| File | Where | Purpose |
|------|-------|---------|
| `config-build.psd1` | `build\windows\` (gitignored) | Build-time paths and flags. Generated by `xtask configure`. |
| `server.ini` | `%ProgramData%\llama.cpp\config\server@<profile>.ini`, the server profile the instance's record names (shipped: `server@default.ini`; Linux: `/etc/llama.cpp/server@<profile>.ini`; macOS: per user) | Machine-wide llama-server runtime (port, host, threads, threads-batch, models dir, max simultaneous models). Single `[Server]` section. Written by `pai`. |
| `models.ini` | `%ProgramData%\llama.cpp\config\` (Linux: `/etc/llama.cpp/`; macOS: per user) | Per-model profiles: one section each, headed by the profile's id (8 hex digits under the manager), with model path, ctx size, GPU layers, GPU distribution (device / split-mode / tensor-split), load mode, the image encoder's device, batch sizes, cache types, flash-attn, sampling, MoE expert offload, chat-template kwargs, speculative decoding (draft model / spec-type / draft device+layers). Consumed directly by `llama-server --models-preset`. Written by `pai`. |

> **GPU distribution** is a positional pair: `--tensor-split` is a vector over the devices named by `--device`, so the two must be written together and in the same order. Two footguns make it worth reading carefully: a blank `--tensor-split` over 2+ GPUs means *split by free VRAM*, not evenly; and the **image encoder (mmproj/CLIP) is placed on its own**: it follows the first `--device` entry, and with no device pinned llama.cpp puts it on the first GPU backend it finds, where it holds VRAM but only works on image requests; the model profile's `mmproj-device` overrides both. The per-card guides carry the measured detail ([docs/README.md](docs/README.md)).

`config-build.psd1` keys:

| Section | Keys |
|---------|------|
| Paths | `DistRoot`, `LlamaCppDir`, `OpenSSLDir`, `HipPath`, `VsDevShell`, `WixExe` |
| Build | `GpuTargets`, `BuildType`, `CCompiler`, `CxxCompiler`, `Linker`, `BuildJobs` |

Runtime configs are created and edited with `pai` (`pai server`, `pai model-profile`, ...) and, on Windows and Linux, in the web UI. The framework's installer ships `pai`, `pai-manager` and `pai-bff` in its `bin\` (`llama-server.exe` is in llama.cpp's own install), with an optional Start Menu shortcut ("Private AI Framework") that opens the web UI (`pai.exe web`). On Windows and Linux the server and model profile files belong to the `private-ai-manager` service, and `pai` and the web UI change them through it. See [crates/README.md](crates/README.md).

## Phases

`xtask <phase>` below is short for `cargo run -p xtask -- <phase>`, run from the repo root; `cargo run -p xtask -- <phase> --help` lists each phase's options. `scripts\` holds only helpers: the prerequisites bootstrap and wrappers that run the same cargo commands.

| Command | Description |
|---------|-------------|
| `scripts\00-install-prerequisites.ps1` | Windows: idempotent toolchain bootstrapper, the one step that is not cargo (it installs what cargo needs). Installs missing winget packages (PowerShell 7+, OpenSSL, the .NET SDK, Node.js LTS) and upgrades present ones in a single UAC-elevated session, which also installs the newest stable ROCm/TheRock dist, CUDA Toolkit and Vulkan SDK into `<DistRoot>\<Name>\<Version>\windows`; installs or updates sccache from its latest GitHub release (sha256-verified, user scope); installs the WiX Toolset at its pinned version with its extensions (and reports a WiX EULA still to accept); fetches the llama.cpp clone and flags a rebuild when a newer release tag is available. Accepts `-DistRoot`. |
| `scripts/00-install-prerequisites.sh` | Linux and macOS: the system packages (apt, or Homebrew) and Rust, then `xtask prereq`. |
| `xtask prereq` | Linux and macOS: sccache and the newest stable GPU SDK dists, the llama.cpp release check. Accepts `--dist-root`, `--skip`. |
| `xtask configure` | Detects environment, verifies tools, writes the build config (`config-build.psd1` on Windows, `config-build.toml` elsewhere). Accepts `--llama-cpp-dir` and `--dist-root`. |
| `xtask build` | Builds **both** llama.cpp (CMake configure out-of-source into `build\<os>\llama.cpp-cmake\` + Ninja, checked out at the newest `vX.Y.Z` release tag: upstream also tags every merge to master `bNNNN`, and those nightlies are not candidates; `--revision <ref>`, llama.cpp only, builds a ref you name instead) **and** the web UI in `fe\` (`npm ci`, `npm run build`), then `pai`, `pai-manager` and `pai-bff` (`cargo build --release` into `cargo-target\` under the build root). `xtask build llama` and `xtask build framework` build one of them; `pai` is also copied beside `llama-server` for the build tree (and the macOS package). Auto-clones llama.cpp into `build\<os>\llama.cpp\`. Uses sccache when available. |
| `xtask package` | Windows: stages each product into `build\windows\staging\<product>\`, then runs WiX to produce `dist\llama.cpp-v<release>-<arch>.msi` and `dist\private-ai-framework-v<version>-<arch>.msi` and validates each (`--wix`, `--keep-staging`; `xtask package llama` or `framework` builds one). Linux: the `.deb` and `.rpm` of each component (`--deb`, `--rpm`), the framework's executables from `cargo-target/release/`; `xtask package llama` or `xtask package framework` packages one product and leaves the other's files in `dist/`; macOS: the `.pkg` of each component, the same `llama` or `framework` choice. |
| `xtask install` | Installs the newest package in `dist/` on this machine, on Linux and macOS the newest of each component or the files named (`--dry-run`). Windows: the newest llama.cpp MSI, then the newest framework MSI, or the files given (at most one of each, llama.cpp's first), each through `msiexec /qb` (progress bar and the UAC prompt, all features, the recorded install directory; a downgrade removes the installed version of that product first, llama.cpp's keeping the instance services; a first install of both has run in CI, the rest is type-checked only). Linux and macOS: the `.deb`, `.rpm` or `.pkg` through the package manager (`--force` installs while a program of the packages runs: on Linux a llama-server outside the framework's services, run from `/usr/bin` or holding a library of `/usr/lib/private-ai` (the services are stopped and started again by their packages, other programs are not checked); on macOS one from `/opt/llama.cpp` or `/opt/private-ai`, the engine's `.pkg` laid down first; the framework's MSI stops them itself). |
| `xtask test` | The full suite, the run on main after the merge and before installing: `cargo test --workspace` in the debug profile with the target under the build root, then `npm ci` and `npm test` in `fe\`, stopping at the first failure. On Windows it refuses without the generated `.cargo\config.toml`, naming `xtask configure`. |
| `crates\cli\` | `pai`, the command line (package `pai-cli`): reads and writes `server.ini` / `models.ini`, the instance and server profile pools, starts and stops llama-server, runs benchmarks, and opens the web UI (`pai web`). Documented in [crates\README.md](crates/README.md). |
| `crates\bff\`, `fe\` | `pai-bff`, an HTTP service, plain HTTP on `bff.ini`'s `[Bff] Bind` and `Port` (all interfaces, localhost, or interfaces by name; an earlier `Listen` ip:port is converted at the manager's start; the default and the first install's port are in [crates\README.md](crates/README.md#default-tcp-ports)) serving the web UI built from `fe\` (React + Vite, TypeScript), embedded in the binary. A service on Linux (`private-ai-bff.service`) and Windows (`private-ai-bff`), none on macOS. See [crates\bff\README.md](crates/bff/README.md). |

## Packaging

`xtask package` produces two Windows Installer packages: **llama.cpp's own MSI**, `dist\llama.cpp-v<release>-<arch>.msi` (e.g. `llama.cpp-v1.0.0-x64.msi`, versioned by the llama.cpp release), and **the framework's MSI**, `dist\private-ai-framework-v<version>-<arch>.msi` (e.g. `private-ai-framework-v2.99.1-x64.msi`), each with its own identity, upgraded on its own. Both have been built, installed, repaired and uninstalled silently in CI, with a minimal engine that has no GPU backend (run 43651545466); the GPU runtimes, the dialogs, a model run and an upgrade have not run on Windows ([installer\AGENTS.md](installer/AGENTS.md), which holds the test plan and what CI covers of it). Install llama.cpp's first: the framework's MSI refuses to install without llama.cpp at the release it was built against or newer.

llama.cpp's MSI:

- Installs llama.cpp to `C:\Program Files\llama.cpp\` by default, the directory choosable, and registers it in `HKLM\Software\llama.cpp`, where the framework finds `llama-server.exe`.
- Is self-contained for the GPU backends: the ROCm and CUDA runtime libraries the backends load (with rocBLAS's and hipBLASLt's kernels for the targeted GPU architectures) are copied out of the dists the build linked against, into `bin\` and `.kpack\`. The Vulkan loader, the Visual C++ runtime and LLVM's OpenMP runtime are bundled too. The target machine needs the GPU drivers; nothing is downloaded at install time.
- Creates `%ProgramData%\llama.cpp\` with `config\` (the instances' server and model profile files and the instance records, which users reach only through the manager), `logs\` (each instance's `llama-server@<id>.log`), `models\` and `state\` (the folders an instance uses when its server file sets no models folder or snapshot folder: one in a user's profile is not readable by the instances; `pai` leaves both unset at a save and scans and downloads into `models\`, which only an elevated user can write), and copies its defaults into `config\` only when missing (`server@default.ini` with the port and host, an empty `models.ini`, and the instance record `instances.ini` with the instance profile pool `instance-profiles.ini`, the pair copied only when `instances.ini` is missing).
- Removes release 2.4's `llama.cpp-framework` first, whose folder and registry key it takes over.
- Stops the running instances before a repair or upgrade replaces its files and starts them again afterwards.
- On a machine with a previous llama.cpp installation that is not an MSI, stops before changing anything and asks to uninstall that one first.
- Uninstalling it deletes the instances' services and keeps `%ProgramData%\llama.cpp\` unless the user ticks the box that offers to delete it; a silent uninstall and every upgrade keep it. A folder that another account owns or can change is kept even with the box ticked.

The framework's MSI:

- Installs `pai.exe`, `pai-manager.exe`, `pai-bff.exe` and `llama.ico` to `C:\Program Files\private-ai\bin\` by default, the directory choosable.
- Installs the `private-ai-manager` service (LocalSystem, started at boot), which runs each llama-server instance as its own service (`llama.cpp_<id>`, under the virtual account `NT SERVICE\llama.cpp_<id>`, started at boot only when its start type is automatic: `pai server boot on`) and serves `pai` and the web UI over the named pipe `\\.\pipe\private-ai-manager`: any interactive user, an Administrators member or a member of the local group `pai`, which this MSI creates empty, may start and stop the server, only a member of `pai` (or the local system account) may change its settings ([installer\AGENTS.md](installer/AGENTS.md)).
- Installs the `private-ai-bff` service (`pai-bff.exe service`, started at boot, under the virtual account `NT SERVICE\private-ai-bff`, restarted after a failure), which serves the web UI on the address its `bff.ini` names (`http://127.0.0.1:8590` on a machine that has none, 23601 on a first install: [the ports](crates/README.md#default-tcp-ports)); its `bff.ini` goes in `%ProgramData%\private-ai\config\`, which outlives an uninstall.
- Optionally adds `bin\` to the system PATH (on by default), so `pai` runs from any new terminal.
- Optionally creates a Start Menu shortcut ("Private AI Framework") that runs `pai.exe web`, opening the web UI (minimized), at the address the web service listens at.
- No install-time configuration page: all runtime configuration (server settings and per-model profiles) is done post-install with `pai` or in the web UI.
- Stops the framework's programs before it replaces or removes their files (gracefully first with `pai.exe control stop`, so the conversation snapshot is saved; an install being replaced that has no `pai.exe` is stopped through its `pai-config.exe`: [installer\AGENTS.md](installer/AGENTS.md)).
- Supports upgrades (removes the previous version first; refuses a downgrade). From release 2.4: install llama.cpp's MSI first (it removes 2.4), then this one, into `C:\Program Files\private-ai\` (a directory chosen in 2.4 is not carried over); `pai` moves the 2.4 user tree `%LOCALAPPDATA%\llama.cpp\` at its first start. On a machine with a previous installation that is not this MSI, it stops before changing anything and asks to uninstall that one first from Settings > Apps (answering No to its question keeps the user data).
- Is listed in Settings > Apps (and Programs and Features). Uninstalling from there removes the manager's, the web service's and the instances' services and preserves `%LOCALAPPDATA%\private-ai\` (settings, benchmark results, an earlier install's configs and logs) unless the user ticks the box that offers to delete it; a silent uninstall always preserves it.

A release comes out for every OS at once, built against one llama.cpp release, and carries the packages of each.

### When an install is refused over a data folder

On Windows the packages keep their machine data in `%ProgramData%\llama.cpp` and `%ProgramData%\private-ai`. An install, upgrade or repair stops when one of them, or one of the folders the packages keep directly inside (`config`, `models` and so on), is a link or belongs to an account other than SYSTEM or the Administrators, or when another account can change one of the two. An uninstall is never stopped. CI has not shown a refused install yet, so this section is written from the code.

**What you see.** Windows Installer reports only that the installation failed. The reason is in its log, on a line that begins with `Refused:` and names the folder. In a PowerShell opened as administrator, in the package's folder:

```powershell
msiexec /i <package>.msi /l*v install.log
Select-String -Path install.log -Pattern 'Refused:'    # once the installer has closed
```

After the install the `private-ai-manager` service makes the same check at each start, and does not start on a refused folder. The reason is in `%ProgramData%\private-ai\logs\private-ai-manager.log`, unless the refused folder is `private-ai` itself or one inside it: then no log has it, and Windows' service manager shows only exit code 1 (`sc.exe query private-ai-manager`).

**1. Look at the folder first**: who owns it, who can change it, what it holds, and whether it is or holds a link.

```powershell
$d = "$env:ProgramData\private-ai"    # or llama.cpp: the folder the log names
Get-Item -LiteralPath $d -Force | Format-List FullName, LinkType, Target
Get-Acl -LiteralPath $d | Format-List Owner, AccessToString
Get-ChildItem -LiteralPath $d -Force
Get-ChildItem -LiteralPath $d -Recurse -Force -Attributes ReparsePoint    # the links in it
```

**2. Rename it** (the safe choice, and the one to take when you do not know who made it or it holds a link). The installation makes a new folder; copy back afterwards only the files you recognise. If the framework or an instance is running, stop its services first, or the rename fails on the files in use.

```powershell
Rename-Item -LiteralPath $d -NewName "$(Split-Path $d -Leaf).old"
```

**Or hand it to the Administrators**, only when you trust all it holds and the last command of step 1 printed nothing:

```powershell
takeown /f $d /a
icacls $d /reset
icacls $d /inheritance:r /grant:r "*S-1-5-18:(OI)(CI)F" "*S-1-5-32-544:(OI)(CI)F"
takeown /f $d /a /r /skipsl /d Y
```

This makes the Administrators the owner of the folder and its contents, and leaves SYSTEM (`S-1-5-18`) and the Administrators (`S-1-5-32-544`) the only accounts with rights on the folder. A file or folder inside that has rights of its own keeps them: check it with `Get-Acl`. `/d` takes the letter of "yes" in Windows' own language. These commands follow Microsoft's pages for [takeown](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/takeown) and [icacls](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/icacls) (`/skipsl` is in `takeown /?` only); the change of owner has not been tried on a refused install.

**3. Install again.**

**Models on another disk.** A `models` folder that is a link is refused. Rename or remove the link, install, then name the folder instead, as a member of the group `pai`: `pai node set models-dir D:\models`.

## Licence

Copyright (c) 2026 Emiliano De Simoni. The Private AI Framework is distributed under the **GNU Affero General Public License, version 3 or later** ([LICENSE](LICENSE)): every crate of this repository (the five `pai-*` crates and `xtask`) declares `AGPL-3.0-or-later`, and the framework's packages carry that text. llama.cpp stays under its own MIT licence, and every bundled library (the ROCm, CUDA, Vulkan and OpenSSL runtimes, the web UI's fonts, icon set and React) keeps its own; each package ships every text beside the libraries it covers, with a `README.txt` naming which covers what ([docs/build-packaging.md](docs/build-packaging.md)). Releases published before the relicensing are MIT and stay MIT. Under AGPL section 13, whoever runs a modified `pai-bff` and makes it available to others over a network must offer those users its source.
