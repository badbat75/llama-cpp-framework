# Brief 109s (SH2c): the Strata pages offer only what the model's shape takes

PLAN.md 13c, SH2: each Strata shape runs its own engine program, which refuses most flags (architect,
2026-12-18, from each program's usage text). SH2a (2696c041) made the manager refuse, at a model
profile's save, a key or a `kv` value the shape does not take; a configuration's save cannot see the
model's shape, so there the refusal comes only at the start (PLAN.md "Known limit of SH2a"). This
slice closes that gap in the web UI: both pages offer only the shape's keys and `kv` values, and keep
on screen, marked, a saved value the shape does not take, so the user can clear it. Coordinator's call
(overnight, the user reviews): a key the shape does not take is refused when saved, never dropped
silently.

## 1. Source of truth (`crates/core/src/strata_cfg.rs`, SH2a)

- `emits_flag(key, value)`: a key becomes an engine flag when it is one of `FLAGS`, `FLAGS_AFTER`,
  `FLAGS_LAST` (any value), or `mmap-experts = true`, `expert-profile-learn = on`. `vision` is no
  longer refused by shape: SH2b renders `--vision <mmproj path>` on hy4 and inkling2, and a missing
  `mmproj` is refused with `strata-model-key-missing` [mmproj], as on the default shape.
- `shape_flags(shape)`: `hy4` takes only `native`, `max-context`, `kv`; `inkling2` takes those and
  `vram-reserve-mib`; `default` and `q4_lite` take every flag key.
- `shape_kv(shape)`: `default` fp16, int8, q4_0, k8v4; `q4_lite` fp16, int8, q4_0, k8v4, fp8; `hy4`
  fp16, q8, auto; `inkling2` auto, fp16, fp8 (in this order, which the select keeps).
- `check_model_profile` runs on every Strata model profile save and create (`service.rs` 4640,
  `strata_cfg.rs` 897) and on the import (`strata_import.rs` 128); `check_shape` also runs at the
  render (`strata_cfg.rs` 695, model profile and configuration together).
- Refusals (`crates/core/strings/cli.toml` 1072, 1074): `strata-shape-key` args `[key, shape]`,
  `strata-kv-value` args `[value, shape]`. The web UI maps neither today (`StrataModelForm.tsx`
  REFUSALS knows `strata-shape-engine` only).

Non-flag keys are never refused by shape: on the model profile `display-name`, `shape`, `arch`,
`tokenizer`, `mmproj` and the sampling and `reasoning-effort` rows; on the configuration `gpu`,
`layer-split`, `replicas`.

Which rows each page offers (rows not listed are always offered):

| Page | Row (key) | default, q4_lite | hy4 | inkling2 |
|---|---|---|---|---|
| model | Pack folder (`pack`) | yes | no | no |
| model | Model file (`native`) | yes | yes | yes |
| model | Per-layer embeddings file (`ple-gguf`), Dense weights file (`native-dense-gguf`), Multi-token prediction (`mtp`), Expert profile (`expert-profile`), Expert profile output (`expert-profile-save`) | yes | no | no |
| model | Draft window (`spec`), Draft confidence (`spec-min-p`): the Speculation card | yes | no | no |
| configuration | Context size (`max-context`), KV cache format (`kv`) | yes | yes | yes |
| configuration | Prompt chunk (`prefill`), Expert cache (`expert-cache`), Conversation cache size and slots, Read experts from the file (`mmap-experts`) | yes | no | no |
| configuration | Card memory kept free (`vram-reserve-mib`) | yes | no | yes |
| configuration | Rebalance every, Swaps per rebalance: the Adaptive experts card | yes | no | no |
| configuration | Picture reader (`vision`) | yes | yes | yes |

## 2. Decisions (overnight, the user reviews)

1. **A row the shape does not take is hidden while empty, shown and marked while it holds a value**
   (on the page or in the file). Hiding a saved value would hide what Save sends; refusing to show
   it would leave the user unable to clear it. **Recommended over** hiding everything (silent) and
   over showing every row disabled (a long page of dead rows on hy4).
2. **The page refuses Save itself** while a marked row holds a value, with the same words as the
   manager's refusal, before any request: the configuration's save cannot be checked by the manager
   (SH2a's limit), so only the page can stop it; on the model profile the page's check spares a round
   trip and names the row.
3. **Changing the Shape select on the model profile re-draws at once** (draft only, nothing saved):
   rows the new shape does not take and that are empty disappear; those with a value stay, marked.
   Switching back brings every row back with what it held. Nothing is cleared for the user.
4. **The configuration page learns the shape from the model profile it already reads**
   (`readFromModel`, `InstanceProfileModelEntry.tsx` 362: `shape` joins `FROM_MODEL`; absent =
   `default`; a Shadow reads its original's). If that read fails, the page cannot tell: it offers
   every row and says so (SH2c.9); the start still refuses.
5. **Vision is the same on every shape** (SH2b landed first): the Picture reader works as on the
   default shape, with the existing "Set the picture projector first" line when the model profile has
   no `mmproj`; no shape-specific line.
6. **A ticked KV cache format shows `fp16` only on the `default` shape** (the engine's own, brief
   108); on `q4_lite`, `hy4` and `inkling2` no source states the program's default, so the ticked
   select shows `field-default-words-engine` "the engine decides" (108d's rule).

## 3. Criteria (prefix `SH2c`, free in `fe/src` and `fe/ux`)

- **SH2c.1 Model profile rows by shape.** On `#/profiles/model/<strata id>`, with Shape `hy4` or
  `inkling2`, the rows of section 1's "no" cells are absent from the page while empty, and the
  Speculation card is absent when both its rows are; with `default`, `q4_lite` or the box ticked, every
  row is drawn as today.
- **SH2c.2 The shape's note.** Under the Shape select of a shape that takes fewer keys, a muted line
  `strata-shape-fewer` filled with the shape, in the select's `aria-describedby`
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)). None on `default` or `q4_lite`.
- **SH2c.3 Changing the shape re-draws** (decision 3): a test changes Shape from `default` to `hy4` on a
  profile holding `pack` and `spec`: Pack folder and Draft window stay, each marked (SH2c.4); Multi-token
  prediction (empty) is gone; back to `default`, every row is drawn with its text. The focus stays on
  the Shape select; nothing is sent ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)).
