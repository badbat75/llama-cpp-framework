# Brief 29: the models folder leaves the server profile (F3c)

`ARCHITECTURE.md` F1 amendment (7) item 9 and "Amendment: UR2, F2c, F3b, F3c, F5 and UL0 resliced" item 17:
the models folder is the node's (`[Node] ModelsDir` of `manager.ini`), so the server profile neither shows
nor saves it. Not installed before M7 is.

## 1. What exists and what the reader would lose (read on main, 2026-12-03)

- The field "Models folder" is the last of the Resources card (`fe/src/ServerForm.tsx`, `TextField`
  `ModelsDir`). Its placeholder, the folder of an instance with none set, is
  `paths::instance_models_dir()`, which is wrong once `manager.ini` names another one.
- The Model file picker (New model profile, the Assets card) names the folder only when it is empty or
  unreadable (`model-files-empty`, `model-files-unreadable`). With files in it, its options are relative
  and its count says "the models folder". Node info has no such row.
- `GET /api/node/model-files` already answers `dir`, the folder the manager really walks, and the picker
  already holds it.

## 2. Decisions (preferences)

1. The folder is named in **the Model file field's About text**, once the picker's read answered. That is
   where a reader asks "where do I put the file", it costs no request and adds no control.
2. Not on Node info: it would need a bff change or the folder walk on a page that reads facts only. Not
   on the server profile page as a read-only line either: it is not a fact of the profile.
3. Not in the count line: it is a polite status spoken at each keystroke.
4. No text says how to change it: it is a node file, the docs' matter. `pai server set --models-dir`
   already names `manager.ini` in its refusal (F3b). The web and `pai` agree: neither writes it.

## 3. Criteria

bff (`crates/bff`, the server profile and the instance `server` routes alike):

- **29 F3c.1** The read's `values` and `defaults` have no `ModelsDir`; every other key is as before, a file
  holding the line included.
- **29 F3c.2** A save whose `values` carries `ModelsDir`, of any JSON type and with a `;` or `#`, answers as
  the same body without it: the key is unknown, so ignored. The file it writes has no active `ModelsDir`
  line (the commented hint stays until F5).

fe:

- **29 F3c.3** The server profile page has no "Models folder" box, label, About or placeholder. The
  Resources card keeps its other fields in their order and ends with the memory margin; the Tab order goes
  from it to the next card. No card is added, moved or renamed; `CARD_IDS` is unchanged, so the remembered
  closed cards hold.
- **29 F3c.4** The body of a save holds no `ModelsDir` when the read has none.
- **29 F3c.5** A 422 that names `ModelsDir` (an older manager) marks no field: its text goes to the Save
  bar's alert.
- **29 F3c.6** The Snapshot folder field is unchanged, its two placeholders included
  (`server-folder-instance-default`, `server-folder-unused-default` stay: `StateDir` uses them).
- **29 F3c.7** The Model file field's About text is `model-file-hint-folder` with the reply's `dir` when the
  folder's read answered with a non-empty `dir` (the ready, empty and no-match states). It is
  `model-file-hint` while it loads, when it failed or asks for sign-in, when it is unreadable (that line
  names the folder) and when `dir` is empty. The choice follows the read; no focus moves, the text is not
  a live region, the toggle's name does not change
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)).
- **29 F3c.8** A 200-character path with no space in that text wraps in the field at 320 px, also at 200 %
  text, with no sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
  [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)). jsdom sees no layout: the designer measures it in
  the review, the unit test reads the text only.

## 4. Texts

| Key | English |
|---|---|
| `model-file-hint-folder` (new) | `A .gguf file in this machine's models folder, {0}: type part of its name to narrow the list, then pick it. For a model split in parts, the list shows the first part, which loads them all.` |

Removed: `server-models-folder`, `server-models-folder-hint`. Kept: `model-file-hint` and every other
`model-files-*`.

## 5. Tests and fixtures the slice touches

- Tests that use Models folder only as "a text field" take another one: the OpenCode base URL for the
  `;`/`#` marker and focus cases, the Snapshot folder (with its switch on) for the trim and blank-to-null
  ones. In `fe/src`: `ServerSave`, `SaveAlertClean`, `ServerProfilePage1`, `InstancePage`,
  `ModelProfileFullValue`, `test/savealert.tsx`, `test/bff.ts`. In `crates/bff/src/server_tests.rs`: the
  cases that name `ModelsDir`.
- `fe/ux/stub.py`: `ModelsDir` out of `SERVER_DOC`'s `values` and `defaults`. `fe/ux/check.js`: no state
  names the field and none is added; `server-profile` and `model-profiles-new` render the two changes.
- `fe/briefs/api-contract.md` (the tester or docs, with the code): `ModelsDir` out of the read's
  `defaults` example and its sentence, the `values` strings and the key count, the `;`/`#` list, the blank
  rule; the "Nothing creates `ModelsDir` after a save" question closed; `GET /api/node/model-files` loses
  its stale "No page calls it yet". `crates/bff/README.md`'s `defaults` line likewise.

## 6. Out of scope

Changing the folder from the web, a Node info row, the launch and the render (F5), `pai` (F3b).
