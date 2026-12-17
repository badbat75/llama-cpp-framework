# Brief 108: one Default box, no `default` option

User, 2026-12-17: "in some configurations (server and instance profiles) the default checkbox is missing; in
some it is in the list of options (remove it from there)." And, the same day: on a Strata configuration, KV
cache format set from int8 to "default" and saved comes back showing int8 (the file holds no `kv` key after
it, so the save is right; the page cannot tell an absent key from an explicit int8: `StrataEntryCards.tsx`
55 `SHOWN_DEFAULT`).

Rule (into `fe/DESIGN.md`, "Default box"): a field whose key can be left out of the file, so that the
engine uses a value of its own, shows the Default box before its control. No select lists an option
whose text is `default` (`option-default`). Two cases keep no box:

- an option that names the behaviour itself and that the save already turns into the key's removal,
  so no explicit spelling of it can come from the page (`split-mode` "layer", `no-host` /
  `load-on-startup` / `embeddings` "off", Strata `vision` "off", the device selects'
  "(auto / same as model)"): that option IS the unset state, a box would change nothing;
- a text whose absence means "none" (a file path, a message): an empty field says it.

Booleans drawn as one checkbox and always written (`Webui`, `fit`, ...) and the radio and check lists
(`Devices`, the Bootstrap interface, the GPU list) are unchanged.

No API change: a ticked box sends exactly what the option `default` sends today (llama.cpp server:
`null`, `ServerForm.tsx` 342-353; model cards: `selectSend` returns `null` at `absent`,
`ModelProfileCards.tsx` 1557; Strata: `null` for `''`, `StrataServerForm.tsx` 86-89,
`StrataEntryCards.tsx` `sendOf`). The one save change is DB108c.1's: an unticked Strata `kv` at its
shown default now sends it.

## 1. Inventory (code as of 5b15e7ff)

Legend: **box** has a Default box; **opt** has a `default` option; **miss** can be unset, has neither;
**same** an option that names the unset behaviour (kept); **n/a** never unset by the form, or a list.

### llama.cpp server profile (`ServerForm.tsx`): 20 fields

| Field | Now | Line | Unset possible | 108 |
|---|---|---|---|---|
| Base URL `OpencodeBaseUrl` | box | 1046 | yes | keep |
| API key `OpencodeApiKey` | box (No key) | 1058 | yes | keep |
| GPUs `Devices` | radios | 1070 | n/a | keep |
| CPU threads, Batch threads | box (auto) | 1154, 1167 | yes | keep |
| Max models, Memory margin | box | 1180, 1193 | yes | keep |
| MoE direct I/O `MoeCacheDirectIo` | **opt** | 1215 | yes | box |
| Web UI, MCP proxy, Save on shutdown, ROCm GTT, Profiler, GPU graphs, KV rotation (7) | checkbox, always written | | n/a | keep |
| Log level `LogVerbosity` | select, always written (`Number`, 346) | 1246 | no | keep |
| Snapshot folder `StateDir` | **miss** (placeholder) | 1271 | yes (`folder('')` is null) | box |
| hipBLASLt `RocblasUseHipblaslt` | **opt** | 1301 | yes | box |
| AllReduce `CudaAllreduce` | **opt** | 1338 | yes | box |
| Bootstrap interface | radio list (brief 72) | 1362 | n/a | keep |

### Strata server profile (`StrataServerForm.tsx`): 6 fields

| Field | Now | Line | 108 |
|---|---|---|---|
| Backend | **opt** with one build, `choose` with two (407) | 386 | special, DB108a.8 |
| Parallel, Shutdown timeout | box (key `option-default`) | 415, 428 | keep, key `field-default` |
| Allowed hosts | **miss** (placeholder) | 445 | box |
| Answer room, Close retry | **opt** | 476, 491 | box |

### llama.cpp configuration (`EntryCards.tsx` over the `ModelProfileCards.tsx` rows): 37 keys

- box (15): `ctx-size`, `parallel`, `batch-size`, `ubatch-size`, `n-gpu-layers`, `n-cpu-moe`,
  `moe-cache-mib`, `n-cpu-ffn`, `fit-ctx`, `n-gpu-layers-draft`, `kv-unified-per-slot`, `cache-ram`,
  `ctx-checkpoints`, `checkpoint-min-step`, `spec-draft-n-ubatch`.
