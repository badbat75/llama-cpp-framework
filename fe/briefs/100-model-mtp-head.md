# Brief 100: the model's own MTP head as a drafter, and the `ple` row (PLAN step 36, slice PLE1's read-only row)

Criteria are numbered **100.n**; test names cite them so (`100.4`). No `100.` id exists in `fe/src` (grep,
2026-12-17). One slice of the tester's size: 100.1 to 100.14.

User's requirement (2026-12-17, `PLAN.md` step 36): a model whose GGUF embeds MTP heads
(`<arch>.nextn_predict_layers` > 0, e.g. Swift-Qwen4-35B-A3B-Q8_K_XL, profile 7453ad0c on this node) needs
`spec-type = draft-mtp` with no `model-draft`; the Drafter picker could not write it.

---

## 0. What exists

- **The picker** (`fe/src/OptionalPicker.tsx`, kind `draft`): a radio group None / A model file
  (`model-source-none`, `model-source-file`), then the file field (`ModelSourceFields`). `Source` is
  `'file' | null`; the saved source is `file` when `model-draft` is held, else None. `specWith(held, draft)`
  puts a `draft-*` entry first and keeps the rest; `specEdited()` composes the spec-type; the page merges it
  into `gateValues` (`ModelProfilePage.tsx` ~1441), so the Drafter row and the Speculative decoding card's Draft
  group follow the picker **live**, before Save.
- **The Draft group's rule** (`ModelProfileCards.tsx` `specGroupOn`, ~2152): on when `model-draft` is held or a
  `spec-type` entry starts with `draft-`. So once the picker writes `draft-mtp` the group is on, and the
  "an MTP model with no drafter has the group off here" difference in that comment goes away for models that
  have the pick made. Draft device and Draft GPU layers are locked by their `file` rule (draft file only);
  Draft n-max, p-min, n-min, n-ubatch and the draft cache types need no file and open with the group
  (hints already say so: `model-profile-draft-device-hint`, `-gpu-layers-hint`, `-n-ubatch-hint`).
- **The facts read**: `GET /api/profiles/model/{id}/model-info` (`api.ts` `readModelInfo`, `parseModelInfo`,
  `ModelFacts`) answers `{model, info, reason}`; `info` has `blockCount`, `moe`, `expertCount`, `expertUsed`,
  `tensors`. The profile page stopped reading it with IP5; the instance profile entry page reads it.
- **`pai-config`**: `crates/app/src/gguf.rs` `nextn_predict_layers` (> 0 means embedded heads) and
  `model_profiles.rs` `prune_inactive_draft_keys(p, embeds_mtp)` (a `draft-mtp` with no file and no heads is
  dropped at save, since llama-server refuses to load it). The GUI offers the embedded head the same way
  (`spec-type` alone, no `model-draft`). Same names and order here; the only difference is that the web page
  asks the bff for the fact.
- **Playbook trap**: `pai-bff` links `pai-core` only; `nextn_predict_layers` is read in `pai-app` `gguf.rs`.
  The manager answers `ModelInfoAs`; the coder must add the count to that reply (or move the one-line read),
  not make the bff open the file.

## Design choices (and why)

1. **A third radio on the same picker, not a new control.** "The model's own MTP head" beside None and A model
   file. One question ("Draft model"), one answer; the radio group already does what is needed
   ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)). Rejected: a checkbox beside the picker (two
   controls could contradict each other).
