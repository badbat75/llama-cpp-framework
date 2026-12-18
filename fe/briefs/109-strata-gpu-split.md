# Brief 109: Strata configuration, GPUs as checkboxes, layer split and expert cache sliders

User, 2026-12-17: "in Strata's instance configuration, GPUs: instead of 0 and 1 put checkboxes on the GPUs
to use; also create a helper for layer split"; "a slider showing the min and max values and the selected
value"; "there too, with the default values"; "expert cache should also have a helper with a slider".

Today (`fe/src/StrataEntryCards.tsx`) `gpu`, `layer-split` and `expert-cache` are free text fields. This
brief reuses what the llama.cpp configuration already has: the GPU rows of briefs 14 and 67
(`fe/src/GpuSplit.tsx`: checkboxes, checked rows first in their order, Move up / Move down), the
"Range beside a number field" of `fe/DESIGN.md` (`FieldRange` in `Field.tsx`, the GPU layers slider) and
brief 108's Default box.

## 1. What Strata accepts (primary sources: Strata 0.1.83, `/opt/strata/hip/terminal/0.1.83/`)

- `gpu`: one card or a list, "numbered as nvidia-smi numbers them" (`serve/server_parts/engines.py` 686
  `gpu_list`); AMD cards in KFD order (`monitored_gpu`, same file ~519). pai checks only a comma list of
  whole numbers (`crates/core/src/strata_cfg.rs` 276 `gpu_indices`, refusal `strata-gpu-list`) and
  renders a JSON list (694-696).
- No `gpu`: one card, HIP's device 0 when it can run, else the runnable discrete card with the most
  memory (`engines.py` 1058 `pick_hip_devices`, `serve/server.py` 4378 `hip_auto_devices`, HIP only).
  Unset never splits.
- `layer-split`, passed through unchecked by pai (`strata_cfg.rs` 699-700): `"auto"` (the default,
  also absent or empty) "places them by each card's free VRAM"; otherwise **the first layer of each
  later GPU**, one rising number per GPU after the first ("24,36,42" on 4 GPUs = layers 0-23, 24-35,
  36-41, 42 to the end); per-card counts, a wrong count (n - 1 for n cards) and a list not rising from
  2 are refused (`engines.py` 758-788 `layer_split_value`). Fewer than two cards: dropped
  (`strata_cli/launch/runner.py` 465-482). "26" on two cards = layers 0-25 on the first
  (`strata-framework/docs/findings.md` 655, 755).
- Order: with `auto` the engine may reorder the cards, the faster last; a manual split keeps the list's
  order (`serve/server.py` 4324-4338 `ordered_gpus`). The last card runs "the output head, the draft
  layer and the check of its guesses" (`strata_control/gpu_roles.py` 1-8).
- `expert-cache` (flag `--expert-cache`): the number of **slots** of the card's expert cache, each
  holding one expert of one layer; `auto` "gives the cache what is left" of the card's memory after
  everything else (`strata_control/vram_fit.py` 4-6, 14; `uma_pool.py` 1-9: "cache slots x slot size").
  **Unset = 0, no expert cache** (the engine binary's usage text, "--expert-cache N ... DEFAULT 0",
  read with `strings` from `/opt/strata/hip/engine/strata`, 0.1.83); pai passes no flag when unset.
  Values seen: `auto` (`setup_config.py` 219, `qwen4_family.py` 1860), 10000 and 5000 by hand
  (`uma_pool.py` 5-6), 64 on a Mac (`qwen4_family.py` 1897). The count is for the whole model, not per
  layer (10000 against 40 layers x 256 experts = 10240: **inferred**, not stated by a source). No
  minimum or maximum is checked by pai; Strata's own bound is not found.

## 2. What the page lacks (API change, for the coordinator and the architect)

