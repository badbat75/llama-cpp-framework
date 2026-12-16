# Brief 91: rename a configuration (user, 2026-12-16; plan step 34c)

Criteria are numbered **91.n**; test names cite them so (`91.3`). No em-dashes. The word is **configuration**
(brief 90, `fe/DESIGN.md` section 7); "Shadow" stays in the code, the keys and `ARCHITECTURE.md`.
Screenshots of the entry page as it is now: `build/ux-review/91/` (`entry-1280.png`, `entry-320.png`;
`model-*.png`: the model profile page). Script: `build/ux-review/91/shots.js`.

User request: "add also the possibility to rename the configuration name".

## 0. What exists and what the architect decided

- The entry page (`fe/src/InstanceProfileModelEntry.tsx`, route `#/profiles/instance/<p>/models/<id>`) shows
  under the Summary a muted line `instance-profile-entry-name-locked` ("Clients select it by the name {0}. The
  name is fixed when a configuration is added.", ~line 2022), then the paragraph that says what the page sets,
  then the cards with one sticky Save bar (`save-button`, `save-discard`, Ctrl+S, `save-unsaved`).
- The add form (`InstanceProfilePage.tsx` ~1890 to 1930) already asks the name in place: label
  `instance-profile-shadow-name`, hint `instance-profile-shadow-name-hint`, and maps `profile-name-taken` to
  `instance-profile-shadow-name-taken` and `invalid-model-profile-id` to `api-invalid-model-profile-id`
  (~1268 to 1275, ~1530 to 1537). The rename reuses these words and this mapping.
- Wire (`ARCHITECTURE.md` "Renaming a Shadow"): the entry save `PUT /api/profiles/instance/{p}/models/{m}`
  `{values, revision}` accepts `"display-name"` in `values`; absent keeps the name. Refusals, nothing written:
  409 `profile-name-taken` and 422 `invalid-model-profile-id`, both with `field: "name"`; 409 `stale-revision`
  and the rest as the page already handles them. The answer's `revision` is read back after the write. A
  running instance keeps serving the old name until it restarts: the answer lists it in `running`, which the
  page already shows for any entry save ("Saved: restart {0} to apply.", `save-saved-restart-ids`, with the
  restart offer). Compared without letter case against the other configurations of the profile; the
  configuration's own name in another case is allowed.
- `pai-config` has no rename of a configuration (the GUI does not know Shadows): the web UI is first, on
  purpose (`ARCHITECTURE.md`).

## 1. The design

The name is a setting of the configuration, so it is edited where the configuration is edited, in the
same form, with the same Save. No pencil, no second write: a pencil (brief 28) writes at once and would
move the entry's revision under the open form (the architect's option B, rejected for the same reason).
The line that said the name was fixed becomes the field.

Where: the field replaces the locked line, **under the Summary and above the paragraph "This page sets..."**,
outside the cards. Why not in the **Common** card: Common is the hardware settings people tune; the name is
the configuration's identity and is changed rarely, and in Common it would sit below the fold at 320 px
(the Common card starts about 700 px down at 1280 px, `entry-1280.png`) and read as one more tunable. At the
top it is the first thing the page asks and the page's own `h1` shows it.

```
Qwen3-27B_cp01                                  (h1: the saved name)
A configuration of ... (Summary)
Name clients select
[ Qwen3-27B_cp01                       ]
Clients ask for the model by this name. Letters, digits, '.', '-' and '_'. ...   (hint)
Clients that ask for Qwen3-27B_cp01 must be changed to ...                         (warning, only when edited)
This page sets this configuration's ...
```