2. **The API field is `info.mtpHeads` of `model-info`**, not a field of `GET /api/profiles/model/{id}`. Reason:
   the manager already opens the header for `model-info`, the profile read is a pure INI read of 5 s that would
   gain a file read, and `info` is the place for facts about the file (a dense model's `moe`, `blockCount`).
   Cost: the profile page must make the read again (once per arrival, beside the profile read, as brief 19 did).
   The alternative the coordinator named (`mtpHeads` on the profile document) is the same value; say if you
   prefer it, the criteria change only in 100.1 and 100.2.
3. **Offered only when the facts say heads are there.** A radio the model cannot honour would write a
   `draft-mtp` that makes the model fail to load. While the read is pending, failed or answered a reason,
   the radio is absent (nothing to disable, nothing to focus); nothing else on the page changes.
4. **The hint is always visible under the radios while the radio is offered**, not a tooltip (1.4.13), and says
   without figures that an embedded head is not always faster. **Preference**, from a measurement on this node
   (2026-12-17): a model's embedded head decoded slower than no drafter, while a separate drafter file sped
   another model up. No figure goes in the UI text.
5. **A drafter file wins when the profile holds both** (hand-edited `model-draft` plus `draft-mtp`): llama.cpp
   pairs the file with the speculator, so the saved source reads as the file, the MTP radio stays unchecked,
   and nothing is rewritten. One pick, one source: choosing the MTP radio sends `model-draft: null`.
6. **The `ple` row is read-only and shown only when the profile holds the key.** Most profiles have none, and
   an empty row on every page is noise; same as `Project URL` it reads as a path. Showing it only when held is
   a **preference**.

---

## 1. The radio (100.1 to 100.7)

Strings (proposed keys, `fe/src/strings/en_US.json`):

| key | English text |
|---|---|
| `model-source-mtp` | `The model's own MTP head` |
| `draft-mtp-hint` | `Uses the draft layers built into the model file, so no separate drafter file is needed. It is not always faster than no drafter: compare the speed with and without it.` |

**100.1** `model-info`'s `info` carries `mtpHeads`: a whole number of 0 or more, the file's
`<arch>.nextn_predict_layers` (0 for none). `api.ts` `ModelFacts` gains `mtpHeads: number`; `modelFacts` reads
an absent, negative or non-whole value as 0 and never fails the read for it. (Contract: add to
`fe/briefs/api-contract.md`, section of `model-info`, **proposed**.)

**100.2** The profile page reads `model-info` once per arrival, beside the profile read (never polled, never
re-read on typing), only to learn `mtpHeads`; a failed read hides the radio (100.3) and shows no alert (the
page keeps its session, as `readModelInfo`'s decision 1).

**100.3** The Draft model fieldset offers a third radio `model-source-mtp` after A model file **exactly when
the facts read answered `mtpHeads` > 0**. Absent while the read is pending, answered a reason, failed, or says 0.
Test: facts `mtpHeads: 4`, `mtpHeads: 0`, `reason`, no answer (4 cases).

**100.4** The radio is checked at arrival when the profile holds no `model-draft`, no `hf-repo-draft`, and a
`spec-type` entry equals `draft-mtp` (entries split as `specTypeEntries`: trimmed, `none` dropped); it is then
the **saved** source, so no changed mark shows. A profile that holds `model-draft` has the file radio checked
(design choice 5). If the facts read lands after the first paint, the radio appears and is checked in place
with no changed mark and no focus move (the `followed` rule of the saved source).

**100.5** While the MTP radio is checked the file field and its Browse are not shown, as under None; the radio
group and the other picker keep their order and ids.

**100.6** `draft-mtp-hint` is a `<p class="muted after-radios">` under the radios, shown while the MTP radio is
offered (checked or not), and its id is in the fieldset's `aria-describedby`. A screen reader reading the group
hears the legend, the choices, then the hint.

**100.7** Keyboard: the three radios are one Tab stop with the arrow keys moving through them
([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard)); the new radio is last in the order; a refusal at Save
focuses the checked radio, as today (`checkedId`). The radio appearing late takes no focus.

## 2. What Save writes (100.8 to 100.11)

**100.8** Choosing the MTP radio and saving sends `spec-type` as `specWith(held, 'draft-mtp')`: `draft-mtp`
first, every other non-draft entry kept in its order (`draft-mtp,ngram-map-k4v` from `ngram-map-k4v`; from
`draft-simple,ngram-mod` it gives `draft-mtp,ngram-mod`; `none` dropped). It sends `model-draft: null` when the
document held one, and `hf-repo-draft: null` when it held one (the existing every-save rule). It sends nothing
else for the draft.

**100.9** Choosing None from a saved MTP head sends the spec-type without its `draft-*` entries (`null` when
nothing remains), as brief 46's 46.7 does for a file; choosing A model file and picking a drafter sends
`draft-<kind>` first as 46.6 does (`draft-mtp` for an `mtp-` file). Switching MTP back to the saved source
before Save leaves the picker not dirty and sends nothing.

**100.10** The Drafter row of the Assets card reads `draft-mtp` and the N-gram drafters row reads the n-gram
entries as soon as the radio is checked (before Save), as for a file pick (40 F.12); the changed mark shows on
the fieldset (`ChangedText`) while the radio differs from the saved source.

**100.11** The Speculative decoding card's Draft group turns on live when the radio is checked
(`specGroupOn` reads `draft-mtp`) and its note `model-profile-draft-group-off` goes; Draft device and Draft GPU
layers stay locked, their rule being a draft **file** (their hints say "Disabled with built-in MTP heads"). Draft
n-max, n-min, p-min, n-ubatch and the two draft cache types are editable. Unchecking the radio turns the group
off again with the same note. The configuration page (instance profile entry) is outside this brief: DR1 makes it
read the model profile's `spec-type` and unlock the draft cache type and n-ubatch rows the same way, with
device-draft and n-gpu-layers-draft locked there too; the two pages agree on which rows a `draft-mtp` opens.

## 3. The `ple` row (100.12 to 100.14)

The key `ple` (llama.cpp `--ple`: the per-layer n-gram embedding table file of a model whose GGUF is split in
extra shards) is being added as a model file key by slice PLE1. Shown read-only until that slice makes it
editable.

| key | English text |
|---|---|
| `model-profile-ple` | `Per-layer n-gram table` |

**100.12** The Assets `<dl>` gains a row `model-profile-ple` after the N-gram drafters row, **only when the read
holds a non-empty `ple`** (trimmed); its value is the held value as a path (`pathRow`: the same class as the
Project URL, long unbroken values wrap by `anywhere`, no sideways scroll at 320 px).

**100.13** A profile with no `ple`, or with an empty one, shows no such row (no `None`). The row has no control,
no Tab stop, and is not in the page's Save, changed marks or gate (key not editable here; `api-contract.md`
"Accepted keys" is unchanged by this brief). PLE1 may widen that later.

**100.14** `model-profile-assets-read-only` (the line under the Assets pickers) stays; its text gains the new row
only if the coder shows the line while the row is there. Proposed text when `ple` is held:
`The Project URL and the Per-layer n-gram table cannot be changed here yet; they stay as the file has them. The Drafter follows the draft model picked above, and the N-gram drafters follow the boxes beside their names under Speculative decoding.`
(new key `model-profile-assets-read-only-ple`; the original is used when `ple` is absent).

---

## Accessibility

- Radios keep native `input type=radio` in the existing `fieldset` with `legend` ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)); the new radio's name is its full label, 40 px target
  ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
