---
title: Building on macOS
type: reference
updated: 2026-12-23
---

# Building on macOS

The macOS build from prerequisites to package, kept in one place because it differs from the other
systems in every phase. What it shares with them is linked where it applies, and the phases are in
[Build pipeline](build-pipeline.md).

**The macOS build is Apple Silicon only, and only its minimal build has run.** It was written on
Linux and compile-checked for `aarch64-apple-darwin`; its one run is the CI workflow below, never a
user's Mac. `configure` refuses another architecture. The phases are in `xtask/src/macos/`, and
everything generated goes to `build/macos/`.

**CI.** `.github/workflows/installers-macos.yml` runs on GitHub's `macos-15` (arm64) runner, started
by hand only (`workflow_dispatch`). It ran green on its first run, 43645311957 (36 min, 2026-11-14,
as commit `2439e72` records, when the framework also shipped a GUI package. It covers the
prerequisites with `--skip vulkan`, `configure --minimal`,
`build`, `package` (exactly the three `.pkg` of a minimal build), `xtask install`,
`llama-server --version` and `pai --version` from `/opt` (`pai`'s against `Cargo.toml`), the `/usr/local/bin`
symlinks, the three `pkgutil` receipts, and a reinstall of the same version that must restore the
removed `/usr/local/bin/pai` link; the `.pkg` files are uploaded. It does not cover the Vulkan SDK,
MoltenVK or the `llama.cpp-vulkan` package, a model run, an upgrade from an older version or an
uninstall (the project documents none for a `.pkg`). The green run above predates the removal of the
GUI package, so the counts here are read from the workflow today, not from that run.

**Backends.** Metal is part of the system, and Vulkan runs through MoltenVK. No CUDA or ROCm exists
there. The CPU backend keeps `GGML_CPU_ALL_VARIANTS`, which upstream implements on Apple as
`apple_m1`, `apple_m2_m3` and `apple_m4`.

`xtask/cmake/macos.toml` follows upstream's own macOS release build:

| Option | Why |
| --- | --- |
| `GGML_CUDA=OFF`, `GGML_HIP=OFF` | Neither exists there |
| `GGML_METAL=ON` | Stated rather than inherited |
| `GGML_METAL_EMBED_LIBRARY=ON` | No `default.metallib` to find at run time |
| `CMAKE_OSX_ARCHITECTURES=arm64` | Apple Silicon only |
| `CMAKE_OSX_DEPLOYMENT_TARGET=13.3` | The oldest macOS the binaries run on, upstream's value |
| `LLAMA_BUILD_BORINGSSL=ON` | HTTPS through a static BoringSSL fetched at configure time: no OpenSSL dylib, no Homebrew path |

**Prerequisites.** `scripts/00-install-prerequisites.sh` does these in order:

1. Checks the Xcode Command Line Tools with `xcode-select -p`. Their installer is a GUI dialog, so
   it is reported and not run.
2. Installs the Homebrew packages `cmake ninja node` (`--skip brew`). Homebrew itself is checked,
   not installed.
3. Installs Rust as [on Linux](build-prerequisites.md#linux-prerequisites).
4. Runs `xtask prereq`: sccache (the `aarch64-apple-darwin` asset) and the Vulkan SDK.

**Dist layout.** The layout is `<root>/VulkanSDK/<Version>/macos`, with the root defaulting to
`~/dists`, [configurable as on the other systems](build-prerequisites.md#dist-layout-and-root).

- The newest version is LunarG's `sdk/latest/mac.txt`.
- The zip `vulkansdk-macos-<version>.zip` is checked against `files.json` (`mac` key) and unpacked
  with `ditto`. It needs 4 GiB free.
- Its installer app runs unattended:
  `--root <dir> --accept-licenses --default-answer --confirm-command install copy_only=1`.
  `copy_only=1` writes nothing to `/usr/local` and needs no sudo.
- `find_vulkan` (`xtask/src/macos/dists.rs`) requires the marker, `vulkan.h`, `glslc`,
  `libvulkan.1.dylib` and the MoltenVK manifest.

**Configure** writes `build/macos/config-build.toml`: Apple's `clang` and `clang++` by full path
(`xcrun --find`), the dist root, the clone, build type and jobs, and `minimal` for
`configure --minimal` ([the minimal build](build-compiling.md#the-minimal-build): Metal only, no
Vulkan, for CI).

**Build** uses the [shared checkout and patches](build-compiling.md#release-tag-and-patches) and
[options](build-compiling.md#cmake-options), Apple's clang and Ninja. The Vulkan SDK's include
directory, loader and `glslc` are
[pinned as on Linux](build-compiling.md#pinning-the-vulkan-sdk-and-the-cuda-toolkit). The build
tree's binaries find the SDK's loader through their build RPATH. A changed compiler path wipes the build directory, since a
new Xcode can move it.

**Package.** `xtask package` and `xtask install` have run only in the CI workflow above, on a
minimal build; the rest, the Vulkan package first, is read from the code (`xtask/src/macos/package.rs`,
`install.rs` and the pure `xtask/src/common/macos_pkg.rs`, whose tests run on Linux). As
[on Linux](build-packaging.md#packaging), the engine is packaged apart from the framework, each in its
own prefix: llama.cpp in `/opt/llama.cpp` with its Vulkan runtime, the framework in `/opt/private-ai`.
`pkgbuild` writes four `.pkg` files into `dist/`, split by path by `components.rs`:

| Package | File | Identifier | Version |
| --- | --- | --- | --- |
| The engine | `llama.cpp-v<release>-arm64.pkg` | `org.privateai.llama.cpp` | The llama.cpp release |
| Its Vulkan runtime | `llama.cpp-vulkan-v<sdk>-arm64.pkg` | `org.privateai.llama.cpp.vulkan` | The SDK's, or the framework's for an SDK outside the layout |
| `cli` (`pai`) | `private-ai-framework-cli-v<framework>-arm64.pkg` | `org.privateai.framework.cli` | The framework's |
| `core` | `private-ai-framework-core-v<framework>-arm64.pkg` | `org.privateai.framework.core` | The framework's |

For example `llama.cpp-v1.0.0-arm64.pkg` and `private-ai-framework-cli-v2.99.1-arm64.pkg` (the
`macos_pkg` tests). The engine's file has no `+pai<N>`: no system package shares its name. macOS has no
manager and no web service, so no `bff` package, and `core` holds only `cli.toml`. A minimal build
packages three: no `llama.cpp-vulkan`, and the engine is `llama.cpp-v<release>-minimal-arm64.pkg`.

`xtask package llama` or `framework` builds one product's packages and leaves the other's files in
`dist/`, as `xtask build llama` and `build framework` build one. The engine needs `llama-server` in the
build's `bin/`; the framework needs `pai` there (`xtask build framework` copies it)
and refuses a built `pai` whose version differs from the root `Cargo.toml`'s. For either product
it refuses, as on Windows, a llama.cpp clone not on a `vX.Y.Z` release tag (Linux also accepts an
exact `bNNNN` HEAD, at the newest release reachable from it).

| Path | Package | Holds |
| --- | --- | --- |
| `/opt/llama.cpp/bin/` | The engine | llama.cpp's executables, libraries and backends, without `test-*` |
| `/opt/llama.cpp/lib/` | Vulkan | The Vulkan loader and MoltenVK (`libMoltenVK.dylib`) |
| `/opt/llama.cpp/share/architectures.txt` | The engine | The architectures llama.cpp knows, one per line (written by `xtask package llama.cpp`; see [Packaging](build-packaging.md#the-deb-and-rpm-linux)) |
| `/opt/llama.cpp/share/licenses/llama/`, `vulkan/` | Each its own | The licence texts, with the MoltenVK and Vulkan loader ones in `vulkan/`; see [Packaging](build-packaging.md#packaging) |
| `/usr/local/share/vulkan/icd.d/llama.cpp-MoltenVK_icd.json` | Vulkan | The driver manifest, with an absolute `library_path` to `/opt/llama.cpp/lib/libMoltenVK.dylib` |
| `/opt/private-ai/bin/` | `cli` | `pai`, the framework's only executable |
| `/opt/private-ai/share/benchmarks/` | `cli` | The benchmark method |
| `/opt/private-ai/share/strings/` | `core` | `cli.toml`, the text `pai` prints (so `pai` needs `core`) |
| `/opt/private-ai/share/licenses/<suffix>/` | Each its own | The licence texts |
| `/usr/local/bin/` | Each its own executables' | A symlink per executable, into its own prefix |

- `pai` looks for llama-server beside itself and in the build trees (under
  `build/macos/`, `paths::build_os_dir`) first, then in `/opt/llama.cpp/bin/` when that holds
  `llama-server` (`paths::engine_install_dir`, pinned on Linux over a temporary root).
- The manifest goes to `icd.d` because the loader does not look next to itself. A system-wide Vulkan
  SDK install adds its own MoltenVK manifest there too.
- The bundled libraries are the `otool -L` closure of the staged files restricted to the SDK, copied
  into the engine's `lib/`. Any other non-system dependency, such as a Homebrew dylib, fails the
  phase, and so does an SDK dependency of a framework file.
- Every staged Mach-O loses its build rpaths and gets `@loader_path`, plus `@loader_path/../lib` in
  the engine's `bin/`.
- Each then gets an ad hoc signature (`codesign --sign -`), because arm64 runs no unsigned or
  modified-and-unsigned code.
- The packages are unsigned and not notarized, so Gatekeeper blocks them when downloaded through a
  browser.

**A `.pkg` has no dependency mechanism, so nothing ties the four together.** `xtask install` takes the
newest of each in `dist/` with `installer`, or only the files given; it takes no product. It lays the
engine's down first, then the framework's. It refuses while a program runs from `/opt/llama.cpp/bin/`
or `/opt/private-ai/bin/` (`--force` goes ahead), and checks `/opt/private-ai/bin/pai --version`
against the `cli` package's version when a `cli` package is among the files. Without the Vulkan package ggml skips that backend and Metal runs.

**A release 2.4 install is not removed by these packages** (decided by the user on 2026-12-23): remove
it by hand, **before** installing the new ones, since the new engine uses the same `/opt/llama.cpp`.
These steps were read from 2.4's packaging code (tag `2.4.0`) and **never run on a Mac**.

1. Stop whatever runs from the old install; `pgrep -fl llama` lists the candidates.
2. `pkgutil --pkgs | grep badbat75` lists 2.4's receipts: `io.github.badbat75.llama-cpp-framework.`
   followed by `config`, `llama` and, when built with Vulkan, `vulkan`.
3. Remove its files, then its receipts (`--forget` removes no file):

   ```sh
   sudo rm -rf /opt/llama.cpp
   sudo find /usr/local/bin -type l -lname '/opt/llama.cpp/*' -delete
   sudo rm -f /usr/local/share/vulkan/icd.d/llama-cpp-framework-MoltenVK_icd.json
   for p in config llama vulkan; do sudo pkgutil --forget io.github.badbat75.llama-cpp-framework.$p; done
   ```

   Without the `vulkan` receipt, its `--forget` has nothing to forget.
4. Install the new packages.

If the new packages are already installed, these steps delete the new engine and its links too: run
them, then install again. Leave the user's `~/.config/llama.cpp` and `~/.local/share/llama.cpp` in
place: `pai` moves its files from them at its first start
([Migration from 2.4](../crates/README.md#migration-from-24)).

**`pai`** builds with its existing non-Linux, non-Windows fallbacks: it runs llama-server itself
(`Backend::Direct`), and the pieces with no macOS implementation (the start-at-login entry, the
manager's GPU probe) are not ported. Its paths follow the Linux ones (`~/.local/share/private-ai`,
`~/.config/private-ai`) per `paths.rs`, and so does the move of release 2.4's trees at its start.
