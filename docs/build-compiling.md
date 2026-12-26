---
title: Compiling llama.cpp and the framework
type: reference
updated: 2026-12-25
---

# Compiling llama.cpp and the framework

What `xtask configure` and `xtask build` do and why: the recorded config, the release tag and the
patches, the CMake line, the compiler cache, LTO and the linker, the GPU targets, the job count, and
the generated architecture tables, the web UI `pai-bff` embeds, and what is specific to Windows and Linux. The [source map](#source-map) closes the page. The phases and
what breaks are in [Build pipeline](build-pipeline.md); macOS has
[its own page](build-macos.md) for what differs there.

## Configure phase

**`xtask configure` records what the build needs from this machine and fails if a required tool is
missing.** The config is still written, so you can fix the gaps one at a time.

| Recorded | Windows | Linux | macOS |
| --- | --- | --- | --- |
| Dist root | `DistRoot` | `dist_root` | `dist_root` |
| Build dir | `BuildDir` | `build_dir` | n/a |
| Clone | `LlamaCppDir` | `llama_cpp_dir` | `llama_cpp_dir` |
| ROCm dist | `HipPath` | `hip_path` | n/a |
| GPU targets | `GpuTargets` | `gpu_targets` | n/a |
| Compiler | `CCompiler`, `CxxCompiler` | `c_compiler`, `cxx_compiler` | `c_compiler`, `cxx_compiler` |
| Linker | `Linker` | `linker_type` | n/a |
| nvcc host compiler | n/a | `cuda_host_compiler` | n/a |
| Jobs and build type | `BuildJobs`, `BuildType` (Release) | `build_jobs`, `build_type` | `build_jobs`, `build_type` |
| Minimal build | `Minimal` (`1` or `0`) | n/a | `minimal` |
| Strata part | `StrataGpuTargets`, `StrataCudaVariant`, `StrataCudaArchs`, `StrataBuildJobs`, `StrataOffloadJobs`, `StrataCmakeExtra` | `[strata]` table, [below](#strata-engine-build) | n/a |
| Windows only | `OpenSSLDir`, `VsDevShell`, `WixExe` | n/a | n/a |

**The CUDA Toolkit, NCCL and the Vulkan SDK are shown, not recorded.** The build finds the newest of
each on every run. Hand edits to the config survive until the next configure.

**`xtask configure --build-dir <path>` moves the whole build out of `build/<os>`**, for a checkout on a
disk too slow for it. The order is the flag, then what the config recorded, then blank, and blank is
the repo's `build/<os>`; a relative path counts from the repo root. Blank is recorded blank, never the
resolved default, so the record keeps naming `build/<os>` after the checkout moves. The clone, its
CMake tree, the sccache dir, the cargo target dir and the staging follow the root; the config file
stays in `build/<os>`, since it is what names the root, and `dist/` stays in the repo. macOS refuses
the flag: its build stays in `build/macos`. The paths are in
[Where things land](build-pipeline.md#where-things-land).

**The compiler is stored by full path.** On Windows, the dist's `lib\llvm\bin\clang.exe` comes
before PATH, because PATH may name another dist. A bare `clang` fails at cmake time in consoles
whose PATH predates the machine-environment change. On Linux it is the dist's `clang` and `clang++`,
then a system clang, then GCC.

**Required tools.**

- Windows: `cmake`, `ninja`, `clang`, `git`, `node`, `npm`, `VsDevShell` and OpenSSL. Tools are
  detected in the VS environment, and fall back to `HipPath\bin` and `HipPath\lib\llvm\bin`.
- Linux: `git`, `cmake`, `ninja`, `g++`, `node`, `npm` and `cargo`.
- macOS: Apple's `clang`, `git`, `cmake`, `ninja`, `node`, `npm` and `cargo`.
- `node` and `npm` are required because `xtask build framework` builds the
  [web UI](#the-web-ui-and-pai-bff) and generates a missing `resources/llama.ico` with them.

**WiX is checked but never a gap.** `WixExe` is `wix.exe` on PATH, else
`%USERPROFILE%\.dotnet\tools`. A missing or off-pin version is a warning, because only
`xtask package` needs it.

### The minimal build

**`xtask configure --minimal` records a build without the GPU backends that need an SDK, for CI
only.** It is meant for GitHub's runners, which have no ROCm, CUDA or Vulkan SDK (`.github/workflows/installers-windows.yml`, `installers-macos.yml`).
Read from the code and its tests (`xtask/src/main.rs`, `cmake_options.rs`, `msi.rs`, `macos_pkg.rs`);
both branches have run in CI, green: Windows last in run 43654217880, macOS in run 43645311957.

- `xtask build` adds `xtask/cmake/minimal.toml` over the OS options: `GGML_CUDA`, `GGML_HIP` and
  `GGML_VULKAN` off, every other option as in the full build. Windows is left with the CPU backends,
  macOS with Metal. Windows also skips the check for ROCm clang 24 or newer.
- `xtask package` names the engine's file `llama.cpp-v<release>-minimal-<arch>.msi` or `.pkg`, which
  no release upload command matches, and on macOS builds no `llama.cpp-vulkan` package. The framework's
  packages are the same build either way and keep their names. `xtask install` takes the minimal
  engine file like any other.
- Linux refuses `--minimal`: its GPU runtimes are separate packages already.
- The flag stays in the config until the next `configure` without it.

## Release tag and patches

**By default `xtask build` checks out the newest llama.cpp release tag, never master and never a
nightly; `--revision <ref>` builds a ref you name instead.** Upstream tags every master merge with a
lightweight `bNNNN` and each release also with an annotated `vX.Y.Z`. Nightlies are ignored even when
newer, on that default path.

- `git describe --abbrev=0` would return the nearest nightly, so xtask lists the `v[0-9]*` tags
  merged into `origin/master` and takes the highest by version.
- Only exact `vX.Y.Z` names count, so a `-rc` is not mistaken for a release.
- Comparison is numeric, so v0.10.0 outranks v0.2.0.
- No reachable release tag is a hard failure.
- A missing clone is cloned first.

**`--revision <ref>` is llama.cpp only** (refused with strata, which keeps its own pin, and with the
framework): the checkout resolves the ref with `git rev-parse <ref>^{commit}` and detaches onto it,
so a tag, a branch, a commit or a `bNNNN` nightly all work; fetch, the patches and the re-run
behaviour are the default path's. On Linux the engine package built from a `bNNNN` HEAD carries the
ref after the pai counter, `1:<ver>+pai<N>+<ref>` (e.g. `1:1.2.0+pai4+b13550`; the `.rpm` writes it
into its Release), at the newest release reachable from the tag as its base:
[packaging](build-packaging.md) states the version rule in full. A release packages a release tag unless
the user decides otherwise: 2.99.9's Linux engine is `b13550`, because v1.2.0 has no `nemochonk`.

**Patches are provisional.** `patches/llama.cpp/*.patch` apply onto the fresh release tag. A ref that is not a release tag (`--revision`) also takes `patches/llama.cpp/next/*.patch`,
a file there replacing the base one of the same name, all in name order. Carried: `0001` (FastMTP sidecars on `qwen35`), `0005` and `0006` (draft
reallocations after an image on `qwen35` and `qwen4exp`), `0007` (an OAuth token for Hugging Face's listing),
`0008` (the HIP staged upload's small rows) and, in `next/`, a refreshed `0006` and `0009` (graph reallocations on `nemochonk`).

- They are reverted before a checkout that moves HEAD, when one applies in neither direction, or when
  one that left the set is still applied, because a tag bump touching a patched file would abort the checkout.
- A re-run on the same tag rewrites nothing, so nothing recompiles.
- What the reverts leave behind, such as an older patch revision or a hand edit, is stashed in the
  clone and never discarded.
- The revert and the apply both probe with `git apply --check`, so a re-run is a no-op.
- A patch that applies in neither direction fails the build instead of being skipped.
- When upstream lands the same support, the patch stops applying and is deleted, not rebased. The
  provenance and the proving log line are in `patches/llama.cpp/README.md`.

**The speed texts are checked.** After the patches, `xtask build llama.cpp` stops, naming the text, when
the clone's `tools/server` sources no longer hold one that the observer reads speeds from
(`LLAMA_SPEED_TEXTS`, `crates/core/src/speeds.rs`).

**The chat UI must end up in the binary.** `xtask build` refuses to finish without
`ui/apps/chat/dist/index.html` under the build directory, or a `dist` in the source tree: v1.1.0
moved the chat UI from `tools/ui/` to `ui/apps/chat/`. It reports which path produced the UI, and the
download path leaves a `.ui-stamp`. See `LLAMA_BUILD_UI` below for why this guard exists.

## CMake options

**The configure line has two halves.** `xtask/cmake/` says what is built and is machine-independent.
Each `build_llama.rs` adds what depends on this machine, and owns the `-U` unsets.

| File | Applies to | Today |
| --- | --- | --- |
| `xtask/cmake/common.toml` | Every OS: the generator (`Ninja`) and the defines | Checked in |
| `xtask/cmake/<os>.toml` | One OS: its defines follow the common ones and replace an entry of the same name | `linux.toml`, `windows.toml`, `macos.toml` |
| `xtask/cmake/minimal.toml` | The [minimal build](#the-minimal-build) only: applied last, replacing by name | The three SDK backends off |

An entry is one `NAME[:TYPE]=VALUE` string. An invalid one or an unknown key fails before cmake
runs, so a typo fails as a typo. `cmake_options` in `xtask/src/common/cmake_options.rs` reads them,
and each entry's full reason sits beside it in the file. `linux.toml` holds one entry,
`GGML_BACKEND_DIR=/usr/lib/private-ai`, where the Linux packages put the ggml backends
([The `.deb` and `.rpm`](build-packaging.md#the-deb-and-rpm-linux)).

| Option | Why |
| --- | --- |
| `GGML_NATIVE=OFF` | The binaries ship to other machines; ISA-specific code is in the CPU variants |
| `GGML_BACKEND_DL=ON` | Backends load separately, so a machine missing a vendor's runtime skips that backend and still starts |
| `GGML_CPU_ALL_VARIANTS=ON` | One ggml-cpu library per ISA level, chosen at run time by ggml's feature score |
| `GGML_CUDA`, `GGML_VULKAN`, `GGML_HIP` `=ON` | The three GPU backends |
| `GGML_CUDA_FA_QUANTS=q4_0-q4_0,q8_0-q8_0,q5_0-q5_0,q5_1-q5_1,bf16-bf16,f8_e4m3-f8_e4m3` | Adds the q5 pairs to the native FlashAttention kernels; upstream's set carries f8_e4m3, see below |
| `GGML_LTO=ON` | See [LTO and `-march`](#lto-and--march) |
| `LLAMA_BUILD_IS_DEV=OFF` | The default checkout is a release tag, so a `-dev` suffix in `--version` would be false; `--revision` may check out a nightly, the flag stays OFF |
| `LLAMA_BUILD_UI=ON` | Builds the UI from the same tag as the server, see below |
| `LLAMA_USE_PREBUILT_UI=ON` | If the npm build fails, fetches the prebuilt UI of this build number. `OFF` makes the guard fail the build |
| `CMAKE_C_FLAGS=-w -Wno-error=incompatible-pointer-types` | See [LTO and `-march`](#lto-and--march) for the flag; `-w` because upstream's warnings bury the output that matters |
| `CMAKE_CXX_FLAGS`, `CMAKE_CUDA_FLAGS`, `CMAKE_HIP_FLAGS` `=-w` | The same. `CMAKE_HIP_FLAGS` matters on Linux; on Windows the sources compile as CXX |
| `CMAKE_CXX_FLAGS=-w --offload-compress` (Windows) | Compresses the GPU code inside `ggml-hip.dll`, see below |

**On Windows the GPU code of `ggml-hip.dll` is compressed, because Windows does not load a library
that large.** The loader refuses an image (`SizeOfImage`) somewhere between 0x76FF1000 and 0x77001000
bytes, about 1.86 GiB, with error 193 (measured on Windows 11, 2026-12-24). llama.cpp `b13550` with the
20 targets gave 2,032,607,232 bytes: the build, the MSI and its install all succeeded, and
`llama-server` listed no ROCm device and said nothing. The HIP runtime decompresses the code when it
loads it. `xtask package` refuses a library over the limit.

**`GGML_CUDA_FA_QUANTS` keeps the q5 and f8_e4m3 caches off the slow path.** Upstream's default is
`q4_0-q4_0;q8_0-q8_0;f16-f16;bf16-bf16;f8_e4m3-f8_e4m3`, with `f16-f16` added whatever the list says;
the framework's list adds the two q5 pairs to it. A pair outside the list still runs on the GPU. But
every decode step of 1 or 2 query tokens then converts the whole used K and V to f16, and llama-server
logs "no FlashAttention vector kernel compiled ... (slow)".

- Batched steps (prefill, MTP verify batches of 3 or more) convert to f16 for every type and are
  unaffected.
- Mixed pairs, such as a q8_0 K with a q5 V, are not listed and stay slow.
- The value uses commas, because a comma cannot turn into a CMake list on the way through the
  command line.
- Each pair costs about 80 s of nvcc and 160 s of HIP clang, plus 1.6 MB of `ggml-cuda.dll` and 7 MB
  of `ggml-hip.dll`.

**`LLAMA_BUILD_UI=ON` is pinned because upstream's `OFF` default can ship no UI.** Under `OFF`, the
UI is downloaded from a HuggingFace bucket at configure time. When that fails, the build proceeds
with no UI on only a cmake warning.

**On v1.1.0 the npm build fails, so the UI comes from the prebuilt fallback.** Upstream's
`ui/apps/chat` lock file is out of sync with its `package.json`, so `npm ci` refuses with "Missing:
@sveltejs/kit@2.70.4 from lock file". The build takes the prebuilt UI of the same build number
(`b12774`) from HuggingFace and xtask warns that the assets are prebuilt (our build of 2026-11-26).

**The machine-derived half.**

| What | Windows | Linux | macOS |
| --- | --- | --- | --- |
| Compilers | `CMAKE_C_COMPILER`, `CMAKE_CXX_COMPILER` | The same, with `CMAKE_HIP_COMPILER`, `CMAKE_HIP_COMPILER_ROCM_ROOT` | `CMAKE_C_COMPILER`, `CMAKE_CXX_COMPILER` |
| GPU targets | `GPU_TARGETS`, `-UGPU_BUILD_TARGETS` | The same | n/a |
| Linker | `CMAKE_LINKER`, `-U` of the three linker flags | The three flags set, `-UCMAKE_LINKER_TYPE` | Nothing |
| Vulkan | Four `Vulkan_*` paths | The same | The same |
| CUDA | `CMAKE_CUDA_COMPILER` | The same, with `CUDAToolkit_ROOT`, `CMAKE_BUILD_RPATH`, `CMAKE_CUDA_HOST_COMPILER` | n/a |
| Other | `OPENSSL_ROOT_DIR`, `OpenMP_libomp_LIBRARY` | `GGML_HIP_RCCL`, `NCCL_INCLUDE_DIR`, `NCCL_LIBRARY` | n/a |
| Launchers | C, CXX; `-U` CUDA | C, CXX, HIP; `-U` CUDA | C, CXX; `-U` OBJC |

**These are CACHE entries, so deleting a line does nothing on an existing build directory.** The
entry keeps its cached value. To retire an option, set it explicitly, or wipe
`build/<os>/llama.cpp-cmake`.

**What each change costs.**

| Change | Effect |
| --- | --- |
| Compiler path differs from the cache | The build directory is wiped: full rebuild, on every OS |
| Build directory or repo moved (Windows) | The build directory is wiped, because cmake refuses a cache that names another location |
| OpenMP library differs from the cache (Windows): a new pin, a moved dist root, a tree from before the pin | The build directory is wiped: [OpenMP](#windows) |
| CUDA Toolkit version | Only the CUDA objects recompile |
| Vulkan SDK version | Only the Vulkan backend recompiles |
| `GGML_CUDA_FA_QUANTS` | ggml-cuda and ggml-hip recompile in full |
| NCCL added or removed (Linux) | ggml-cuda recompiles in full: a compile definition changes on every source |
| sccache launcher on or off (Linux) | All of ggml-hip recompiles once |
| `LLAMA_BUILD_IS_DEV` | The `llama` target recompiles, not the GPU kernels |

### Pinning the Vulkan SDK and the CUDA Toolkit

**Both are resolved from the layout and passed explicitly on every configure.** A console's stale
`VULKAN_SDK` or `CUDA_PATH`, and paths CMake has cached, would otherwise keep pointing at an older
version. `xtask build` exports each in its own process.

**Vulkan.** `FindVulkan` reuses `Vulkan_INCLUDE_DIR`, `Vulkan_LIBRARY`, `Vulkan_GLSLC_EXECUTABLE`
and `Vulkan_GLSLANG_VALIDATOR_EXECUTABLE` without checking the files exist, so all four are passed
(the validator only when present). This replaces a build directory wipe, which would cost a full
CUDA and HIP rebuild.

**CUDA.** The toolkit is chosen by version, never by `CUDA_PATH`, which names whatever NVIDIA's
installer set up last. An upgrade leaves the old toolkit working, so nothing else would notice.

A changed `CMAKE_CUDA_COMPILER` alone makes CMake delete the whole cache and top-level `CMakeFiles`.
So on a change, the build resets only the CUDA half:

- it removes `CMakeCUDACompiler.cmake`, `CMakeDetermineCompilerABI_CUDA.bin` and `CompilerIdCUDA/`;
- it passes `-U` for `CUDA_*`, `CUDAToolkit_*`, `_cmake_CUDAToolkit_*` and
  `FIND_PACKAGE_MESSAGE_DETAILS_CUDAToolkit`;
- the `GGML_CUDA_*` options survive.

The assembled toolkit holds no CUPTI, so `CUDAToolkit_CUPTI_INCLUDE_DIR` stays `NOTFOUND`. ggml
links none of it.

## sccache

**sccache caches the C, C++ and HIP compiles, and nvcc from sccache 0.20.0 (Linux and Windows).** `xtask build`
looks for it at the fixed install path first, then on PATH, so a console with a stale PATH still
finds the right copy. The launcher path is part of every compile command, so it must not move.

| Setting | Value | Why |
| --- | --- | --- |
| `SCCACHE_DIR` | `build/<os>/.sccache` | Per OS |
| `SCCACHE_CACHE_SIZE` | `10G` | |
| `SCCACHE_IDLE_TIMEOUT` | `0` | No idle shutdown during a long build; the build stops the daemon itself |
| `SCCACHE_MAX_FRAME_LENGTH` | `104857600` | GPU multi-arch objects are large |
| `SCCACHE_CLIENT_SIDE` | `1` | sccache 0.17+: no per-compile daemon round trip. Older versions ignore it. Stats still aggregate |
| `SCCACHE_SERVER_PORT` | `4227` | Not the default 4226, see below |

**The build runs its own daemon.** A daemon's cache directory and settings win over the client's
environment. A daemon left on the default port by another process would therefore serve the whole
build from its own cache, silently. So `xtask build` stops any leftover on port 4227 and starts its
own. It prints the stats and stops the daemon once the build ends, failed builds included.

**nvcc is wrapped by a version gate.** For the PTX-only `compute_90` gencode (ggml's default
`90-virtual`), nvcc runs `ptxas -arch=compute_90` with no `-o`. sccache treats that as cacheable,
and every `.cu` dies with `Missing "cubin" file output`. [sccache PR #2809, "Don't cache ptxas
PTX-verification passes"](https://github.com/mozilla/sccache/pull/2809), merged 2026-11-02, stops
that, and the release that carries it is 0.20.0 (the repository's compare of `f71a7dce` to
`v0.20.0` is ahead of the merge). So `xtask build` reads `sccache --version` and passes
`CMAKE_CUDA_COMPILER_LAUNCHER` only at 0.20.0 or newer (`SCCACHE_NVCC_MIN` in
`xtask/src/common/llama.rs`), and prints `nvcc: cached` or `nvcc: not cached` with the line it read.
An older sccache, and a version line with no readable version in it, keep nvcc unwrapped. Strata's
CUDA build on Windows asks the same gate about the sccache its CMake arguments name. Do not drop
`90-virtual` to dodge the old failure, because that changes what the shipped `ggml-cuda.dll` covers.

**CUDA compiles hit the cache through the wrapper.** Measured on 2026-12-23 with sccache 0.20.1,
not in bench.db: three CUDA files compiled twice with an empty cache of their own gave 45 of 45 hits
the second time, also from another output directory (72, 225 and 5.5 s cold, then 9, 20 and 2 s).
Full builds on the build machine ran through it, and their durations suggest hits (inferred, their
statistics were not kept); a hit of nvcc is not instant, so check `sccache --show-stats`, not a step's
duration. On Windows it was tried on 2026-12-25 with sccache 0.23.0 on two small files: compiled again, 36 of
36 cacheable steps hit and the objects were identical.

**cl through sccache must not write one PDB from parallel compiles.** `/Zi` then fails with C1041, `/FS` or not (0.19.0 and
0.23.0), so Strata's CUDA engine is built with upstream's `STRATA_KEEP_SYMBOLS=ON`, which gives `/Z7`.

**HIP is cached on Windows and Linux, by different launchers.**

- Windows: the ggml-hip sources compile as CXX, so the CXX launcher wraps them.
- Linux: `CMAKE_HIP_COMPILER_LAUNCHER`.
- macOS: C and C++ only. The Metal backend's Objective-C sources compile uncached.

sccache caches the `-x hip` compile as its HIP language, with the whole `--offload-arch` list in the
hash. On 0.18.0, a repeat compile of one ggml-cuda object was a `Cache hits (HIP)` hit, 0 s against
27 s cold (read by hand, not recorded).

**Without sccache, every launcher is cleared with `-U`**, so a cache configured with sccache does
not keep calling a missing exe.

## LTO and `-march`

**No global `-march`, and LTO only as far as `GGML_LTO` reaches.**

**A global `-march` leaks into every ggml-cpu variant.** The fallback tiers, `ggml-cpu-x64.dll` and
`ggml-cpu-sse42.dll`, would carry AVX2 code. ggml's runtime score
(`ggml-cpu/arch/x86/cpu-feats.cpp`, keyed on per-variant `GGML_AVX2`-style macros) would still pick
them on pre-AVX2 CPUs. The variants carry their own `-m` flags. Everything else builds at the
compiler's default baseline, as upstream's release binaries do.

**`-Wno-error=incompatible-pointer-types` is for that `sse42` variant.** It compiles the SSSE3
branch of `ggml-cpu/arch/x86/quants.c`. Its `_mm_prefetch` calls pass a block pointer where clang's
`xmmintrin.h` wants `const char *`, a default error on recent AMD clang. Apple clang accepts the
flag and has nothing to waive.

**`GGML_LTO=ON` sets `CMAKE_INTERPROCEDURAL_OPTIMIZATION` in `ggml/src` scope only.**

| Target | LTO |
| --- | --- |
| ggml-base, every ggml-cpu variant, ggml-vulkan, the host half of ggml-hip | `-flto=thin` |
| ggml-cuda (nvcc) | No |
| llama, common, llama-server | No |

- A global `CMAKE_INTERPROCEDURAL_OPTIMIZATION=ON` would also reach the CUDA target, so it is not
  passed.
- LTO moves codegen into the links, so links are slower. sccache still caches the compiles.
- lld-link's ThinLTO backend defaults to one thread per physical core, so there is no thread flag.
- LTO depends on lld on Linux, see [lld](#lld).

## lld

**lld links everything on Windows and Linux, by a different mechanism for each half.** To tell which
linker produced a Windows binary, look for the Rich header MSVC's `link.exe` stamps into the PE's
DOS stub. lld does not write one.

| Half | How | Blank or fallback |
| --- | --- | --- |
| Windows C++ | `lld-link.exe` next to the resolved clang, recorded as `Linker`, passed as `CMAKE_LINKER` | Blank with a bare `clang` or an MSVC toolchain: CMake keeps `link.exe` |
| Windows Rust | `linker = "rust-lld.exe"` in the generated `.cargo/config.toml` | Unconditional |
| Linux C, C++, HIP, CUDA | `-fuse-ld=lld` in the three `CMAKE_*_LINKER_FLAGS`, when `ld.lld` sits next to the clang | Flags passed blank, so none survives in the cache |

**Windows C++.** It mostly pins what CMake does anyway, so that a fallback to `link.exe` cannot
happen silently.

**Windows Rust.** The bare name is deliberate. `rust-lld` ships inside the toolchain
(`<sysroot>\lib\rustlib\<target>\bin`, not on PATH), always present and version-matched to rustc. An
external `lld-link.exe` would borrow whatever LLVM is installed. The generated config sets no
`rustflags`: the one flag it carried, `/force:multiple`, was there because Skia linked ICU
statically beside the `windows` crate's system `icuuc.dll`, and the GUI that pulled Skia in is gone
(`xtask/src/ci_windows.rs` pins the generated text carries neither).

**Linux keeps `GGML_LTO` alive through lld.** ThinLTO objects are bitcode, GNU ld cannot link them,
and llama.cpp then drops LTO on a failed `check_ipo_supported` without failing the build.

- GNU-style drivers choose their linker by flag, hence not `CMAKE_LINKER`.
- `CMAKE_LINKER_TYPE=LLD` is not usable: CMake 4.2 defines no linker types for the HIP language, and
  the configure dies in the HIP compiler check.
- The flag also reaches the CUDA link, through g++, which finds `ld.lld` on the build PATH.

**On Windows, the three `CMAKE_*_LINKER_FLAGS` are cleared with `-U` on every configure and none is
set.** They are language-agnostic: a `-Wl,...` also reaches the CUDA DLL, which lld-link links
directly through `cmake -E vs_link_dll` and warns `ignoring unknown argument`. They are also CACHE
entries, so an experiment would outlive itself. A per-language option, such as a ThinLTO cache
(`/lldltocache:<dir>`), needs a `$<LINK_LANGUAGE:CXX>` guard through a `CMAKE_PROJECT_INCLUDE` file.

## HIP targets

**`xtask configure` derives the targets from the installed ROCm dist, by one rule on Windows and
Linux.** They are never hand-maintained, so a dist bump only needs a re-run. The rule is
`gpu_targets` in `xtask/src/common/rocm.rs`.

1. **Start** from the architectures the dist ships BLAS kernels for: `.kpack/blas_lib_gfx*.kpack`.
   The fallback is `TensileLibrary_lazy_gfx*.dat` in `bin/rocblas/library` or `lib/rocblas/library`.
2. **Drop** `gfx9xx` (CDNA, Vega).
3. **Drop** `gfx125x`.
4. **Add** the Ryzen iGPU set `gfx1035`, `gfx1036`, `gfx1103`, `gfx1152`, `gfx1153`, even if a
   future dist drops their kernels.

| Rule | Why |
| --- | --- |
| Drop `gfx9xx` | Windows has no driver for them and gfx906's kernels are gone. On Linux, where MI cards have a driver, this is a parity choice |
| Drop `gfx125x` | Only the Linux dist ships it (`gfx1250`, the `gfx125X-dcgpu` family). llama.cpp v0.6.0's `mma.cuh` uses the gfx12 WMMA builtins, which gfx1250 lacks, so one such target fails ggml-hip |
| Keep the iGPU set | The driver's HIP runtime fails kernel-module load on every visible device when one has no code object: "device kernel image is invalid" |

**The result is 20 architectures on both systems:** RDNA1 `gfx1010-1012`, RDNA2 `gfx1030-1036`,
RDNA3 `gfx1100-1103`, RDNA3.5 `gfx1150-1153`, RDNA4 `gfx1200`, `gfx1201`. Each costs about 56 MiB of
`ggml-hip`.

- A static list of those 20 is used only when no dist or no kernel list is found.
- Prune by hand in the config only if size matters, and never the iGPU set. On Linux you can also
  add an MI card.
- ROCm's `hip-config-amd.cmake` derives `--offload-arch` from `GPU_BUILD_TARGETS`, seeded from
  `GPU_TARGETS` by a `set(... CACHE ...)` that does nothing once cached. So `xtask build` passes
  `-UGPU_BUILD_TARGETS` on every configure.

## ROCm kernel stores

**A Windows ROCm dist carries two kernel stores, and `ROCBLAS_USE_HIPBLASLT` decides which is
read.** With it off on gfx1201, everything runs out of `bin\rocblas\library`, the store that looks
legacy.

| Store | Owner | Size (ROCm 10.1.0) |
| --- | --- | --- |
| `.kpack\blas_lib_gfx*.kpack` | hipBLASLt | About 5 MiB per architecture |
| `bin\rocblas\library\` | Tensile, found relative to `rocblas.dll` | About 700 MiB |

The `.kpack` scan in [HIP targets](#hip-targets) only enumerates architectures.

**Do not delete `bin\rocblas` to trim a dist.** A dist without it stops counting for the finders. A
build or package that already names that dist breaks late: the backend loads and enumerates, then
the first matmul dies with `Could not initialize Tensile host`. About half of `bin\rocblas\library`
is `gfx908` and `gfx90a`, which are never built. That CDNA half is the safe and only worthwhile
thing to delete.

## Build parallelism

**`xtask configure` sets the job count to all logical cores but two, at least one, so two cores stay
free during long CUDA and HIP compiles** (`default_build_jobs` in `xtask/src/common/util.rs`). A machine
with up to 3 cores gets 1 job.

- The value is `BuildJobs` or `build_jobs` in the config.
- It feeds CMake and Ninja's `-j` and `cargo build --jobs`.
- `0` means all cores.
- `-j` bounds compile processes, not CPU: there is no affinity, and nvcc and threaded lld links can
  exceed it.

**On Windows, the same number caps bare cargo commands.** `.cargo/config.toml` is generated and
gitignored, so a `cargo build` or `cargo test` from a shell or IDE obeys it too.

| Key | Effect |
| --- | --- |
| `[build] jobs` | rustc and codegen |
| `[env] RUST_TEST_THREADS` | The libtest harness. An existing value wins, so `RUST_TEST_THREADS=1 cargo test` works for serial debugging |
| `[env] RUST_MIN_STACK` | 8 MiB: the e2e tests build `AppWindow` on a test thread, and the 2 MiB default leaves under 1 MiB of headroom |

**The file names no target dir.** It is one per checkout, and cargo reads it from every OS on a shared
one, so a value there would be the Windows dir seen from Linux. The target dir follows the build root
instead: `xtask build` sets `CARGO_TARGET_DIR` to `cargo-target` under it (`resolve_cargo_target_dir`
in `xtask/src/common/util.rs`) and ignores what the environment exports, so `xtask package` always
finds the binaries the build wrote. A bare cargo is outside that and uses its own environment, which
is what keeps an agent's build apart from the packaged one: it lands in `target/` at the workspace
root, or where its `CARGO_TARGET_DIR` points.

**Linux and macOS write no such file, so bare cargo there is not capped.** On a repo shared with
Windows, cargo reads the Windows file on Linux too: its jobs and test threads do apply, its linker
settings are scoped to the msvc target and do nothing there.

**Never reconfigure or run ninja in the build directory while a build runs there.** Ninja holds
`.ninja_deps` open, so on Windows the generate step fails with
`failed recompaction: Permission denied` after rewriting `build.ninja` and the cache. The two then
disagree until the next configure.

## Generated architecture tables

**The per-architecture lists are generated from the clone, so a bare `cargo build` or `cargo test` of
`pai-app`, and of `pai-cli` over it, needs the clone: run `xtask build` first.**
`crates/app/build.rs`, with `crates/app/arch_tables.rs`, reads `src/llama-arch.cpp` and writes the recurrent, hybrid and
tensor-split deny lists to `OUT_DIR`, from `llm_arch_is_recurrent`, `llm_arch_is_hybrid` and
`llm_arch_supports_sm_tensor`. llama.cpp compiles them in and exposes them through no public API by name.
`xtask package llama.cpp` reads the same file a second time, for the architecture list it ships as
`architectures.txt` ([packaging](build-packaging.md#the-deb-and-rpm-linux)).

- There is no fallback list, since a wrong one would be silent. No clone, or a source of another
  shape, stops the build. A new shape means updating `arch_tables.rs` for that release.
- `xtask` passes the recorded clone through `PRIVATE_AI_LLAMA_CPP_DIR`. A bare cargo command reads the
  default clone of the target OS, `build/<os>/llama.cpp`, unless that variable is set. The build script
  hardcodes that default, so a build under `--build-dir` needs it at `<root>/llama.cpp`. The Windows
  type check on Linux (`--target x86_64-pc-windows-gnu`) therefore looks for `build/windows/llama.cpp`
  and stops; point it at the Linux clone instead. Its path is the `llama_cpp_dir` value recorded by
  `xtask configure` in `build/linux/config-build.toml`, always absolute (the repo's
  `build/linux/llama.cpp` when no build root is recorded), and a relative one would resolve against
  `crates/app`, where the build script runs. From the repo root, this form works with or without a
  recorded build root:
  `PRIVATE_AI_LLAMA_CPP_DIR="$(sed -n 's/^llama_cpp_dir = "\(.*\)"/\1/p' build/linux/config-build.toml)" cargo check -p pai-app --all-targets --target x86_64-pc-windows-gnu`.

## The web UI and pai-bff

**`xtask build framework` builds the web UI in `fe/` before cargo, so it needs node and npm on every
OS.** It runs `npm ci` (a clean install from the committed `package-lock.json`, refused when the
lock and `package.json` disagree) and `npm run build` (`tsc -b && vite build`, into `fe/dist`), then
builds `pai-bff` with the other programs and sets `PRIVATE_AI_FE_DIST=<repo>/fe/dist`. A failed web
build stops the build, and a built `pai-bff` never holds the test fixture. `pai-bff` stays in
`cargo-target/release/`, not copied beside the server: `xtask package` takes it from there
([Packaging](build-packaging.md)), as on Linux it takes the other three. What it serves is in [crates/bff/README.md](../crates/bff/README.md).

**`crates/bff/build.rs` compiles one directory into the binary**, as a table of path, bytes and
content type, and fails when that directory holds no `index.html`:

1. `PRIVATE_AI_FE_DIST`, which must be an absolute path: a relative one stops the build.
2. Else `fe/dist`, when it holds an `index.html`.
3. Else `crates/bff/fe-fixture/`, so `cargo test -p pai-bff` needs no node.

The chosen directory reaches the crate's targets as `PAI_BFF_FE_DIR`, and `tests/fe.rs` compares the
routes with it, so the tests check what was embedded, not what is on disk now.

**A `fe/dist` built after a bare cargo build is embedded only once `fe/src`, `fe/index.html` or the
fixture changes**, or at once through `PRIVATE_AI_FE_DIST`, which `xtask build` sets. On the fixture
the script watches those three, not the missing `fe/dist`: cargo treats a missing watched path as
changed, which would rebuild `pai-bff` at every build. It never watches `fe/` whole, whose
`node_modules` npm rewrites.

## Windows

**The HIP compile vars are set per process and must never be set machine-wide.** `hip_env` and
`vs_env` in `xtask/src/windows/mod.rs` set them for `xtask build` and `xtask package`.

| Var | Value | Without it |
| --- | --- | --- |
| `HIP_PATH` | `HipPath` | |
| PATH | `HipPath\bin` and `HipPath\lib\llvm\bin` (where clang lives) | |
| `HIP_DEVICE_LIB_PATH` | `lib\llvm\amdgcn\bitcode` | The device compile dies with "cannot find ROCm device library" |
| `HIP_PLATFORM` | `amd` | |
| `LLVM_PATH` | `lib\llvm` | |

The Adrenalin driver's own HIP runtime (System32's `amdhip64_7.dll` and `amd_comgr_3.dll`) reads
`LLVM_PATH` at run time. Pointing it at TheRock's LLVM breaks it:

- `hipMemGetInfo` returns "invalid argument";
- devices report 0 MiB;
- every llama-server child dies with 0xC0000005 during weight upload.

The prerequisites script removes machine-wide copies, which heals a poisoned machine.

**ROCm clang 24 is the floor.** Up to AMD clang 23, the stock `__clang_hip_runtime_wrapper.h`
included `<cmath>` before the HIP device math headers, so MSVC's `_CLANG_BUILTIN2` constexpr
overloads clashed with the device declarations. Clang 24 (TheRock ROCm 10.1.0) carries [the LLVM fix
to that wrapper (#201563)](https://github.com/llvm/llvm-project/pull/201563), so the stock header is
used and nothing is force-included.

- The major is read from the dist: `lib\llvm\lib\clang\<N>`, or `lib\clang\<N>` in a legacy layout.
- A major below 24 fails fast in `xtask build` and `tools\pcie-bench\build.ps1`.
- `CMAKE_CXX_FLAGS` and `CMAKE_HIP_FLAGS` also replace the `-include` that a cache built with an
  older patched wrapper still holds.

**The VS environment comes from `VsDevCmd.bat`.** It sits beside the `Launch-VsDevShell.ps1`
recorded as `VsDevShell`, and `xtask build` and `xtask package` copy its result into their process.
`cmake --install` needs it too.

**OpenSSL.** When `OpenSSLDir` changes, `xtask build` drops the paths FindOpenSSL cached in
`CMakeCache.txt`. CMake would otherwise reuse them without checking them. The search runs again with
no build directory wipe.

**OpenMP is LLVM's `libomp.dll`, not Visual Studio's.** CMake's own search finds the `libomp.lib` of
Visual Studio, which imports `libomp140.x86_64.dll`, a file that may not be shipped. `xtask build`
passes `OpenMP_libomp_LIBRARY` with the `libomp.lib` of the version pinned in
`installer/llvm-openmp.psd1`, from `<DistRoot>\LLVM-OpenMP\<version>\windows`, and stops when one of
its files is missing (the [prerequisites script](build-prerequisites.md#windows-prerequisites) puts
them there). The objects do not depend on which library is linked, so ninja would keep the old links:
when the cache names another library, the build directory is wiped. A tree built before the pin is
therefore rebuilt in full once.

**The framework's three programs** build with `CARGO_TARGET_DIR` at `cargo-target` under the build
root, and the binaries stay in `release\`. `xtask package` stages them from there.

**PowerShell libraries.**

- `scripts\dists.ps1` is the dist layout for PowerShell: `Resolve-DistRoot`, `Find-Dist`. The
  prerequisites script and `scripts\common.ps1` dot-source it. xtask has its own finders.
- `scripts\common.ps1` is the bootstrap for `tools\pcie-bench\build.ps1`, its only consumer. It sets
  `$buildRoot`, `$cfg`, `$sources`, `$distRoot`, `$cargoTargetDir`, PATH and the same HIP vars. Its
  `Enable-VsDevShell` is opt-in.
- `xtask build`, `xtask package` and the prerequisites script do not dot-source
  `scripts\common.ps1`.

## Linux

**Linux shares the topics above and adds these pieces.** Nothing is set machine-wide: no profile
script and no `/etc/environment`. `load_build_env` in `xtask/src/linux/build_llama.rs` sets
`HIP_PATH`, `ROCM_PATH`, `HIP_DEVICE_LIB_PATH`, `HIP_PLATFORM` and `PATH` for the build process
only. `ROCM_PATH` is what ggml-hip's CMakeLists reads, and its fallbacks are `/opt/rocm` and `/usr`.

**HIP is its own CMake language here.** `enable_language(HIP)` means `CMAKE_HIP_COMPILER` (the
dist's `clang++`) and `CMAKE_HIP_COMPILER_ROCM_ROOT` are passed explicitly. The MSVC `<cmath>`
workaround does not exist here.

**RCCL is linked when the ROCm dist has it.**

- It is the collective library `--split-mode tensor` reduces through when every device of the split
  is a ROCm one, in place of ggml's internal AllReduce. The internal path stages each reduction
  through pinned host memory, and it is all Windows has.
- The option is passed here and not in `common.toml`, because the Windows dist ships no RCCL and
  `find_package(rccl REQUIRED)` would fail its configure.
- It is `ON` or `OFF` on every configure, by whether the dist has
  `lib/cmake/rccl/rccl-config.cmake`. So a cached `ON` cannot outlive a dist without the library.
- Upstream's default is `OFF` ("not universally beneficial during testing"), so it is a default to
  measure, not a guarantee.

**`GGML_CUDA_ALLREDUCE` picks the path at run time, with no rebuild.** The values are `internal`,
`nccl` and `none`. The web UI's server page exports it as "Tensor-split AllReduce"
(`server-allreduce`), into `server.ini` `CudaAllreduce`.

**NCCL, the CUDA counterpart, is linked when its dist is installed.** `GGML_CUDA_NCCL` is `ON` by
upstream default and only needs ggml's `FindNCCL` to find the library. So the build pins
`NCCL_INCLUDE_DIR` and `NCCL_LIBRARY` to the newest dist on every configure, and clears them with
`-U` when there is none. The configure then prints "NCCL not found", and two CUDA cards in tensor
mode take the internal AllReduce.

**nvcc's host compiler is `g++`**, through `CMAKE_CUDA_HOST_COMPILER`. nvcc supports a narrow range
of host compilers, and the ROCm clang is not one. `CUDAToolkit_ROOT` is passed with the compiler, so
FindCUDAToolkit stays inside the pinned toolkit.

**`CMAKE_BUILD_RPATH` names the toolkit's `lib` by hand.** It is an implicit link directory of nvcc,
which CMake leaves out of the computed RPATH. Without it, `libggml-cuda.so` cannot load
`libcudart.so.13` and `libcublas.so.13`, and the CUDA backend is silently absent:
`llama-server --list-devices` shows no `CUDA0`.

**The build tree runs without `LD_LIBRARY_PATH`.** The binaries carry an RPATH to the dists they
linked against. Moving or deleting a dist breaks the backend that used it. The build ends by running
`llama-server --version`.

**The framework is built last (`xtask build framework`): the web UI first (`npm ci`, `npm run build`),
then `pai`, `pai-manager` and `pai-bff`, and `pai` is copied beside the server**, into
`build/linux/llama.cpp-cmake/bin/` (`configurator.rs` `NEXT_TO_SERVER`), where a build tree runs it.
The packages do not use the copy: `xtask package` stages the framework's executables from
`cargo-target/release/`.

- It is staged as `.<name>.new` and renamed over the old file, as `install(1)` does, so a running
  program keeps its file.
- `paths::llama_bin` looks in the exe's own directory first, so the copy is the one to launch. The
  exe left in `cargo-target/release` finds the same tree through its `../../llama.cpp-cmake`
  fallback.
- The cargo is the one running xtask, else PATH, else `~/.cargo/bin`.
- A missing `resources/llama.ico` is generated before cargo runs, on every OS (`configurator.rs`,
  node + npm, network), and `xtask package` on Windows regenerates it too if the build skipped it.
  Nothing generates it for a bare cargo command any more, and neither path reads the clone.

**`cargo test` on Linux has 6 expected failures.** Their fixtures are Windows paths (`C:\m\x.gguf`),
which `std::path` does not split on Linux. The code under test is not at fault.

## Strata engine build

`xtask build strata --backend hip|cuda` builds [Strata](strata.md) on Linux and Windows; the steps told first are Linux's,
Windows' own are after the table of keys. `--backend` is required: each backend is a full
engine compile for all its architectures, and there is no default. Run `xtask configure` first; it writes the `[strata]`
part below. The phase builds the newest stable Strata release tag (`vX.Y.Z` or `vX.Y.Z.W`, never a pre-release or
nightly) and nothing else of the framework; its packages are [Strata's packages](build-packaging.md#the-strata-packages-linux).
It applies `patches/strata/` on the clone and stops when a patch no longer applies; what each one
does is in `patches/strata/README.md` (`0001-speeds-line` logs the figures the observer reads).

**A new release with changed scripts stops the build.** `xtask/strata/upstream-scripts.toml` pins, by git blob id, the
upstream scripts whose work our build does itself (Linux's hip build still runs some of them, until slice S13g of
`ARCHITECTURE.md`). When one differs or is gone at the release to build, the phase stops
before compiling and names it, with the `git diff` of the two ids to run in `<root>/strata/source`. Read the change,
carry what matters into our build, then update the file as its own comment says.

**What it does.** The steps are those of strata-framework's `01-configure.sh`, `02-build.sh` and `common.sh`, ported into
`xtask/src/linux/build_strata.rs` (the clones, the patches and the logs in `xtask/src/common/strata_build.rs`, pure parts in
`xtask/src/common/strata.rs`). It clones Strata into `<root>/strata/source`,
checks out the llama.cpp commit Strata pins (its `terminal/setup.py`) in `<root>/strata/llama.cpp`, a clone apart from the
framework's `<root>/llama.cpp`, and builds in `<root>/strata/<backend>/`: `engine/stage` (the engine), `engine/shapes`
(the hip shapes `hy4`, `inkling2` and `q4_lite`, and the NemoChonk engine, shape `nemochonk`), `kpack` (RCCL's archives,
hip), `terminal/` (the Terminal archive), and `build-info.sh`, which the package phase reads. The engine is accepted on
its `STAGE-DONE` line alone, as the script does; the exit code is recorded in the message only. The log is
`<root>/strata/<backend>/engine.log`.

**Linux's `cuda` engine** takes none of upstream's scripts: xtask runs cmake itself for the engine and the reader (the
steps shared with Windows, `xtask/src/common/strata_steps.rs`; logs `engine/b.log` and `engine/bv.log`). `engine/stage`
is wiped first and is the engine folder: the two programs, the CUDA libraries they need copied from the dist, and
`BUILD.json`. It needs `patchelf`, which leaves `$ORIGIN` as the only RUNPATH of each staged file, and `readelf`, which
checks that and that no stack is executable.

The NemoChonk engine (hip only) is built by xtask driving the engine's own HIP tree `engine/src/nemochonk/hip`
directly: cmake configures that tree (`-DNC_HIP_ARCH`, which its CMakeLists reads into `CMAKE_HIP_ARCHITECTURES`, the
dist's clang++ and root, and the `$ORIGIN` RPATH pair package_engine.py requires of a release package), and the build
names the `ncx` target, whose OUTPUT_NAME is `strata-nemochonk`. Strata's own `tools/packaging/nemochonk/build.py` is
not used: at v0.2.35 its hip branch configured the root tree, whose `ncx` links `CUDA::cudart` and `cublas`
unconditionally, so cmake generate failed under a HIP-only dist. The stage takes the program, the repo's LICENSE and
Strata's NemoChonk NOTICE, then `collect_libs.py` with `--data` for the dist's rocBLAS and hipBLASLt kernel folders
and `--data-arch` for the archs, and `patchelf --set-rpath $ORIGIN` runs over the program and every staged library.
`package_engine.py` runs through the repo's `package_engine_wrap.py` (`--shape nemochonk --entrypoint
strata-nemochonk --tree --build-id <first 12 commit hex>+rocm-x86_64`), and `verify_pkg.py` through
`verify_pkg_wrap.py`; both wrappers add the one licence rule upstream's `lib_notices.py` lacks, for the libomp the
TheRock clang links under the LTO setting (the text `rocm-comgr-llvm.txt` carries). The step runs after the shapes
folder's wipe, which would delete a package written before it, and wipes its own build folder first, a CMake cache
keeping an old flag across reconfigures ([build findings](#build-findings)). The phase accepts it only with an
executable `strata-nemochonk` and an `engine-component.json` in the package folder
(`engine/shapes/nemochonk/engine/<engine version>-linux-x86_64-hip`); its log is
`<root>/strata/hip/engine/nemochonk.log`.

```sh
cargo run -p xtask -- configure
cargo run -p xtask -- build strata --backend hip
```

**The `[strata]` part** of `build/linux/config-build.toml`. A configure re-run keeps the hand edits of `gpu_targets`,
`build_jobs`, `lto`, `offload_jobs` and `cmake_extra`; the dist paths are detected again. A build that needs a key the
part leaves empty stops and names it.

| Key | Written by configure | What it sets |
| --- | --- | --- |
| `hip_path` | the newest complete TheRock dist | the HIP SDK of `--backend hip` |
| `cuda_path` | the newest CUDA 12 or 13 dist with its `cuda_variant` | the CUDA SDK of `--backend cuda` |
| `gpu_targets` | the ten gfx targets of strata-framework's `ALL_HIP_ARCHS` | the hip GPU targets; required for hip. llama.cpp's `gpu_targets` must cover them: [the package links to its ROCm runtime](build-packaging.md#the-strata-packages-linux) |
| `cuda_variant`, `cuda_archs` | from the CUDA dist | the cuda build's variant and architectures; both required for cuda |
| `build_jobs` | three quarters of the cores, below the core count | the make jobs (`default_jobs`) |
| `lto` | `false` | the ThinLTO route of the hip engine, under [build findings](#build-findings); cuda only adds the plain flag |
| `offload_jobs` | `4` | the device-image jobs of the hip engine (`STRATA_FW_OFFLOAD_JOBS`) |
| `cmake_extra` | the sccache launchers, when sccache is on PATH | extra CMake arguments, appended to every engine's |

**On Windows** the same keys are flat in `config-build.psd1`, with the prefix `Strata` (`StrataGpuTargets` is
`gpu_targets`), and a re-run keeps the same hand edits. Three have no Windows key: the ROCm dist is `HipPath`,
the CUDA dist is found at build time, and there is no `lto`.

The Windows build (`xtask/src/windows/build_strata.rs`, its cmake command lines in `xtask/src/common/strata_steps.rs`)
runs cmake itself, in the same folders, one log beside each tree (`engine\b.log`, `engine\split.log`, ...). It needs Python 3
on `PATH`, for the Terminal. It leaves in `engine\stage` and `engine\shapes` the programs, their `BUILD.json` and the
tuning tables, not the ROCm or CUDA libraries, and it does not clone the llama.cpp Strata pins, which nothing it compiles
reads. A tree whose configure line, `CUDAFLAGS` or MSVC tools changed is wiped and built again. The build stops before
compiling a tree when cmake lists a `STRATA_` or `NC_` variable it was given and did not use, and also when the
CUDA dist found is of another variant than the recorded one, when the sccache of `StrataCmakeExtra` does not start, when a
split engine lacks the code of one of its families, and when the `q4_lite` engine reports another geometry. The next phase is
[Strata's MSI](build-packaging.md#stratas-msi-windows). No CUDA engine of Strata has ever run on Windows.

**Deviations from the scripts**, kept on purpose: no `nice -n 10`; a failed step prints the log path
instead of a `tail`; LTO and the offload jobs come from `[strata]`, not from the environment; with CUDA 11 and 12 both
installed, the 12 dist is used at the point where the script stopped; RCCL's libraries are copied as files, which the
loader finds by SONAME.

**What has run.** S2, checked 2026-12-16: `build strata --backend hip` completed on this machine, Strata v0.2.33,
engine 0.1.83. The coordinator checked its stage against what `02-build.sh` leaves; the values above are read back from
`build-info.sh`. Checked again 2026-12-21: Strata v0.2.36.1, engine 0.1.88, the first build with the NemoChonk engine;
its package carries `shapes/nemochonk/engine/0.1.88-linux-x86_64-hip/strata-nemochonk`, whose `--version` names
0.1.88. Checked again 2026-12-23: Strata v0.2.40, engine 0.1.92; on 2026-12-24 v0.2.41, engine 0.1.93, is the build installed on this node. The NemoChonk instance `609b1812` started and answered
requests on engine 0.1.88 (2026-12-21). The start, packages and remaining 13c NM
work: [build-packaging.md](build-packaging.md#the-strata-packages-linux) and [PLAN.md](../PLAN.md) step 13c. The `cuda` build has not run.

### Build findings

- **Plain LTO does not link.** `CMAKE_INTERPROCEDURAL_OPTIMIZATION=ON` with the host GCC and the HIP clang fails at the link
  of `strata` (`ld.lld: undefined symbol`, 2026-11-19, Strata 0.2.16): the GCC LTO objects are not the LLVM bitcode lld reads.
  The route that links compiles the host code with the dist's clang, adds `-flto=thin` and `-fuse-ld=lld` to the HIP
  compiles through a CMake project include, and uses `llvm-ar` and `llvm-ranlib`. CUDA keeps the plain flag: `check_ipo_supported(LANGUAGES CUDA CXX)` said yes with nvcc 13.5 and a GNU host
  (2026-11-19); the CUDA build itself was not measured, so whether it gains is open.
- **A reconfigure keeps the old flag.** A `-D` writes a cache entry, so a configure without it keeps `ON` until the `b`, `bv`
  and `bh` trees are wiped. The same holds for the sccache launchers.
- **sccache's idle timeout and a hang.** The sccache server exits after 600 s idle, and a multi-architecture HIP object
  compiles for longer: the client then compiles locally, with only a warning. `SCCACHE_IDLE_TIMEOUT=0` (the table above) is the
  cure. On objects of about 100 MB the client and server also hung once (ninja stopped at 127 of 134 for 22 minutes, sccache
  0.19.0; the cause is in sccache's server, not reproduced). The client-side mode and the 100 MB frame of the table above
  were the cure, and the build finished green.
- **Production medians, not a controlled A/B.** Decode medians from the serve log: 94.2 tok/s on the older engine with THP on (2026-11-16 to 19, 14,765 requests) and 97.2 on the ThinLTO engine with THP off (2026-11-19, 96 requests). The source's text quotes 98.8 (+4.9%) where its own table says 97.2; the table is used here.
- **Crash loop under ThinLTO (open).** On 2026-11-19 a ThinLTO engine had 6 of 12 starts in 55 minutes end with
  `illegal memory access (700)`. The engine before it had none in 2.7 days, and older builds showed the same signature. With
  transparent huge pages set to `never` the next 27 minutes were clean, too few to tell the causes apart. Not settled: the
  rollback is the non-LTO build.

## Source map

| Path | What it is |
| --- | --- |
| `Cargo.toml` | The workspace: `crates/core` (package `pai-core`, the shared library), `crates/app` (`pai-app`, the logic behind the command line), `crates/manager` (`pai-manager`, the binary of the `private-ai-manager` service), `crates/cli` (`pai-cli`, binary `pai`, the command line), `crates/bff` (`pai-bff`, the backend-for-frontend service), `xtask` and `tools/site`. The profiles live here because cargo reads them only at the root, and so does the framework version, `[workspace.package] version`, one for the five `pai-*` crates. |
| `xtask/src/main.rs` | The phases and their options |
| `xtask/src/common/` | Shared: `dists.rs`, `llama.rs`, `cmake_options.rs`, `configurator.rs`, `prereq.rs`, `rocm.rs`, `version.rs`, `bench_share.rs`, `components.rs` (Linux and macOS: which package owns each staged file, and which product, `llama` or `framework`, each package is), `macos_pkg.rs` (the macOS `.pkg` names, identifiers, versions, prefixes and install order, pure so Linux tests them) |
| `xtask/src/<os>/` | One OS's phases: `configure.rs`, `build_llama.rs`, `package.rs`, `install.rs`, `dists.rs` (the finders) |
| `xtask/src/common/strata*.rs`, `xtask/src/common/strata_package.rs`, `xtask/src/linux/build_strata.rs`, `xtask/src/linux/package_strata.rs`, `xtask/strata/` | Strata, the second engine (Linux): the pure parts of its configure, build and packages, the steps that run them, and the CMake helpers and `package_engine_wrap.py` ported from strata-framework |
| `xtask/cmake/` | The checked-in llama.cpp CMake options |
| `crates/app/build.rs`, `crates/app/arch_tables.rs` | `pai-app`'s build script and the [architecture tables](#generated-architecture-tables) it generates from the clone |
| `fe/`, `crates/bff/build.rs` | The web UI (React + Vite in TypeScript) and the build script that [embeds it](#the-web-ui-and-pai-bff) in `pai-bff` |
| `installer/dist-sources.toml` | Dist roots and download sources for xtask, with no versions |
| `installer/dist-sources.psd1` | The same data for the Windows PowerShell scripts: a source changes in both files |
| `installer/wix-toolset.psd1` | The WiX pin |
| `installer/llvm-openmp.psd1`, `xtask/src/common/llvm_openmp.rs` | The pin of LLVM's OpenMP runtime (Windows) and the code that finds and links it |
| `xtask/src/common/vc_runtime.rs`, `xtask/src/common/windows_imports.rs` | What `xtask package` does for the MSIs: finds the Microsoft C++ runtime, and refuses an import nobody provides |
| `scripts/00-install-prerequisites.*` | The bootstrap, the one step that is not xtask's |
| `scripts\dists.ps1`, `scripts\common.ps1` | PowerShell libraries, see [Windows](#windows) |
| `patches/llama.cpp/` | Out-of-tree patches; their README says what each changes and when to drop it |
