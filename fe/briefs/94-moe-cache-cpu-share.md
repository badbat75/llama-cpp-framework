# Brief 94: "MoE cache CPU share" on the configuration page (user, 2026-12-16)

Criteria are numbered **94.n**; test names cite them so (`94.3`). No em-dashes. Edit no code here.

User request (2026-12-16): expose llama-server's new `--moe-cache-cpu-share F`. Source: llama.cpp
`common/arg.cpp` ~2774 (the clone at the build root): "share of the MoE cache misses that the CPU computes from
the host experts instead of uploading them to the GPU once the cache is full, from 0 to 1 (default: 0.00)"; a value
outside 0..1 is refused by llama.cpp ("invalid value"); env `LLAMA_ARG_MOE_CACHE_CPU_SHARE`; default
`moe_cache_cpu_share = 0.0f` in `common/common.h`. It acts only with a MoE cache (`moe-cache-mib` above 0).

## 0. What exists

- `moe-cache-mib` is in `PLACEMENT_KEYS` (`crates/core/src/checks.rs`): it lives in the instance profile's
  configuration entry. The configuration page (`InstanceProfileModelEntry.tsx`, rows from `EntryCards.tsx`
  `ENTRY_KEYS`) draws it **read-only** with the note `model-profile-moe-later` (the web cannot yet compute its
  floor: `MODEL_PROFILE_KEYS_NOT_ON_WEB`).
- Floats on the page use `FLOAT_KEYS` and `numberError` (`ModelProfileCards.tsx`): a decimal, comma allowed
  (`field-error-decimal`), no range. `n-cpu-moe` and `n-cpu-ffn` are editable beside it.
- `pai-config` (the GUI) has no instance profiles: the web is first, as for briefs 88 to 93.

## 1. Decisions (the designer's)

- **Editable now, in the entry, directly after "MoE cache".** The share is a plain 0..1 number that needs no model
  facts, so the reason that keeps the MoE cache read-only does not apply. Making the user edit a file for it would
  be the worse design. It is a row of the same card as `moe-cache-mib` (the MoE keys), after it.