1. **The model's facts.** The page reads `GET /api/profiles/model/<model>/model-info` for a Strata
   entry already (`InstanceProfileModelEntry.tsx` 449), but the manager resolves the file from
   llama.cpp's `models.ini`, so a Strata model gets none. Proposed: `model_info` of a Strata model
   profile reads the GGUF header of its `native` key (the model's first GGUF file), the same
   `{model, info, reason}` (`blockCount`, `moe`, `expertCount`, `mtpHeads`). Until it lands SG109.9 and
   SG109.13 (no slider) are what every Strata entry shows; the slice ships before it.
2. **Strata's card numbers.** This brief maps Strata card N to the device of the profile's backend whose
   id ends in N (hip: `ROCm<N>`, cuda: `CUDA<N>`, from `GET /api/node/devices`). **Unverified**:
   llama.cpp's ROCm index is HIP's ordinal, Strata's AMD order KFD's; CUDA's default order is fastest
   first, Strata's nvidia-smi's (PCI bus). A sure source is Strata's own probe (`strata-device
   --list-devices`, `server.py` 4388) relayed by the manager.

## 3. Criteria (prefix `SG109`, free in `fe/src`)

The backend is the Strata server profile's `Backend`, else the only build installed (the entry's read
of its server profile, `readServerDevices`). Unknown (two builds, none chosen): every GPU row of the
probe, labelled by its id alone.

### GPUs

- **SG109.1** A `fieldset` "GPUs" (`strata-entry-gpu`) with one checkbox row per GPU of the backend, as
  the llama.cpp rows (`ul.check-list.gpu-rows`, DESIGN): "Card N" (`strata-entry-card`) then the product
  name, the memory line under it. Checked rows first, in the file's order, then the others in probe
  order; checking appends ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- **SG109.2** With two or more checked, each checked row has Move up / Move down
  (`model-profile-gpu-move-up`, `-down`; disabled at the ends), focus staying on the button used. The
  first checked row's memory line ends with `strata-entry-card-first`, the last's with
  `strata-entry-card-last`.
- **SG109.3 Unset, its default shown.** No row checked: a line at body colour first after the legend,
  `strata-entry-gpu-default`. No row is drawn checked for it: Strata's pick depends on what each card
  can run, which the page cannot see **(recommendation: words rather than a checked row that may be
  wrong)**.
- **SG109.4 Save.** `gpu` = the checked card numbers in row order joined by `,`; none = `null`. A card
  the file names that the probe lacks is a checked row "Card N" with `(not detected)`, kept. A value
  that is not a comma list shows `strata-entry-gpu-unreadable`, no row checked, and is sent unchanged
  until a box is touched.
- **SG109.5** Probe pending: the page's loading state (the entry waits for every read). Probe failed:
  the llama.cpp GPU fieldset's line `model-profile-gpu-failed` (briefs 67, 69), then the file's cards
  as checked rows "Card N" (`strata-entry-card`) in the file's order, with no product name and no
  memory line, as the llama.cpp fieldset draws the GPUs a profile names; unchecking one still works,
  Move up / Move down as SG109.2, and no other card can be added (the line says to open the page
  again). No `gpu` in the file: the failed line alone, no row (review of SG2, 2026-12-18).

### Layer split

- **SG109.6** Drawn only with two or more checked cards: a `fieldset` "Layer split"
  (`strata-entry-layer-split`), the Default box `default` (`field-default`; ticked = key unset), then
  one slider per boundary, n - 1 for n cards: native `input type="range"`, `step` 1, each labelled
  `strata-entry-split-first` ("First layer on card N", N the later card). With fewer than two checked
  the field is gone and the save sends `layer-split: null` if the file holds one.
- **SG109.7 Bounds and value, shown.** L = the model's layers (question 3); boundary i (from 0) of n
  cards: min 2 for i = 0, else boundary i-1 plus 1; max L - (n - 1 - i). Min and max printed at the
  track's ends (muted, `aria-hidden`: the slider exposes them), min, track and max one item
  (`fe/DESIGN.md` "Range beside a number field"), each boundary on its own line; the selected number
  joined to its label as one item before the track (a wrapper span holding the `label` and the value's own span, no punctuation added: "First layer on card 0  26"); under the sliders
  the split card by card, `strata-entry-split-line`, one line per card (a plain list), never broken
  inside "Card N".
  `aria-valuetext`: `strata-entry-split-valuetext`. Arrows step 1, Home / End to the bounds (native)
  ([APG Slider](https://www.w3.org/WAI/ARIA/apg/patterns/slider/),
  [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value),
  [2.5.7](https://www.w3.org/TR/WCAG22/#dragging-movements)). At 320 px each slider takes the row's
  width ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).
- **SG109.8 Box ticked: the default shown.** Sliders disabled, thumbs at the even split (boundary i at
  round(L x (i + 1) / n), Strata's own example share, `engines.py` 778); in place of the number and in
  each `aria-valuetext` the words `strata-entry-split-auto`: Strata's choice depends on free memory at
  its start, so no number is claimed. Unticked: enabled, thumbs where they were held, else at the even
  split; the field is marked changed.
- **SG109.9 No layer count** (no model facts): no slider; one short number field per boundary
  (`inputmode="numeric"`), same labels, and the line `strata-entry-split-no-count`. A number below 2 or
  not above the one before is refused on Save with `strata-entry-split-rising`, on that field.
- **SG109.10 Save.** Unticked: the boundaries joined by `,`; ticked: `null`. Checking or unchecking a
  card while unticked redraws the boundaries at the even split; Move keeps them (they belong to
  positions). A file `auto` reads as ticked and is sent unchanged unless touched. A file value the cards
  cannot hold (wrong count, not rising) shows `strata-entry-split-unreadable`, box unticked, thumbs at
  the even split, sent unchanged until a slider moves.

### Expert cache

- **SG109.11** `expert-cache` becomes the DESIGN "Range beside a number field": the Default box
  `default` (ticked = key unset = 0, no cache), the number field (`inputmode="numeric"`, the value;
  `auto` may still be typed, and leaves the slider where it was), then a slider `0..max`, `step` 1,
  written into the field as it moves, the field read and clamped into it. max = `blockCount` x
  `expertCount` (every expert of every layer), shown at the track's end with 0 at the start; `aria-valuetext` `strata-entry-expert-valuetext` ("5000 of
  10240 experts").
- **SG109.12 Box ticked: the default shown.** The field disabled showing `0`, the slider disabled at
  0, `aria-valuetext` `strata-entry-expert-none` ("0: no expert cache, Strata's default"). A file
  value `auto`: box unticked, field `auto`, slider disabled at the middle with `aria-valuetext`
  `strata-entry-expert-auto` (auto is sized from free memory at start, unknown to the page).
- **SG109.13** No model facts, or a model that is not MoE (`moe` false): no slider, the number field
  with its box as today's text field plus the box (brief 108 DB108c.3).
- **SG109.14** No memory estimate in this slice: the cache holds Strata's repacked experts, whose size
  the GGUF's tensors need not give (question 5).

### All

- **SG109.15 Errors and focus.** A 422 on `gpu` marks and focuses the first checkbox; on `layer-split`
  the first slider, or the box when ticked; on `expert-cache` the number field, or the box when ticked
  (DESIGN 5.2). A check, a move or a slide writes nothing
  ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)).

Strings (`fe/src/strings/en_US.json`; `strata-entry-gpu-placeholder` goes; the hints' default lines
also follow brief 108's default table):

```
"strata-entry-gpu-hint": "The cards this model runs on. With two or more checked, Strata splits the model's layers between them in the order shown: the first card takes the first layers, the last one runs the output and the draft layer.\ndefault = one card, the first that can run the model.\nKey: gpu",
"strata-entry-gpu-default": "No card checked: Strata runs the model on one card, the first one that can run it.",
"strata-entry-card": "Card {0}",
"strata-entry-card-first": "first layers",
"strata-entry-card-last": "output and draft layer",
"strata-entry-gpu-unreadable": "The file holds gpu = {0}, which is not a list of card numbers. Check the cards to replace it.",
"strata-entry-layer-split-hint": "Where each later card's layers start.\ndefault = Strata places the layers by each card's free memory when it starts, and may put the fastest card last.\nKey: layer-split",
"strata-entry-split-first": "First layer on card {0}",
"strata-entry-split-line": "Card {0}: layers {1}-{2} ({3})",
"strata-entry-split-valuetext": "{0}: card {1} layers {2} to {3}, card {4} from {0}",
"strata-entry-split-auto": "Strata chooses when it starts",
"strata-entry-split-no-count": "The model's layer count is not known, so there is no slider: type the first layer of each later card.",
"strata-entry-split-rising": "Each number must be 2 or more and larger than the one before it.",
"strata-entry-split-unreadable": "The file holds layer-split = {0}, which does not fit these cards: Strata would refuse it. Move a slider to replace it.",
"strata-entry-expert-cache-hint": "How many experts the card keeps, counted over every layer, or auto: what is left of the card's memory after everything else. More is faster and takes more graphics memory.\ndefault = 0, no expert cache (the engine's own).\nKey: expert-cache (flag --expert-cache)",
"strata-entry-expert-none": "0: no expert cache, Strata's default",
"strata-entry-expert-valuetext": "{0} of {1} experts",
"strata-entry-expert-auto": "auto: Strata sizes it when it starts"
```

Out of scope: `replicas`, card roles beyond order, the expert-cache peer card (`--peer-device`).

## 4. UX check

The stub needs a Strata entry with two cards and model facts: a `stratacfg` variant (e.g.
`stratacfg=split`: entry `gpu = 1,0`, `layer-split = 26`, `expert-cache = 5000`; model info
`blockCount` 48, `moe` true, `expertCount` 256), and the probe's ROCm devices.

- New `strata-gpu-split-109`: `#/profiles/instance/strata-ip/models/a1b2c3d4`; expect the GPUs group
  with two checked rows, one `input[type=range]` in the Layer split group at value 26, the line
  `Card 1: layers 0-25 (26)`, and the Expert cache slider at 5000.
- New `strata-gpu-split-auto-109`: no `layer-split`, no `expert-cache`: both boxes checked, the sliders
  disabled, the words `strata-entry-split-auto`, the expert cache field `0` and its slider at 0.
- New `strata-gpu-default-109`: no `gpu`: no row checked, `strata-entry-gpu-default` first after the
  legend, no Layer split group.
- Amend `strata-configuration-entry`: the Placement card no longer has a GPUs text field.

Look at the 320 px shots: min and max under the track's ends, the value beside it, nothing cut.

## 5. Questions

1. Card numbering (2.2): **recommend shipping with the ROCm / CUDA index and having the architect
   check it on this node, both lists side by side, before the slice closes.**
2. Model facts for Strata (2.1): **recommend the manager reads `native`'s GGUF header**, the file
   Strata itself reads; SG109.9 and SG109.13 cover the gap.
3. L: `blockCount`, or minus `mtpHeads`? **Recommend checking against the Swift 27B model (findings
   755: layers 0-47 over two cards) before the tester pins it.**
4. Three or more cards: n - 1 sliders (this brief), each bounded by its neighbours. **Recommended**:
   the same control whatever the count.
5. An expert-cache memory estimate ("about N GiB"): **recommend not yet**; it needs the repacked
   expert size, which only Strata's pack knows (ask the Strata agent whether a pack states it).
6. Expert-cache bounds: is 1 Strata's minimum, and is the count really over every layer (inferred
   above)? **Recommend asking the Strata agent before the tester pins SG109.11.**
