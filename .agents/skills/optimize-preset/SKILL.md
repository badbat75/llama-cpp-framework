---
name: optimize-preset
description: Tune one model's section of models.ini for speed (prefill and decode t/s) and GPU memory (VRAM used, headroom), measuring every change with pai bench run and recording it in bench.db. Use when asked to optimize, tune, speed up, fit, or shrink a preset, to raise its context, to rebalance tensor-split / n-cpu-moe / override-tensor across GPUs, or to pick KV cache type, ubatch-size or a speculator for a model.
---

# Optimize a preset (speed and VRAM)

Goal: for ONE preset, find the configuration that is fastest on the user's real workload
while leaving a safe VRAM margin on every card, and prove it with measurements recorded in
bench.db. Never claim a number you did not measure; never apply a value that only loaded.

## 0. Read first

- `docs/AGENTS.md` and the guides it lists: the card guides (`docs/amd_ai_pro_r9700.md`,
  `docs/nvidia_rtx4070_super.md`) and the model guide if one exists
  (`docs/qwen3.8_*.md`). Their "Settings" tables are the measured optimum per key, their
  "look better than they measure" tables are the refuted levers, their placeholder
  tables are the open questions. Start from these, do not re-derive them.
- The memory notes (VRAM headroom, per-model tuning, workload): they hold the last
  measured state of each preset and the levers still untested.
- Module headers of `crates/app/src/gpu_split.rs` (`tensor-split` is normalized over the
  blocks plus the output layer) and `crates/app/src/tensor_override.rs` (`override-tensor`: a
  regex searched anywhere in the tensor name, anchor with `^` and `$`). The old "Footguns" page
  went with the GUI: `load-mode`, `parallel` (divides the context; absent means auto 4 slots),
  the embedding table left in pinned host RAM and `spec-type` vs MTP heads are the model
  guides' and llama.cpp's own docs.

## 1. Establish the baseline

```bash
pai model-profile list            # ids, model paths, which instance profiles list each
pai model-profile show <id>       # the section as INI
pai instance-profile list         # each profile: its server profile, the models it lists
pai instance-profile show <p>     # the pool: the [<p>] section and its [<p>/<model>] entries
pai server show                 # Threads, ThreadsBatch, env knobs
pai bench query campaigns --db benchmarks/bench.db
pai bench query summary --db benchmarks/bench.db --model <name> \
  --show ctx-size,cache-type-k,n-cpu-moe,tensor-split,ubatch-size
```

Config lives in the manager's tree: `/etc/llama.cpp/` on Linux, `%ProgramData%\llama.cpp\config\`
on Windows (type-checked only there): `server@default.ini`, `models.ini` (the model profiles: the
engine's own keys; the name and the sampling are in the record `model-profiles.ini` of the framework's
config dir, `/etc/private-ai/` on Linux, as `temperature`, `repetition-penalty`...) and the instance profile pool `instance-profiles.ini` (the placement and memory
keys, in the entry `[<profile>/<model>]`), root-owned, so a hand edit needs the administrator's
rights; `settings.ini` is the per-user file, `instances.ini` is written only through the manager.
**A model profile has no switch under the manager** (IP7f, 1724495d): it is on for an instance when
the instance profile lists it. `pai model-profile enable|disable` answers its retirement text; keep
a model out of a run with `pai instance-profile remove <p> <m>` and give it back with `add`.
The `models.ini.disabled` pair is a per-user tree's only (macOS, where `pai` runs the
engine itself).
**A sweep of a placement or memory key writes the entry of the instance profile the instance
`default` runs, not `models.ini`** (IP7b, `crates/app/src/bench/sweep.rs` `write_entry`): back up
`instance-profiles.ini` too, and the model must be listed there (`no-instance-profile-model`
refuses a sweep of a model the profile does not list).
**Back up before any edit**: `sudo cp /etc/llama.cpp/models.ini /etc/llama.cpp/models.ini.bak-$(date +%Y%m%d-%H%M%S)` (the write lands in the root-owned tree, so it needs root too), and `model-profiles.ini` the same way.

Ask the user (once, only what is unknown):
- the minimum acceptable context (`ctx-size`) and slot count (`parallel`);
- the workload. Default assumption on this machine: conversations grow gradually, so
  rank by **decode deep in the context** (the long prompt, ~40k tokens) and short-increment
  prefill; cold full-prompt prefill is secondary.

