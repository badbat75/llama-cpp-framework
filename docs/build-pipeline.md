---
title: Build pipeline
type: reference
updated: 2026-12-25
---

# Build pipeline

The pipeline turns a llama.cpp release into an installable package with the CUDA, Vulkan and ROCm
backends, and the framework: the command line `pai`, the manager and the web service `pai-bff` with
its UI. It runs on Windows (two MSIs: the
framework's, and llama.cpp's own with its GPU runtimes, which the framework's requires) and
Linux (eight `.deb` and eight `.rpm` packages: the framework's command line, web service, core and
gateway, at the framework's version, and the engine `llama.cpp` with one package per GPU runtime, at their
own versions). Linux and Windows also build and package Strata, the second engine, as a product of its own, `strata`
([on Linux](build-packaging.md#the-strata-packages-linux), [on Windows](build-packaging.md#stratas-msi-windows), never yet installed on a machine). It also runs on macOS (Apple Silicon, four `.pkg`: llama.cpp and its Vulkan runtime, the framework's
two), where only the minimal Metal build has run, in CI.

**In short.** Run the bootstrap script once, which also runs `xtask prereq` on Linux and macOS. Then
run `xtask configure`, `build`, `package` and `install` in that order; on main, `xtask test` runs the
full suite before installing. `xtask <phase>` is short for
`cargo run -p xtask -- <phase>`. The GPU SDKs come from the dist layout, in their newest stable
version, and everything generated stays under the build root, `<root>`: the repo's `build/<os>`, or
the dir `xtask configure --build-dir` recorded ([the build dir](build-compiling.md#configure-phase)).
Before changing the build, read this page and the [topic page](#topics) of what you change.
[Footguns](#footguns) lists what breaks. The MSIs themselves are in
[installer\AGENTS.md](../installer/AGENTS.md); both build, install, repair and uninstall silently in
CI, with a minimal engine and no GPU backend.

![The bootstrap script, then the xtask phases prereq, configure, build, package and install, with what each writes](assets/diagrams/build-pipeline.svg)

## Topics

| Page | What it answers |
| --- | --- |
| [Build prerequisites](build-prerequisites.md) | Where do the GPU SDKs live, which one is taken, and what do the bootstrap scripts install? |
| [Compiling](build-compiling.md) | What do `configure` and `build` do and why: release tag, patches, CMake options, sccache, LTO, lld, HIP targets, build parallelism, the web UI, the Windows and Linux specifics, the source map |
| [Packaging and install](build-packaging.md) | What goes in the two MSIs and in each `.deb` and `.rpm`, how do the packages depend on each other, and how does `xtask install` lay them down? |
| [Building on macOS](build-macos.md) | The whole macOS story, every phase |

## Phases

| Step | What it does | What it writes |
| --- | --- | --- |
| Bootstrap script | Installs Rust and the system packages. On Windows, also the GPU dists, LLVM's OpenMP runtime, sccache and WiX. | System packages; Windows dists under the dist root |
| `xtask prereq` | Linux, macOS: installs sccache and the newest GPU dists. On Windows it refuses: the script does this. | Dists under the dist root |
| `xtask configure` | Detects paths and tools, derives the GPU targets, records the dist root and the build dir. | `build/<os>/config-build.*`; on Windows also `.cargo/config.toml` |
| `xtask build` | Checks out the newest llama.cpp release (`--revision <ref>` builds a ref you name instead, [Compiling](build-compiling.md#release-tag-and-patches)), applies the patches, builds llama.cpp, then the web UI in `fe/` with npm, then `pai`, `pai-manager` and `pai-bff`. With `strata --backend hip\|cuda` (Linux, Windows) it builds Strata alone: the newest Strata release, the engine and the Terminal, on Linux also its own llama.cpp clone at the commit Strata pins. | `<root>/llama.cpp-cmake/`, `<root>/cargo-target/`, `fe/dist/`; for Strata `<root>/strata/` |
| `xtask package` | Stages the binaries and GPU runtimes, then builds the packages. From the last Strata builds, `strata --backend hip\|cuda` makes that backend's two packages on Linux (`strata`, `strata-<backend>`), and `strata` one MSI of both backends on Windows. | `dist/` |
| `xtask test` | The full suite, on main before installing: `cargo test --workspace` in the debug profile with the target under the build root, then `npm ci` and `npm test` in `fe/`, stopping at the first failure. On Windows it refuses without the generated `.cargo/config.toml`, naming `xtask configure`. | `<root>/cargo-target/`, `fe/node_modules/` |
| `xtask install` | Installs the newest package in `dist/`, on Linux and macOS the newest of each (on macOS the engine's first), on Windows llama.cpp's MSI, the framework's, then Strata's: first install, upgrade, reinstall or downgrade. `install strata --backend hip\|cuda` installs Strata's two packages on Linux, and only those; on Windows `install strata` installs its one MSI, and `--backend` picks a one-backend MSI. | The machine |

| Phase | Options |
| --- | --- |
| `prereq` | `--dist-root <path>`, `--skip <steps>` |
| `configure` | `--dist-root <path>`, `--llama-cpp-dir <path>` (default `llama.cpp` under the build root), `--build-dir <path>` (Linux, Windows: records the dir the whole build lives in, default `build/<os>`; macOS refuses it, [the build dir](build-compiling.md#configure-phase)); Windows and macOS `--minimal`, a build without the GPU SDKs for CI, never a release ([the minimal build](build-compiling.md#the-minimal-build)) |
| `build` | `llama.cpp` (alias `llama`: llama.cpp), `pai` (alias `framework`: the web UI and the four cargo binaries) or `strata` (Linux, Windows) for one product (default: `llama.cpp` and `pai`, in that order); `--backend hip\|cuda`, required with `strata` and refused without it; `--revision <ref>`, llama.cpp only: build the ref it names (a tag, branch, commit, a `bNNNN` nightly) instead of the newest release, refused with the other two products |
| `package` | `--keep-staging`; `llama.cpp`, `pai` or `strata` (Linux: with `--backend`; Windows: without it, or with it for an MSI of one backend) for one product's packages (default: `llama.cpp` and `pai`; the other product's files in `dist/` are left as they are); Linux `--deb`, `--rpm`; Windows `--wix <wix.exe>` |
| `install` | `--dry-run`, a package file (Linux and macOS: any number, and only those install; Windows: at most one of each product, llama.cpp's first), or a bare product name (`llama.cpp`, `pai`, `strata`: that product's newest packages); Linux `--deb`, `--rpm`; Linux and macOS `--force`; `--backend hip\|cuda` with `strata` (Linux) |
| `test` | None |

**After a change, re-run the phases below.** The bootstrap report names the same steps.

| What changed | Run |
| --- | --- |
| The ROCm dist or the dist root | `configure`, `build` (a full rebuild, since the compiler path moves), `package` |
| The CUDA Toolkit, NCCL or the Vulkan SDK | `build`, `package`: the build finds the newest on every run |
| The pin of LLVM's OpenMP runtime (Windows) | The bootstrap script, then `build llama.cpp` (a full rebuild, [OpenMP](build-compiling.md#windows)), `package llama.cpp` |
| A newer llama.cpp release | `build`, `package` |
| The framework only (`crates/`, `fe/`), on Linux and Windows | `build pai`, `package pai` (the aliases `framework` and `llama` still work) |
| llama.cpp's patches or CMake options only, on Linux and Windows | `build llama.cpp`, `package llama.cpp` |
| Strata's tag, engine or Terminal (Linux) | `build strata --backend <b>`, `package strata --backend <b>`, then `install strata --backend <b>` |
| Strata's tag, engine or Terminal (Windows) | `build strata --backend hip`, `build strata --backend cuda`, `package strata` |
| The `[strata]` knobs (Windows: the `Strata*` keys) | `build strata --backend <b>` (a configure keeps the hand edits) |
| Tools or their paths | `configure` |

## Running the phases

**Windows.** Start in any PowerShell, since the script runs under Windows PowerShell 5.1. Open a new
terminal after it, because it changes the machine environment.

```powershell
.\scripts\00-install-prerequisites.ps1    # -DistRoot <path> for another root
cargo run -p xtask -- configure           # --dist-root <path> only if the script's root is not recorded
cargo run -p xtask -- build
cargo run -p xtask -- package
cargo run -p xtask -- test      # the full suite, on main before installing
cargo run -p xtask -- install
```

**Linux and macOS.** The script installs the system packages and Rust, then runs `xtask prereq`
itself.

```sh
scripts/00-install-prerequisites.sh       # --dist-root <path>, --skip <steps>
cargo run -p xtask -- configure
cargo run -p xtask -- build
cargo run -p xtask -- package
cargo run -p xtask -- test      # the full suite, on main before installing
cargo run -p xtask -- install
```

**The wrappers are optional.** `scripts/01-configure`, `02-build`, `03-package` and `04-install`
exist as `.ps1` (PowerShell 7) and `.sh`. They only run the cargo phase with `CARGO_TARGET_DIR` set
to `build/<os>/cargo-target`, which is where they compile xtask itself: the build phase sets its own,
under the build root. They do not change directory, so relative arguments keep working.

A bare `cargo run -p xtask` builds xtask into `target/` at the repo root, or wherever an exported
`CARGO_TARGET_DIR` points. The framework's binaries always go to `cargo-target/` under the build
root.

## How the operating systems differ

| | Windows | Linux | macOS |
| --- | --- | --- | --- |
| Status | The two MSIs build, install, repair and uninstall in CI, minimal build only; the full build installed on one real machine, what ran there in `installer\TEST-PLAN.md` | Working; the script's packages are Debian and Ubuntu | Apple Silicon only; the minimal Metal build runs in CI, nothing else has run |
| Backends | CUDA, Vulkan, HIP | The same, with RCCL and NCCL | Metal, Vulkan through MoltenVK |
| Compiler | ROCm dist's clang | ROCm dist's clang, else system clang, else GCC | Apple's clang |
| Linker | `lld-link` | `ld.lld` | Toolchain default |
| HIP sources | Compiled as CXX | CMake's HIP language | No HIP |
| HTTPS | OpenSSL from winget, DLLs bundled | Distro OpenSSL | Static BoringSSL |
| Config file | `config-build.psd1` | `config-build.toml` | `config-build.toml` |
| `.cargo/config.toml` | Generated | Not written | Not written |
| Default dist root | `E:\` | `/mnt/data` | `~/dists` |
| Dists | `TheRock`, `CUDA`, `VulkanSDK`, `LLVM-OpenMP` (pinned) | `TheRock`, `CUDA`, `VulkanSDK`, `NCCL` | `VulkanSDK` |
| Machine environment | `HIP_PATH` and PATH of the active ROCm dist | None | None |
| sccache binary | `%LOCALAPPDATA%\Programs\sccache\sccache.exe` | `~/.local/bin/sccache` | `~/.local/bin/sccache` |
| Packages | Two MSIs | Eight `.deb`, eight `.rpm` (Strata's two per backend beside them) | Four `.pkg` (the minimal build's three run in CI) |
| Installs to | `Program Files\private-ai` and `Program Files\llama.cpp` (each choosable) | `/usr` (`/usr/bin`, `/usr/lib/private-ai`, `/usr/libexec/private-ai`, `/usr/share/private-ai`) | `/opt/llama.cpp` and `/opt/private-ai`, links in `/usr/local/bin` |

## Where things land

**Everything an OS generates stays under the build root `<root>`, apart from the web UI's files in
`fe/`:** the repo's `build/<os>/` when nothing is recorded, else the dir
[`configure --build-dir`](build-compiling.md#configure-phase) named. `build/` is gitignored, and a
root outside the repo is outside git. A clone shared between systems would mix line endings, patch
state and the UI's platform-specific `node_modules`. `rm -rf` of the build root removes the cache and
the release build too.

| Path | What it holds |
| --- | --- |
| `build/<os>/config-build.psd1` or `.toml` | The machine-derived half of the build, written by `xtask configure`; stays in the repo's `build/<os>`, and is what names `<root>` |
| `<root>/llama.cpp/` | The llama.cpp clone, detached on a release tag (or on the `--revision` ref) |
| `<root>/llama.cpp-cmake/` | The CMake build directory; the binaries are in `bin/` |
| `<root>/strata/source/`, `<root>/strata/llama.cpp/` | Strata's clone (Linux, Windows; at its newest release tag) and the llama.cpp clone at the commit Strata pins (Linux only) |
| `<root>/strata/<backend>/` | Strata's build of one backend (Linux, Windows): `engine/`, `terminal/`, the logs and `build-info.sh`, which the package phase reads; on Linux also `kpack/` (hip) |
| `<root>/cargo-target/` | The cargo output of `pai`, `pai-manager` and `pai-bff`, and the target dir of `xtask test` |
| `<root>/.sccache/` | The compiler cache |
| `<root>/staging/` | The package tree (on Windows one per product, `llama/` and `framework/`); deleted after packaging unless `--keep-staging` |
| `<root>/package/` | Linux, macOS: one tree per package, and on Linux the control files, specs and rpmbuild tree; transient |
| `<root>/staging/<product>.wix-obj/`, `<product>.license.rtf` | WiX intermediates, deleted after packaging; the licence page each MSI shows |
| `<root>/msi-install-<product>.log`, `msi-uninstall-<product>.log` | The logs of `xtask install` (`llama.cpp`, `private-ai-framework`) |
| `dist/` | The finished packages (gitignored) |
| `fe/node_modules/`, `fe/dist/` | The web UI's npm packages and its build, which `pai-bff` embeds: not per OS, since every `xtask build` remakes both (`npm ci`, `npm run build`); gitignored |
| `.cargo/config.toml` | Windows only: generated and gitignored, at the repo root because cargo discovers it by walking up from the current directory; it names no target dir |
| `target/` | The output of a bare `cargo build` / `cargo test` outside xtask, at the workspace root, unless its own `CARGO_TARGET_DIR` points elsewhere |

On Windows, `$buildRoot` in `scripts\common.ps1` names `build\windows`.

**Linux and macOS read only `config-build.toml`.** A `config-build.sh` beside it is ignored.

## Footguns

| Do not | Because |
| --- | --- |
| Set `LLVM_PATH` or the other HIP compile vars machine-wide (Windows) | The driver's HIP runtime breaks: devices report 0 MiB, llama-server dies with 0xC0000005. [Windows](build-compiling.md#windows) |
| Reconfigure or run ninja in a build directory while it builds | `build.ninja` and the cache end up disagreeing until the next configure. [Build parallelism](build-compiling.md#build-parallelism) |
| Delete a line from `xtask/cmake/` to restore a default | CACHE entries keep their value. Set it explicitly or wipe the directory. [CMake options](build-compiling.md#cmake-options) |
| Pass a global `-march` | It leaks AVX2 code into the fallback CPU variants, which ggml still picks on pre-AVX2 CPUs. [LTO and `-march`](build-compiling.md#lto-and--march) |
| Pass a global `CMAKE_INTERPROCEDURAL_OPTIMIZATION` | It reaches the CUDA target. [LTO and `-march`](build-compiling.md#lto-and--march) |
| Wrap nvcc in sccache on an sccache older than 0.20.0, or drop `90-virtual` to allow it | Every `.cu` fails, or the shipped `ggml-cuda.dll` covers less. [sccache](build-compiling.md#sccache) |
| Set `CMAKE_*_LINKER_FLAGS` on Windows | They reach the CUDA link and outlive the experiment in the cache. [lld](build-compiling.md#lld) |
| Use `CMAKE_LINKER_TYPE=LLD` on Linux | The configure dies in the HIP compiler check. [lld](build-compiling.md#lld) |
| Link Linux clang objects without lld | llama.cpp drops LTO silently. [lld](build-compiling.md#lld) |
| Prune the iGPU targets | A visible iGPU breaks the dGPU: "device kernel image is invalid". [HIP targets](build-compiling.md#hip-targets) |
| Delete `bin\rocblas` from a ROCm dist | The first matmul dies with `Could not initialize Tensile host`. [ROCm kernel stores](build-compiling.md#rocm-kernel-stores) |
| Leave two ROCm directories on PATH (Windows) | `amdhip64_*.dll` gets an ambiguous load order. [Windows prerequisites](build-prerequisites.md#windows-prerequisites) |
| Move or delete a dist a Linux build tree linked | The backend that used it stops loading. [Linux](build-compiling.md#linux) |
| Export `HIP_PATH` or `ROCM_PATH` before `xtask configure` on Linux | A usable one wins over the layout. [Dist layout and root](build-prerequisites.md#dist-layout-and-root) |
| Run bare `cargo` on Linux with the Windows `.cargo/config.toml` present | Its jobs and test threads cap the Linux build too; its linker settings are scoped to the msvc target. [Build parallelism](build-compiling.md#build-parallelism) |
| Share a clone or build directory between systems | Line endings, patch state and `node_modules` mix. [Where things land](#where-things-land) |
| Test a tree-built `llama-server` on Linux while the `llama.cpp` package is installed | It loads the installed backends from `GGML_BACKEND_DIR`, `/usr/lib/private-ai`, before its own. [The `.deb` and `.rpm`](build-packaging.md#the-deb-and-rpm-linux) |
| Upgrade the Linux packages under a llama-server started by hand | It would load new kernels with old libraries; `xtask install` refuses (the services' instances are stopped and started again by `llama.cpp`'s scripts). [Install](build-packaging.md#install) |
| Leave out the runtime package of a GPU the machine has | llama-server skips that backend at start, with only a log line. [The `.deb` and `.rpm`](build-packaging.md#the-deb-and-rpm-linux) |
| Copy all of `OpenSSLDir\bin` into the package | Most of it is providers that must not ship. [The MSIs](build-packaging.md#the-msis-windows) |
| Switch an MSI to external cabinets | Each installer is one file, under GitHub's 2 GiB limit. [installer\AGENTS.md](../installer/AGENTS.md) |
