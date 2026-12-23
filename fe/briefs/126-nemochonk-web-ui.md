# Brief 126: NemoChonk in the web UI (step 13c, NM4)

A NemoChonk model run by Strata (`shape = nemochonk`) can be created and edited in the web UI: the Strata part of its model
profile and its configuration on an instance profile, `ram-gib` included. The pages offer what its program takes and nothing else.

Three slices, in this order: **NM4a** core and bff (section 3), **NM4b** the model profile page (section 4), **NM4c** the
configuration page (section 5). Each is one sitting. Criteria **NM126.n**.

Sources: `ARCHITECTURE.md` "The shape engines"; `crates/core/src/strata_cfg.rs`; brief 109s (`109-strata-shapes.md`), whose rules
hold here; the installed Strata 0.2.38: its server under `/opt/strata/hip/terminal/current/`, and the source its engine is
built from, `engine/src/nemochonk/ncx/` at tag v0.2.38 (below `ncx_main.cu`, `ncx_serve.inc`). What the engine does is read in
that source, not seen in a start, unless said.

Not now: DMTP5, `nemochonk_vision_ram_gib`, `--vision-mode auto`, the scan, the fit estimate.

## 1. What is there today

**What the core takes** (`strata_cfg.rs`, lines of 2026-12-23, the file is being edited): the flag keys (`shape_flags`, 359):
`pack`, `max-context`, `kv`, `conversation-cache-mib`, `conversation-cache-slots`, `ram-gib`; the `kv` values `bf16`, `q8_0`, `q4_0` (`shape_kv`, 376);
`ram-gib` a whole number from 0 (`check_shadow_value`, 455), refused on every other shape (`check_shape`, 401). The render (`render_run_for`,
the nemochonk branch from 837) requires `pack` and `tokenizer`, refuses `native`, and writes `--ram-gib 0` when the key is unset (971). Refusals:
`strata-shape-key` [key, shape], `strata-kv-value` [value, shape], `strata-model-key-missing` [key], `not-whole-number-in-range`
[key, text, 0, 2147483647]. The key `conversation-cache-min-free-mib`, being added to the core now, is not one this program takes.

**What the pages do today with such a profile** (one made by `pai strata import`): they do not know the shape, so they treat it as
`default`. The model page offers all the rows and says a model file is missing, which this shape refuses. The configuration page
marks `kv = bf16` as refused, offers settings the start refuses (Prompt chunk, Expert cache and others), and has no `ram-gib`.

**Already right, no change wanted:**

| What | Where |
|---|---|
| Creating: Model profiles `+`, engine Strata, a name; then the page, Shape and the files, one Save | `fe/src/NewModelProfile.tsx` 358; `crates/bff/src/model_profiles.rs` `requested` |
| Hiding an empty refused row, marking a held one, opening its card, refusing Save, error in place of notice | `StrataModelForm.tsx` `shown`, `marked`, `noticeOf`, `failures`; `StrataEntryCards.tsx` `shapeRefusal`, `strataShapeMarks`; `strataShape.ts` `useMarkedOpen` |
| The line "takes fewer settings", and the one for a shape that cannot be read | `StrataModelForm.tsx` 604; `InstanceProfileModelEntry.tsx` 2645, 2648 |
| The configuration reads the shape and the `mmproj` from the model profile's Strata form | `InstanceProfileModelEntry.tsx` 350 to 398, 507 |
| Picture reader off, CPU, GPU, and its "set the projector first" line | `StrataEntryCards.tsx`, the `strata-entry-vision` card |
| 422 refusals mapped to their row, on both pages | `StrataModelForm.tsx` 172 to 224; `InstanceProfileModelEntry.tsx` 1040, 1090, 1100, 1127 |
| Strata not installed: a Notice, the fields disabled | `ModelProfilePage.tsx` 3695; `InstanceProfileModelEntry.tsx` 701, 2579 |
| The bff takes every key of the core's lists, `ram-gib` too: one list | `crates/bff/src/instance_pool.rs` 1188 (`strata_cfg::entry_values`) |
| No layer slider and no expert slider: there is no GGUF to read them from | `StrataEntryCards.tsx` `expertMax`; the manager answers `model-info-no-native` |