- **A fraction 0..1, as llama.cpp takes it, not a percentage.** One value the user sees is the value in the file
  and the flag; a percentage would need a conversion the hint must explain. The hint gives the reading ("0.25 =
  a quarter") instead.
- **Never disabled, never hidden.** While the MoE cache is off the field stays editable (a user may prepare it
  before turning the cache on in the file), and a note under it says it has no effect yet. The note is the state;
  a disabled field would hide a value the file holds.
- **"MoE cache is off"** = the entry's `moe-cache-mib` is unset, blank or 0. Read from the same value the MoE cache
  row shows (no new read).
- **Unset is the default.** Blank means "llama.cpp's own, 0"; saving a blank removes the key (the same as every
  optional number on the page). A typed 0 is kept as typed (it is a valid, explicit value).
- Out of scope: making `moe-cache-mib` editable (needs the model's facts), a slider, the model profile page (the key
  is placement, not model), the bff or `pai` command line beyond what section 4 says.

## 2. The row

Label key `model-profile-moe-cache-share`, English "MoE cache CPU share". A `kind: 'number'`, `integer: false`,
editable, with a range 0 to 1 (see 94.5). Text input, `inputmode` decimal (no sign needed; the existing floats
get none, keep that). No unit suffix (a ratio). Placeholder, if the page shows one for blank floats, is the default
`0`; if it shows none, none.

States:

| State | The row shows |
|---|---|
| Blank, MoE cache off | empty input; the off note below it |
| Blank, MoE cache on | empty input, no note (default 0 applies, said by the hint) |
| Value, MoE cache on | the value; no note |
| Value, MoE cache off | the value; the off note |
| Invalid text or outside 0..1 | `aria-invalid`, the inline error under the field, Save refused client side |
| Saving, saved, restart offer | as every field of the page (DESIGN 5.2); a change needs a restart, the page's Restart offer shows |

## 3. Texts (proposed keys for `fe/src/strings/en_US.json`)

- `model-profile-moe-cache-share`: "MoE cache CPU share"
- `model-profile-moe-cache-share-hint`: "When the MoE cache is full and a token needs an expert that is not in it, llama.cpp can either upload that expert to the GPU or let the CPU compute it from the copy in RAM. This is the share of such misses the CPU takes: 0 uploads them all, 1 computes them all on the CPU, 0.25 a quarter.\nA higher share spares PCIe traffic and costs CPU time. Experimental, like the MoE cache.\nNo effect while MoE cache is 0 (off).\nDefault: 0 (llama.cpp's own).\nFlag: --moe-cache-cpu-share"
  (the page's hint shape: prose, `Default:` and `Flag:` lines; the Flag line is what the hints already end with)
- `model-profile-moe-cache-share-off`: "MoE cache is off, so this share has no effect yet."
- `field-error-share`: "Enter a number from 0 to 1, such as 0.25 (a decimal comma also works)."
- `api-share-out-of-range`: "{0} = `{1}` is not a number from 0 to 1" (the bff refusal, shape of `api-not-a-number` at line 441;
  args: key, value). The existing `api-not-a-number` serves a non-number.

Existing key `model-profile-moe-later` stays as is (it speaks for the MoE cache only). Its mention in the hint of
"MoE cache" must match the label of that row ("MoE cache").

## 4. What the backend needs (for the coordinator and the tester; no Rust design here)

1. `moe-cache-cpu-share` in `PLACEMENT_KEYS` (`crates/core/src/checks.rs`) so it moves into the configuration entry
   with `moe-cache-mib` and is in the model profile key set once (the "every key is placement or stay, never
   both" invariant already tested), and in `ENTRY_KEYS` (`fe/src/EntryCards.tsx`, mirror).
2. A 0..1 float check: the value parses like the float keys (`ini::parse_float`, comma accepted, finite), then
   `0.0 <= v <= 1.0`, else a new refusal `share-out-of-range` (key, value) with its `cli.toml` text and the bff's
   key; a non-number keeps `not-a-number`. The name `MODEL_PROFILE_FLOAT_KEYS` lists keys with no range, so the
   range check is a second, separate list or rule. Accepted blank (the key is removed).
3. Written into the llama-server section of the entry's launch (as `--moe-cache-cpu-share <value>`, or the key in
   the effective section the manager renders), omitted when unset, so llama.cpp's default applies. The value is
   written as the user typed it after the decimal-comma normalisation (the same as `min-p`).
4. The bff's accepted entry keys (`fe/briefs/api-contract.md` "Accepted keys") gain it; a key outside the list is 400.
5. The `models.ini` comment block that documents each key (`model_profiles.rs` ~2300) gains one line for it.

## 5. Acceptance criteria

- **94.1** The configuration page of an entry shows a row labelled "MoE cache CPU share" directly after the row
  "MoE cache", in the same card, editable (an enabled text input, not `aria-disabled`).
- **94.2** The row's value is the entry's `moe-cache-cpu-share` (the stub's entry body); blank when the key is absent.
- **94.3** The hint (`model-profile-moe-cache-share-hint`) is reachable the way every row's hint is (the existing
  hint control; the input is `aria-describedby` it or its own pattern), and ends with the `Flag: --moe-cache-cpu-share`
  line.
- **94.4** When the entry's `moe-cache-mib` is absent, blank or `0`, the note `model-profile-moe-cache-share-off`
  shows under the field and the input's `aria-describedby` includes the note's id (4.1.3: the note is a status of
  the field, not an alert). When `moe-cache-mib` is above 0, the note is not in the DOM. Editing the share does
  not change the note.
- **94.5** Client validation: blank is valid; `0`, `0.25`, `0,25` and `1` are valid; `-0.1`, `1.01`, `2`, `abc` and
  `1e` are not. A bad value sets `aria-invalid="true"`, shows `field-error-share` under the field (linked by
  `aria-describedby`, 3.3.1), and refuses Save without a request.
- **94.6** Saving a valid value sends `moe-cache-cpu-share` in the entry's save body exactly as typed with a decimal
  comma turned into a point (`0,25` sends `0.25`); saving blank sends the key removed (as an optional number does
  today). Save with no change to this field sends it unchanged, as the page does for every field.
- **94.7** The server's refusal `share-out-of-range` (422, key and value as args) shows `api-share-out-of-range`
  with the args filled, **under the field** (the page's field-refusal rule: a refusal that names a field is that
  field's error, not the page's alert; coordinator decision, 2026-12-16), and moves focus to the field and marks it
  `aria-invalid` (3.3.1). The field the refusal names is `moe-cache-cpu-share` (`InstanceProfileModelEntry.tsx`
  `REFUSALS.text` and `.field`, the `share-out-of-range` cases).
- **94.8** A change that is saved shows the page's Restart offer when the instance is running (DESIGN 5.2), no
  separate text.
- **94.9** Keyboard and reader: Tab reaches the input after the MoE cache row's last stop (MoE cache is read-only,
  so after "MoE CPU layers"; the order is the visual order, 2.4.3); the input has its visible label as its name
  (4.1.2, 2.5.3: the name contains the visible text "MoE cache CPU share"); an error is announced on focus through
  `aria-describedby`; no placeholder carries meaning (3.3.2).
- **94.10** 320 px (1.4.10): the label wraps and the input fits the card with no sideways scroll; at 200% text no
  clipping. Same grid as the neighbouring number rows (the Pitfalls on `.field` apply; measure x at 1280 px).
- **94.11** The new strings keys exist in `en_US.json`, have no em-dash, and `strings` lint finds none unused or
  missing.
- **94.12** Backend (the tester's `pai-core`/`pai-bff` tests): section 4.1 to 4.4: the key is accepted in an
  entry save, a value 0..1 is stored, `1.5`, `-1` and `nan` are refused (`share-out-of-range` or `not-a-number`),
  blank removes it, and the launch line carries `--moe-cache-cpu-share` only when set.

## 6. UX check states (`fe/ux/check.js`)

Add one state on the stub's entry (the one that lists entries, `default` or `coder`, never `office`): the page with
the share row visible and the off note shown (stub entry with no `moe-cache-mib`), Chromium, Firefox and WebKit at
1280 and 320 px, light and dark, axe clean, no sideways scroll. A second state with a typed `2` and the error shown
(`field-error-share`), same matrix. No other new state.

## 7. Questions only the user can answer

1. Fraction 0..1 (recommended, matches the flag and the file) or percentage? Brief assumes the fraction.
2. Should the field stay editable while the MoE cache is off (recommended, with the note) or be disabled until the
   cache is above 0? Brief assumes editable.