- The hint is text in the page, not a tooltip, and meets 4.5:1 as `.muted` does ([1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum),
  [1.4.13](https://www.w3.org/TR/WCAG22/#content-on-hover-or-focus) is moot).
- A radio appearing after the read changes nothing the user is on: no live-region announcement, no focus move
  ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input), [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
- Reflow at 320 px: the radio's label wraps ("The model's own MTP head"), the hint wraps with `overflow-wrap:
  anywhere`, no sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)); text at 200 % likewise
  ([1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).

## States

| state | what the user sees |
|---|---|
| facts pending / failed / reason | None and A model file only; no alert, no hint |
| facts `mtpHeads` 0 | same; a held `draft-mtp` with no file stays as the file has it (None checked, Drafter row `draft-mtp`), no change by the page |
| heads, nothing saved | three radios, None checked, the hint under them |
| heads, `draft-mtp` saved, no file | MTP checked, not changed; the Draft group on |
| heads, a drafter file saved | file checked (wins), MTP unchecked |
| saving refused (422) | as every picker: the alert under the radios, focus on the checked radio |

## Out of scope

Making `ple` editable (PLE1). Strata model profiles (brief 98c). The configuration page's rows (DR1, coordinator).
Showing the head's quantisation or speed (no figure in UI text). A hand-edited `draft-mtp` on a model with no
heads: the manager's save prune handles it, as today.

## Tests the tester turns (names `100.n`)

100.1, 100.2 `api.test`/page with a stub model-info; 100.3 four cases; 100.4 saved and late arrival (no changed
mark); 100.5 field absent; 100.6 hint id in `aria-describedby`; 100.7 radios in order, arrow keys; 100.8 three
bodies (from none, from a file, from `draft-simple,ngram-mod`); 100.9 None and back; 100.10 rows live; 100.11
Draft group on/off, device-draft locked, n-ubatch open; 100.12 to 100.14 the row with and without `ple`. A UX
check state is not required for this slice (a radio and a muted line); the designer's review shoots the card at
1280 and 320 px with the profile 7453ad0c.