## 2. What the engine really does, and the decisions

1. **`kv` does nothing on this program.** `ncx_main.cu` 4614 reads `--kv` as a bare switch of `--info` and skips the word after it;
   the format comes from an environment variable the framework does not set, and the engine steps down by itself from bf16 to
   q8_0 to q4_0 when the context is large (1526 to 1555). Strata's own launcher writes no `--kv` for a pack
   (`strata_control/nemochonk_fit.py` 151). **Decision: not offered, and refused by the core** (NM4a), as every key a shape does not take
   ("refused, never dropped", SH2). A select that changes nothing is worse than none.
2. **`layer-split` does nothing either**: the server never splits this family (`serve/server_parts/engines.py`, `layer_split_of`).
   Same decision.
3. **One card.** The program uses a second card only with `--peer-device`, which nothing passes. With `gpu = 0,1` the model
   runs on one of them. `replicas` still works: the server starts one engine per card. **Decision: the checkboxes stay,
   the words change, nothing is refused**: the node's own configuration holds `0,1`.
4. **`ram-gib` is not a cap once it is above 0.** With 0 the engine pins nothing and loads nothing else (`ncx_main.cu`, "RAM tier" and "overflow
   tier", 2287 to 2403). With a number above 0 it pins that much, then **also** fills the free RAM with the experts left over,
   down to about 4 GiB free. That is what the user ruled out (2026-12-21: the RAM is for parked conversations). **Decision: 0
   is the default shown, and a number above 0 shows a note that says it.**
5. **The conversation cache is off by default** here (0 MiB; 12 slots; `ncx_main.cu` 4570, `ncx_serve.inc` 360), not "from
   free RAM", and the context default is 8192, not 4096 (4602). The rows show this shape's defaults.
6. **Row by row words, not a second page.** The rows stay the same components; only the texts that are false for this shape
   get a key of their own, ending in `-nemochonk`.

## 3. NM4a: core and bff (no page)

- **NM126.1** `nemochonk`'s `shape_flags` loses `kv`, its `shape_kv` is empty, and `check_shape` refuses `layer-split` on `nemochonk` unless it is `auto`:
  each `strata-shape-key` [key, `nemochonk`]. Every other shape is unchanged. The render writes no `--kv` for it.
- **NM126.2** `pai strata import` of a nemochonk run config refuses `--kv` with `strata-import-flag` [`--kv`] and a `layer_split` other than
  `auto` with `strata-import-key` [`layer_split`], before anything is made: otherwise it would make a configuration that cannot start.
- **NM126.3** `GET /api/profiles/model`: a Strata row's `model` is `native`, else `pack`, else `""` (`model_profiles.rs` 285, `strata_rows`). Today it is
  empty for NemoChonk, so the list's filter does not find the file name (`ModelProfiles.tsx` 377) and Settings > System does not
  count it among the profiles outside the models folder. The line in `api-contract.md` and `crates/bff/README.md` follows.

It changes tests that pin NM1 and NM2 (`strata_cfg_tests.rs`: the key list, the three `kv` values, the goldens with `--kv`) and the import
of `--kv`. The architect updates "The shape engines". No configuration on this node holds `kv` or `layer-split` for this shape (`docs/build-packaging.md`,
"NemoChonk on this node"). To check before the deploy.

## 4. NM4b: the model profile page

The table `fe/src/strataShape.ts` is finished here, for both pages.

- **NM126.4 The table.** `shapeTakes('nemochonk', k)` is true for `pack`, `max-context`, `conversation-cache-mib`, `conversation-cache-slots`, `ram-gib` and for the keys
  that are no flag (`gpu`, `replicas`, `vision`, `arch`, `tokenizer`, `mmproj`), false for every other flag key, `kv` and `layer-split`.
  `shapeTakes(s, 'ram-gib')` is false on `default`, `q4_lite`, `hy4` and `inkling2`; `shapeTakes(s, 'layer-split')` stays true on those four. `shapeEmits`:
  `ram-gib` with any text, `0` included; `layer-split` with any text but `auto`. `shapeKv('nemochonk')` is `[]`. `shapeFewer('nemochonk')` is true.
- **NM126.5 The Shape select** lists `q4_lite`, `hy4`, `inkling2`, `nemochonk`, in this order (the core's).
- **NM126.6 The rows** on `nemochonk`, in page order:

| Row (key) | Control, when empty | Hint |
|---|---|---|
| Shape | select; line `strata-shape-fewer` | as today |
| Architecture (`arch`) | text; placeholder `nemochonk` (data, not a string) | `strata-model-arch-hint-nemochonk` |
| Pack (`pack`) | text; "not set" | `strata-model-pack-hint-nemochonk` |
| Tokenizer folder (`tokenizer`) | text; no placeholder | `strata-model-tokenizer-hint-nemochonk` |
| Picture projector file (`mmproj`) | text; "no picture reader" | `strata-model-mmproj-hint-nemochonk` |

  Absent while empty: Model file, Per-layer embeddings file, Dense weights file, Multi-token prediction, both Expert
  profile rows, the Speculation card.
- **NM126.7 The label "Pack folder" becomes "Pack"** on every shape (`strata-model-pack`): here it is a file. The hints say which.
- **NM126.8 Model file can be refused now.** On `nemochonk` a held `native` keeps its row, enabled, with the notice
  `strata-shape-not-taken` in the input's `aria-describedby`, and the hint `strata-model-native-hint-shape` (no "Required"). It comes
  after Pack in the order of the marked rows. On the other shapes the row is drawn as today.
- **NM126.9 Changing the shape** from `default` to `nemochonk` with `pack` and `native` held: Pack stays unmarked, Model file is marked,
  the empty rows go, nothing is sent, the focus stays on the select ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)).