- **SH2c.4 A held key the shape does not take is marked.** Its row stays, enabled, with a notice under
  its control, `strata-shape-not-taken` filled with the shape, in the control's `aria-describedby`;
  clearing the row (empty text, or the Default box ticked) removes the notice and, on the next render,
  the row (decision 1).
- **SH2c.5 Configuration rows by shape.** On the configuration page of a model whose shape is `hy4`:
  Context size and KV cache format are drawn; Prompt chunk, Expert cache, Card memory kept free,
  Conversation cache size and slots, Read experts from the file and the Adaptive experts card are not;
  GPUs, Layer split and Replicas are drawn as today. On `inkling2` the same, plus Card memory kept free.
  On `default` and `q4_lite`, as today.
- **SH2c.6 KV formats by shape.** The KV cache format select lists `shape_kv`'s values in its order
  (section 1), no other. Ticked: `fp16` on `default`, else the words "the engine decides" (decision 6).
  A held `kv` the shape does not take is a last extra option, selected (108c's unlisted-value rule),
  with the notice `strata-shape-kv-not-taken` filled with the shape and the value, in the select's
  `aria-describedby`; choosing a listed value or ticking the box removes it.
- **SH2c.7 Vision on hy4 and inkling2** (amended: SH2b landed first): the Picture reader behaves as on
  the default shape: enabled with a projector, disabled with `strata-entry-vision-needs` and the model
  profile's link without one. No shape-specific line, no mark on a held `cpu` or `gpu`.
- **SH2c.8 The page refuses Save** while any marked row holds a value (SH2c.4, SH2c.6): no
  request is sent; the Save bar shows the alert `api-strata-shape-key` (or `api-strata-kv-value` for
  `kv`) filled as the manager would fill it, the first marked row in page order gets `aria-invalid` and
  the focus (DESIGN 5.2, [3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)). Clearing the
  rows lets Save send.
- **SH2c.9 Shape unknown.** When the configuration page's model profile read fails, every row is drawn
  as today and a muted line `strata-shape-unknown` sits under the intro. No row is marked.
- **SH2c.10 The two refusals, mapped.** On both forms a `422` `strata-shape-key` shows
  `api-strata-shape-key` and marks the row of its key (args[0]); a key with no row on the page marks
  the Shape row (model) or the intro's alert alone (configuration). `strata-kv-value` shows
  `api-strata-kv-value` on the KV cache format row. Focus as DESIGN 5.2.
- **SH2c.11 What is sent.** Hidden rows send nothing (they are empty); a row the user cleared sends its
  removal as today; the page never removes a key on its own.
- **SH2c.4a A marked row is never folded away** (review of SH2c, 2026-12-18: Draft window's notice sat
  in the Speculation card, folded by default, `StrataModelForm.tsx` 379). A card holding a marked row
  (SH2c.4, SH2c.6) is open on arrival, whatever the stored card layout says, and opens when a Shape
  change marks a row in it (the card memory's `show`, as a focus move does, 23 K.6). The user's own
  toggle still folds it afterwards.
- **SH2c.12 Tokenizer on hy4 and inkling2.** These programs read no pack, and the render requires
  `tokenizer` (`strata_cfg.rs` ~699, `required(profile, "tokenizer")` when the shape has its own
  flags). On these shapes the Tokenizer folder row has no placeholder (today "the pack's tokenizer"),
  and its hint is `strata-model-tokenizer-hint-own` filled with the shape. The page today does **not**
  refuse Save for a missing required key: it shows the Notice `strata-model-incomplete` above the
  cards while `pack` or `native` is empty (98c.3, `StrataModelForm.tsx` 582-594), and the profile
  saves. This slice matches that: on hy4 and inkling2 the Notice is `strata-model-incomplete-own`,
  shown while `native` or `tokenizer` is empty, and `pack` no longer counts (it is not taken there);
  on `default` and `q4_lite` the Notice is unchanged. No Save refusal for a missing key.
- **SH2c.13 A row the shape does not take drops its "Required" words.** On hy4 and inkling2 the Pack
  folder's hint is `strata-model-pack-hint-shape` filled with the shape (no "Required to start"); the
  other refused rows' hints state no requirement and stay as they are.
- **SH2c.14 The error replaces the notice.** While a marked row is `aria-invalid` (after SH2c.8's
  refusal, or a 422, SH2c.10), its notice (`strata-shape-not-taken`, `strata-shape-kv-not-taken`) is
  not rendered and its `aria-describedby` names the error and the hint, not the notice; once the row
  is changed (the error cleared) and it still holds a value the shape does not take, the notice is back.
- **SH2c.15 The configuration says why it is short.** On a configuration whose model's shape is hy4 or
  inkling2, the muted line `strata-shape-fewer` filled with the shape sits right under the intro
  (`entry-strata-intro`); none on `default`, `q4_lite`, or an unknown shape (SH2c.9's line instead).

## 4. Strings (`fe/src/strings/en_US.json`)

```
"strata-shape-fewer": "The {0} program takes fewer settings: only those are shown.",
"strata-shape-not-taken": "The {0} program does not take this setting. Clear it before saving.",
"strata-shape-kv-not-taken": "The {0} program does not take the format {1}. Choose one of its formats, or tick default.",
"strata-shape-unknown": "The model profile could not be read, so this page cannot tell the model's shape: every setting is shown, and a start refuses those the shape does not take.",
"api-strata-shape-key": "The shape {1} does not take the key {0}. Clear it, or choose another shape.",
"api-strata-kv-value": "The shape {1} does not take kv = {0}. Choose one of its formats.",
"strata-model-tokenizer-hint-own": "The tokenizer's folder. Required to start: the {0} program reads no pack, so it needs this folder named.\nKey: tokenizer",
"strata-model-incomplete-own": "This model profile cannot start an instance until its model file and its tokenizer folder are named.",
"strata-model-pack-hint-shape": "The folder of Strata's repacked weights. The {0} program reads no pack: clear it.\nKey: pack (flag --pack)"
```

`{0}` and `{1}` in the `api-` keys follow the manager's args (`[key, shape]`, `[value, shape]`); the
page fills them the same way for its own refusal (SH2c.8). Shape names (`hy4`, `inkling2`) are data,
not strings.

## 5. UX check (`fe/ux/check.js`) and stub (`fe/ux/stub.py`)

Stub: a new `stratashape` setting (default `none`, today's documents):
- `q4_lite`, `hy4`, `inkling2`: `strata_model_doc` gets `shape` = that value (stub fix after the
  first run: `stub.py` ~953 rebuilt `values` for hy4 and inkling2 and dropped `shape`; the rebuilt
  dict keeps `"shape": shape`); for `hy4` and `inkling2`
  its values are `native` and `tokenizer` only (no `pack`, no `mmproj`); with `stratacfg=one` the
  entry's values are `gpu = 0,1`, `max-context = 8192` only (no `kv`, `vision` off).
- `hy4keys`: `strata_model_doc` with `shape = hy4` plus `pack` and `spec = 4`; with `stratacfg=one`
  the entry is today's `one` (`kv = q4_0`, `vision = cpu`), so both pages hold refused values.
- The model-info read (`stratasplit`) is unchanged.

New states (`session=admin&engines=two&stratacfg=one&stratashape=...`):
- `strata-model-shape-hy4-sh2c` (`hy4`), `#/profiles/model/strata-a`: expect the Model file row and the
  `strata-shape-fewer` line; absent: the Pack folder row, the Speculation card's toggle, the Notice
  `strata-model-incomplete-own` (native and tokenizer are named) and any input with the placeholder
  `strata-model-tokenizer-placeholder` (SH2c.12).
- `strata-model-shape-keys-sh2c` (`hy4keys`), same page: expect `strata-shape-not-taken` under the Pack
  folder row and under the Draft window row (count 2: the Speculation card opens itself, SH2c.4a), and
  the Notice `strata-model-incomplete-own` (the `hy4keys` stub profile names no `tokenizer`). Opens: fill the model name or any taken field,
  click Save, `then` the Save bar's alert holding `api-strata-shape-key` filled with `pack`, `hy4`.
- `strata-configuration-hy4-sh2c` (`hy4`), `#/profiles/instance/strata-ip/models/a1b2c3d4`: expect the
  Context size and KV cache format groups and the `strata-shape-fewer` line (SH2c.15); absent: the
  Prompt chunk and Card memory kept free groups. The KV options: a `script` step sets the select to `q8` and a `wait`
  for `select:has-text("q8")` (the playbook's select rule).
- `strata-configuration-inkling2-sh2c` (`inkling2`): expect the Card memory kept free group; absent:
  Prompt chunk.
- `strata-configuration-keys-sh2c` (`hy4keys`): expect `strata-shape-kv-not-taken` under KV cache format;
  the Picture reader card holds no `strata-shape-not-taken` (vision is taken, SH2c.7).
Each runs the probes `default-box` and `default-words-fit`. Expects only what the page draws on
arrival; what a click brings goes in the `opens` chain's `then` or `wait` (an expect is read before
`opens`).

Look at the 320 px shots: the notices under their rows, nothing cut, and the hy4 configuration page
(short) not looking broken.

## 6. Out of scope

`--engram`, the import's own messages (SH2d), the server profile
(no shape-dependent key), Shadow keys the configuration page draws no row for (`split-engine`,
`ple-io`, `expert-profile-learn`: never set by the web UI).

## 7. Questions

1. Settled (coordinator, 2026-12-18): the page follows `shape_kv`, the single source; the HIP note
   (inkling2's launcher allows fp16 and fp8 only) is recorded in PLAN.md as unverified.
2. q4_lite's default `kv`: no source; the ticked select says "the engine decides" (decision 6).