**91.1 Structure.** One `.field` (label above the input at 320 px, as the page's fields do), drawn
only when `doc.name !== ''` (a hand-edited entry with no name has nothing to rename: the manager refuses an
empty name, so no field and no line, as today). Order inside it: the label `instance-profile-shadow-name`
("Name clients select", reused), a text input (`type="text"`, class `mono`, `spellCheck={false}`,
`autoCapitalize="off"`, `autoCorrect="off"`, `autoComplete="off"`, `maxLength` none), the hint
`instance-profile-entry-name-hint`, then the warning of 91.3, then the error of 91.5. The input's value is
the loaded name (`doc.name`), its accessible name the label, `aria-describedby` the hint, the warning
when drawn and the error when drawn (1.3.1, 3.3.2, 4.1.2).
`instance-profile-entry-name-locked` is retired (removed from the strings file).
The input keeps the 40 px control height (2.5.8) and `max-width: 100%`; at 1280 px it is as wide as the
page's text inputs (no full-width bar: names are short).

**91.2 It is part of the page's form.** The name is dirty when the trimmed text differs from the loaded
name, case included (`Qwen3-27B_cp01` to `qwen3-27b_cp01` is a rename, which the manager allows). Dirty
shows `save-unsaved` and enables Save changes and Discard, as any field; Discard puts the loaded name back
and clears the warning and any error; Ctrl+S saves it; the "Changed elsewhere" re-read (`save-rebased*`)
keeps the user's typed name on top of the re-read, as it keeps other edits, and adopts the re-read name when
the user had not touched it. The save sends `display-name` in `values` **only when the name is dirty**
(trimmed of spaces and tabs), with the other changed values; a save that changes only a card sends no
`display-name`; a save that changes only the name sends `values: {"display-name": "<new>"}` and the revision
read with the page. The copy panel ("Copy settings from another entry") never touches the name (it copies
hardware keys; `reinit` keeps the typed name). (3.3.7 Redundant Entry:
https://www.w3.org/WAI/WCAG22/Understanding/redundant-entry)

**91.3 The warning.** While the trimmed text is a valid name (91.4) that differs from the loaded name, a
muted paragraph under the hint says what the rename does to clients, `instance-profile-entry-name-warning`.
It is plain text tied to the input by `aria-describedby`, **not a live region** (it would be re-announced
on every keystroke; the press of Save announces the result, 91.7). It is absent when the name is untouched,
empty, invalid, or put back. A warning that only appears when it matters is read by those who rename and
costs nothing for those who tune the hardware (the coordinator's start said "a short warning": kept, made
conditional). (3.3.2 Labels or Instructions: https://www.w3.org/WAI/WCAG22/Understanding/labels-or-instructions)

**91.4 Checks before the send, and the manager's after.** On the press of Save (not per keystroke, as the
page's other fields), the trimmed name is judged as the manager does (`checks::model_profile_id`): empty
shows `field-error-required`; a character outside letters, digits, `.`, `-` and `_` shows
`api-invalid-model-profile-id` with the typed text as `{0}` (reused, copied from the GUI). Either is the
field's own error (91.5), nothing is sent, the other fields' edits stay. The uniqueness rule is the
manager's alone (the page lists the profile's other names only if it already has them; it need not read
them): the refusal comes back as 91.6. The hint states the rule in advance (3.3.2).

**91.5 A refused field.** The error is a `p.field-error` under the hint, linked by `aria-describedby`, the
input `aria-invalid="true"`, the Save bar's line `save-invalid` ("Not saved: correct the marked fields.")
as the page already does for a field it marks, and the focus moves to the input (3.3.1 Error Identification,
3.3.3 Error Suggestion: https://www.w3.org/WAI/WCAG22/Understanding/error-identification). The error clears
when the text changes. At 320 px a focused input is scrolled into view above the sticky bar (2.4.11 Focus
Not Obscured: https://www.w3.org/WAI/WCAG22/Understanding/focus-not-obscured; the playbook's WebKit
pitfall: read the rect, do not trust `focus()`).

**91.6 Every answer of the save, for the name.**

| State | What the user sees |
| --- | --- |
| idle | the field with the loaded name, hint; Save and Discard as for a clean page |
| edited, valid | the warning; Save enabled with `save-unsaved` |
| edited, invalid or empty | no warning; on the press: the error of 91.4, focus in the input |
| saving | `save-saving`; the input `aria-disabled` and `readOnly` (never native `disabled`: it keeps its place in the Tab order and its value) like the page's other fields |
| 409 `profile-name-taken` (`field: "name"`) | `instance-profile-shadow-name-taken` with the **sent** name as `{0}`; as 91.5; nothing else lost; the revision is unchanged, a second Save after typing another name works with no re-read |
| 422 `invalid-model-profile-id` (`field: "name"`) | `api-invalid-model-profile-id` with the sent name; as 91.5 (only reachable if the page's own check let one through) |
| 409 `stale-revision` | as today: `save-rebasing`, re-read, the name kept on top (91.2) |
| 401 / 403 / timeout / other | as today; the typed name is kept |
| saved, nothing running | `save-saved`; below |
| saved, an instance runs the profile | `save-saved-restart-ids` with those instances and the restart offer, as for any entry save |

After a 2xx (answer `revision` read back, as for any save): the input shows the saved name and is clean;
the `h1`, the document title (`<title>`), the Summary, the "Copy from" options and every later request use
the new name or the entry's id; **the page keeps addressing the entry by its id** (the `doc.id` of the
read, not the name from the address), so a page opened at a hand-typed name does not 404 on its next save
or re-read, and the address hash is replaced with the id form (no history entry). The warning goes (the
loaded name is the new one). The focus stays on Save changes (as today after a save).
(4.1.3 Status Messages: https://www.w3.org/WAI/WCAG22/Understanding/status-messages)

**91.7 Keyboard, focus, screen reader.** Tab order: the back link, the Summary's links, the name input,
the paragraph's links, the copy button, the cards... (DOM order, 2.4.3). The input is announced "Name
clients select, edit text, Qwen3-27B_cp01", then the hint, then (when drawn) the warning and the error as its
description. The error is the only thing announced on a refusal beside the Save bar's status
(`role="status"`, as today); the warning is not announced as it is typed. Nothing changes the page's
heading order (the `h1` is the page's, no new heading, 1.3.1). 320 px and 200 % text: the label, input,
hint, warning and error wrap, no sideways scroll (1.4.10 Reflow, 1.4.4 Resize Text); a long name (the
manager allows long ones) scrolls inside the input, and the hint, the warning and the error take
`overflow-wrap: anywhere` since they quote the name (`{0}` of an unbroken 40-character name).

## 2. Words (strings, `fe/src/strings/en_US.json`)

| Key | English | Change |
| --- | --- | --- |
| `instance-profile-shadow-name` | Name clients select | unchanged (the label of the add form and of this field) |
| `instance-profile-entry-name-hint` | Clients ask for this configuration by this name. Letters, digits, '.', '-' and '_'; no other configuration of this instance profile may have the same name, whatever the letter case. | new |
| `instance-profile-entry-name-warning` | Clients that ask for {0} must be changed to {1}. A running instance keeps serving {0} until it is restarted. | new ({0} the loaded name, {1} the typed one, trimmed) |
| `instance-profile-entry-name-locked` | (retired: remove the key) | removed |
| `instance-profile-shadow-name-hint` | Clients ask for the model by this name. Letters, digits, '.', '-' and '_'. You can change it later on the configuration's page. | value ("It cannot be changed later." is no longer true) |
| `instance-profile-shadow-name-taken` | unchanged | reused for the 409 |
| `api-invalid-model-profile-id` | unchanged | reused for the 422 and the page's check |
| `field-error-required`, `save-*` | unchanged | reused |

## 3. The model profile page (`fe/src/ModelProfilePage.tsx`) and the model profile create form

Since Shadows a model profile's name is a label of the template: the served name is the configuration's
`display-name` (`ARCHITECTURE.md`: `set_model_profile_name` "changes the template's label only and moves no
served name"). So the warnings that "clients that ask for {0} must be changed to {1}" and the restart lines
that follow a rename are **false** and must go. What replaces them is one true sentence in the place where
the user decides, the pencil's hint, and the rename becomes a plain save.

**91.8 Pencil form.** `model-profile-name-edit-hint` (~618) says where the name clients select lives. The
form's `warn` (~626 to 632) is removed: the two keys `model-profile-name-warning` and
`model-profile-name-warning-empty` are retired (removed from the strings file). No replacement warning:
a rename has no consequence to warn about (the principle of least text).
**91.9 After the save.** `profile-name-saved` ("Name saved: {0}.") is the outcome, always: the
`outcomeOf` branch for `running.length > 0` (~733) goes, with the status line
`model-profile-name-saved-restart`, the `model-profile-name-saved-unfit` line, the rename's `RestartOffer`
and its `renamedOffer` state, and the keys `model-profile-name-saved-restart` and
`model-profile-name-saved-unfit` (retired). If the architect confirms the rename's answer can still list
`running` (the manager's `running_listing`), the coder asks the coordinator before deleting the offer:
nothing then needs a restart, so the offer would offer a restart that changes nothing.
**91.10 Words.**

| Key | English | Change |
| --- | --- | --- |
| `model-profile-name-edit-hint` | Letters, digits, '.', '-' and '_'. This names the model profile in lists and on this page. Clients select the name of a configuration, set in its instance profile. | value (was: "Clients such as OpenCode ask for the model by this name.") |
| `model-profile-name-hint` (the create form, `NewModelProfile.tsx` ~600) | Letters, digits, '.', '-' and '_'. This names the model profile in lists. Clients select the name of a configuration of it, asked when one is added. | value, same reason |
| `model-profile-name-warning`, `-warning-empty`, `-saved-restart`, `-saved-unfit` | | retired |

(1.3.1 and 3.3.2 as in 91.1. The model profile page keeps its pencil: a template's label is renamed
alone, there is no hardware form there.)

## 4. Out of scope

`pai` and `pai-config` (no rename command: `ARCHITECTURE.md`); the instance profile's and server profile's
renames (pencils, brief 28); renaming from the Configurations table (one click more is cheap: the row's name
is already a link to the page that has the field); a confirmation dialog (the rename is undone by a rename,
not destructive); checking the other names in the page (the manager is the judge); the docs
(`fe/briefs/api-contract.md`, the READMEs: the `docs` agent, slice 4 of the architect's).

## 5. Tests to amend and add

- Amend: `Shadows88a.test.tsx`, `Shadows88b.test.tsx`, `Shadows88c.test.tsx`, `Shadows88cUx.test.ts`,
  `InstanceProfileTable90b.test.tsx` (every assertion on `instance-profile-entry-name-locked`, and the add
  form's hint through `en('instance-profile-shadow-name-hint')`); `NamesPagesV2dModel.test.tsx`,
  `NamesPagesV2eModel.test.tsx` and `RestartOfferClears56.test.tsx` (the model profile rename: the
  warning, the saved-restart line and the offer they pin go; the pencil's hint is
  `model-profile-name-edit-hint`, the outcome `profile-name-saved`); `fe/ux/check.js` ~1594 (waits on the
  locked line: now waits on the field `input` labelled `instance-profile-shadow-name`).
  `strings.test.ts`: the retired keys are removed, the three new or changed keys used.
- Add (`InstanceProfileRename91.test.tsx`, stub `fetch` by URL and method): 91.1 (field drawn with the
  loaded name, labelled, described by the hint, no locked line; absent for an entry with `name: ""`);
  91.2 (dirty by case-only change; Discard restores; a card-only save sends no `display-name`; a name-only
  save sends exactly `{display-name}` with the revision; the rebase keeps the typed name); 91.3 (warning
  exactly when valid and different, with `{0}` and `{1}`, not `role=status`, in `aria-describedby`); 91.4
  (empty and invalid refuse before any request, text, focus, `aria-invalid`); 91.5/91.6 (409 and 422 with
  `field: "name"`: texts with the sent name, focus, `save-invalid`, error cleared on typing, a second save
  works with the same revision; 409 `stale-revision`; 401; timeout keeps the typed name); 91.6 saved:
  `h1`, `document.title`, input clean, hash replaced by the id for a page opened at a name, the next save
  addresses `models/<id>`, `save-saved-restart-ids` and the offer when the answer lists `running`, focus on
  Save; 91.8 to 91.10 (the model profile rename: no warning in the form, no restart line, no offer, the
  outcome is `profile-name-saved`, the two hints).
- Stub (`fe/ux/stub.py` ~739, the entry `PUT`): when `values` holds `display-name`, record it in the
  entry (the next `GET` answers it), and honour a new switch `ename=ok|taken|invalid` (409
  `profile-name-taken` or 422 `invalid-model-profile-id`, both with `field: "name"`); default `ok`. Add
  `ename` to `DEFAULTS` in `fe/ux/check.js`.
- UX check states (`#/profiles/instance/coder/models/9c0d1e2f`, a profile that lists entries; 1280 and 320
  px, light and dark, three engines, axe clean, no sideways scroll): `instance-profile-entry-name` (the
  field with value `Qwen3-27B_cp01`, the hint text, no locked line, no warning), `-name-edited` (a `type`
  step; the warning's text, Save enabled), `-name-taken` (`ename=taken`: the error text, `aria-invalid`,
  focus in the input; probe: the input's rect inside the viewport and not under the Save bar at 320 px),
  `-name-saved` (the status `save-saved`, `h1` showing the new name). Marker texts built as
  `S[key]?.split('{0}')[0]` (never a bare `.split`). A `scrollWidth` vs `clientWidth` probe on the field at
  320 px with a 40-character name. Run the matrix once at the end.

## 6. Design advice beyond the brief (not in the slice)

1. **(recommend next) The Configurations table could show the rename's result at once**: nothing to do, the
   list re-reads on visit; noted so nobody adds a refresh.
2. **(consider) Say who is asking for the old name**: the page cannot know which clients use a name (the
   gateway keeps no per-name stats). A later brief could show the gateway's last request per model name; not
   worth it now.
3. **(small, recommend) The Summary line, the name field and the "This page sets..." paragraph make three text
   blocks before the first card at 1280 px (about 330 px, `entry-1280.png`).** After this slice the locked
   line is gone and the field takes its place, so the stack does not grow; a later pass could fold the
   "This page sets..." paragraph's second sentence into the copy panel's disclosure.
