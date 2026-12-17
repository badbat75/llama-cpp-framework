# Brief 98d: the Strata configuration page and the one-model rule (S7w, slice d; user 2026-12-16)

Criteria **98d.n**. Reads `98-strata-web-ui.md` first (decisions 0.4, 0.5, 0.6, 98.7, 98.8, 98.10) and uses 98b's
field mechanics (98b.2, 98b.4, 98b.7, 98b.8). No em-dashes. Edit no code here.

Source of the keys: `crates/core/src/strata_cfg.rs` `SHADOW_KEYS` (17), `check_shadow_value`, `check_one_model`, S5
decisions 4, 6, 7; texts from `build/linux/strata-params.md` section 3 and the strata-framework `docs/findings.md`
(the conversation cache, lines 107, 203, 500 to 521).

## 0. Words and what differs on purpose

- The user's word is **configuration** (a Shadow: the model profile's form for this instance profile, `fe/DESIGN.md`
  2.1). Its page is `#/profiles/instance/<p>/models/<m>` (`InstanceProfileModelEntry.tsx`, `EntryCards.tsx`). For a
  Strata profile the page keeps its shell: heading, name pencil is not here (the entry's name is the field "Name
  clients select", brief 91, `display-name`, saved by the page's Save), the copy-from button, the Save bar. Its cards are
  Strata's, below; none of llama.cpp's (GPU distribution, Tensor placement, KV cache, Speculative decoding, Common).
- `same-as` is never shown (the page's "Configuration of <model profile>" link, existing). `split-engine` has no row:
  its one accepted value is `off` in this milestone (`strata-split-engine-off-only`), so nothing is offered to choose;
  the bff and the fe never send it.
- The keys that stayed with the model profile (files, sampling, speculation) are linked, not repeated: the existing
  sentence under the name, with `entry-strata-intro` as its Strata text.

## 1. The document and the save

`GET /api/profiles/instance/{p}/models/{m}`: the entry envelope of IP4c with the Strata keys:
`{"profile", "server", "model", "engine": "strata", "engineAvailable", "values": {<key>: <text>}, "enabled", "revision",
"name", "shadowOf": {"id", "name"}}`. `PUT` takes `{"values": {<key>: <text>|null}, "revision"}`; a key outside
`SHADOW_KEYS` is 422 `model-profile-unknown-key`; a model-profile key sent to an entry is the same 422 (the llama.cpp
`model-profile-stay-key` does not apply). `PUT .../enabled` `{"enabled": bool}` as brief 96: with a Strata profile that
already has one configuration on, switching a second on is 409 `strata-one-model` (no args, no field).
`POST /api/profiles/instance/{p}/models` on a Strata profile that has one configuration on creates the new one
**switched off** and answers `{"id", "name", "enabled": false, "running", "notConverged"}`; with none on it creates it
on (`enabled: true`). The manager's `strata-one-model` is therefore never met by an add.

- **98d.B1** The bff serves the three routes above for Strata profiles (the answer of an add carries `enabled` for
  every engine; llama.cpp's is always `true`, so its tests are unchanged). Dependency for the coordinator: the
  manager's add must create it switched off, which S6c's verbs do not say (they refuse with `strata-one-model`); to
  settle with the architect before the coder starts.

## 2. The cards

**Card `strata-entry-placement` ("Placement", open)**

| Key | Label key | Control | Absent | Hint key | Refusals |
| --- | --- | --- | --- | --- | --- |
| `gpu` | `strata-entry-gpu` | `TextField`, a comma list of card numbers, placeholder `strata-entry-gpu-placeholder` | engine's choice | `strata-entry-gpu-hint` | `strata-gpu-list` |
| `layer-split` | `strata-entry-layer-split` | `TextField` | unset | `strata-entry-layer-split-hint` | none |
| `replicas` | `strata-entry-replicas` | `DefaultBoxField` numeric, from 1 | off | `strata-entry-replicas-hint` | `not-whole-number-in-range` |

**Card `strata-entry-memory` ("Context and memory", open)**

| Key | Label key | Control | Absent | Hint key | Refusals |
| --- | --- | --- | --- | --- | --- |
| `max-context` | `strata-entry-context` | `DefaultBoxField` numeric, unit `tokens` | per setup | `strata-entry-context-hint` | none |
| `kv` | `strata-entry-kv` | `SelectField`: `option-default`, `int8`, `q4_0`, `k8v4`, `fp16` (literal, data) | int8 | `strata-entry-kv-hint` | none |
| `prefill` | `strata-entry-prefill` | `TextField`, placeholder `auto` | auto | `strata-entry-prefill-hint` | none |
| `expert-cache` | `strata-entry-expert-cache` | `TextField`, placeholder `auto` | auto | `strata-entry-expert-cache-hint` | none |
| `vram-reserve-mib` | `strata-entry-reserve` | `DefaultBoxField` numeric, unit `MiB` | engine's | `strata-entry-reserve-hint` | none |
| `conversation-cache-mib` | `strata-entry-conv-mib` | `DefaultBoxField` numeric, unit `MiB` | from free RAM | `strata-entry-conv-mib-hint` | none |
| `conversation-cache-slots` | `strata-entry-conv-slots` | `DefaultBoxField` numeric | engine's | `strata-entry-conv-slots-hint` | none |
| `mmap-experts` | `strata-entry-mmap` | `SelectField`, `option-default`, `option-on`, `option-off`, saved `true`/`false` | engine's | `strata-entry-mmap-hint` | `not-one-of` |

**Card `strata-entry-vision` ("Picture reader", open)**: `vision` (`strata-entry-vision-label`, `SelectField`:
the words `off`, `cpu`, `gpu` shown as `strata-vision-off`, `strata-vision-cpu`, `strata-vision-gpu`; absent reads as off;
refusals `not-one-of`).

**Card `strata-entry-adaptive` ("Adaptive experts", folded)**: `adapt-every` (`strata-entry-adapt-every`) and
`adapt-swaps` (`strata-entry-adapt-swaps`), numeric `DefaultBoxField`s, one hint each.

## 3. Criteria

- **98d.1** For a Strata entry the page draws, in order: the heading and engine line (98.7), the name field and the
  intro (`entry-strata-intro`), the copy-from button (existing, entries of the same profile), the four cards, the Save
  bar; none of llama.cpp's cards (a test finds none of their headings). The "Name clients select" field and its
  warning are the existing ones.
- **98d.2** Read, change, save and refusals as 98b.2 and 98b.4, per table; a number row sends its text trimmed; the
  Save bar's Delete, the revision conflict (`stale-revision`, read again, edits kept) and the restart offer are the
  existing ones.
- **98d.3** `vision` is gated by the model profile's `mmproj` as llama.cpp's Vision card is (the page already reads the
  model profile document for `mmproj`): with none, the select is drawn with the native `disabled` attribute, set to
  `off`, and an `ElsewhereLine` says `strata-entry-vision-needs` with a link to the model profile; with one, the
  select is enabled. A saved `cpu` or `gpu` whose model profile later lost its `mmproj` is shown as read, disabled,
  with the same line (the manager refuses the start with `strata-model-key-missing`).
- **98d.4** **The one-model rule on the instance profile page** (`InstanceProfilePage`, the Configurations table of a
  Strata profile). Under the Configurations heading, once, a muted paragraph `instance-profile-strata-one-model` (not a
  Notice). Each row keeps the existing enabled switch (brief 96). While one configuration E is on, the switch of every
  other row is disabled in the page's disabled-control way (`aria-disabled`, the tip `strata-one-model-tip` with E's
  name, reachable by keyboard and by hover and tap, 1.4.13, brief 92) and E's switch stays enabled; switching E off
  enables the others at once, no reload. With none on, every switch is enabled; switching one on disables the others'
  after the write answers (no optimistic enable of two).
- **98d.5** **Add a configuration, Strata.** The `+` and its picker (only Strata model profiles, 98.8) are the existing
  ones. When the 201 says `enabled: false` the page shows in its status (role `status`, not an alert)
  `instance-profile-strata-added-off`, naming the new configuration and the one that is on; when `enabled: true`
  the existing added text. The new row is listed either way, with its switch in the state of 98d.4.
- **98d.6** **The refusal as a backstop.** A 409 `strata-one-model` on a switch (two tabs, a hand-edited file) shows
  `api-strata-one-model` in the table's alert, re-reads the profile and puts the switches back as read; a profile that
  already has two on when read shows the same text once as a Notice above the table, with every on-switch enabled so
  one can be turned off, and Start of a running instance is not affected by it (the manager refuses a start).
- **98d.7** A Strata profile's server select and the Delete of the profile are the existing ones (98.8 limits the
  select to Strata server profiles).
- **98d.8** Keyboard, screen reader, 320 px, 200 %, dark: as 98b.7 and 98b.8. A disabled switch is read with its tip as
  its description; the status of 98d.5 is announced once (4.1.3). The UX check gains the entry page and the
  Configurations table with one on and one off.

- **Review 2026-12-17, decisions accepted.** A Strata entry page does not draw the entry's own enabled switch (96.14): the
  Configurations table holds the one-model rule and its switches. CardControls (expand/collapse all) and the jump list
  are not drawn on a Strata entry page (four cards only).

## 4. Strings

```json
"entry-strata-intro": "This sets how Strata runs the model here: GPUs, context, memory and cache. The model's files and sampling are in the linked model profile.",
"instance-profile-strata-one-model": "A Strata instance serves one model, so only one configuration of this profile can be on at a time.",
"strata-one-model-tip": "{0} is on. Switch it off first to switch this one on.",
"instance-profile-strata-added-off": "{0} was added switched off, because {1} is on. Switch {1} off, then {0} on, to serve it.",
"api-strata-one-model": "A Strata instance serves one model: switch off the configuration that is on before switching another on.",
"strata-entry-placement": "Placement",
"strata-entry-gpu": "GPUs",
"strata-entry-gpu-placeholder": "the engine chooses",
"strata-entry-gpu-hint": "The cards the engine uses, as numbers separated by commas, such as 0,1. Several cards split the model's layers between them.\nEmpty = the engine chooses.\nKey: gpu",
"strata-entry-layer-split": "Layer split",
"strata-entry-layer-split-hint": "How the model's layers are split between the cards.\nEmpty = unset.\nKey: layer-split",
"strata-entry-replicas": "Replicas",
"strata-entry-replicas-hint": "Data-parallel replicas of the model.\ndefault = off.\nKey: replicas",
"strata-entry-memory": "Context and memory",
"strata-entry-context": "Context size",
"strata-entry-context-hint": "The largest context the engine holds, in tokens.\ndefault = the size the model's setup chose.\nKey: max-context (flag --max-context)",
"strata-entry-kv": "KV cache format",
"strata-entry-kv-hint": "The format of the KV cache: int8, q4_0, k8v4 or fp16.\ndefault = int8.\nKey: kv (flag --kv)",
"strata-entry-prefill": "Prompt chunk",
"strata-entry-prefill-hint": "How many prompt tokens are read at a time, a number or auto.\nKey: prefill (flag --prefill)",
"strata-entry-expert-cache": "Expert cache",
"strata-entry-expert-cache-hint": "How many experts of a mixture-of-experts model stay on the card, a number or auto.\nKey: expert-cache (flag --expert-cache)",
"strata-entry-reserve": "Card memory kept free",
"strata-entry-reserve-hint": "Memory left unused on each card, in MiB, for the system and the engine's working buffers. The picture reader on a card adds 700 unless this is set.\ndefault = the engine's own figure.\nKey: vram-reserve-mib (flag --vram-reserve-mib)",
"strata-entry-conv-mib": "Conversation cache size",
"strata-entry-conv-mib-hint": "The size of the engine's conversation cache, in RAM.\ndefault = sized from the RAM free when the instance starts.\nKey: conversation-cache-mib (flag --conversation-cache-mib)",
"strata-entry-conv-slots": "Conversation cache slots",
"strata-entry-conv-slots-hint": "How many conversation snapshots the cache holds.\nKey: conversation-cache-slots (flag --conversation-cache-slots)",
"strata-entry-mmap": "Read experts from the file",
"strata-entry-mmap-hint": "Map the experts from the model file instead of loading them into memory.\ndefault = the engine decides. on = map them. off = load them.\nKey: mmap-experts (flag --mmap-experts)",
"strata-entry-vision": "Picture reader",
"strata-entry-vision-label": "Run the picture reader on",
"strata-vision-off": "off",
"strata-vision-cpu": "the CPU",
"strata-vision-gpu": "the GPU",
"strata-entry-vision-hint": "Lets the model read pictures with a separate reader process. Needs the picture projector file set in the model profile.\nKey: vision",
"strata-entry-vision-needs": "Set the picture projector in the model profile first.",
"strata-entry-adaptive": "Adaptive experts",
"strata-entry-adapt-every": "Rebalance every",
"strata-entry-adapt-every-hint": "How often the engine re-balances which experts stay on the card, in steps; the engine's tuner uses 1 to 4.\nKey: adapt-every (flag --adapt-every)",
"strata-entry-adapt-swaps": "Swaps per rebalance",
"strata-entry-adapt-swaps-hint": "How many experts it may swap each time; the engine's tuner uses 80 to 160.\nKey: adapt-swaps (flag --adapt-swaps)",
"api-strata-gpu-list": "gpu = `{0}` is not a comma list of card numbers, such as 0,1."
```

Sources of the hints (checked 2026-12-17): `kv` formats and the int8 default, `layer-split` ("Per-card layer split") and
the conversation cache size ("sized from the RAM free at the start", findings.md 107 and 203) are in
`build/linux/strata-params.md` lines 89 and 40 and `strata-framework/docs/findings.md`. Their interpretive wording
("smaller/largest", "two cards, 26 layers", "parks the state, so a returning conversation...") was cut as unsourced. Still
unsourced: none. `replicas` is strata-params.md line 61 ("Data-parallel replicas", off), cut to that; the slots hint is
findings.md line 646 ("the 12 GiB pool held at most 2 snapshots (`--conversation-cache-slots 2`)"). The 700 MiB
reserve is strata-params.md line 12.

## 5. For a next slice (designer's advice, not asked)

Swapping the served configuration is two clicks (switch one off, the other on). A "Serve this one" action that does
both in one atomic manager write, with a Confirm in place when the instance runs, would be one click; it needs one
manager verb, so it is proposed, not required.