- **NM126.10 Save with a held refused key** sends nothing: the bar's alert, `api-strata-shape-key` filled with `native` and `nemochonk` on the
  row, `aria-invalid`, the focus on it ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)). Cleared, Save sends `native: null` with the other changes.
- **NM126.11 The Notice** above the cards on this shape is `strata-model-incomplete-nemochonk`, while `pack` or `tokenizer` is empty; an empty
  `native` does not count. It does not stop Save, as today.
- **NM126.12 A new profile in one Save**: an empty Strata profile, Shape set to `nemochonk`, Pack and Tokenizer folder filled: one `PUT` with `shape`, `pack` and
  `tokenizer` and no other key; the Notice goes as soon as both are filled.

## 5. NM4c: the configuration page

- **NM126.13 The rows** on `nemochonk`, in page order:

| Card | Row (key) | Control, unit | Shown while default | Untick starts at | Hint |
|---|---|---|---|---|---|
| Placement | GPUs (`gpu`) | checkboxes | as today | | `strata-entry-gpu-hint-nemochonk` |
| Placement | Replicas (`replicas`) | as today | as today | | as today |
| Context and memory | Context size (`max-context`) | number, tokens | `8192` | `8192` | `strata-entry-context-hint-nemochonk` |
| Context and memory | Conversation cache size (`conversation-cache-mib`) | number, MiB | "off" (`field-default-words-off`) | empty | `strata-entry-conv-mib-hint-nemochonk` |
| Context and memory | Conversation cache slots (`conversation-cache-slots`) | number | `12` | `12` | `strata-entry-conv-slots-hint-nemochonk` |
| Context and memory | RAM for experts (`ram-gib`) | number, GiB | `0` | `0` | `strata-entry-ram-gib-hint` |
| Picture reader | Run the picture reader on (`vision`) | as today | off | | as today |

  Absent while the file does not hold them: Layer split, KV cache format, Prompt chunk, Expert cache, Card memory kept free, Read
  experts from the file, the Adaptive experts card. RAM for experts is the same component as its neighbours (`DefaultBoxField`,
  `numeric`), after the slots and before Read experts from the file.