- **opt** (10): `cache-type-k`, `cache-type-v` (`CACHE_TYPES`), `op-offload`, `repack`, `kv-unified`,
  `flash-attn` (`TRISTATE`), `lazy-mode`, `load-mode`, `spec-draft-type-k`, `spec-draft-type-v`.
- **miss** (2): `moe-cache-cpu-share`, `fit-target` (text, empty = unset).
- same (5): `split-mode`, `no-host`, `load-on-startup`, `device-draft`, `mmproj-device`.
- n/a (5): `device` and `tensor-split` (the GPU list), `override-tensor` (rule list), `fit`,
  `mmproj-offload` (checkboxes).

### Strata configuration (`StrataEntryCards.tsx`): 14 rows

- box (7): `replicas`, `max-context`, `vram-reserve-mib`, `conversation-cache-mib`,
  `conversation-cache-slots`, `adapt-every`, `adapt-swaps` (key `option-default`, 193).
- **opt** (2): `kv` (242; absent shown as `int8` through `SHOWN_DEFAULT`: the reported defect),
  `mmap-experts` (282).
- **miss** (4): `gpu`, `layer-split` (both redrawn by brief 109), `prefill`, `expert-cache`
  (placeholder `auto`; absent = auto, brief 98d table).
- same (1): `vision` (absent = off; `sendOf` never writes off).

`SHOWN_DEFAULT` is the only such map: none in `StrataServerForm.tsx` or `StrataModelForm.tsx`.

### Model profile pages (not named by the user)

- llama.cpp (`ModelProfileCards.tsx`, the renderer the configuration page uses too): 4 more **opt**
  rows, `pooling` (848), `reasoning-effort`, `reasoning-preserve`, `backend-sampling`; the text rows
  `reasoning-budget-message`, `chat-template-kwargs`, `ple` are "none" texts (no box).
- Strata (`StrataModelForm.tsx`): `shape` **opt** (522); 8 sampling boxes (key `option-default`);
  11 text rows: files, and the effort word.

Totals on the pages the user named: 30 boxes today, 17 `default` options (llama.cpp server 3, Strata
server 2 plus Backend's, configurations 12), 7 unset-able fields with neither (2 of them handed to brief
109). The model pages add 5 options.

**Recommendation (the coordinator decides): apply the rule to the model profile pages too.** The
llama.cpp model page shares the row renderer with the configuration page, so it comes with 108b at no
cost; gating it off would add code and draw one field two ways ("same task, same words"). Strata's
`shape` is one select (108c). The Strata model text rows stay boxless (files); `reasoning-effort`
(unset = the engine's own level) is the one candidate for a box, not briefed here.

## 2. Criteria

Three sub-slices, each under 12 criteria; hand the tester only its own. Test names cite `DB108x.n`
(the prefix is free in `fe/src`).

### 108a: the select with a box, and the two server profile pages

- **DB108a.1** A select field with a box is a `fieldset` named by its label (as the text Default box:
  `getByRole('group', { name })`) holding, in order, the checkbox `default` (`field-default`) and the
  select. Tab order: About, box, select
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
  [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)).
- **DB108a.2** Ticked: the select is disabled and shows the default the row knows, else an empty
  selected option; its other options stay in the list, so its width does not change. Unticked: the
  select is enabled, the empty option is gone, and it shows the option it held before the tick; for a
  field loaded unset, the known default, else the first option **(preference: unticking says "I will
  set this"; the first option is visible and the field is marked changed)**.
- **DB108a.3** No select on either server profile page offers an option whose text is `default`.
- **DB108a.4** llama.cpp: MoE direct I/O, hipBLASLt and AllReduce take the box. No key in the file:
  ticked. Ticked: the save sends `null`. No known default (their hints say "default = don't set the
  variable"), so ticked they show the empty option.
- **DB108a.5** The Bootstrap interface shows while AllReduce's box is ticked or at `nccl` (today:
  `default` or `nccl`, `ServerForm.tsx` 1359).
- **DB108a.6** Strata: Answer room and Close retry take the box; ticked, they show `on` and `off`
  (their hints: "default and on", "default and off"). Allowed hosts takes the text box; ticked, the
  input is disabled and empty, and the placeholder goes.
- **DB108a.7** Snapshot folder takes the text box: ticked, the input shows `defaults.StateDir`, empty
  when the read gives none; `server-folder-instance-default` and `server-folder-unused-default` are
  dropped. While Save on shutdown is off, box and input are both disabled (DESIGN "Dependent field").
- **DB108a.8** Strata Backend: no `default` option. One build installed and no key: the select lists
  that build and shows it, and the save sends nothing for it (the file stays without the key). Two
  builds: the `choose` prompt and its refusal `field-error-choose` stay as they are.
- **DB108a.9** Ticking or unticking writes nothing; it marks the field changed against the read, and
  Discard restores the box ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)).
