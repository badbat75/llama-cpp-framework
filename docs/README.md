---
title: Documentation
type: reference
updated: 2026-12-23
---

# Documentation

Configuration references measured on this framework, and the developer references. Every
measured value names the campaign in `benchmarks/bench.db` it comes from; how pages are
written is in [AGENTS.md](AGENTS.md). For easier reading, the same pages are on the
[site](https://badbat75.github.io/private-ai-framework/), with charts and a page per cited campaign.

## Cards (`type: gpu`)

| page | covers | measured with |
| --- | --- | --- |
| [AMD Radeon AI PRO R9700](amd_ai_pro_r9700.md) | RDNA4, 32 GB, ROCm (HIP); Windows and Linux, two cards on Linux; NemoChonk-Nano-95B-A7B on two cards | llama.cpp v0.5.0 to v1.2.0 |
| [NVIDIA GeForce RTX 4070 SUPER](nvidia_rtx4070_super.md) | Ada, 12 GB, CUDA; Windows and Linux | llama.cpp v0.5.0 to v0.7.0 |

## Models (`type: model`)

| page | covers | measured with |
| --- | --- | --- |
| [Qwen3.8-27B](qwen3.8_27b.md) | dense, embedded MTP head; the R9700 with the RTX 4070 SUPER, two R9700s (layer and tensor split, two requests at once) | llama.cpp v0.5.0 to v0.8.0 |
| [Qwen3.8-Flash-Next](qwen3.8_flash_next.md) | MoE (`qwen4exp`), experts in RAM, MoE cache, drafters; the same machines; the Swift fine-tune on two R9700s (layer against tensor split) | llama.cpp v0.6.0 to v0.8.0 |

## Engines (`type: engine`)

| page | covers |
| --- | --- |
| [Strata](strata.md) | the inference engine that is not llama.cpp: Qwen3.8-Flash-Next, Qwen4-35B-A3B, Inkling-2-Mini and NemoChonk-Nano on the R9700s (Linux, Windows in part); Strata 0.2.7 to 0.2.41, no `llama-cpp` key, nothing in bench.db |

## References (`type: reference`)

| page | covers |
| --- | --- |
| [Build pipeline](build-pipeline.md) | the entry page: the `xtask` phases, what to re-run after a change, how the OSes differ, where things land, the footguns |
| [Build prerequisites](build-prerequisites.md) | the dist layout and root, the bootstrap scripts on Windows and Linux |
| [Compiling](build-compiling.md) | the configure phase, release tag and patches, CMake options, sccache, LTO, lld, HIP targets, build parallelism, the Windows and Linux specifics, the source map |
| [Packaging and install](build-packaging.md) | the two MSIs, the split `.deb` and `.rpm` packages, `xtask install` |
| [Building on macOS](build-macos.md) | the whole macOS build, every phase (Apple Silicon, untested) |
| [Benchmarks](../benchmarks/README.md) | bench.db, the versioned method (`standard-<X.Y>`), the shipped prompts, how to query |

New pages start from [templates/](templates/) (`gpu.md`, `model.md`, `engine.md`).