Before any measurement after a reboot, check every GPU's host link: `journalctl -k -b | grep
'available PCIe bandwidth'` names the narrowest link upstream of each device, and a bridge
that trained below its width (e.g. a chipset uplink at x2 instead of x4) halves the bandwidth
of everything behind it. It reads like a driver or build regression (a tensor split's prefill
follows the slow card's host link); a full power-off retrains it. `tools/pcie-bench` measures
the link (on Linux: `hipcc -O2 -x hip --offload-arch=gfx1201 pcie-bench.cpp`, one card per run
with `HIP_VISIBLE_DEVICES`). Before blaming the software, repeat a run bench.db already holds.

Record the baseline: one live run with the long prompt and one with the short prompt,
plus the memory readout of section 3. Without a baseline there is no "faster".

## 2. Levers, in the order they usually pay

Use the model's facts (the model profile page's model info, or the GGUF header: layers,
experts, attention interval, MTP heads, `token_embd` quant) to skip levers that cannot
apply.

1. **Placement (VRAM, biggest decode effect).** Everything on the GPUs beats anything in
   RAM. Dense: `device` + `tensor-split` (layer split; the last device gets output head,
   drafter logits and sampling: give it the card with spare VRAM). Under `split-mode tensor`
   every matrix is cut by the vector and an uneven one inflates the buffers (model and KV,
   several GiB over two cards) besides loading one card more: start from `1,1`; the load
  log's `Meta()` line read per card on Swift Flash-Next (26911 MiB each, confirmed by each card's used
  memory), so read each card's share from free memory. MoE: lowest
   `n-cpu-moe` that fits, then fine balance with partial `override-tensor` moves
   (`^output\.weight$=<dev>`, single `blk\.N\.ffn_*_exps` tensors). Keep the device order
   explicit; dropping `device` can reorder the cards.
   A **looped** model (`*.loop.end` < `block_count`: Inkling-2-Mini, 24 blocks, `loop 6..18` × 3
   = 48 logical layers) cannot be balanced by a layer split: the split cuts the LOGICAL range, so
   every looped block lands on one card (measured 2026-11-29, v1.1.0 b12774, `tensor-split 1,1`
   `n-gpu-layers 999`: 48/48 blocks = 25 581 MiB on ROCm0, ROCm1 got only the 469 MiB output
   layer, 469 MiB stayed on `ROCm_Host`). `n-gpu-layers` > `n_layer_all` then turns pipeline
   parallelism on (`src/llama-context.cpp:590`) and that quadruples the compute pp reserve
   (52 050 MiB asked vs 26 641 MiB without, 32 624 MiB usable): the load dies in
   `failed to allocate compute pp buffers` after the weights fit. Budget the global layers' KV
   first (8 704 MiB for 2 slots at 262 144 tokens, q8_0). The manager's fit check models a layer
   split over `n_layer_all + 1` positions, so it passes a looped entry that does not fit
   (a known gap, `git show 5678e943:PLAN.md` step 16): for a looped model trust the load log, not the check.
   The `compute pp` reserve scales with **`ubatch-size`** (the reserve graph is
   `min(n_ctx, n_ubatch)` tokens, `src/llama-context.cpp:812`) and with the FULL-context layers, but
   it does **not** scale linearly, so never size it from a ratio: measured on Inkling-2-Mini-Q8_0
   (48 logical layers, 583 graph splits per ubatch, two cards), the compute buffer on the busy card is
   `128 tokens = 2 314 MiB`, `512 = 7 472 MiB`, `768 = 19 832 MiB` (OOM). Prefill did not scale with
   it either: **247.90 t/s at 128, 182.57 at 512**. A bigger batch is an experiment that costs a
   restart, so read the number from the log, one point per setting. `ctx-size` moves the KV
   (`n_ctx` cells x full-context layers x bytes) and the reserve only when it drops under the batch.
   `--fit on` is NO help when `n-gpu-layers` is set: the tracker aborts
   (`common_fit_params: n_gpu_layers already set by user to 999, abort`).
   An all-GPU shape (no `n-cpu-moe`) needs `split-mode = tensor` with an even `tensor-split`,
   which puts ~half of every tensor on each card and, per `src/llama-context.cpp:590`, turns
   pipeline parallelism off by itself: in layer mode a looped model has all its looped weights on
   one card, so pipeline parallelism has no second stage and only doubles the buffers.
   **Both other split modes are closed for a looped arch on ROCm** (measured 2026-11-29): `tensor`
   is refused per architecture (`LLAMA_SPLIT_MODE_TENSOR not implemented for architecture
   'inkling2_loop'`: a whitelist, `llm_arch_supports_sm_tensor`, `src/llama-model.cpp:419`), and
   `row` needs the backend to export `ggml_backend_split_buffer_type` (`make_gpu_buft_list`,
   `src/llama-model.cpp:1383`), which only SYCL and Hexagon do, so on CUDA/ROCm it silently
   degrades to whole tensors. The only all-GPU split left is **`override-tensor` per tensor**: in a
   MoE the routed experts are nearly all the bytes (Inkling: 24 786 MiB of the 25 581 MiB of
   blocks, a uniform 1 032.8 MiB per block), so move whole blocks' experts to the second card,
   `override-tensor=^blk\.(1[01]|[0-9])\.ffn_.*_exps\.weight$=ROCm1` (no `,` in the rule: the
   framework splits rules on `,`). An override also counts as a tensor override, so pipeline
   parallelism is off and the reserve halves.
   **An override is a capacity tool here, not a speed one** (measured 2026-11-29): with `split-mode
   layer` and no override, all the model's weights land on the first card (Inkling: 25 581 MiB of
   25.9 GiB), leaving ~4.7 GiB of 32.6, so the compute buffer cannot be allocated at all (6 984 MiB
   asked at `ubatch-size 256`, 19 290 MiB with pipeline parallelism on). Prefill speed does not
   follow the placement: a 28 310-token prompt ran at 182.57 t/s with 12 blocks on the second card
   and `ubatch 512`, a 10 106-token prompt at 178.95 with 18 blocks and `ubatch 128`, so the batch and
   the split are noise next to the prompt length (a 4 877-token prompt measured 247.90). A token
   walks the blocks in order, so the cards' weight reads never overlap; only a per-tensor cut puts
   both cards on the same token, and the engine refuses that for a looped arch. So: split the
   experts to make the model **fit**, then tune the batch for speed.
   With `parallel 2` a second concurrent request starves the first: 457 tokens of prefill at 36 t/s
   and 483 at 20.5 t/s while a 28k prompt held the batch, against ~180 for the long one alone. For a
   single client stream `parallel 1` is the honest setting.
   **Sizing that reserve** (Inkling-2-Mini-Q8_0, `-sm layer`, experts of blocks 0..17 overridden to
   ROCm1, `no-host`, 2026-11-29): `ubatch 128 = 2 314 MiB`, `256 = 6 984`, `512 = 13 407` on the card
   running the graph (99 MiB on the other, 397 on the host), so about **26 MiB per ubatch token**,
   which is the per-expert buffers: 128 experts x 24 blocks x ubatch x `n_embd` 2304 x 2 B. A bigger
   batch is paid there, in full, even though only 8 experts are used per token. The same model with
   the experts of 0..11 overridden instead wants only 7 472 MiB at 512, so the split depth moves the
   reserve too: measure each shape, do not carry a number across shapes.
   **The split was the prefill bottleneck, not the kernels** (measured 2026-11-29/30): the two-card
   shape (`split-mode layer` + override of blocks 0..17) ran 186-234 t/s with both cards 99% busy at
   650 GB/s of 2 660 and the graph cut into `splits = 595` per batch; the same model on ONE card
   (`device = ROCm0`, no override, IQ4_NL, `ubatch 384`) ran a 12 743-token prompt at 792-1013 t/s,
   3.4-4.4x, with `splits = 2` and a 9 664 MiB reserve. The MoE graph is fused (`build_moe_ffn` calls
   `ggml_mul_mat_id`, `src/llama-graph.cpp:1935`) and `flash_attn` was already enabled, so the cost
   was the per-batch crossings of the split, not per-expert kernels. **Measure the single-card
   fallback before tuning any two-card MoE shape.** The batch curve 178.95 t/s at 128, 197.96 at 256,
   218-224 at 512 belongs to that split layout, not to the model. A smaller quantization only helps
   by making the single-card shape FIT (IQ4_NL 16 331 weights vs Q8_0 25 581: only the former leaves
   room for the 9 664 reserve), which is worth 4x, far above its ~5% as a same-shape swap.
   `ubatch 512` does not fit the single-card shape at `parallel 2` (12 885 MiB asked, OOM at
   00:16): 384 does, with ~2 GiB of headroom.
2. **KV cache type.** `f16` decodes faster deep in context and has smaller compute
   buffers; `q8_0` only to reach a context `f16` cannot fit. It fits ~66% of q8_0's
   context, not half: measure, do not compute. `f16` is not universally available on gfx1201 (R9700):
   it works where the bundled hipBLASLt carries the kernel (Swift-1.5-Qwen3.8-27B ran `f16` KV on
   these two cards in campaign 43) and fails where it does not (Inkling-2-Mini, 2026-11-29: the engine
   loops on `hipModuleLoad failed ... TensileLibrary_..._gfx1201.co: no kernel image is available for
   execution on the device`, then `named symbol not found` and `Clearing modules and retrying`). It is
   a per-model question, so try it and read the log: a `hipModuleLoad failed` loop means back to
   `q8_0` at once, it never recovers.
3. **`ubatch-size`.** Prefill only (+5% from 512 to 1024 on dense, +3% from 512 to 768 on
   Flash-Next), decode unaffected; it costs compute buffer on EVERY card (with `split-mode = layer`
   the pp graph lands on the card that runs it: 7 472 MiB on the card holding the blocks, 23 MiB on
   the other, Inkling 2026-11-29), and the slope
   depends on the model (~0.5 MiB per ubatch token per device on the dense 27B, ~1.0 to
   1.15 on Flash-Next): take it from the `compute buffer size` lines of the last load,
   not from a constant. On MoE with experts in RAM a larger ubatch is paid in experts
   moved off the GPU: usually not worth it (`docs/qwen3.8_flash_next.md` section 8), unless VRAM
   was freed elsewhere: the mmproj and the draft hold whole expert layers' worth on their card
   (`ModelInfo` over D-Bus lists each tensor's bytes), so a text-only use that drops the projector
   brings expert layers back and pays for the ubatch.
4. **Speculator.** `draft-mtp` if the GGUF has MTP heads or a separate MTP head file
   exists (`model-draft`); otherwise `ngram-map-k` (size-m 64, size-n 12 measured best).
   Sweep `spec-draft-n-max`. Read per-rep numbers: a speculator changes the output path.
   `spec-type` takes a comma list and the n-gram types are always tried first, the draft
   model only on a step with no n-gram match: chain `ngram-map-k4v,draft-mtp` and measure
   it on a code-rewrite prompt as well as the prose one (the n-gram gain shows only where
   the output repeats the context). No code prompt ships (only the two `standard` pins):
   use a file of your own with `--prompt-file`, a `custom` run, and say so in the guide. On a reasoning model give the code leg
   `--max-tokens` large enough to get past the reasoning into the rewritten code (1536 on
   Qwen3.8-27B; at the default 256 every leg ends inside the reasoning and the n-gram stage
   reads as worthless). The n-gram draft length is its own key
   (`spec-ngram-map-k4v-size-m`), not `spec-draft-n-max`, which only sizes the model
   drafter. At temperature 1 a code leg's mean follows how much of the prompt the sampled
   reply copies (sd of 20-35 t/s on ~130): read the n-gram acceptance and the copied
   tokens per leg before calling a draft length a winner. An embedded MTP head keeps its
   KV and compute buffer on the output head's card: it can cost that card MORE than a
   separate drafter file. A separate MTP file's context is the TARGET's
   (`ctx-size`, not a draft size), so budget its weights, its KV at the full context and
   its compute buffer on `device-draft` before the first load. For a no-drafter baseline
   remove `model-draft` too: with `spec-type` unset llama.cpp reads the type from the draft
   GGUF's header and turns the drafter back on.
5. **MoE extras.** `no-host = true` with `op-offload false` (+9% prefill), `load-mode`
   per the guides (NemoChonk on two R9700s: `docs/amd_ai_pro_r9700.md`, section 4), `moe-cache-mib` off.
   A sweep puts its key back with the same value on another line: compare the files by content, not by checksum.
6. **Server-wide** (`server set`, affects every preset; ask first): `Threads` =
   `ThreadsBatch` = physical cores.

## 3. Measuring VRAM (do this for every candidate)

A load-only check is not enough: the CUDA/HIP pools grow at the first real prefill,
and by an amount that depends on the model (~40 MiB on the 4070 and ~85-170 on the R9700
with the dense 27B, ~320 and ~510 with Flash-Next-XXS at `q8_0` KV). Read memory **after
a long-prompt prefill**:

```bash
nvidia-smi --query-gpu=index,name,memory.used,memory.free --format=csv   # use memory.free: ~406 MiB is driver-reserved
for d in /sys/class/drm/card*/device; do [ -r $d/mem_info_vram_used ] && \
  echo "$d used=$(( $(cat $d/mem_info_vram_used)>>20 ))MiB total=$(( $(cat $d/mem_info_vram_total)>>20 ))MiB gtt=$(( $(cat $d/mem_info_gtt_used)>>20 ))MiB"; done
