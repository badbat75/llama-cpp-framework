# Brief 97: MoE cache direct I/O, a Default / On / Off control on the server profile form (step 36c, user 2026-12-16)

Criteria are numbered **97.n**; test names cite them so (`97.3`). No em-dashes. Edit no code here.

Backend done (cf299bd3): `GET` and `PUT` of `/api/profiles/server/<id>` carry `MoeCacheDirectIo` as `true`, `false`
or `null` (`null` = no line in the file, llama.cpp decides; `crates/bff/src/server.rs` `FIELDS`, kind `Bool`).
Design: ARCHITECTURE.md "llama.cpp's environment switches: `MoeCacheDirectIo`". Out of scope: a `pai` flag, the model
profile page, any check that the model is a MoE one or that the MoE cache is on (the hint says it), any check of
the filesystem.

## 0. What exists, and a correction to the request

- The named neighbour `RocmHostMemoryGtt` is a **checkbox** (`CheckboxField`, `ServerForm.tsx` ~1332): `null` and
  `true` both draw it ticked, so it cannot show a third state. It is not reused.
- The neighbour that is a real Default / On / Off is `RocblasUseHipblaslt` (`SelectField`, `ServerForm.tsx` ~1316,
  options `option-default`, `option-on`, `option-off`; draft `'default'|'on'|'off'`, saved as `null`|`'on'`|`'off'`).
  The new control is the same `SelectField` with the same three option strings. The only difference is the wire:
  `true`/`false`/`null` instead of `'on'`/`'off'`/`null`.
- Placement (designer's choice): the **Resources** card (`server-resources`), as its last row, after the memory
  margin. The SDK tuning card is for the GPU vendor's libraries and says "not llama.cpp flags"; this variable is
  llama.cpp's own and concerns memory and the model file. It keeps the card open or folded as the card is.

## 1. The control

- **97.1** A row labelled `server-moe-direct-io` is the last row of the Resources card: a `SelectField` with exactly
  three options in this order: `option-default` ("default"), `option-on` ("on"), `option-off` ("off"). It has a
  visible label and an About toggle after it that discloses the hint (`LabelField` in `Field.tsx`, as hipBLASLt; 1.3.1, 3.3.2).
- **97.2** Read: `null` (or the key absent from the reply) shows "default"; `true` shows "on"; `false` shows "off".
- **97.3** Save: "default" sends `MoeCacheDirectIo: null` (the key is present, as hipBLASLt sends `null`), "on" sends
  `true`, "off" sends `false`. Nothing else in the document changes because of the control.
- **97.4** Changing the select marks the row changed (`changed`, the page's own mark) and enables Save as any field;
  changing it back to the read value un-marks it and a save of an unedited form sends the value as read.
- **97.5** No client check (a closed list cannot be wrong); no disabling: the control is enabled whatever the MoE
  cache or the other fields hold, because the setting belongs to the server profile, not to a model profile.

## 2. Texts (`fe/src/strings/en_US.json`)

- `server-moe-direct-io`: "MoE cache direct I/O"
- `server-moe-direct-io-hint`:
  "Chooses how llama.cpp reads the MoE experts that stay in the model file when the MoE cache is on. Direct I/O reads them from disk without filling the page cache; the alternative is memory mapping.\nIt only matters for MoE models with a MoE cache above 0 (set per model profile) whose experts are not loaded in memory.\ndefault = don't set the variable: llama.cpp chooses, and uses direct I/O when those experts are larger than about 1.2 times the free memory.\non = always direct I/O. It helps only on a filesystem that supports direct reads; on one that does not (ntfs3 was measured), llama.cpp falls back to memory mapping and writes that in the log.\noff = never direct I/O.\nApplies to every instance that uses this server profile, at its next restart.\nVariable: LLAMA_MOE_CACHE_DIRECT_IO"
- The option words reuse `option-default`, `option-on`, `option-off`. The error under the field, when there is one, is
  the API's `{key, args}` text through the page's usual `errors.<Key>` path (97.8); no new error key.
- The "Applies ... at its next restart" line is a hint sentence only: the restart offer and "needs restart" marks
  the page already shows after a save (`RestartOffer`) are not changed or repeated.

## 3. States

- **97.6** Loading, read failed and the withheld-key state are the page's own (`server-load-failed`, etc.); the row
  shows only when the form shows. No new loading or empty state.
- **97.7** Success: after Save the page's existing "saved" status and restart offer appear exactly as for
  hipBLASLt; the row keeps the chosen word; a reload of the document returns the same word.
- **97.8** Refusal: a 422 whose error names `MoeCacheDirectIo` (the manager's `not-one-of`, reachable only by a
  hand-written request) shows its text under the row in the page's field-error style, sets `aria-invalid="true"` on
  the select, and puts the focus on it with the error linked by `aria-describedby` (3.3.1, 4.1.3). Any other
  refusal behaves as before and does not touch this row. The draft is kept.
- **97.9** A bff reply for a document that lacks the key (an older bff) renders "default" and, on Save, sends
  `MoeCacheDirectIo: null` without error.

## 4. Keyboard, screen reader, 320 px, dark

- **97.10** Keyboard: the select is one Tab stop (the About button is another, right after the label), in DOM order after the memory margin field and before the card's
  end; arrow keys and typing the first letter change it as any native select; no key writes anything until Save
  (3.2.2 On Input). The playbook's "a select whose change writes needs a button" does not apply: the change is a
  draft.
- **97.11** Screen reader: the select's accessible name is the label text; the hint is NOT its description: it sits
  behind the About button (`aria-expanded`, `aria-controls` to the hint, name carrying the label), closed at first,
  opened with Enter or Space; the chosen option is announced as its word; an error is announced when it appears
  (4.1.3). A test finds the select by its label, the About button by its name, and reads the hint after opening.
- **97.12** 320 px and 200 % text: no sideways scroll; label, select and hint stack as the neighbouring selects do
  (1.4.10, 1.4.4); the hint wraps with the page's body wrapping, its long variable name last line included.
- **97.13** Dark and forced colours: the select, its focus ring and the changed mark use the existing tokens only;
  no new token, class or CSS (1.4.3, 1.4.11).

## 5. Tests the brief expects

- Unit (jsdom, `ServerForm`): 97.1 (three options in order), 97.2 (null, true, false, absent), 97.3 (the three
  bodies), 97.4, 97.8 (a stubbed 422), 97.9. Extend the fixtures `fe/src/test/bff.ts` and the full-document
  expectations of `ServerSave.test.tsx` (which list every key sent) with `MoeCacheDirectIo: null`.
- UX check (`fe/ux/check.js`): no new state; the server profile page states already cover axe, 320 px and dark, and
  the new row is in them. The coder must not add a stub key that makes the stub's `PUT` return a body without the
  field.

## 6. Choices for the user

1. **Placement in Resources, not in SDK tuning** (above). Alternative: SDK tuning, next to the other environment
   variables; I advise against it because that card's intro says the settings are the GPU vendor's.
2. **Control**: a select (like hipBLASLt), not three radios or a checkbox with a "default" box; a select takes one
   row and is what the page already uses for the same three states.
