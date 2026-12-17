# Brief 101: `ple` as a plain text field (PLAN step 37, slice PLE2)

Criteria are numbered **101.n**; test names cite them so (`101.4`). Grep of `fe/src` for `101.` found none
(2026-12-17). One small slice: 101.1 to 101.9.

User's word (2026-12-17): "attiva solo ple e basta per ora". `ple` becomes a web key, shown on the model
profile page as **one plain text field** in the Assets card: the comma list of paths as llama.cpp takes it
(`--ple` / `--shard`: a shard holding only the per-layer token embedding table replaces the model's own, so one
table can serve several quantizations). No rows, no picker, no listing check, no folder logic (an earlier
draft of this brief had them; the user cut them). Brief 100's read-only `ple` row and its `-ple` note variant
**are replaced** by this field.

## 0. What exists and why plain

- Backend (PLE1): `ple` is kept across saves, comment markers refused, one `files` row per path, delete-with-
  files rule. The web PUT refuses it today (`MODEL_PROFILE_KEYS_NOT_ON_WEB`): the bff accepts it in this slice
  (section 4).
- `pai-config` takes the same typed list. Same key, same text. Reused: the page's plain text field of a free-
  text key (`chat-template-kwargs`'s kind of field: label, hint, changed mark, absent value, `aria-invalid`).
- A free-typed path is the only way for now; whether it exists is not checked here (a missing file fails at the
  engine's load, as for any hand-written value). **Preference**: the hint says so in one line.

## 1. Strings (proposed keys, `fe/src/strings/en_US.json`)

| key | English text |
|---|---|
| `model-profile-ple` | `Per-layer n-gram table` (exists from brief 100; now the field's label) |
| `model-profile-ple-hint` | `Optional. Extra GGUF files for the model, such as a per-layer n-gram table, separated by commas (llama.cpp's --ple). The paths are not checked here.` (reworded to the source: llama.cpp's `--ple` help says only "extra GGUF shards for the model, comma separated; paths may live anywhere") |
| `model-profile-assets-read-only` | its original text; remove `model-profile-assets-read-only-ple` if brief 100 added it |

The field's absent value, changed mark and errors use the strings the other text fields use.

## 2. The field (101.1 to 101.6)

**101.1** The Assets card, after the Draft model picker and before the read-only `<dl>`, has a text field
labelled `model-profile-ple` with the hint `model-profile-ple-hint` always visible under it (`<p
class="muted">`, its id in the input's `aria-describedby`). Shown for every profile, not only when `ple` is
held. Brief 100's `<dl>` row `model-profile-ple` and the `pleOf` read-only code go.

**101.2** The field holds the saved value as the file has it (trimmed) at arrival; no `ple` is an empty field
with no placeholder text beyond the page's usual one for an unset key. Monospace, as the other path fields.

**101.3** Typing changes the field: the changed mark (`ChangedText`) shows while the trimmed text differs from
the saved one, and the Assets card's changed state and the page's Save follow it, as for any text key.
Put back to the saved text it is not changed and sends nothing.

**101.4** Save sends `ple` as the typed text trimmed of spaces and tabs, written as typed (no splitting, no
re-joining, no check of the paths). Emptied (blank after trimming) sends `ple: null`. Unchanged: no `ple`.
Nothing else is written for it.

**101.5** Refusals: 422 `comment-markers` with `field` `ple` (the text has `;` or `#`) shows the refusal's
text on the field (`aria-invalid`, `aria-describedby` to it) and moves focus to the input; the typed text is
kept. A comma list with spaces after commas is accepted as typed. Any other refusal on `ple` (the manager's
whole-section check) is shown the same way. 409 and the rest as the page already does for a text key.

**101.6** While a save runs the field is switched off (`disabled`), so the text cannot change under the request. The page's other fields are not switched off during a save (`FieldsOff` follows only the engine being unavailable), so this is the one field that is, on purpose (as coded in `PleField`). Ended session and the rest as the page does for a text key.

## 3. Accessibility and 320 px

- **101.7** A visible label tied to the input (`label for`), hint and error by `aria-describedby`, native text input
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships), [3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions), [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)); the error is text beside the colour
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color), [3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)); the refusal moves focus to the field ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification), [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)); the field is one Tab stop after the Draft
  model picker's controls and before the next card's first control ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
- **101.8** At 320 px the input takes the row's width, the hint wraps with `overflow-wrap: anywhere`, a long
  path does not push the page sideways ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)); the input is at least 40 px tall
  ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)); the text is readable at 200 % ([1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).

## 4. The API change (**101.9**, for the coder)

`api-contract.md` "Proposed, brief 101": `ple` moves from `MODEL_PROFILE_KEYS_NOT_ON_WEB` to
`WEB_MODEL_PROFILE_KEYS` (the coder recounts the accepted keys); the value is written trimmed; no path is
checked against the models folder; `null` clears; empty is 400 (the page sends `null`); `;` and `#` stay 422
`comment-markers`, `field` `ple`. No manager change. Tests: the key is accepted, `null` removes it, a `;`
is refused, and the key stays out of every other route's accepted list.

## States

| state | what the user sees |
|---|---|
| no `ple` | the empty field and the hint |
| a saved list | the field holds it as the file has it |
| edited | the changed mark |
| refused (422 `comment-markers`) | the text on the field, focus in it |

## Out of scope

A file picker, rows, a listing check, a folder for tables, reordering, the download of a table (later
slices); the configuration page and Strata profiles.

## Tests the tester turns

101.1 label, hint id, no `<dl>` row; 101.2 saved and absent; 101.3 changed mark and back; 101.4 three bodies
(typed, emptied, unchanged); 101.5 the 422 on `ple` with focus; 101.6 off while saving; 101.7 and 101.8 names,
`aria-describedby`, no sideways scroll (read in a browser at 320 px by the designer's review); 101.9 bff tests.