grep -E 'model buffer size|KV buffer size|RS buffer size|compute buffer size' \
  <(sudo journalctl -u llama.cpp@default --no-pager) | tail -30   # the instance's log is the journal (sudo, or the groups systemd-journal, adm, wheel); a plain file only where `pai` spawns llama-server itself (macOS: ~/.local/share/private-ai/logs/llama-server.log)
```

Windows: `tools\report-memory.ps1` (requested vs actual, spill into shared memory). For
the background sampler of section 4: `nvidia-smi --query-gpu=memory.free` for the NVIDIA
card and `Get-Counter '\GPU Adapter Memory(*)\Dedicated Usage'` for the AMD ones (one
instance per adapter LUID; free = the card's total minus it).

What the buffer lines leave out: the ROCm runtime of each `llama-server` process holds about
1,000 MiB more per card it opens, beside every ggml buffer. Read it on this node (2026-12-20,
embedding instance: `/sys/class/kfd/kfd/proc/<pid>/vram_<gpu id>` 1,509 and 1,445 MiB for 949 MiB
of buffers) and budget it per card, with what the other instances hold (`mem_info_vram_used`
before the load). A budget from the buffer sizes alone puts too many layers on the cards.

Margins to keep (free memory after the prefill):
- R9700 / ROCm: >= ~500 MB. Below ~50 MB hipBLASLt runs out and the child hangs (kill -9).
- RTX 4070 SUPER / CUDA: >= ~300 MiB `memory.free` is comfortable; ~30 MiB has worked
  but `cudaGraphInstantiate` OOM has been seen at ~400 MiB with ngram-mod. Tell the user
  the margin when it is below ~500 MiB and let them choose.
- GTT growing above idle on an AMD card means spill into system RAM: a regression.

## 4. Measuring speed: one key per sweep

```bash
pai bench run --model-profile <id> --key <key> --values '<a>,<b>,<c>' \
  --reps 3 --prompt-file /usr/share/private-ai/benchmarks/prompts/bench-prompt-43k-1.0.txt \
  --campaign <model>-<key>-<yyyymmdd> --question "<what this answers>"