- **DB108a.10** A refusal on a field whose box is ticked marks the box (`aria-invalid`, the error in its
  `aria-describedby`) and focuses it; the disabled select carries no marks (DESIGN 5.2, ruling of
  2026-12-11) ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)).
- **DB108a.11** The Strata boxes use the key `field-default` (the same English text).

Strings:

```
"strata-server-backend-hint": "The Strata build that runs the instance: HIP for AMD cards, CUDA for NVIDIA cards. Only the builds installed on this node are listed.\nWith one build installed the instance uses it even when the file names none; with two you must choose.\nKey: Backend",
```

The other hints keep their "default = ..." lines: they now describe the box named `default`.

### 108b: the llama.cpp cards (configuration page, and the model profile page if kept)

- **DB108b.1** Every select row whose options include `option-default` loses that option and takes
  the box (the 10 configuration rows of section 1, and the 4 model page rows if kept). DB108a.1, .2,
  .9 and .10 apply.
- **DB108b.2** Ticked, the select shows the empty option. A row with an `unsetNote` (`load-mode`) shows
  that note while ticked (today: while at `absent`).
- **DB108b.3** A file value the select does not list is still the extra last option (DESIGN "Select"),
  box unticked. The written-as line (124) and the full-value line (118) apply while unticked only.
- **DB108b.4** A row disabled by a rule (`enabledWhen`, `ruleLocked`: `kv-unified` under Parallel,
  `fit-target` under Fit) disables its box too; the box keeps its state.
- **DB108b.5** `moe-cache-cpu-share` and `fit-target` take the text box; ticked, the input is
  disabled and empty; `moe-cache-cpu-share`'s off note (brief 94) is unchanged.
- **DB108b.6** Ticked, a row sends what it sends today at `absent` (`null`); unticked, its value. The
  Copy settings panel (86e) sets the boxes from the copied values (a key it lacks ticks the box).
