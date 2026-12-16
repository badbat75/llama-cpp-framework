# Brief 95: "MoE cache" becomes editable on the configuration page (user, 2026-12-16)

Criteria are numbered **95.n**; test names cite them so (`95.3`). No em-dashes. Edit no code here.

User request (2026-12-16): the last read-only data row of the web UI, "MoE cache" (`moe-cache-mib`, llama-server
`--moe-cache-mib N`: MiB of GPU cache for the MoE experts kept in host memory, split among the GPUs like the
layers; 0 or absent = off), is edited on the web. The user accepted: an integer MiB field on the entry page, blank
or 0 = off; with split mode tensor the field stays editable and the page says the combination is refused; the
manager's refusal shows under the field; the share's off note (brief 94) follows the cache value live. Out of scope:
suggesting a size from the model's facts (later), a slider (no maximum is known), the model profile page.

## 0. What exists

- The row: `ModelProfileCards.tsx` ~632, `kind: 'number'`, `integer`, `unit: 'MiB'`, **not** `editable`, preceded by
  the note row `moe-later-note` (`model-profile-moe-later`, "stays as the file has it ... change it in models.ini").
  The key is already in `INT_KEYS` (min 0, no max, `field-error-number-min` with 0), in `ENTRY_KEYS`
  (`EntryCards.tsx`), in `PLACEMENT_KEYS` and in the manager's `INT_NON_NEGATIVE` list (`checks.rs` 337). So the
  entry save already takes it as a whole number from 0 up.
- The share row (brief 94, shipped) reads `values['moe-cache-mib']` for its off note: once the cache is editable it
  follows the draft live with no new code (95.6 pins it).
- The refusal exists: `moe-cache-with-tensor-split` (`checks::moe_cache_split`: `moe-cache-mib` above 0 with
  `split-mode` = `tensor`, trimmed; blank, `layer`, `row`, `none` pass), 422, no args. `InstanceProfileModelEntry.tsx`
  `REFUSALS` already maps it to the field `moe-cache-mib` and `api-moe-cache-with-tensor-split`.
- llama.cpp's own doc (`docs/moe-cache.md`): the cache helps only for experts that stay in host memory (`-cmoe`,
  `-ncmoe`, `-ot`); the existing hint `model-profile-moe-cache-hint` already says it, in its second line. Kept.
- `pai-config` (the GUI) has no instance profiles: the web is first. `pai` edits the key in the file.

## 1. Decisions (the designer's)

- **Same control as MoE CPU layers and the other MiB fields**: text input, `inputmode="numeric"`, unit "MiB" after
  it (DESIGN "Unit"), no slider (the upper bound needs the model; "Slider only while the maximum is known"),
  no placeholder (criterion 87: blank is not a value).
- **Blank and 0 both mean off.** Blank removes the key on save (as every optional integer of the page); a typed `0`
  is sent as `0`. No separate switch: a switch would only repeat "0".
