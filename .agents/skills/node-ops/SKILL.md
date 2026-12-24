---
name: node-ops
description: Operate this node's running engines and their configuration: read what an instance serves, change a server, model or placement key through the manager, restart an instance safely, and verify the result (launched arguments, VRAM, journal timings). Use for any live work on llama.cpp@<id>, strata@<id>, the bff, the gateway or the files under /etc/llama.cpp and /etc/private-ai. Not for tuning campaigns (optimize-preset) or for building and packaging (xtask).
---

# Skill: node-ops

Rules are in `AGENTS.md`. Format of this file: `AGENTS.md`, under "Skills".

## How to

### What is on this node

- Services: `private-ai-manager` (owns every config write and check), `private-ai-bff` (:23601),
  `private-ai-gateway` (:8580, fronts every engine, `Bind = all`), `private-ai-observer`, and one unit per
  instance: `llama.cpp@<id>.service`, `strata@<id>.service`.
- The instances and what they serve: `pai instance list` (name, instance profile, port, state),
  `pai instance-profile list` (each profile, its server profile, the model profile entries it lists).
- `:8580` is the gateway, not an engine; the OpenCode agents of this repo run on it, so an engine you
  restart is the model other agents are using. The engine's own port is the instance's
  (`llama.cpp :23620` = `e3c2f44b`, `:23621` = the embedding instance, `strata :23622`).
- A `hip` Strata runs its R9700 path's own default, fast (0.2.37 and 0.2.38 hung on long prompts in it, 0.2.40 and 0.2.41 did not). If a
  long prompt hangs, set `STRATA_R9700_Q4_EXACT=1` in a drop-in of the instance's unit and restart it.
- Config, all root-owned, all the manager's: `/etc/private-ai/model-profiles.ini` is the record of
  every model profile, one for both engines (name, sampling, `reasoning-effort`; the tags in `model-tags.ini`
  beside it); `/etc/llama.cpp/` holds `models.ini` (llama.cpp's own keys of each profile, same id; Strata's
  are in `/etc/strata/models.ini`),
  `instance-profiles.ini` (the pool: one `[<profile>]` section plus one `[<profile>/<model>]` entry per
  model), `instances.ini`, `server@<id>.ini`, `launch@<id>.ini`; `/etc/private-ai/` holds `bff.ini`,
  `manager.ini`, `gateway.ini`. `models@<id>.ini` is GENERATED at the instance's start from the enabled
  entries ("do not edit" in its header): read it to see what the manager rendered, never write it.

### Which surface owns a key