```

- After any change to the bench code or the node's profiles, try one leg with `--db <scratch>` before a
  campaign; stop a run with `kill -INT $(pgrep -x pai)`, so a sweep puts its key back.
- `--db <path>` records this run in that database instead of `settings.ini` `BenchDb` (on this
  machine the public `benchmarks/bench.db`): use it for a test or unattended run; blank is
  refused; `bench query`, `answer` and `publish` keep `BenchDb` (AU5).
- `--values` with commas inside a value (`device`, `tensor-split`): separate with `;`,
  and end a single such value with one (`'16,50;'`): without a `;` the spec splits on
  `,` and sweeps `16` and `50`. `unset` removes the key for a leg. Ranges: `2..8`.
- Not every preset key is sweepable (`mmproj-device` is refused, `mmproj-offload` is
  not; the refusal lists the sweepable keys): set the key where it lives (the entry
  `[<profile>/<model>]` of `instance-profiles.ini` for a placement key, `model-profiles.ini` for
  a name or sampling key, `models.ini` for the rest), then run a
  one-leg sweep of a sweepable key (its current value) into the same campaign; the run
  records every key, so `bench query runs --show <key>` tells the legs apart even though
  their labels look alike. Launch-line levers are not preset keys at all: `Threads` and
  `ThreadsBatch` go through `server set --threads-batch N` (server-wide, every preset: ask
  first), then the same one-leg sweep records them (`ThreadsBatch` is a run parameter);
  `--poll`, `--cpu-strict`, `--prio-batch` have no server profile key, so they can only
  be screened by hand on a standalone llama-server (the "where a prefill step goes" launch
  below, plus the flag), unrecorded, and only a winner is worth adding as a key.
- Before a leg that moves experts to RAM, size the RAM: `CPU model buffer size` (plus
  `CPU_REPACK`) from a previous load, or the layer count times the per-layer size, against
  the machine's free RAM; a leg that pages (free RAM near zero, single-digit t/s on the
  warm-up) is not a measurement, stop it. A MoE cache only holds non-repacked experts, so
  with `no-host` it needs `repack = false`, and the pinned host buffer (`no-host` off) is
  impossible at tens of GB.
- Live mode restarts llama-server per leg and sends `cache_prompt: false`, temp 0.
  Temp 0 is right for every lever that leaves the drafter alone (placement, KV type,
  ubatch, threads, graphs): the output is the same text on every leg, so only speed
  differs. It is wrong for drafter levers (`spec-type`, `spec-draft-*`, `spec-ngram-*`,
  `model-draft`): greedy output is what a drafter predicts best and inflates acceptance
  far above the preset's own sampling. Sweep those with `--temp preset` and `--reps 5` or
  more, compare means (no seed is sent, so each repetition writes a different text), and
  confirm a winner on replayed real turns at the workload's depth.
  Synthetic mode (llama-bench) needs the server DOWN and cannot model the drafter,
  `ctx-size` or `parallel`: use it only for raw prefill/decode of placement or quant.
- Two keys that must move together (e.g. `n-cpu-moe` + `tensor-split`): set one by
  editing models.ini, sweep the other; or run one sweep per combination into the same
  campaign. Restart (`pai control restart`) after every manual edit: the
  router reads models.ini only at start.
- `--apply original` (default) leaves the preset as it was; apply the winner yourself
  after the memory check. After an interrupted sweep, restore with `--restore-to` (the
  value is in `~/.local/share/private-ai/bench/sweep-pending-*.json`).
- A speculator's first repetition after a restart can take another output path and read
  several t/s low (DFlash: on every leg): with a drafter, compare the later repetitions
  and use `--reps 4` when two legs are within a few percent.
- Differences under ~3% are noise unless sd says otherwise; re-run in reversed order
  (thermal drift lands on the last leg).
- Never re-measure a configuration bench.db already holds (same key values, build and
  prompt: `bench query runs --campaign <earlier>`): sweep only the untested values and
  cite the existing run as the baseline in the question and the guide. A repeat is only
  for a stated purpose (noise check, drift, a new build).
- A leg that does not load or OOMs is a result too: note the boundary (e.g. "180224 f16
  does not load").
- Swapping `device` order changes which card takes the output head, MTP head and
  sampling, so the mirrored `tensor-split` usually does not fit: size the split from the
  per-layer weights before sweeping. `llama-gguf <first shard> r` (in the build tree's
  `bin/`) lists every tensor with its bytes (each tensor twice: dedupe by name); sum per
  block, experts (`_exps`) apart, and add the output head. A split `a,b` over 48 blocks
  gives the first device blocks `0..a-1` and the second the rest plus the output layer
  (`a + b = 49`); with `n-cpu-moe N` the first N blocks weigh only their attention. Check
  the sums against the last load's `model buffer size` lines (within ~2%), then budget each
  card: weights + KV (per attention layer it holds) + RS + the compute buffer + the pool
  growth, against total minus the driver's reserve. Take the compute buffer from a load
  with the SAME KV type (`q8_0` KV makes it 874 MiB per card where `f16` takes 531 to 592,
  Flash-Next at `ubatch 512`) and the pool growth from the sampler of an earlier run of
  the same model (section 3), or the projection lands hundreds of MiB optimistic; the
  weight sums themselves came within 1 % of the log. Sweep the computed split and the next
  block up (one campaign): the one that fails to load fixes the boundary at the cost of
  one leg. Expert sizes vary per layer in mixed-precision quants, so an average misleads.
- A live run now records `run_device` (free MiB per card after the first measured prompt,
  from a `--list-devices` probe beside the running server, shown in `bench query summary`'s
  "free MiB" column): enough to rank legs, but the probe's own contexts make it read
  ~190 MiB low on CUDA and ~25 on ROCm (~400 on each ROCm card under `split-mode tensor`), so
  near a margin threshold keep the sampler below.
- A sweep restarts the server per leg, so one readout after it shows only the last leg:
  run a background sampler of free memory per card (the section 3 commands every 2 s,
  into a file) and take each leg's minimum after its load phase.
- On Windows the command line is `pai.exe`, a console executable (no `windows_subsystem`:
  `crates/cli/src/tests/split_lint.rs`), so a shell should wait for it; it has not yet run on
  Windows, so check that the prompt does not come back at once. If it does, start it with
  `Start-Process -FilePath <exe> -ArgumentList @(...) -NoNewWindow -PassThru
  -RedirectStandardOutput <out> -RedirectStandardError <err>` and wait with `$p.WaitForExit()`
  (not `-Wait`, which also waits for the llama-server the sweep leaves running); `-ArgumentList`
  does not quote an element with spaces, so wrap the `--question` text in literal double quotes.
  A sweep started twice runs both at once and wrecks both: before starting one, check
  `Get-CimInstance Win32_Process` for a running `bench run`.
- First look, on the live instance (Linux): `perf record -F 499 -p <pid>` on the instance's
  llama-server (the child of the unit's `MainPID`; `pgrep llama-server` finds the embedding
  instance first) during one `/completion` request that names the `model` (router mode refuses
  one without it) with `cache_prompt: false`, then `perf report --no-children --sort dso,symbol`:
  the experts' CPU dot kernel on top (`ggml_vec_dot_mxfp4_q8_0` for mxfp4) means the CPU expert
  layers bound the prefill; `kmp_flag::wait` is OpenMP idling, not work, so a thread's CPU% proves
  nothing; no `sched` or `gallocr` symbol means the journal's `sched_graph_realloc: graph
  reallocation` lines (INFO) cost nothing. Each card's busy share: `rocm-smi --showuse --csv`
  sampled during the request. The tracing below comes after, for the GPU side.
- Where a prefill step goes (when a lever's effect needs explaining, not for every
  run): stop the server, start a standalone llama-server with the child's argument list
  from the router's log (`spawning server instance ... with args`, without
  `--slot-save-path`) and send one `cache_prompt: false` request of the long prompt.
  CUDA side: `nsys launch -t cuda`, then `nsys start` / `stop` around the request and
  `nsys stats --report cuda_gpu_kern_sum,cuda_gpu_mem_time_sum,cuda_api_sum` (CPU
  sampling needs an elevated shell; `nsys` cannot attach on Windows). HIP side on
  Windows (the TheRock dist ships no rocprofiler): `AMD_LOG_LEVEL=3` makes the runtime
  log every HIP call with entry and return stamps on stderr (~120 MB per 43k prefill, no
  measurable slowdown): the `hipStreamSynchronize` pairs are the GPU time the thread
  waits for, the `hipMemcpyAsync` durations the blocking host-to-device copies. Each
  card's busy share: `Get-Counter '\GPU Engine(pid_<pid>_*)\Utilization Percentage'`.
  Read the copies by size: a size that repeats once per ubatch names its tensor
  (`n_ubatch x n_embd x 4` bytes is a hidden state crossing between cards, `x n_ff` a
  gate or up output split by an `override-tensor` rule, a size growing with the context
  the attention mask), and a blocking copy of tens of ms per 20 MiB is pageable memory
  on a HIP runtime (the Windows one stages at ~2 GB/s): llama pins its input buffers for
  the FIRST device only, and cross-card hops go through `malloc`. Both show up as time
  only on Windows; on Linux the runtime pins pageable memory on the fly.
  HIP side on Linux: a running instance can be traced in place (the server profile's
  `ROCP_TOOL_ATTACH`, the package's attach library and SDK, 2026-12-08): as root,
  `rocprofv3 --attach <model pid> --attach-children=false --attach-duration-msec 6000
  --kernel-trace --output-format csv -d <dir>` with TheRock's `bin` and `lib` on PATH and
  LD_LIBRARY_PATH; `<dir>` must be writable by the instance account (`/var/tmp/<x>`, mode 1777),
  or the trace is lost; the model pid is the router's child, not the router; as a normal user
  the attach fails (status 5) under `kernel.yama.ptrace_scope = 1`. Or launch the standalone
  server under the profiler (`rocprofv3 --kernel-trace --memory-copy-trace --output-format csv -d <dir> -- llama-server
  ...`), prefill once with `cache_prompt: true`, send the decode request, stop the server
  with SIGINT so the trace is written (start it from a scratch directory: it leaves a
  `.rocprofv3/` in the cwd), and analyse the window of the decode request from
  the trace's end: per card the union of kernel intervals over the wall time (on a layer
  split the cards run in series, so their shares add up), the top kernels, the copies by
  direction. The profiler slows decode ~12% on a dense model and 35-40% on a MoE with ~3000 kernels per token: it charges per kernel, so compare kernel time, not its t/s, across legs with different kernel counts. On a card without AtomicOps the kernel timestamps overlap (78-95% of kernels on the x4 R9700): the union of intervals reads far too low, use the sum of durations there and call it an estimate.
  Example of what it finds: `docs/qwen3.8_27b.md` section 6.

Read results:

```bash
pai bench query summary --campaign <campaign> --show <key>
pai bench query diff <run-a> <run-b>
```

(Add `--db benchmarks/bench.db` when `settings.ini` `BenchDb` does not already point at
the repo's database; on this machine it does.)

## 5. Safety rules

- **Warn before the first live run**: a benchmark request replaces the slot's
  conversation, and the next restart with `SaveStateOnShutdown` on overwrites that
  model's `.llamastate` snapshot. Get an OK. Applying a new KV type (`q8_0` to `f16`) or
  drafter makes the saved snapshot unloadable ("incompatible key rotation", "draft state
  ... dropped"): say so when applying; the client re-prefills the conversation once.
- When watching a sweep with a log pipeline (Monitor), `mawk` buffers piped input and so does `cut` behind a `grep --line-buffered`: use a bash `while read` loop, or the events arrive at the end, or never.
- Ctrl-C or SIGTERM on `bench run` puts the keys and the server back and exits with 130. A `sweep-pending-*.json` left behind means kill -9, a crash or a power cut: put its value back, delete the marker.
- Check the keys you believe a preset has in the load log's arguments (`spec-draft-n-max` absent means the default 3), not from memory, before writing them in a question or a guide.
- Never `pkill -f <pattern>` with a pattern that appears in your own command line; use
  `pai control stop|restart`, or kill by PID. The same self-match makes a
  `while pgrep -f <pattern>` wait loop spin forever.
- Never drop or reorder `device` on a multi-GPU preset without meaning to.
- `spec-type = draft-mtp` on a model without MTP layers fails to load.
- One preset at a time; do not touch other presets, `models.ini`, `instance-profiles.ini` or
  server.ini without asking.
- When another session may use the GPUs, wrap every GPU job (sweep, standalone server,
  profiler) in `flock` on one agreed lock file and, after taking it, wait until no other
  process holds `/dev/kfd` open (`ls -l /proc/*/fd` lists it): an unwrapped job still
  shares the cards and wrecks both measurements. A live sweep owns server.ini's `Port`.
  Use `flock -o`: a live sweep leaves the router running, and without `-o` the router
  inherits the lock's descriptor and holds the lock after the sweep exits, so the next
  `flock` waits forever (`lslocks` names the holder).

## 6. Apply and record

1. Present a table: candidate, prefill and decode (short and long prompt, mean +- sd),
   free VRAM per card after prefill, context reached. Recommend one; the user decides
   when the trade is speed vs margin or context.
2. Apply the chosen values to models.ini (a sampling key: to the record `model-profiles.ini`) and, for a placement or memory key, to the entry of the
   instance profile that lists the model (back both up first), restart, run one confirming
   long-prompt measurement and the memory readout.
3. `pai bench answer <campaign> "<conclusion with the numbers>"`, and
   `bench publish <campaign> --to benchmarks/bench.db` when the runs went to the
   working db. Scan for secrets before committing: the db is public.
4. Update the guides in the same change: the row in the model/card guide's settings
   table with "(campaign `<name>`)", fill or retire the placeholder it answers, no
   absolute paths, no em-dashes. Per-card guides stay about their card
   (no split vector of one pairing).
5. Update the memory note for that model with the new preset, the numbers, the backup
   file name and the levers still untested.
6. Update this skill (section 7) before closing the task.

## 7. Keeping this skill current

This file is the procedure, and every optimization run is a chance to correct it. Before
reporting the result, review what the run taught about the METHOD and edit this file
(`.agents/skills/optimize-preset/SKILL.md`; `.claude/skills` is a symlink to the same
file) in the same change as the guides.

Update it when the run:
- used a command, flag or check that worked and is not here (a new `bench` subcommand or
  option, a better VRAM readout, a log line that tells a fact faster);
- found a step here wrong, stale or missing: a command that changed or failed, a margin
  that proved too small or too large, an ordering of levers that misled;
- found a new lever that pays, or refuted one listed in section 2 (keep the lever's
  numbers in the guide; here only the rule and where the evidence lives);
- hit a new failure mode or safety trap (an OOM pattern, a hang, a key combination that
  fails to load);
- changed with a new llama.cpp release or `pai` version (a renamed key, a removed
  flag, a new default).

What goes where:
- **Here:** how to optimize, valid for any model and machine: steps, commands, checks,
  rules of thumb with the regime they hold in, traps.
- **The guides (`docs/`):** measured values of a card or a model, with their campaign.
- **Memory:** this machine's state: the current presets, backups, what is still untested.
  A fact that is only true of one preset never goes here.

How to edit:
- Change the section the lesson belongs to; do not append a log or changelog (git
  history is the changelog). Rewrite or delete what the run proved wrong instead of
  adding a contradicting line.
- Keep it terse and generic: cite a guide section instead of copying its numbers, keep a
  number here only when it is a threshold the procedure acts on (a VRAM margin, a noise
  level).
- Verify a command with `--help` or by running it before writing it down.
- Repo rules apply: no em-dashes, no absolute paths outside the per-user config and data
  directories already named here, no secrets. Keep the frontmatter `description` in step
  with the sections when the scope changes.
- In the final report, list what changed in the skill and why (one line each), or say
  that the run taught nothing new about the method.
