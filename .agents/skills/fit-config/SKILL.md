---
name: fit-config
description: Derive and write the best llama.cpp configuration for a model file on this node: from a GGUF (a local path, or the HF repo it names) to the instance profile entry's keys (device, split, CPU experts, context, draft, mmproj), using pai's own fit estimate. Use when asked to configure, fit, size or place a model or preset for the GPUs, before any measurement. Tuning an existing preset with measurements is the optimize-preset skill, not this one.
---

# fit-config: a model file to its best configuration

The goal, checkable: the entry `[<instance profile>/<model profile>]` holds the keys that
make the model load on this node's cards at the requested context, resident RAM kept as low
as asked, and the rendered `models@<instance>.ini` shows them.

The fit does the arithmetic: `pai model-profile download --list` reads every quantization's
GGUF headers against this machine's GPUs and prints the placement keys and the
recommendation, and `pai model-profile fit <path>` does the same for one local file's own
header, offline (step 40). The agent's job is to run it, correct its budget, write the keys, check the
render. Do not redo its arithmetic.

## Token rules

- Never parse a GGUF header yourself (no Python, no reading tensors): one `download --list`
  answers every quantization of a repo; a local file takes `pai model-profile fit <path>`,
  no network and no repo needed.
- Do not read `docs/`, `crates/` or the web during the task. The only exceptions: the
  fallback below, and a refusal naming a rule you do not know.
- One `pai instance-profile placement` call writes every key (all `KEY=VALUE` at once);
  verify with one `show` and one read of the rendered file.
- Quote every value for the shell; `override-tensor` holds no space.

## Procedure

0. Know the target: `pai instance list` (instances and their profiles),
   `pai instance-profile list` (the pool), `pai model-profile list` (the model profiles).
   The three ids: the instance `<I>`, the instance profile `<P>`, the model profile `<M>`.
1. The estimate: `pai model-profile download --list <org/repo>` (a drafter sidecar: add
   `--draft mtp|dflash|dspark`; the mmproj counts by default, `--no-mmproj` skips it).
   Every row: the quantization's size, its placement keys against this machine, what the
   fit leaves short; the report ends with the recommended quantization and the assumptions.
   Take the recommended row, or the user's quantization; read its placement keys, do not
   recompute them.
2. Correct the budget. The fit sizes against each card's TOTAL memory minus a 2 GiB
   reserve and knows nothing already running. Subtract, per card: what the other instances
   hold, and about 1,000 MiB of ROCm runtime per card the new process opens (how to read
   both: optimize-preset section 3). Keep at least ~500 MiB free after the prefill. Short:
   move experts to CPU, then lower `ctx-size`, then `ubatch-size`, in that order.
3. Write. The model profile must exist: `pai model-profile download <org/repo>:<QUANT>`
   fetches it and creates the profile (a file already on disk keeps its profile). Then the
   Shadow, if the entry is not there yet (`pai instance-profile show <P>` tells):
   `pai instance-profile --instance <I> add <P> <M>` (`--from-profile`/`--from-model`
   copies a working entry's keys instead). Then every key at once:

       pai instance-profile --instance <I> placement <P> <M> 'device=ROCm0,ROCm1' ...

   The keys: the row's, corrected by step 2 and the table below. A download's
   `--instance-profile` already saved the fit's placement (since ecbc50da): correct it with
   this call where the table below says so.
4. Check: `pai instance-profile --instance <I> show <P>` (the entry), then read the
   rendered section in the instance's `models@<I>.ini` (read only). The manager re-checks
   the memory at the render and refuses with a reason; a refusal means back to step 2.
   `pai` answers with the restart notice: never restart, load or bench without the user's
   go-ahead.
5. Report: the keys written, one line of the per-card budget math, what is unverified (no
   load happened), the tuning levers in order.

## What the fit does not do (correct it yourself)

| need | keys |
|---|---|
| experts on chosen blocks, per card | `n-cpu-moe` counts from block 0 only; `override-tensor = blk\.(A\|B)\.ffn_(up\|down\|gate\|gate_up)_(ch\|)exps=CPU` (grammar: `crates/app/src/tensor_override.rs`; no space, matched with `regex_search`) |
| resident RAM minimal | `load-mode = mmap`, `no-host = true`, `repack = false`, `op-offload = false`: the CPU part maps from file, never anonymous. On ROCm the uploaded pages are pinned by the runtime (eviction stalls, ~1.5 s per GPU per hour on a 0.6B model, measured; unmeasured on large ones): say the trade-off |
| drafter | `device-draft = <card>` (always name it on a split), `n-gpu-layers-draft = 99`; the draft's compute scales with the target's ubatch: `spec-draft-n-ubatch = 32` when memory is tight |
| vision | `mmproj-offload = true`, `mmproj-device = <card>`: the mmproj loader does not mmap; on CPU it is anonymous RAM and a slow ViT; on a card its weights and compute buffer are expert layers left on CPU, so ask whether the use needs vision before fitting a MoE model that does not fit whole (measured on the CPU with NemoChonk: `docs/amd_ai_pro_r9700.md`, section 4) |
| cards chosen | `device = ...` explicit when the server profile carries no `Devices` (else every card, the iGPU included, joins the split) |
| context | `ctx-size`, `parallel`, `kv-unified`, `kv-unified-per-slot`, `cache-type-k/v`; `fit = off` once the context is set by hand |

Two refusals of the estimate itself: a looped architecture (`*.loop.*`) whose split the
estimate does not model; an engine too old for the architecture (check
`llama-server --version` against the model's requirement: the keys write, the load waits
for the engine).

## Fallback: the fit verb's answer is not enough

Run `pai model-profile fit <path>` first (step 40): it is the same estimate a download
gets, for the file's own header. Hand-compute only when that answer is not enough (its
known gaps: the looped architectures, what was measured in `git show 5678e943:PLAN.md` step 16; the budget ignores what runs).
The expensive path, last resort. Read only the sources of the formulas:
`crates/app/src/hf_fit.rs`'s module header (what the estimate assumes, its constants),
`crates/core/src/gguf_shape.rs` (`shape_of`, `kv_per_token`, `full_gpu_bytes`), and
compute the three numbers: the per-card weight bytes after the split, the KV bytes at the
context, the budget of step 2. Say in the report that the numbers are hand-computed.

## Hard rules

- No restart, model load, benchmark or engine install without the user's go-ahead.
- Before the first write of the task, back up what the manager will write, timestamped:
  `sudo cp -p` of `instance-profiles.ini`, `models.ini` and `models@<I>.ini` in the
  engine's config dir, and of `/etc/private-ai/model-profiles.ini` (names and sampling).
- Touch only this task's entry: no other instance's profile, no server profile's
  `Devices`.
- Tuning once measurements exist is `optimize-preset`, not this skill.

## Keeping this skill true

It names: the `pai` verbs of the procedure (`instance list`, `instance-profile
list/add/show/placement`, `model-profile list/download/fit`, the download's `--list`,
`--draft`, `--no-mmproj`, `--instance-profile`), the fit's estimate (`pai-app`
`hf_fit`: its constants, the placement it returns, the download's profile), the
manager's render and its memory check at the render, the key validity of `pai-core`
`checks.rs` and the override grammar of `tensor_override.rs`, and the budget reads
of `optimize-preset` section 3. A change to any of them changes this skill in the
same commit (AGENTS.md, "Skills").