- **DB108b.7 Every checkbox is a 24 x 24 px target** (108b review, 2026-12-18: a 20 px Default box under
  the sticky Save bar's edge at 320 px failed axe `target-size` in `instance-profile-entry-moe-cache-error`,
  Firefox; any 20 px box fails the same way wherever a scroll leaves it at the bar's edge). The sheet's one
  checkbox rule (`input[type='checkbox']`, `fe/src/index.css` ~2853, shared by Default boxes, check rows
  and the GPU rows) gives the element itself at least `1.5rem` by `1.5rem` (24 px at the 16 px root),
  so [2.5.8 Target Size (Minimum)](https://www.w3.org/TR/WCAG22/#target-size-minimum) holds by size,
  not by the spacing exception. It is the element's own box that counts: axe measures the focusable
  element, so padding on the wrapping `label` does not help. **(preference: the drawn box simply
  grows to 24 px, the tick centred in it as today; drawing a 20 px box inside a 24 px element is
  allowed but buys nothing)**. The row switch (`.model-profiles-switch`, 44 x 24) is unchanged.
  What the tester pins: (1) `fe/src/HearthTokens.test.ts` **H1a.12** "the sizes that moved are the
  controls" is amended by name: the checkbox rule carries `min-width: 1.5rem` and `min-height: 1.5rem`
  (or `width`/`height` of at least that; the test reads the rule from the sheet, as it does the block
  slider's 24 px); (2) the UX check's `instance-profile-entry-moe-cache-error` passes in the three
  browsers at 320 px with the state unchanged (no scroll or masking step added), and the full check has
  no `target-size` finding. jsdom cannot measure the box; nothing else is pinned there. The geometry
  probes that measure a `label.check` band against its box (designer playbook, 2026-12-14) are re-run;
  a probe that pinned 20 px is amended in the same slice.

### 108c: Strata configuration (and the Strata model's `shape`)

- **DB108c.1** `kv`, the reported case. The `''` option goes, the box comes, and `SHOWN_DEFAULT`'s
  `kv` entry goes: an absent key no longer shows as a selected value. The box's known default is the
  engine's own, **fp16** (Strata's engine usage text: "--kv fp16|int8 ... default fp16 until gate G-C
  accepts int8"; int8 is only what Strata's launcher writes, `docs/TERMINAL_LAUNCH.md` 95, and pai
  passes no `--kv` when the key is unset, `strata_cfg.rs` FLAGS); the hint `default = int8` was wrong
  (question 2):
  - no `kv` key: box checked, select disabled showing `fp16`;
  - `kv = int8` in the file: box unchecked, select enabled at `int8`;
  - from an explicit `int8`, ticking and saving sends `kv: null`; read again, the box is checked and
    the select disabled at `fp16`, never an enabled `int8`;
  - from no key, unticking leaves the select at `fp16`, marks the field changed, and the save sends
    `kv: "fp16"`.
- **DB108c.2** `mmap-experts`: the box; ticked, the select shows `off` (the engine's own default,
  section 4).
- **DB108c.3** `prefill` takes the text box; ticked, the input is disabled and empty (Strata
  documents no default, section 4); the placeholder `auto` goes; `auto` may still be typed.
  `expert-cache`: brief 109 SG109.11 (its default is 0, the engine's own).
- **DB108c.4** `vision` keeps no box (its off is the removal; `SHOWN_DEFAULT`'s `vision` stays): no
  key and `vision = off` both show off, enabled, and Save never writes off. Pinned as is.
- **DB108c.5** `gpu` and `layer-split`: brief 109.
- **DB108c.6** (if kept) Strata model `shape`: the box; ticked, the empty option.

Strings: section 4.

Out of scope: the radio and check lists, the always-written booleans, Log level, the Strata model text
rows.

### 108d: every default named in its hint (user, 2026-12-17: "several hints are missing their default values")

- **DB108d.1** The hint of every field with a Default box (or an unset state) has a line
  "default = <value or behaviour>." stating what applies when the key is unset, from a primary source
  (table below); a framework default says so ("the framework's"); a default no source gives says
  "not documented by <engine>", never a guess. Lines such as "Empty = unset." go.
- **DB108d.2** The coder writes the proposed strings of the table into `en_US.json`; a test pins, per
  page, that each boxed field's hint contains `default =`.

- **DB108d.3 A ticked select shows the engine's known default, and unticking lands on it** (108b
  review: unticking a cache type landed on the first option, f32, which Save would write, twice the
  KV memory of llama.cpp's own f16). Each llama.cpp select row with a box carries its default from
  section 4: `cache-type-k`, `cache-type-v`, `spec-draft-type-k`, `spec-draft-type-v` f16
  (`common.h` 622-623, 370-371); `flash-attn` auto; `op-offload` on; `repack` on; `lazy-mode` auto;
  `kv-unified` off; `load-mode` none on an instance whose server profile runs on ROCm on Linux, else
  auto (the framework's rule, `service.rs` 11386-11415; where the page cannot tell, the empty option
  and the unset note as today); `pooling` and `reasoning-effort` have no single value (the model's or
  the template's own): the empty option. Ticked: the select is disabled at that option. Unticked from
  unset: the select shows that option, the field is marked changed, and Save writes it. This replaces
  DB108a.2's "else the first option" wherever a default is known; the first option remains only where
  none is.
- **DB108d.4 A ticked field never reads blank when its default is known.** A ticked number or text
  field shows the default value in its disabled input (Parallel 1 on Strata; `batch-size` 2048,
  `ubatch-size` 512, `ctx-checkpoints` 32, `checkpoint-min-step` 8192, `fit-ctx` 4096, `fit-target`
  1024, `cache-ram` 8192, `moe-cache-cpu-share` 0 and the rest of section 4's values; `max-context`
  4096, `conversation-cache-slots` 4 on Strata). Where the default is a behaviour, not a value
  (`n-gpu-layers` auto, `ctx-size` the trained context, Threads the physical cores, Allowed hosts,
  Strata `conversation-cache-mib`), the disabled input shows short default words in muted text
  (`field-default-words-*` keys, one per field, e.g. "auto: as many as fit", "the trained context",
  "localhost and IP addresses"); where section 4 says "not documented", it stays empty. A ticked select
  with no value (DB108d.3's empty option) carries the same words as its empty option's text. The words
  are display only: they are never sent, and the select's list while unticked never holds them.
  Screen readers hear them as the control's value ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)).

Table: section 4.

## 3. UX check (`fe/ux/check.js`)

A probe `default-box` (registered beside `strata-note-geometry`) returns a finding for: (1) any `main
select` with an option whose trimmed text is `S['option-default']`; (2) any fieldset whose `default`
checkbox (label text `S['field-default']`) is checked and enabled while a `select` or text `input` of
the same fieldset is enabled. Folded cards are opened first (`opens` on each card toggle), or the
probe sees nothing.

- New `server-profile-default-box-108`: `session=admin&key=shown`, `#/profiles/server/default`,
  Resources and SDK cards opened; expect
  `fieldset:has(> legend :text-is("${S['server-moe-direct-io']}")) input[type=checkbox]:checked`;
  probe `default-box`.
- New `server-profile-strata-default-box-108`: `session=admin&engines=two`,
  `#/profiles/server/strata-edge`; expect the Answer room group's checked box; probe.
- Amend `instance-profile-entry` (108b): open Hardware and KV cache; probe.
- Amend `model-profile` (108b, if kept): probe.
- Amend `strata-configuration-entry` (108c): open Context and memory; expect the KV cache format
  group's checked box and its disabled select (the stub's `a1b2c3d4` holds no `kv`; if it does, add a
  `stratacfg` variant without it); probe.

Look at the 320 px shots of the two new states: the box and the select on one line, or the select
wrapping under the box, never cut.

## 4. Default lines of the hints (DB108d)

Researched 2026-12-17 against llama.cpp **v1.2.0** (`~/.cache/private-ai/build-linux/llama.cpp`), Strata
Terminal 0.1.83 (python sources) and its engine's usage text (`strings` of
`/opt/strata/hip/engine/strata`), and `crates/core`. No `*.conf` or run-config JSON was opened.
Volatile figures (engine defaults) carry their source here; the strings may hold them.

### Already right (no change)

llama.cpp server: Base URL, API key, Batch threads, Max models (4, `common/common.h` 732), Memory margin
(0, `common.h` 733), MoE direct I/O (`src/llama-moe-cache.cpp` 1499-1510), AllReduce
(`ggml/src/ggml-cuda/ggml-cuda.cu` 1780-1787), hipBLASLt (the "RDNA4" claim has no primary source:
unverified, kept). Strata server: Answer room (on, `serve/server.py` 10316), Close retry (off, 10336).
llama.cpp rows: `n-cpu-moe`, `moe-cache-mib`, `moe-cache-cpu-share`, `n-cpu-ffn`, `op-offload`,
`repack`, `no-host`, `lazy-mode`, `fit-ctx` (4096), `fit-target` (1024 MiB), `n-gpu-layers-draft`,
`parallel`, `kv-unified`, `kv-unified-per-slot`, `batch-size` (2048), `ubatch-size` (512), `pooling`,
the cache types (f16, `common.h` 622-623, 370-371), `flash-attn` (auto), `cache-reuse`,
`ctx-checkpoints` (32), `checkpoint-min-step` (8192), the reasoning rows, sampling, image tokens,
draft and n-gram bounds (`common.h` 242-410). Strata: `replicas` (off, `serve/replicas.py` 8-13).

### Changed (the coder writes these values into `en_US.json`)

| Field | Default when unset | Source |
|---|---|---|
| Threads | the physical cores (llama.cpp's own); hybrid Intel on Linux: performance cores | `common/common.cpp` 206-220, 309-318 |
| StateDir | the instance's own state folder, the framework's | `crates/core/src/launch.rs` 441-457, `paths.rs` 290-305 |
| LogVerbosity | TRACE:4, the framework's (llama.cpp's own INFO:3) | `server_cfg.rs` 232-238, `common.h` 568 |
| Backend | the only build installed, the framework's | `strata_cfg.rs` 433-443 |
| Parallel (Strata) | 1 | `serve/server_parts/engines.py` 822-846 |
| ShutdownTimeout | 30 s, the framework's (strata serve's own also 30) | `strata_cfg.rs` 747-765, `strata_cli/cli.py` 82 |
| AllowedHosts | localhost, `*.localhost`, IP addresses | `serve/server_parts/http_api.py` 177-209 |
| n-gpu-layers | auto: as many as fit with Fit on, else all | `common.h` 507-510, `arg.cpp` 2797 |
| load-mode | none on ROCm (Linux), the framework's; auto elsewhere | `crates/manager/src/manager/service.rs` 11386-11415 |
| ctx-size | the trained context; cut to fit with Fit on | `common.h` 484, `common/fit.cpp` 218-226 |
| cache-ram | 8192 MiB; 0 on a decision model | `common.h` 670-671, `server-context.cpp` 1641 |
| max-context | 4096 (engine) | engine usage "--max-context N ... (default 4096)" |
| kv | fp16 (engine) | engine usage "--kv fp16\|int8 ... default fp16" |
| prefill | not documented | engine usage |
| expert-cache | 0 (engine) | engine usage "--expert-cache N ... DEFAULT 0" (string in brief 109) |
| vram-reserve-mib | not documented; 700 with vision on the card, the framework's | `strata_cfg.rs` 649-652 |
| conversation-cache-mib | from free RAM, up to 8192; 0 = off | engine usage |
| conversation-cache-slots | 4 | engine usage |
| mmap-experts | off: experts loaded in RAM, mapped when they do not fit | engine usage, `strata_cfg.rs` 631-633 |
| adapt-every, adapt-swaps | not documented | engine usage |
| shape | the general engine, the framework's | `strata_cfg.rs` 615-616 |
| spec, spec-min-p | not documented (setup writes 4, 0.5) | engine usage |
| Strata sampling | the model card's values for the family | `serve/server_parts/http_api.py` 654-722 |
| reasoning-effort (Strata) | none: the chat template's own | `serve/server.py` 5669-5688 |

```
"server-cpu-threads-hint": "How many CPU threads generate tokens. More won't help once the GPU is the limit.\ndefault = the physical core count (llama.cpp's own); on Linux with a hybrid Intel CPU, the performance cores only. Maximum = the logical processors of the computer running the server.\nFlag: --threads",
"server-snapshot-folder-hint": "Where snapshots go. A snapshot is about the size of the KV cache in use: it grows with the tokens actually in the conversation, NOT with Context size (a model's guide gives its size per token). Expect more on a hybrid model or with a drafter.\ndefault = the instance's own state folder, the framework's: /var/lib/private-ai/.local/share/private-ai/state/<id> on Linux, %ProgramData%\\llama.cpp\\state\\<id> on Windows. Both are on the system drive: point it at a data disk if that is tight.\nThe folder is created at launch: llama.cpp refuses to start without it.\nFlag: --slot-save-path",
"server-log-level-hint": "How much llama-server writes to its log. Each level includes the ones below it: OUTPUT:0 writes almost nothing, DEBUG:5 everything.\ndefault = TRACE:4, the framework's (llama.cpp's own is INFO:3); it records each request in the instance's log. DEBUG:5 also logs the per-tensor lines tools\\report-memory.ps1 reads.\nFlag: --log-verbosity",
"strata-server-backend-hint": "The Strata build that runs the instance: HIP for AMD cards, CUDA for NVIDIA cards. Only the builds installed on this node are listed.\ndefault = the only build installed, the framework's. With two installed you must choose.\nKey: Backend",
"strata-server-parallel-hint": "How many requests the engine works on at once (its slots).\ndefault = 1, one request at a time (strata serve's own).\nKey: Parallel",
"strata-server-shutdown-hint": "How long a stop waits for requests in progress to finish before the engine is stopped, from 0 to 300 seconds. 0 stops at once.\ndefault = 30 seconds, the framework's (strata serve's own is also 30).\nKey: ShutdownTimeout",
"strata-server-hosts-hint": "The host names the server accepts in a request's Host header, separated by commas. It stays empty unless a client calls the instance by a name.\ndefault = localhost, names ending in .localhost and IP addresses only (strata serve's own), which is what the gateway uses.\nKey: AllowedHosts",
"model-profile-gpu-layers-hint": "How many of the model's layers run on the GPU. The rest stay on the CPU: less VRAM, slower.\nSlider maximum = all layers, once the model file is read.\ndefault = auto (llama.cpp's own): with Fit to VRAM on, as many layers as fit; with it off, all layers, and a model too big for the GPU fails to load.\nFlag: --n-gpu-layers",
"model-profile-context-size-hint": "How many tokens of conversation the model can hold. Bigger = longer history, more VRAM for the KV cache. It can be divided among requests: see Parallel slots.\ndefault = the context the model was trained with (llama.cpp's own); with Fit to VRAM on, cut down to what fits, never below Fit min context. 0 asks for the full trained context and turns that cut off.\nFlag: --ctx-size",
"model-profile-cache-ram-hint": "How much RAM may hold past prompts for reuse, in MiB, so they need not be read again. Context checkpoints count against it: on a large hybrid model with long prompts and several slots, old prompts are dropped sooner than their KV size suggests.\ndefault = 8192 MiB (llama.cpp's own), 0 on a decision model. 0 = off, -1 = no limit.\nFlag: --cache-ram",
"strata-entry-context-hint": "The largest context the engine holds, in tokens.\ndefault = 4096 (the engine's own).\nKey: max-context (flag --max-context)",
"strata-entry-kv-hint": "The format of the KV cache: int8, q4_0, k8v4 or fp16.\ndefault = fp16 (the engine's own); int8 is what Strata's launcher writes.\nKey: kv (flag --kv)",
"strata-entry-prefill-hint": "How many prompt tokens are read at a time, a number or auto.\ndefault = not documented by Strata.\nKey: prefill (flag --prefill)",
"strata-entry-reserve-hint": "Memory left unused on each card, in MiB, for the system and the engine's working buffers.\ndefault = not documented by Strata; with the picture reader on the card, 700, the framework's.\nKey: vram-reserve-mib (flag --vram-reserve-mib)",
"strata-entry-conv-mib-hint": "The size of the engine's conversation cache, in RAM.\ndefault = sized from the RAM free when the instance starts, up to 8192 (the engine's own). 0 = off.\nKey: conversation-cache-mib (flag --conversation-cache-mib)",
"strata-entry-conv-slots-hint": "How many conversation snapshots the cache holds.\ndefault = 4 (the engine's own).\nKey: conversation-cache-slots (flag --conversation-cache-slots)",
"strata-entry-mmap-hint": "Map the experts from the model file instead of loading them into memory.\ndefault = off (the engine's own): the experts are loaded into RAM, and the engine maps them instead, saying so in its log, when they do not fit. on = map them. off = load them.\nKey: mmap-experts (flag --mmap-experts)",
"strata-entry-adapt-every-hint": "How often the engine re-balances which experts stay on the card, in steps; the engine's tuner uses 1 to 4.\ndefault = not documented by Strata.\nKey: adapt-every (flag --adapt-every)",
"strata-entry-adapt-swaps-hint": "How many experts it may swap each time; the engine's tuner uses 80 to 160.\ndefault = not documented by Strata.\nKey: adapt-swaps (flag --adapt-swaps)",
"strata-model-shape-hint": "Which engine program runs the model: default is the general engine, the others are special programs built for one model family.\ndefault = the general engine, the framework's.\nKey: shape",
"strata-model-spec-hint": "How many tokens the speculative draft proposes at once. Larger windows are slower when the drafts miss.\ndefault = not documented by Strata (its setup writes 4).\nKey: spec (flag --spec)",
"strata-model-spec-min-p-hint": "The least confidence, from 0 to 1, a drafted token needs to be proposed.\ndefault = not documented by Strata (its setup writes 0.5).\nKey: spec-min-p (flag --spec-min-p)",
"strata-model-sampling-hint": "The defaults for a request that sends none. A client that sends its own value overrides them.\ndefault = the model card's value for the model family (Arch; Qwen3.8-Flash-Next's card when Arch is empty); min-p 0, repetition penalty 1 and presence penalty 0 where the card names none.\nRanges: temperature and presence penalty 0 or more; top-p above 0 to 1; top-k 1 to 64; min-p 0 to 1; repetition penalty above 0.",
"strata-model-effort-hint": "The reasoning level for a request that names none, in the engine's own words, such as low.\ndefault = none: the chat template's own behaviour.\nKey: reasoning-effort"
```

The `load-mode` hint changes only its second line, to: "Default: none on an instance that runs on ROCm
GPUs (Linux), the framework's; auto everywhere else (llama.cpp's own). A value in the models file's [*]
section wins over both." (the coder edits that line of `model-profile-load-mode-hint` in place). The
`strata-server-backend-hint` here replaces DB108a's.

## 5. Questions

1. Apply the rule to the model profile pages too (section 1)? **Recommend yes.**
2. Strata `kv` default: fp16 comes from the engine's usage text, which says "until gate G-C accepts
   int8", so it may be stale. **Recommend confirming on one start with no `kv` (its log line `K / V
   cache --kv ...`) before the tester pins DB108c.1's `fp16`**; the box design does not depend on it.