- **NM126.14 The other shapes** keep their rows, defaults and hints, and have no RAM for experts row. On a shape that cannot be read,
  the row is drawn with the others (SH2c.9).
- **NM126.15 A held `ram-gib` on another shape**, `0` included: the row is drawn and marked with `strata-shape-not-taken` filled with that shape,
  and Save is refused as in SH2c.8. Ticking default clears it.
- **NM126.16 A held `kv` on `nemochonk`**, whatever its value: the KV cache format row is drawn, its select shows that value, the notice is
  `strata-shape-not-taken` (not the "choose one of its formats" one: there are none), and the refusal is `api-strata-shape-key` filled with `kv`,
  `nemochonk`. Ticking default clears it and Save sends `kv: null`. The page never writes `fp16` here.
- **NM126.17 A held `layer-split` on `nemochonk`**: with two cards checked, the row is drawn and marked in the same way; `auto`
  is not marked and draws no row. With fewer than two cards there is no row and Save drops the key, as today (`strataDropped`), and refuses nothing.
- **NM126.18 GPUs.** On this shape no row says "first layers" or "output and draft layer". With two or more cards checked, a muted
  line under the rows, `strata-entry-gpu-one-nemochonk`, named by the fieldset's `aria-describedby`
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)); none with one card or none. Save is not refused. Move up and Move down stay.
- **NM126.19 The note on RAM.** While RAM for experts is unticked and holds a whole number above 0, the muted line
  `strata-entry-ram-gib-fills` stands under it, in the input's `aria-describedby`. None at `0`, while ticked, or on another shape.
- **NM126.20 What is sent**: `ram-gib` as text, trimmed; `null` when ticked; an unticked `0` sends `"0"`. A 422 `not-whole-number-in-range` [`ram-gib`, `x`, `0`,
  `2147483647`] marks and focuses the row with `api-not-whole-number-in-range`.

## 6. Strings (`fe/src/strings/en_US.json`)

```
"strata-model-pack": "Pack",
"strata-model-pack-hint-nemochonk": "Required to start. The model's .strata file.\nKey: pack (flag --model)",
"strata-model-native-hint-shape": "The first file of the model's GGUF. The {0} program reads no GGUF: clear it.\nKey: native (flag --native)",
"strata-model-arch-hint-nemochonk": "The model family, which selects the model card's sampling defaults. Leave it empty.\ndefault = nemochonk, the framework's.\nKey: arch",
"strata-model-tokenizer-hint-nemochonk": "Required to start. The tokenizer's folder. Name it here even when it sits beside the pack.\nKey: tokenizer",
"strata-model-mmproj-hint-nemochonk": "The model's vision .strata file. Set it to turn vision on in a configuration.\nKey: mmproj",
"strata-model-incomplete-nemochonk": "This model profile cannot start an instance until its pack and its tokenizer folder are named.",
"strata-entry-gpu-hint-nemochonk": "The card this model runs on. This program uses one card: check more only to run a copy on each with Replicas.\ndefault = one card, the first that can run the model.\nKey: gpu",
"strata-entry-gpu-one-nemochonk": "The model runs on one of the checked cards. The others are used only by Replicas.",
"strata-entry-context-hint-nemochonk": "The largest context the engine holds, in tokens. The model takes up to 1048576; Strata's own setup uses 131072.\ndefault = 8192 (the engine's own).\nKey: max-context (flag --ctx)",
"strata-entry-conv-mib-hint-nemochonk": "RAM for parked conversations, in MiB. Going back to a parked conversation does not read it all again.\ndefault = off (the engine's own).\nKey: conversation-cache-mib (flag --conversation-cache-mib)",
"strata-entry-conv-slots-hint-nemochonk": "How many conversations can be parked at once. It has no effect while the conversation cache size is off.\ndefault = 12 (the engine's own).\nKey: conversation-cache-slots (flag --conversation-cache-slots)",
"strata-entry-ram-gib": "RAM for experts",
"strata-entry-ram-gib-hint": "RAM set aside at the start for the experts the card has no room for, in GiB. With 0 they are read from the pack when needed: slower, but the RAM stays free for parked conversations.\ndefault = 0, the framework's.\nKey: ram-gib (flag --ram-gib)",
"strata-entry-ram-gib-fills": "This is not a limit: above 0 the engine also loads the remaining experts into free RAM, until about 4 GiB is left. Use 0 to keep the RAM for parked conversations."
```

