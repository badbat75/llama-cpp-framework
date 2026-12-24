---
title: Strata
type: engine
status: draft
engine: strata
gpus: [AMD Radeon AI PRO R9700]
platforms: [linux, windows]
updated: 2026-12-24
---

# Strata: configuration reference (draft)

Reference for [Strata](https://github.com/Niko1221/Strata), an inference engine of its own (not llama.cpp) that serves
Qwen models, Inkling-2-Mini and NemoChonk-Nano on AMD Radeon AI PRO R9700s, on Linux and, for part of the work, on Windows. Its settings are
`strata.conf` keys, `ENV_*` lines (environment variables the engine reads at start) and run-config JSON, not
llama.cpp's `models.ini` profile keys. Measured with Strata 0.2.7 to 0.2.41. Each row gives its date, or says "undated in the source"; the method of
a measurement is in the section that states it (the 2026-10-29 rows use an older method, [section 4](#4-profiling)).
No Strata run is in `benchmarks/bench.db`: no value on this page is in bench.db. Model facts
are in [Qwen3.8-Flash-Next](qwen3.8_flash_next.md#8-on-strata), card and host facts in
[AMD Radeon AI PRO R9700](amd_ai_pro_r9700.md).

**In short.** On Linux, on the board before 2026-12-09, for one stream: Flash-Next IQ3_S with the card then on the
chipset uplink first, holding 22 layers (`GPUS=1,0`, `LAYER_SPLIT=22`), the MTP drafter (`SPEC=4`, `--mtp --batch-mtp`), and the GPU queue settings of
[section 2](#2-settings). That gave 104 to 112 tok/s decode on three cold 43.8k-token runs, a prompt read of about 2,950 tok/s
on the second and third of them (2026-11-10), and a median of 93 tok/s over a day of traffic (2026-11-27). For two conversations at once,
`PARALLEL=2` with `--batch-mtp` and `ENV_STRATA_PIPED_MTP=1` gave 52 to 69 tok/s each (late October 2026).

**Long prompts: use 0.2.40 or later, or exact mode.** On the two R9700s, 0.2.37 and 0.2.38 in their default "fast" R9700 mode
stop on prompts of about 33,000 tokens on Swift-Qwen4-35B-A3B-Q8_K_XL, with GPU page faults (seen by hand,
2026-12-22). 0.2.40 passes them in both modes (layer split, 2026-12-23, by hand): 4 of 4 long prompts in exact mode,
8 of 8 in fast mode (`STRATA_R9700_Q4=1`), then two mixed rounds in each, with no GPU page fault. 0.2.41+pai1 passes
in fast mode (layer split, 2026-12-24, by hand, one run): 8 of 8 fresh 33,390-token prompts answered right, then two mixed
rounds, with no GPU page fault and no hang. Prefill over those 8 prompts was 2,770 tok/s on average (2,325 to 3,077,
n = 8), and 2,160 (1,882 to 2,397, n = 8) in 0.2.40's run. The machine was busy during the 0.2.40 run, so the two figures
do not compare the releases. The framework's manager sets no mode, so a `hip` Strata runs fast; if it hangs, set
`STRATA_R9700_Q4_EXACT=1` in a drop-in of the instance's unit, which the engine inherits. A 0.2.37 or 0.2.38 started by
hand needs `STRATA_R9700_Q4_EXACT=1` in its environment (in `strata.conf`, `ENV_STRATA_R9700_Q4_EXACT=1`). Upstream:
[issue #7242](https://github.com/Niko1221/Strata/issues/7242#issuecomment-7970888993).

## 1. Engine facts

- **Built and packaged per backend.** The newest release tag is built and packaged per backend: HIP for AMD, CUDA for
  NVIDIA. Its CMake refuses both in one build, and it has no Vulkan engine. On Linux, `xtask build strata --backend hip|cuda`
  and `xtask package strata --backend hip|cuda` do it ([build-compiling.md](build-compiling.md#strata-engine-build),
  [build-packaging.md](build-packaging.md#the-strata-packages-linux)); the hip build has run, the cuda one has not.
- **Versions.** The Linux machine has 0.2.41+pai1 (engine 0.1.93) installed (`dpkg -l`, 2026-12-24). The measurements
  here were made on earlier releases, from 0.2.7 (2026-10-29); each row names its release or gives its date.
- **Server.** OpenAI-compatible, on the `PORT` and `HOST` of the conf: `/v1/chat/completions`, `/v1/models`,
  `/v1/messages` (Anthropic), `/health`, `/props`, `/slots`, `/models`, `/metrics` (2026-10-29, 0.2.7). `MODEL_NAME` is
  the id clients see.
- **One model per server, set at start.** A model change is a restart, and a restart drops the requests in flight (one
  ended in error on 2026-10-29). Restart when `/metrics` shows every slot idle.
- **API key and the Host check.** Without `API_KEY`, a request by host name gets 403; with a key, the check is off. A
  proxy in front must still forward `Authorization: Bearer <key>`, or Strata answers 401 (2026-10-29).
- **Launch.** `strata-start` turns `strata.conf` (`KEY=value`) into the server's JSON and runs it; `--dry-run` writes the
  JSON only. Each `ENV_<NAME>=value` line reaches the engine's environment. `PROFILE=<file>` takes the model part from a
  run-config JSON (the one `strata serve --profile` takes), and the conf then gives only the service keys; `ANSWER_ROOM=off`
  lets thinking use all of `max_tokens` (the README, read 2026-12-16).
- **A transient unit vanishes on stop.** A `systemd-run --user` unit is removed by `systemctl --user stop`, so its start
  command must be run again (2026-11-19). A system unit is restarted with `systemctl restart`.
- **Expert tiers.** The routed experts of an MoE model sit in VRAM (the expert cache), in RAM (the RAM tier), or, when
  neither holds them, on SSD. The cache is sized once at start from the free VRAM less `--vram-reserve-mib`
  (`--vram-reserve-later-mib` on the later card). The reserve is not kept free afterwards: the start log prints the VRAM
  left, "N MiB of VRAM free with everything loaded" (read in the engine's source, v0.2.13.1, 2026-11-10).
- **Layer split.** `LAYER_SPLIT=K` puts layers 0 to K-1 on the first card of `GPUS`, the rest with the head and the
  drafters on the second. A card on the slower link keeps its layers' experts in VRAM only up to a count
  ([section 2](#2-settings)); past it, expert traffic crosses that link on every token.
- **Drafter.** The MTP head comes from the model's MTP tensors, built by Strata's own setup. `--spec 4` drafts 3 tokens
  per window (read in the 0.2.22 source), and 1.75 of them were accepted per window (2026-11-27).
- **Conversation cache.** A finished conversation is kept in RAM so its next turn re-reads only the new tokens. Parking
  is skipped when free RAM is under the snapshot plus `--conversation-cache-min-free-mib` (the floor, the configuration key `conversation-cache-min-free-mib`; 2,560 MiB by default
  in the source, and the 2026-11-10 Linux conf sets 1,024). Under load a snapshot that does not fit is skipped and the conversation is re-read from zero (2026-11-09).
- **Conversation snapshot fault.** Copying a conversation snapshot failed with `an illegal memory access was encountered`
  on Qwen4-35B-A3B: once on 2026-10-30 (UD-Q4_K_XL, after a park and a manual stop, not clear which) and twice on
  2026-12-20 (Swift-Qwen4-35B-A3B-Q8_K_XL, `q4_lite`, Strata 0.2.33, at 13:51:51 and 14:05:16), both with no stop around
  the error. The kernel log in the same second showed a GPU `[gfxhub] page fault` (SDMA client) in the `strata` process;
  the 14:05:16 fault matched the 2026-11-23 signature (SDMA0, `GCVM_L2_PROTECTION_FAULT_STATUS:0x00A01A31`) and
  `ENV_GLIBC_TUNABLES` was not set (the Strata configuration has no `ENV` lines). After the 14:05:16 error the engine
  exited (exit code 1) while the unit stayed active; a request at 14:30:05 restarted the engine, and a manual restart at
  14:30:43 was ready at 14:30:54 (context 262144), with no further page fault in the kernel log (service journal and
  kernel log, read 2026-12-20; not in bench.db).
- **Other engines (shapes).** Hy4-Flash (`strata-hy4`), Inkling-2-Mini (`strata-inkling`) and Qwen4-35B-A3B
  (`strata-q4-lite`, the `q4_lite` shape) and NemoChonk-Nano (`strata-nemochonk`) are separate engines, found by the Terminal in the service user's component
  folder. The `q4_lite` shape runs from `strata.conf` with the `ENGINE` and `ARCH` keys (2026-12-09) or from a `PROFILE`
  run config. Inkling was started with `strata launch` (0.2.23, 2026-11-30); no conf key for its shape was recorded.
- **Inkling fast mode.** The engine source (0.2.23) turns fast mode on by default on a verified R9700 (gfx1201, at least
  28 GiB, a card named R9700). The gate passed on this machine (2026-11-30; `mode=FAST` in the engine log).
- **The machine.** Two R9700s (gfx1201, 32 GB each), a Ryzen 9 9900X and 59 GB of RAM (2026-10-29, 2026-12-09); Linux 7.0.
- **Two boards.** Until 2026-12-09 the second card sat behind the CPU-chipset uplink, which trained at x4 or x2 depending
  on the boot. From 2026-12-09 both cards sit on the CPU's Gen5 x8 slots (sysfs). Rows dated before 2026-12-09 mean the
  earlier board; the card facts are in [the card page](amd_ai_pro_r9700.md#2-device-facts).
- **Windows.** The Windows port ran from 2026-11-06 with the same settings where they exist. The HIP runtime there sorts
  devices by index, so the chipset card is always the first stage, whatever `GPUS` says (the engine's start lines,
  2026-11-09). Windows rows are in [section 2](#2-settings).
- **A day of traffic (not a benchmark).** 2026-11-26 22:29 to 2026-11-27 22:33 on Linux, Strata 0.2.22, the Flash-Next
  IQ3_S file: 18,521 requests, 98.6% of their input tokens from the conversation cache, 1.38 M output tokens, a decode
  median of 93.3 tok/s, 69.9% of MTP drafts accepted. Power over 9.1 hours (per-minute GPU and CPU counters, no wall
  meter): 172 W and 107 W on the two cards, 96 W for the CPU (2026-11-27).

## 2. Settings

Settings are grouped by setup. A key not listed is at Strata's default. The evidence column holds the headline
comparison; what it means follows each table.

### Qwen3.8-Flash-Next, IQ3_S file, two R9700s on Linux (2026-11-10 config)

| key | value | evidence |
| --- | --- | --- |
| `GPUS`, `LAYER_SPLIT` | `1,0`, `22`: the card on the chipset uplink first, 22 layers on it | at a 5,376 MiB reserve on both runs: prefill 3,087 against 2,401 tok/s at 22 and 26 layers; decode 100.8 against 96.9 at equal acceptance (reps 2-3, 2026-11-10) |
| `SPEC`, `SPEC_MIN_P`, flags | `4`, `0.5`, `--mtp --batch-mtp` | 1.75 drafts accepted per window; 79 to 87% of drafts accepted on the quick bench, 69.9% over a day (2026-11-10, 2026-11-27) |
| `PARALLEL` | `2` with `--batch-mtp` and `ENV_STRATA_PIPED_MTP=1` | two streams 52 to 69 tok/s each (one pair 51.9 and 65.2), against 30 to 46 without `--batch-mtp` (late Oct 2026, undated in the source) |
| `--resident-budget-gib` | `20` | 20 and 22 measured the same on this layout: the RAM copy is 12.56 GiB, above both budgets (2026-11-10) |
| `--vram-reserve-mib` (first card) | default, 700 | 700 keeps all 11,264 expert slots of 22 layers; 5,376 cut them to 10,010 (2026-11-10, reserve kept at 700) |
| `--vram-reserve-later-mib` | `1194` | the second card's reserve in the 2026-11-10 config (2026-11-10) |
| `--conversation-cache-mib`, `-slots`, `-min-free-mib` | `12288`, `4`, `1024` | 12 GiB parked a 147,508-token conversation in 575 ms with no eviction; 20 GiB parked nothing under load (2026-11-09) |
| `ENV_STRATA_RESIDENT_PIN` | `1` | with `0`, expert RAM was swapped under memory pressure and decoded at a median of about 38 tok/s (2026-11-24) |
| `ENV_GPU_PINNED_MIN_XFER_SIZE` | `1000000` | per-request queue evictions stopped; decode median 63.5 became 77 to 95 tok/s (production traffic, 2026-11-24) |
| `ENV_HSA_USERPTR_FOR_PAGED_MEM`, `ENV_HSA_SVM_FOR_PAGED_MEM` | `0` and `0` | 0 evictions from 2026-11-24 20:41 through two Playwright (browser) runs, against about 4.4 a minute with the pin alone |
| `ENV_GLIBC_TUNABLES` | not set | `glibc.malloc.hugetlb=1` caused `illegal memory access` crash loops (2026-11-18 to 11-23); the 2026-12-20 snapshot faults happened with it unset |
| `KV`, `MAX_CONTEXT` | `int8`, `262144` | 1.87 GiB per slot per card at 262,144 tokens (late Oct 2026, undated in the source) |
| `VISION`, `MMPROJ` | `gpu` with the Swift mmproj, only when pictures are needed | the reader holds 1.3 GB of the first card, the expert cache falls from 12,570 to 11,822 slots (Strata 0.2.7.1, late Oct 2026, undated) |
| `ENV_STRATA_PIPED_READ_PIECE` | `16384` | another conversation decoded about 1,075 tokens during a 77k cold read, against 210; the read took 88 s, against 56 s (2026-10-30) |

The layer split is the largest lever here. On the chipset card the expert cache holds every expert of 22 layers (11,264
slots, 22 times 512) at the 700 MiB reserve. At 26 layers it holds 9,195 of 13,312, the rest crosses the link, and
prefill is 22% slower (both runs at a 5,376 MiB reserve: the 26-layer run's free VRAM, 2,794 MiB, is that config's). The same sweep on Windows (2026-11-09) gave 2,103 and 2,109 tok/s at 22 against 1,810 and 1,811
at 24 on a 98,680-token prompt, decode unchanged. The value 21 is the next to measure ([section 5](#5-not-yet-measured-placeholders)).

Two conversations at once with the real client were measured on 2026-10-30 over 76 minutes and 116 requests: 285 of
293 prompts reused their cache, decode median 49 tok/s per conversation and 59 tok/s for both together, 71% of MTP
proposals kept. The settings then were `--trim-stage-weights` (expert residency 86% to 94%), `--batch-mtp`, the
piece size above and a 5,376 MiB conversation cache; the 2026-11-10 config replaced them with the 12,288 MiB cache.

### Windows, two R9700s (Strata 0.2.11 to 0.2.13, 2026-11-06 to 11-09)

The same file and keys as the Linux rows where Windows has them, with `GPUS=1,2` (the chipset card first).

| key | value | evidence |
| --- | --- | --- |
| `ENV_STRATA_HIP_WMMA` | `1` | decode 82.7 and 79.6 to 88.3 and 88.9 tok/s (+10%) on a 79k cold prompt; prefill unchanged (2026-11-07) |
| `ENV_STRATA_WDDM_BUDGET`, `--vram-reserve-mib` | `0`, `1400` | prefill 1,605 to 2,179 tok/s (+36%); expert residency 82% to 90%; 1,357 and 1,158 MiB free, no warnings (2026-11-07) |
| `LAYER_SPLIT` | `22` | 22 against 24: prefill 2,103 and 2,109 against 1,810 and 1,811 tok/s, decode unchanged (2026-11-09) |

With these the Windows run reached 3,595 and 3,617 tok/s prefill and 90.4 and 85.5 tok/s decode on a 79,016-token
prompt (2026-11-07), against Linux's 3,384 to 3,579 and 90 to 92.6 on a 43.7k prompt, the Linux rows of section 2
(Strata 0.2.11 against 0.2.7: not isolated). The probe at each start must read about 7.0 GB/s for the chipset card; 3.3 to 3.6 GB/s
is an uplink at x2, as the kernel showed on a Linux boot (2026-11-10, [card page](amd_ai_pro_r9700.md#2-device-facts)).

### Qwen4-35B-A3B on two R9700s (q4_lite engine, from 2026-12-09)

Measured with Unsloth's UD-Q8_K_XL file (Strata's pack) on the `q4_lite` engine. These are the settings of the
run, not the current service: the service runs another file from 2026-12-14 (below).

| key | value | evidence |
| --- | --- | --- |
| `GPUS`, `LAYER_SPLIT` | `auto` over both cards | experts 14.4 GiB in RAM, 28.0 and 29.7 GiB of VRAM, RAM 41 to 45 GiB in all; load 35 s (2026-12-09) |
| `PARALLEL`, `MAX_CONTEXT`, `KV` | `4`, `262144`, `int8` | four 262,144-token slots; 4 short requests at once 47 to 48 tok/s each, 186 total (2026-12-09) |
| `SPEC`, `SPEC_MIN_P` | `3`, `0.5` | drafts accepted 63 to 65% (2026-12-09) |
| `--prefill`, `--expert-cache`, `--vram-reserve-mib` | `2048`, `auto`, `256` | the settings of the run; no comparison recorded (2026-12-09) |
| `NCCL_SOCKET_IFNAME` | `lo` | set in the run (2026-12-09) |
| `VISION`, `MMPROJ` | `gpu`, Unsloth's mmproj | a four-colour test image was read right on the first card (2026-12-09) |
| Loop | run-config key `qwen4_loop` only | `args` flags are dropped without a message; `loop_passes: 3` is refused ("expected 1 or 2"); decode 49 to 59 tok/s, not benched (2026-12-09) |

Since 2026-12-14 the service runs the Swift UkisAI Q8_K_XL file through a `PROFILE` run config with images on; the
config's keys are not recorded in this page. On 2026-12-09 the settings `--mmap-experts`, `--conversation-cache-mib 16384` and `--conversation-cache-slots 7` were
added: 48 GiB of RAM available, against 16.5 before. A first look over 7 requests read prompts at 7.3k tok/s and decoded at
86.6 tok/s, against 4.75k and 92 before: too few requests to be a measurement ([section 5](#5-not-yet-measured-placeholders)).

### Inkling-2-Mini SQ-20, one R9700 (2026-11-30, `strata launch`)

| placement | evidence |
| --- | --- |
| `--context 32k --parallel 1 --vision off` (smoke run) | VRAM 21.8 GiB with the model, the drafter 612 MiB; chat decode 87.5 tok/s, with thinking on (2026-11-30) |
| `--context 262144 --parallel 1`, KV FP16 (native at one slot) | prefill 798.9 tok/s on a 231,050-token prompt; decode 28 to 32 tok/s at full context; VRAM 29.3 of 32.6 GiB |
| `--context 250k --parallel 2`, KV FP8 (chosen by the engine) | two 144,050-token sessions both answered their planted amount exactly; prefill about 407 tok/s per stream with both running |
| drafting `dflash2` (the default; probed at each placement) | probe 1.34x at one slot (code 1.73x, chat 1.03x); kept, the gate is 1.10x (2026-11-30) |

The model file is 19.37 GB (`Inkling-2-Mini-SQv2-20.strata`), with its drafter `dflash2.safetensors` beside it (0.55 GB).
Thinking counts against `max_tokens`: a 500-token cap ended one code answer inside its thinking, and 900 finished it.

KV memory follows the engine's own line: KV MiB = slots x context x 0.0322 (FP16) or x 0.0161 (FP8), against 13,542 MiB free on
the first card after the model and drafter (2026-11-30).

Preliminary verdict (2026-11-30, two windows and one smoke run; not a recommendation): one deep session fits (262k with
drafting on, or two light sessions); the drafter serves one request at a time, so parallel streams lose it; concurrent decode
at long context was not measured to a finish. Flash-Next stays the model for several sessions at once.

### NemoChonk-Nano-95B-A7B, one R9700 (2026-12-23, Strata 0.2.38+pai3, engine 0.1.90)

A first look, not a benchmark and not a comparison of engines: two runs on card 0 while other jobs were compiling
(load average 22 to 30 in the first, 16 to 22 in the second). Figures were read by hand from the engine log and the
node, not recorded in bench.db. The file is the Ultra pack; the settings are the `hip` package's `nemochonk` shape.

| key | value | evidence |
| --- | --- | --- |
| `gpu` | `0` | one engine takes one card |
| `ram-gib` | `0` | 0.00 GiB of pinned or pageable expert RAM; available host RAM never below 32.3 GiB |
| `max-context` | `131072` | 7,496 hot experts (52% of them) in 23.59 GiB of VRAM; 32,319 to 32,456 of 32,624 MiB used |
| `conversation-cache-slots`, `conversation-cache-mib` | `7`, `16384` | one 8,473-token conversation parked in 218 MiB |

Keep `ram-gib` at 0: a value above 0 is not a limit. The engine pins that much, then fills the free RAM with more
experts down to about 4 GiB (read in Strata's source, not measured).

The server answered about 22 s after the start (engine load 14.8 s), with no amdgpu fault in the kernel log.

| run 1 and run 2 | first token | prompt read | decode |
| --- | --- | --- | --- |
| 35-token prompt | 1.13 s, 0.74 s | n/a | 43, 42 tok/s |
| about 8,060-token prompt | 7.1 s, 10.4 s | 1,198, 824 tok/s | 56, 44 tok/s |
| follow-up of the long one (8,365 of 8,380 and 8,353 of 8,368 tokens reused) | 0.12 s, 0.15 s | n/a | n/a |

## 3. Choices that look better than they measure

| option | result |
| --- | --- |
| NemoChonk on two R9700s (`--peer-device`, a second card for experts) | not available: CUDA only, and the HIP build says so and goes on with one card (read in the 0.2.41 source, not run; upstream [issue 10334](https://github.com/Niko1221/Strata/issues/10334): on CUDA the launcher plans one card too) |
| `--ple-io ram` (the n-gram table in RAM) | no measurable gain; the table was already in the page cache (2026-10-29, old method) |
| `LAYER_SPLIT=18` (the chipset card holds all its experts and 4.3 GiB of VRAM stays free) | the RAM copy overflows: prefill about 580 tok/s against 2,100 at 22, and the other experts are read from SSD on every chunk (2026-11-09, Windows) |
| `--resident-budget-gib` below the RAM copy | binds: experts that fit nowhere are read from SSD on every chunk; above the copy it changes nothing (2026-11-09, 2026-11-10) |
| `ENV_STRATA_RESIDENT_PIN=0` (pageable expert RAM) | under memory pressure the expert RAM is paged out and decode falls (a median of about 38 tok/s on Linux, 2026-11-24); kept at 1 (2026-11-09, 2026-11-24) |
| 20 GiB conversation cache | parked nothing under load (commit at 98% of the limit); 12 GiB parks (2026-11-09, Windows) |
| embedder (Qwen3-Embedding 0.6B) at context 65,536 on the chipset card | VRAM overflowed into system RAM: decode 19 to 31 tok/s at any context length; at 16,384, 75.6 tok/s (2026-11-09) |
| `PARALLEL=2` with the RAM budget at 35 GiB | nothing parks, every turn re-reads its prompt (80 to 156k tokens in 55 to 158 s); budget 28 fixed it (2026-10-30) |
| `PARALLEL=2` with `--batch-mtp`, last card at 204 MiB free | the engine crashed (`illegal memory access`, hipBLASLt error 700); `--vram-reserve-later-mib 1264` left 768 MiB and no crash since (2026-10-30) |
| `ENV_STRATA_PIPED_READ_PIECE=16384` | kept for the other stream's latency; with nothing else decoding the read is about 5% slower (2026-10-30) |
| UD-Q4_K_XL instead of IQ3_S | prefill 1,536 to 1,582 tok/s against 3,263 to 3,497 (-55%), decode 64 to 68 against 90 to 93 (-28%); IQ3_S kept (2026-10-30; not in bench.db) |
| temperature 0 with the drafter on | drafts accepted look higher; 0.2.20 and 0.2.21 ran requests with no sampling as greedy (release notes), so decode was 101.8 against 94.0 tok/s on 0.2.22 at temperature 1; temperature 1.0 kept (decision 2026-11-26) |
| `ENV_STRATA_HIPBLASLT_TABLE=on` on Windows | a no-op: the installed 10.1.0 dist has no gfx1201 table for hipBLASLt 100401; left unset (2026-11-09) |
| `ENV_STRATA_PIPED_CONCURRENT=1` (concurrent prompt read beside pipelined groups) | the engine turns it off beside an expert source that stages its blobs (here the GGUF file tier), so it did nothing; removed (2026-11-09) |
| Qwen4 Ultra (`strata-q4-lite`, all experts in VRAM on one card) | decode 91 to 95 tok/s alone, but 22 tok/s each and 89 total with four short requests; with two sessions each turn re-read its prompt (upstream issue 8991); ruled out 2026-12-09 |
| Qwen4 UD-Q8_K_XL, 4 slots of 262,144, both cards | chosen 2026-12-09: prefill 4,244 to 9,329 tok/s at 43k to 115k against Ultra's 1,166 to 1,280; decode 75 to 79 |
| `--conversation-cache-mib` on `strata-q4-lite` | accepted and not used yet (2026-12-09): only per-replica prefix reuse |
| Inkling, four slots of 262,144 | refused by the launch planner: the conversations alone need 62.7 GB against one card's 34.3 GB; the two-card split does not pool them (2026-11-30) |
| Inkling, two streams | 49.4 and 49.5 tok/s each, drafting off with two active requests; one stream with drafting 66.6 tok/s (2026-11-30) |
| Inkling, KV FP16 at two slots | 200k tokens against 250k with FP8 (the engine's choice): FP16 costs about a fifth of the context (2026-11-30) |
| Inkling, a second request on a finished 231k prefix | no cache hit: all 231,035 tokens re-read, 317 s (2026-11-30) |
| Inkling, two streams of 144k with 600-token answers | not finished in 590 s (the client's limit); concurrent decode at that length is single digit per stream, estimated, not measured |

## 4. Profiling

Find where the time goes before changing a setting. First Strata's own switches, which print into the server log and
need no rebuild; a profiler only when they point at a kernel. Some switches add synchronisation, so take speed figures
from runs with every switch off, and remove the lines afterwards.

| `strata.conf` line | what it prints | what it tells |
| --- | --- | --- |
| `ENV_STRATA_DECODE_TIMING=1` | where each decode window's time goes (GPU wait, experts, draft) | whether decode waits on experts kept in RAM |
| `ENV_STRATA_VERIFY_PROFILE=1` | the verify window by part | the share of experts, dense projections and head |
| `ENV_STRATA_PREFILL_TIMING=1` | where prompt-read time goes | whether a hipBLASLt tuning table for gfx1201 is worth making |
| `ENV_STRATA_SPLIT_TIMING=1` | each verify stage's host time | whether `LAYER_SPLIT` balances the two cards |
| `ENV_STRATA_DRAFT_TIMING=1` | a draft round's GPU time | whether `SPEC` pays |
| `ENV_STRATA_PIPELINE_TRACE=<file>` | each event of the pipelined batch loop | idle gaps between two conversations |

A switch is applied by a restart: stop the service when `/metrics` shows every slot idle, add the lines to `strata.conf`,
start it, then remove them. `rocprofv3 --kernel-trace --stats -d <out dir> -- <the server start command>` gives
per-kernel totals when a switch names a kernel. It needs the server in the foreground, not under systemd. Not run on
this machine (2026-11-26): whether the engine, a child of the Python server, is traced needs checking on the first run.

**Method.** The benchmark follows the `standard-1.1` spec of llama.cpp-framework (its prompts, pinned by sha256 there).
Strata's rows are not `standard-1.1` and are recorded as derived from it. The rows of section 2 that date from
2026-10-29 use an older method (43.7k tokens with a unique prefix, 512 output tokens, temperature 0, drafter on); do not
compare them with the derived rows.

| `standard-1.1` | Strata | why |
| --- | --- | --- |
| `cache_prompt: false` makes a request cold | a new `run <uuid>` first line in each cold request; check `0 reused` in the log | Strata's server has no `cache_prompt` |
| a warm slot is primed with `cache_prompt: true` | the same request sent first with `max_tokens` 1, then again | reuse is by prefix, through the conversation cache |
| `id_slot` pins a request to its slot | not used | the server picks the slot |
| `spec-type=none` turns the drafter off | a conf copy without `MTP`, `--batch-mtp` and `ENV_STRATA_PIPED_MTP` | not yet run; read the drafts in the log first |
| rates from `timings_per_token` | the `strata serve: prompt` line and the Terminal's `done:` line in the log | Strata's server has no `timings_per_token` |

The passes: `engine` (the first four prompts, temperature 0, drafter off, 3 reps, which measures speed alone),
`real` (the preset's sampling, drafter on, single and concurrent, 5 reps) and `agent` (a coding agent's step with its
prefix cached, 5 reps). The prompts are the 43k and 110k prose files, the code-writing and image files, and the agent
turn. Rules that held in the measurements: one change per run; differences under about 3% are noise unless the spread
says otherwise; the first rep after a restart reads low, so compare the later ones; nothing else on the cards while it
runs; record the Strata and engine versions and the conf without its keys. Results are on this page, not in bench.db:
`pai bench` starts llama-server itself.

## 5. Not yet measured (placeholders)

| parameter | current value | question | result |
| --- | --- | --- | --- |
| `LAYER_SPLIT` | 22 | is 21 better? (21 layers are 10,752 experts, the chipset card's next step down) | TBD |
| hipBLASLt tuning table for gfx1201 on the 10.1.0 dist | none (defaults) | does a table calibrated on this card beat the defaults on prompt read? | TBD: needs the cards to itself for a long run |
| `GPUS` and `LAYER_SPLIT` for the UD-Q4_K_XL file | 26 | the split point of the Q4 file on two cards | TBD |
| standard-1.1 rows on the current engine | the 2026-11-10 quick bench (0.2.13.1) | do the current engines match it? | TBD: needs the cards; a standard-1.1 pass on 0.2.31 |
| `--mmap-experts` with a 16,384 MiB cache and 7 slots (Qwen4, Swift file) | first look only, 2026-12-09 | prompt read and decode before and after, at the same prompts | TBD: needs a before and after measure |
| Qwen4 Loop, two replicas | decode 49 to 59 tok/s, not benched | answer quality and speed against the single-replica run | TBD |
| Qwen4 replica router (upstream issue 8991) | with two sessions, turns re-read their prompt | does a release fix it? | TBD: upstream; not fixed in 0.2.31 (checked 2026-12-15) |
| Inkling at 4 x 126k, the two-card split (`--gpu 0,1 --split-engine on`), `--retune` | 1 x 262,144 and 2 x 250k measured | the session placements a user can run, and the split's prefill | TBD: needs a measured window on the cards |
| Inkling FP8 against FP16 KV on answers | the engine's FP8 at two slots | does FP16 change the answers of the accounting fixtures? | TBD: needs the accounting fixtures |
| Inkling drafting off, and fast mode off (`STRATA_INK_R9700=0`) | drafting on, fast mode on | speed and the words of the answers, with each switch | TBD |
| Inkling: a finished 262k conversation resumed by its prefix | no cache hit on the follow-up | why (capacity, or no parking in the launch path) | TBD: upstream question |
| Inkling, two streams at 144k | not finished in 590 s | decode per stream at that length (streamed, not one response) | TBD |
| HSA pair and XFER, quiet-box A/B | production traffic only | speed with and without the pair | TBD |
| illegal memory access at a conversation snapshot (Qwen4, 2026-10-30 and 2026-12-20) | once on 2026-10-30 and twice on 2026-12-20, also with no stop around it; GPU page fault in the kernel log | cause, an upstream fix or a workaround | TBD |
| `rocprofv3` on the engine | not run | does the profiler trace the engine as a child of the server | TBD: the first run |
| NemoChonk, speed on a quiet box | first look under load, 2026-12-23 | prompt read and decode with nothing else running, beside llama.cpp's | TBD: needs a quiet box |
| NemoChonk, switching between long conversations | one 8,473-token conversation parked | what a switch costs between two long ones | TBD |
| NemoChonk images | not tried | does the vision pack fit and answer on one card? | TBD |
| NemoChonk above 131,072 context | 131,072 | what a longer context costs in expert slots and speed | TBD |