- **Never disabled, not for a dense model either.** The dense note above MoE CPU layers speaks for that field. An
  open cache on a dense file does nothing, harmlessly, as the hint says ("with none, llama.cpp runs without a
  cache"). A lock would hide a value the file holds.
- **The note is shown, the save is not blocked.** With the cache above 0 and the page's draft split mode `tensor`, a
  note under the cache field says the combination is refused. Save still goes to the manager (the user accepted:
  the manager's refusal is the authority and shows under the field, 95.9). While the field shows an error
  (client or refusal) the note is not drawn, so the same message never shows twice.
- **The conflict note lives under the cache field, where the user fixes it**, and the refusal text names the
  fields by their visible labels (the web text, not the INI key names the CLI uses). Fixing it means the cache or
  the split mode, so the note says both.
- **Remove `moe-later-note`** (row, `ENTRY_NOTES` item, string `model-profile-moe-later`): its claim becomes false.
- **Design advice, not in this slice** (ranked): (1) a suggested size beside the field from the model's floor and
  free VRAM (the manager already computes the floor, `validate_moe_cache_floor`, for the model profile save); the
  floor is a hard lower bound, so a user typing 100 MiB today meets a failed load, not a refusal on this page;
  (2) a situational line "no experts in RAM, the cache has nothing to do" when MoE CPU layers is 0 and no rule
  sends `exps` to the CPU; (3) the reverse note under GPU split mode when tensor is picked with a cache set.

## 2. The row

Label `model-profile-moe-cache` ("MoE cache"), existing. Row order unchanged: MoE CPU layers, MoE cache, MoE cache
CPU share, Dense FFN CPU layers.

| State | The row shows |
|---|---|
| Absent, box ticked | "default" box ticked, input disabled and empty, "MiB" after it; nothing else |
| Box unticked, blank or 0 | input empty or `0`; nothing else |
| Value above 0, split mode not tensor | the value; no note |
| Value above 0, split mode tensor (draft) | the value; the tensor note under it |
| Invalid text (`abc`, `-1`, `1.5`, `1e3`), after Save is pressed | `aria-invalid`, `field-error-number-min` ("Enter a whole number of at least 0.") under it, focus on the input, Save refused client side, no tensor note; before Save, only the typed text |
| Manager refusal `moe-cache-with-tensor-split` | `api-moe-cache-with-tensor-split` under the field, focus on the field, `aria-invalid`, no tensor note |
| Saving, saved | as every field (DESIGN 5.2); a change needs a restart: the page's Restart offer |

## 3. Texts (keys of `fe/src/strings/en_US.json`)

- `model-profile-moe-cache-tensor-note` (new): "GPU split mode is tensor, which does not work with a MoE cache: Save will be refused. Set the cache to 0 or pick another split mode."
- `api-moe-cache-with-tensor-split` (existing, rewritten for the web): "MoE cache with GPU split mode tensor: llama.cpp's MoE cache does not support tensor parallelism and the model would not load. Set the MoE cache to 0 or pick another GPU split mode." (the CLI text in `cli.toml` keeps its key names.)
- `model-profile-moe-cache-hint`: unchanged. `field-error-number-min`: existing.
- Deleted: `model-profile-moe-later`.

## 4. Acceptance criteria

- **95.1** On the entry page the MoE cache input (`#model-profile-moe-cache-mib-control`) follows the page's
  pattern for an optional whole number: with the key absent its "default" box (`#model-profile-moe-cache-mib-box`)
  is ticked and the input is natively disabled and empty; unticking the box enables it (no `disabled`, no
  `aria-disabled`). No rule locks it in any state of the model facts read: reading, dense, experts, failed. Its
  "MiB" unit is shown; no slider; no placeholder.
- **95.2** Its value is the entry's `moe-cache-mib`, blank when absent.
- **95.3** `moe-later-note` is gone: its text is nowhere on the entry page, and the key `model-profile-moe-later`
  is not in `en_US.json` (strings lint finds no unused key).
- **95.4** Client validation, as for every number field of the page, runs when Save is pressed, not while typing:
  blank (box ticked), `0`, `512` valid; `abc`, `-1`, `1.5`, `1e3` refuse Save without a request, set
  `aria-invalid="true"`, show `field-error-number-min` (0) under the field linked by `aria-describedby` (3.3.1), and
  move focus to the input (measured 2026-12-16, 1280 and 320 px).
- **95.5** Save sends `moe-cache-mib` as typed when valid; blank sends the key removed; no change sends it as
  read, as for every field of the page.
- **95.6** The share's off note follows the draft live: typing `512` in the cache removes the note
  `model-profile-moe-cache-share-off` under the share before any Save, clearing it (or `0`) brings it back.
- **95.7** With the cache above 0 and the draft `split-mode` `tensor` (loaded or picked in the GPU split mode
  select), `model-profile-moe-cache-tensor-note` shows under the cache field and the input's `aria-describedby`
  includes the note's id. With cache 0 or blank, or another split mode (blank, `layer`, `row`, `none`), the note is
  not in the DOM. It follows both fields live (no Save). Not `role="alert"`.
- **95.8** The note sits inside a container with `role="status"` that is in the DOM before the note appears (4.1.3:
  picking tensor in another field announces it without moving focus). The share's off note (94.4) stays as it is.
- **95.9** A 422 `moe-cache-with-tensor-split` on Save shows `api-moe-cache-with-tensor-split` under the cache
  field (not in the page alert), moves focus to the cache input, sets `aria-invalid` (3.3.1), and hides the tensor
  note while the error shows. Editing the cache or the split mode clears the error as the page does for every
  field refusal.
- **95.10** The model profile page (`#/profiles/model/<id>`) shows no MoE cache and no MoE cache CPU share row:
  both keys are entry keys (`STAY_KEYS` does not list them).
- **95.11** A saved change shows the Restart offer when the instance runs (DESIGN 5.2); no separate text.
- **95.12** Keyboard and reader: Tab order is the visual order (2.4.3): MoE CPU layers input and slider, MoE cache
  input, MoE cache CPU share input, Dense FFN CPU layers. The input's name is its visible label "MoE cache" (4.1.2,
  2.5.3); error and note are read through `aria-describedby`; focus is never taken by the note.
- **95.13** 320 px (1.4.10) and 200% text (1.4.4): label wraps, input and "MiB" stay on one line, the note wraps,
  no sideways scroll, no clipping. Same grid as the neighbouring rows (measure x at 1280 px: the Pitfalls on
  `.field`).
- **95.14** Strings: the new and changed keys have no em-dash, and the lint finds none missing or unused.

## 5. UX check states (`fe/ux/check.js`)

On the stub's entry `default` (never `office`), Chromium, Firefox and WebKit, 1280 and 320 px, light and dark, axe
clean, no sideways scroll:

1. `instance-profile-entry-moe-cache`: the cache field present, no `model-profile-moe-later` text; click the
   "default" box (`#model-profile-moe-cache-mib-box`) and wait for the input enabled, fill `512`, then the share's
   off note is gone (95.6).
2. `instance-profile-entry-moe-cache-tensor`: untick the box, fill the cache `512` and set the GPU split mode select to `tensor` in
   a `script` step (the chain has no select verb), then wait for the tensor note (95.7).
3. `instance-profile-entry-moe-cache-error`: untick the box, fill `-1`, click "Save changes", then wait for the
   error text under the field (95.4). A fill alone shows no error.

The existing 94 states keep their meaning; the first one (off note on the stub entry) stays valid.

## 6. For the coordinator and the tester: what the backend needs

1. **Entry save accepts `moe-cache-mib`**: no change expected (placement key, manager int check). The tester pins
   it with a bff/manager test: 200 with `512`, blank removes the key, `abc`/`-1` is 422 `not-whole-number-in-range`
   with its field.
2. **Refusal field mapping**: `crates/bff/src/instance_pool.rs` ~1406 returns no `field` for
   `moe-cache-with-tensor-split` (`KEY_IS_FIELD` holds only keys whose first arg is the field; this key has no
   args). Add an arm `"moe-cache-with-tensor-split" => Some("moe-cache-mib")` as `model_profiles.rs` `field_of`
   (~342) does, so the contract and the reply agree; the web already maps it client side. The tester pins: an entry
   save with cache 512 and `split-mode = tensor` is 422 with that key and field `moe-cache-mib`. If the entry
   save does not run `moe_cache_split` at all, that is a defect to tell the coordinator before the coder starts.
3. **Docs/comments** (coder, docs agent): the doc comment of `MODEL_PROFILE_KEYS_NOT_ON_WEB`
   (`checks.rs` ~537) says the MoE keys "need the model's facts"; rewrite it: both are entry keys, edited on the
   configuration page and never on the model profile page, so they stay in this list by design.
   `fe/briefs/api-contract.md` ~667 to 670 and `crates/bff/README.md` ~1190, ~1808 say `moe-cache-mib` is read-only
   on the web: update.
4. **Not run at entry save**: `moe-cache-below-floor` (`pai-app` `validate_moe_cache_floor`, reads the model's
   header, a plain text with no key). Out of scope here; if the manager answers it at an entry save it shows as the
   page's alert with its own text, no new mapping.
5. Frontend: `editable: true` on the row; delete the `moe-later-note` row and its `ENTRY_NOTES` item;
   `InstanceProfiles3.test.tsx` ~480 and `fe/src/test/bff.ts` ~1322 name the note and its string: the tester
   updates them.

## 7. Questions only the user can answer

1. Should Save also be refused client side for cache above 0 with tensor (a quicker answer, no round trip)? Brief
   assumes **no**: the manager is the authority, as you accepted; the live note already says it.
2. A suggested size from the model's facts: when? (Advice 1 above is the most useful follow-up; a user cannot
   guess the floor.)