`strata-model-pack` is also in `fe/src/test/bff.ts` 88. Every other text used above exists.

## 7. Keyboard, screen reader, narrow screens

No new component. The Tab order is the page order, RAM for experts being the default box, then the number, then About
([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). The two muted lines are descriptions, not live regions: they follow what the user just did
in the same field. Labels and hints as on the neighbours ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)). At 320 px each line wraps under its control, with no
sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)); a long `.strata` path scrolls inside its input, as today.

## 8. UX check

Stub, setting `stratashape`:
- `nemochonk`: the model `strata-a` holds `shape`, `pack` (a long path ending in `.strata`), `tokenizer`, `mmproj`; the entry `gpu = 0,1`, `max-context = 131072`,
  `conversation-cache-mib = 16384`, `conversation-cache-slots = 7`, `vision = gpu`.
- `nemokeys`: the model also holds `native` and `spec = 4` and no `tokenizer`; the entry also holds `kv = q8_0` and `ram-gib = 8`.

| State (`session=admin&engines=two&stratacfg=one&probe=node`) | Slice | Expects |
|---|---|---|
| `strata-model-nemochonk-nm4` | NM4b | Pack and Tokenizer folder; no Model file row, no Speculation card, no Notice |
| `strata-model-nemokeys-nm4` | NM4b | the notice twice (Model file, Draft window), the Notice; then Save: the error on Model file |
| `strata-configuration-nemochonk-nm4` | NM4c | RAM for experts showing 0, the one-card line; no KV cache format, no Layer split |
| `strata-configuration-nemokeys-nm4` | NM4c | the notice on KV cache format; the note under RAM for experts |

Each with the probes `default-box` and `default-words-fit`. Look at the 320 px shots of the last one: two muted lines and a marked select in one card.

## 9. Tests this changes on purpose

`StrataShape109Mirror.test.ts` (gains the fifth shape and `ram-gib`), `StrataShapes109.test.tsx` (its shape lists), any test that lists the Shape select's options. The
108 hints and defaults (`fe/src/test/hints108d.ts`) do not change.

## 10. To decide, and what is not known

1. **For the coordinator and the architect: NM126.1 takes back part of the approved key list** (`kv`, built in NM1). Recommended, for decision 1. If it is
   refused, only this changes: `kv` is taken in NM126.4, the row stands after Context size on `nemochonk` with `bf16`, `q8_0`, `q4_0`, ticked shows and starts at
   `bf16` (never `fp16`), NM126.16 goes, and NM126.2 keeps only `layer_split`; the select would have no effect.
2. **For the user, with the start of NM6d:** the question "is `--ram-gib 0` read as unset?" is answered by the source: no, 0 pins nothing.
   The start still has to show it. Choosing a cap above 0 would not keep the RAM free (decision 4), so 0 is the recommendation.
3. **Not known:** how much slower 0 is (experts read from the pack), to measure in NM6d.

## 11. Advice beyond the slice

1. The manager does not check that `max-context`, `conversation-cache-mib` and `conversation-cache-slots` are numbers, on any shape: `16 GiB` saves, and this program
   reads it as 16 MiB. A small core slice, more useful than any text.
2. This program refuses with 400 a request that names a presence or repetition penalty (`serve/nemochonk_kind.py`, `refuse`), while Sampling and reasoning offers both. What a penalty
   set in the profile does is not checked: look at it in NM6d before writing a hint.