Pick the surface first: the manager refuses a key sent to the wrong one, and the refusal names the owner
("`spec-draft-n-max` is the model's own: the model profile carries it, the entry of an instance profile
takes only the keys that say where the model's memory sits").

- **Placement and memory keys** (where the model's memory sits: `device`, `tensor-split`, `split-mode`,
  `ctx-size`, `parallel`, `kv-unified`, `kv-unified-per-slot`, `cache-type-k/v`, `cache-ram`,
  `ubatch-size`, `batch-size`, `device-draft`, `n-gpu-layers-draft`, `mmproj-device`, `mmproj-offload`,
  `fit`, `load-mode`, `no-host`, `op-offload`, `repack`): the entry of the instance profile, written with
  `pai instance-profile placement <profile> <model> key=value ...`. `key=` (empty) removes the key. It
  reads, changes and sends the entry WHOLE, so several keys of one change go in ONE call.
- **The model's own keys**: the model profile. The neutral ones (`display-name`, `temperature`, `top-k`, `top-p`,
  `min-p`, `presence-penalty`, `repetition-penalty`, `reasoning-effort`) are in the record, never in an engine's
  `models.ini`; the rest (`model`, `model-draft`, `mmproj`, `spec-type`, `spec-ngram-*`, `spec-draft-n-*`) in
  the engine's. `temp` and `repeat-penalty` are refused. `pai
  model-profile` only lists, shows, deletes, downloads and fits: it has NO write verb. Write them through
  the manager's `UpdateModelProfile` (`ssa(ss)a(ss)s`: profile, engine `llama.cpp` or `strata`, values, form,
  revision). `values`: every neutral key the profile is to KEEP, in neutral names, without `display-name` (a
  rename is `SetModelProfileName`); one left out is DELETED, so an empty list erases the sampling. `form`: every
  key of the engine's own `models.ini` section, one left out is dropped too. The revision is built by the
  caller, `ReadFile` gives each file raw: the engine's `[<id>]` section, header to next header, with the
  record's lines of that id added after its last non-blank line, in the record's order, as `key = value`, in the
  engine's names (llama.cpp: `temp`, `repeat-penalty`), `display-name` included. As a member of `pai`:
  `busctl --system call org.privateai.Manager1 /org/privateai/Manager1 org.privateai.Manager1
  UpdateModelProfile 'ssa(ss)a(ss)s' <id> llama.cpp <n> <k> <v> ... <n> <k> <v> ... "<revision>"` (run on
  2026-12-22 before the record existed, not since: the web UI's page is the easier way). Back up `models.ini`
  and `model-profiles.ini` first and check the result with `cmp` against the backups when restoring.
- `pai instance-profile placement` refuses `enabled`: switching which model an instance serves is
  `SetInstanceProfileShadowEnabled ssb <profile> <entry> <true|false>` over D-Bus (one call per entry),
  then a restart.
- Nothing in the framework passes environment variables to an instance: those (e.g. `KMP_BLOCKTIME=0`)
  are a systemd drop-in, `/etc/systemd/system/llama.cpp@.service.d/<name>.conf` plus `daemon-reload`, and
  they are machine config, not framework config, so say so when you report one. For a test on one
  instance, use a drop-in in `llama.cpp@<id>.service.d/` and leave the shared one alone. Without the
  variable the model process runs with `KMP_BLOCKTIME=200`, ggml's own value: on NemoChonk 0 against 200
  leaves decode unchanged and takes a cold prefill from about 7 CPU cores to 1 (2026-12-22).

### Changing and restarting

1. Read the live state first: `pai instance-profile show <profile>`, the generated `models@<id>.ini`, and
   the launched arguments (below). Back up what you are about to change:
   `sudo cp /etc/llama.cpp/<file> /etc/llama.cpp/<file>.bak-<what>-$(date -u +%Y%m%dT%H%M%SZ)`.
2. One knob per change when the point is to tell its effect; one call per change set when the point is to
   reach a known target.
3. A save does NOT touch the running engine: `pai` answers "restart it to apply". Say plainly which values
   are SAVED and which are ACTIVE; they differ until the restart.
4. Restart: `pai control restart --instance "<name or id>"`, and ONLY with the user's go-ahead. Check
   `/slots` immediately before (`curl -s "http://127.0.0.1:<port>/slots?model=<served alias>"`: under
   the router a bare `/slots` answers `400 model name is missing`): a slot with
   `"is_processing": true` is a live request, and the standing rule here is not to interrupt one.
   Nothing blocks a NEW request from arriving during the restart; say so rather than claiming a safe window.
5. The command returns before the unit settles (`systemctl is-active` can read `deactivating` for a few
   seconds), and under the router the MODEL loads at the first request, not at the restart: a `/models`
   answer with `"status": "unloaded"` means the preset is in place and nothing is proven about VRAM yet.

### Verifying

- **The arguments actually launched**: `curl -s http://127.0.0.1:<port>/v1/models` carries
  `status.args`, the child's whole command line, and `status.value` (`loaded` / `unloaded`); the same list
  is in the journal as `srv load:` lines, and in `/proc/<model pid>/cmdline` (the model process is the
  CHILD of the unit's `MainPID`, `ps --ppid <MainPID>`).
- **The model's served name is the entry's `display-name`**, what `/v1/models` lists, NOT the model profile
  id and not its own `display-name` when they differ: a request with the wrong one gets
  `400 model '<name>' not found`.
- **VRAM**: `/sys/class/drm/card*/device/mem_info_vram_used` and `_total` (the only reading that is not
  deprecated here; `rocm-smi` warns it is retired as of ROCm 10.1 and returns empty for several flags).
  Per process: `/sys/class/kfd/kfd/proc/<pid>/vram_<gpu id>`. The ggml buffer lines of the load
  (`model buffer size`, `KV buffer size`, `compute buffer size`, `mtmd_context`) do NOT add up to the
  used memory: the ROCm runtime holds roughly 1 GiB more per card it opens. Read free memory AFTER a long
  prefill, not after the load.
- **Engine timings**, from the instance's journal (`sudo journalctl -u llama.cpp@<id>`; the manager prefixes
  each line with the child's port): `prompt eval time =` and `eval time =`. The awk fields shift by one
  between them: `eval time` has ms `$20`, tokens `$23`, t/s `$30`; `prompt eval time` has `$21`, `$24`,
  `$31`. Dump the raw rows and eyeball them before aggregating, and never sum per-request latencies as if
  they were wall clock: two slots overlap.
- **Per-request facts**: `sudo journalctl -u private-ai-gateway` writes one JSON line per request (status,
  outcome `done` / `refused` / `client-closed`, backend, model, `first_byte_ms`, prompt and completion
  tokens). A fast first byte means a reused prefix, not a fast request: cache reuse is proven by the slot
  lines (`cached n_tokens`, prompt tokens minus evaluated tokens), never by TTFB alone.

### Probes and benchmarks

- Every probe or benchmark request on this node sends `"temperature": 1.0` (user, 2026-12-22), never the
  preset's default and never 0: a drafter's acceptance, and so its speed, depends on the sampling, and
  temperature 0 inflates it. With temperature 1 each run writes a different text, so compare means over
  several requests, not one. The temperature a request really ran at is in the slot's `sampler params`
  journal line, printed when the request starts (`temp = ...`): read it instead of assuming from the body.
- Record `/proc/loadavg` with every measured request and repeat a leg that ran under load: other agents'
  CPU jobs (load about 27 on 24 CPUs) slowed a decode cycle by up to 12% (2026-12-22). Do not hold a run
  until the node is quiet: a gate at 1 core stalled a test behind another build's links, while rows taken
  beside 3 busy cores were as good as the quiet ones.
- Judge a VRAM floor after the first request and a long prefill: with an MTP draft the card dips to
  150-260 MiB free for about a second between the load and the first request, whatever the settings.
- A drafter's numbers for ONE request are the slot's `draft acceptance` line; the `common_specu:
  statistics` lines add up over the model child's whole life, every request since its load.
- The ROCm tools are in the TheRock dist, not on PATH: `rocprofv3` is
  `/mnt/data/TheRock/10.2.0/linux/bin/rocprofv3`, its libraries in `/mnt/data/TheRock/10.2.0/linux/lib`
  (the newest version folder under `/mnt/data/TheRock/` if that one moved). Never search the whole
  filesystem for a tool (`find /` walks the multi-terabyte data disk for minutes): look there, or report it
  missing.
- A kernel trace of a running model: `rocprofv3 --attach` (optimize-preset section 4) with a passive
  `sudo perf record -k CLOCK_MONOTONIC` beside it; without `-k` perf's default clock runs about 7.3 s
  behind rocprofv3's timestamps and the two cannot be aligned. In the trace, `Stream_Id` tells the
  contexts apart: the target's stream per card, the MTP draft's own stream, a copy stream.
  Add `--hip-runtime-trace` to see whether decode replays HIP graphs (`hipGraphLaunch`): on this node it
  does, for the target on each card and for the draft (2026-12-22), so the microsecond gaps between
  kernels are GPU dispatch gaps inside a graph, not host launch overhead. The memory-copy CSV records no
  byte counts: infer sizes from the tensor shapes and say so.

### Reporting

Report what you measured, what you only estimated, and what is still unverified, each labelled. Name the
source (the exact command or journal line). If a change cannot be made safely, or the brief's assumption
does not hold, stop and report rather than widening the scope or guessing a value.
- Make a Strata instance: `pai instance-profile create`, `add` and `placement`, then D-Bus `CreateInstance ssssq strata <instance-profile> <label> "" <port>`; its cache, expert-RAM and VRAM plan lines are in `state/<id>/strata.log` of the service user's tree.

## Pitfalls

- `pai bench run` sends the request under the MODEL PROFILE's name, which the router does not serve: every
  leg fails with `400 model not found` (2026-12-21). On this node measure with plain `/v1/chat/completions`
  probes against the served alias unless the user asks for a recorded campaign.
- `/metrics` answers `501` here, so queue depth cannot be read from it; `/slots` shows the slots only, and
  a slot that is idle does not mean the queue is empty.
- `server@<id>.ini` and `launch@<id>.ini` are `0640 root:private-ai` and can hold `OpencodeApiKey`: read
  them with `sudo` and a key-scoped `grep`, never whole, or the secret lands in the session output.
- `perf` needs root here (`kernel.perf_event_paranoid = 4`; sudo is passwordless). In a sample of a
  llama-server, OpenMP spin-wait (`kmp_flag_64::wait`, `__kmp_hardware_timestamp`) can be 85%+ of the
  samples and is NOT the critical path: 12 threads at 60% CPU were all spinning while the GPU was the
  bottleneck (2026-12-21). Read the `rocr` signal-wait samples instead.
- `cache-ram` (the prompt cache parked in RAM) and the KV cache in VRAM (`ctx-size`) are two different
  stores: reusing a second conversation on one slot comes from the RAM cache, not from reserving its
  context in VRAM. Do not size one from the other.
- Raising `ctx-size` can push the compute-buffer allocation over the edge: the engine then logs
  `compute buffer allocation failed, retrying without pipeline parallelism` and runs the cards in series.
  It is a WARNING, not an error, and easy to miss; check for it after every context or ubatch change, and
  after the FIRST REQUEST, not after the load: with an MTP draft on (not without one, NemoChonk) the
  buffer is reallocated at the first prompt, and the
  memory of the old one was still counted as used some 20-30 ms later (2026-12-22), so the card needs free
  memory for a second full copy of the pipeline buffer.
- An mmproj or a draft (MTP) head holds a whole card's worth of VRAM on the device it is placed on
  (`mmproj-device`, `device-draft`): budget weights + its KV + its compute buffer before the first load,
  and `mmproj-offload = false` is what keeps the projector on the CPU (no `mmproj-device` needed then).
- A temporary model profile: `CreateModelProfileNamed` and `UpdateModelProfile` over D-Bus (pai has no command), then `pai instance-profile` and `CreateInstance`/`RemoveInstance`; `--instance` takes an instance's name or id, not its profile's.
- Strata's read time and its conversation-cache park and restore times are in `/var/lib/private-ai/.local/share/private-ai/state/<id>/strata.log`, not in the journal.
- Read the gateway's routes as `private-ai-bff` on /run/private-ai-gateway/admin.sock (4-byte LE length, then JSON); test polkit with `systemd-run -p PAMName=login` and `pkcheck`; run an engine on a scratch runtime with `unshare -m` binds and `setpriv --groups`.
- A llama.cpp upgrade leaves a stopped instance stopped.
- VRAM per unit without root: `/sys/class/kfd/kfd/proc/<pid>/vram_*`, grouped by the pid's cgroup. After instances are marked to start on request, the first switch comes 120 s later at the earliest.
- `DynamicPort = true` draws the port at create or save only, not at start: a held port fails the start.
- Stopping `private-ai-observer.service` leaves its socket active, so a client starts it again: check `is-active` after each run that needs it stopped.
- `sudo -u <account> -g <group>` is refused on this node: read as a service account with `sudo setpriv --reuid .. --regid .. --groups ..`.
- To try a patched libllama on one instance: a runtime drop-in (`/run/systemd/system/<unit>.d/`) with LD_LIBRARY_PATH to a root-owned copy; check the child's /proc maps (libggml* must stay in /usr/lib/private-ai). A restart loses the instance's cached conversations (SaveStateOnShutdown off): say so before asking for one.
- A libllama A/B at temperature 0 in a fixed request order repeats exactly on one build: compare tokens AND draft counts request by request before any speed.
- `SwitchStay` counts from the unit being active, the load excluded; `pai node set gateway --switch-<x> default` removes the line from `gateway.ini`.
