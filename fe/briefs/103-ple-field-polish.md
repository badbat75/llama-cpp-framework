# Brief 103: the `ple` field, polished (PLAN step 37, after brief 101)

Criteria are numbered **103.n**; test names cite them so (`103.4`). Grep of `fe/src` for `103.` found
none (2026-12-17). One small slice, 103.1 to 103.12. The user (2026-12-17, "do it now") kept all three
pieces of advice of the brief 101 review. This brief **changes** brief 101's field (`PleField` in
`fe/src/ModelProfilePage.tsx`): 101.1 to 101.9 stay true except where a criterion below says otherwise
(the control is a `textarea`, not an `input`, and the hint text changes).

## 0. What exists, and the choices

- **No bff change.** `ple` is already accepted, written trimmed, `null` clears, `;` and `#` are 422
  `comment-markers` (101.9). Browse reads the folder the page already reads, `GET /api/node/model-files`
  (`api-contract.md` 226).
- **How MMProj and Draft model pick** (`fe/src/ModelSource.tsx`, `fe/src/BrowseFiles.tsx`, `OptionalPicker.tsx`):
  `useModelSource(..., {kind, parent})` shares the main model picker's one folder read (`parent.folder`,
  `readFolder`, `setFolder`, `canRetry`). Browse (`FileBrowse`) opens a portal `Dialog` with a filter box
  and a **single-choice radio list** of the folder's `.gguf` rows, narrowed by the kind's name rule
  (`offersName`: `mmproj` in the name; a drafter marker), up to 200 rows, **Choose** calls
  `ctl.choose(row)`, which writes the row's **whole path** into the field's text (a replace) and sets the
  status line `file-picked` ("{0} picked."). So today it can pick **one file and replace**; it cannot
  build a list.
- **Choice 1, one file at a time, appending** (the picker cannot serve a multi-file list, and a
  multi-select dialog is a new component for a field most users fill with one path): Browse's Choose
  **adds** the picked path to the comma list. Empty field: the list is that path. Held text: the text with
  `,` and the path after it (no space; the field is "written as typed", 101.4, and a leading space on a
  path is not known to be trimmed by llama.cpp, so none is written). A path already in the list (compared
  after trimming each part, exact text) is not added twice: the field is left as it is and the status says so.
  To remove or reorder, the user edits the text. Preference: replacing would lose the first table the
  moment a second one is picked, and no row says which one is meant.
- **Choice 2, a two-row growing textarea** (not a list under the field): one control keeps one label, one
  Tab stop, one changed mark and the saved text exactly as typed; a list of parts under the field would be a
  second rendering of the same text to keep in step. The textarea wraps at any character, so the file name
  at the end of a long path is seen (WCAG 1.4.10 reflow,
  [w3.org](https://www.w3.org/TR/WCAG22/#reflow)).
- **Choice 3, the hint** is cut to what llama.cpp's `--ple` help supports (the same source brief 101's hint
  cites: "extra GGUF shards for the model, comma separated; paths may live anywhere"). The "not checked
  here" line and the "n-gram table" example go: the label already names the table.
- **Where Browse lists from.** The models folder only. A path outside it (the hint says paths may live
  anywhere) is typed. Browse offers **every `.gguf` file** of the folder: a table has no name marker the
  other kinds' rules could match, so the new kind has no name rule and no "Show every .gguf file" checkbox
  (as the draft kind has none, for the opposite reason). Preference: the user can filter by typing.

## 1. Strings (`fe/src/strings/en_US.json`)

| key | English text |
|---|---|
| `model-profile-ple-hint` | `Extra GGUF shards for the model, comma separated; paths may live anywhere.` (replaces the 101 text) |
| `model-profile-ple-file` | `Per-layer table file` (the name Browse says after itself to a screen reader: "Browse files for Per-layer table file") |
| `browse-title-ple` | `Choose a per-layer table file` |
| `model-profile-ple-listed` | `{0} is already in the list.` |

`file-browse`, `file-browse-for`, `file-picked`, `dialog-choose`, `dialog-cancel` and the other `browse-*` keys
are reused. The Browse dialog's empty folder text is `browse-none-of-kind`, which says "looks like one for
this field" and offers "Show every .gguf file"; for the table kind it would offer a checkbox that is not
there: the empty folder shows the folder's own empty text (`folderTextOf`, as for an empty folder in the
model kind), and `browse-none-of-kind` is not used for this kind.

## 2. The field (103.1 to 103.8)

**103.1** The control is a `<textarea id="model-profile-ple-control">`, not an `<input>`: same label
(`label for`), same `aria-describedby` (hint, error, changed mark), same `aria-invalid`, `class` mono,
`spellCheck` false, `autoComplete`, `autoCapitalize` and `autoCorrect` off, `disabled` while saving
(101.6). `rows="2"` is its smallest height. The `input#model-profile-ple-control` selector of the UX state
`model-profile-mtp-head` and of the 101 tests becomes `textarea#model-profile-ple-control`.

**103.2** It grows with its text: after every change, and at arrival, its height is its content's, from two
rows up to at most **eight** rows, then it scrolls inside itself (`overflow-y: auto`). Done in the page's
own way (a ref and `scrollHeight`, or CSS `field-sizing: content` with a `rows`/`min-height`/`max-height`
fallback: the coder picks, the test reads the height). jsdom has no layout, so the unit test pins `rows="2"`
and the `max-height` rule in the sheet; the UX check pins the measurement (103.11). Width is the row's
width (`flex: 1 1 20rem; min-width: 0`), and `overflow-wrap: anywhere` wraps a path with no break point.
No manual resize handle (`resize: none`: the growth is automatic, and a handle is a second way to size the
same thing).

**103.3** **Enter submits nothing and writes nothing.** The Enter key in the textarea is stopped
(`preventDefault` on `keydown` Enter, no Shift or other combination writes a line break either), so the
page's form does not submit and no newline is added. A pasted text has its line breaks (`\r`, `\n`)
removed on `change` (nothing in their place), so the saved text is one line, the same text as before the
change (101.4). Preference: removed, not turned into commas, because a pasted wrapped path would else be
cut in two paths. Tab moves focus on as in any field (no Tab trap; Enter being the only key stopped).

**103.4** Everything else of 101.1 to 101.8 holds for the textarea: the saved text as the file has it
(trimmed) at arrival; the changed mark while the trimmed text differs; Save sends the trimmed typed text,
`null` when emptied, nothing when unchanged; a 422 `comment-markers` refusal on `ple` shows its text on the
field, `aria-invalid`, focus in the textarea, the typed text kept. The label, hint, error and changed mark
stay in the same order and ids (`-hint`, `-error`, `-changed`).

**103.5** The hint under the field is `model-profile-ple-hint`'s new text, always visible (`<p
class="muted">`), its id in `aria-describedby`. The old text is gone from the sheet of strings.

## 3. Browse (103.6 to 103.9)

**103.6** Beside the textarea, in the same `.field-control` row, a **Browse** button as the MMProj and
Draft model fields have (`FileBrowse`: `secondary`, the `folder-open` icon, "Browse" then a visually hidden
"files for Per-layer table file"). The button is the textarea's next Tab stop, then the next card's first
control (2.4.3). It is `disabled` with the textarea while a save runs. At 1280 px it sits beside the
textarea, aligned to the textarea's **top** edge (a button next to a growing control stays at the top);
below 45em it wraps under the textarea, full row, as the MMProj picker's Browse does at 320 px.

**103.7** The dialog is the existing one: title `browse-title-ple`, the same filter box, the folder
line "In {dir}", the radio list of every `.gguf` of the folder (grouped by folder, 200 rows at most), the
status line, Read again on a failed read, Choose and Cancel. Esc, focus trap and the focus back on Browse
on close are the dialog's own (38 B). The Choose button is switched off (`aria-disabled`) until a file is
picked, as now. The dialog's folder read is the page's shared read, so it adds no request: when the page's
read failed or ended the session, the dialog's states are the existing ones.

**103.8** Choose **appends** (choice 1): the textarea's text becomes the held trimmed-text list plus `,` plus
the picked path, or the path alone when the field is blank; the changed mark, the Assets card's changed state
and Save follow, as for typing (101.3); the focus returns to Browse (as for the other kinds); a status line
`file-picked` ("{name} picked.") is announced in the field's `role="status"` line (the one the other pickers
use under their field), shown under the hint. A path already in the list: nothing changes, the status line
says `model-profile-ple-listed` (name is the file's base name). One dialog Choose adds one path.

## 4. Accessibility and 320 px (103.9 to 103.10)

**103.9** A textarea is a named multi-line text box ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value),
[1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)): the label names it, a screen reader reads
the hint and a refusal through `aria-describedby`. Because Enter does nothing, the hint need not explain it
(a text box that takes no line break is the text input users already know). The status line after Choose is
a polite live region ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). Browse's accessible name is
"Browse files for Per-layer table file" ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name): the visible
word "Browse" starts it).

**103.10** At 320 px and at 200 % text the textarea has the row's width and no horizontal scroll of the
page or of the textarea ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
[1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)); the textarea and Browse are each at least 40 px tall
([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)); a path of 100+ characters with no break point
(the stub's `ple=1`) shows its **last characters**, the file name, in the textarea's last visible row
without scrolling it sideways, and grows no more than eight rows; the focus ring is not clipped
([2.4.7](https://www.w3.org/TR/WCAG22/#focus-visible), [2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)).

## 5. UX check and stub (103.11 to 103.12)

**103.11** `fe/ux/check.js`:

- **Update** state `model-profile-mtp-head` (line ~2871): `wait: 'main textarea#model-profile-ple-control'`.
- **New state `model-profile-ple`**: `set: 'session=admin&ple=1'`, `narrowHeight: 568`,
  `hash: #/profiles/model/${MODEL_PROFILE_ID}`, opens the Assets card (`#model-profile-assets-toggle`) and
  waits for `main textarea#model-profile-ple-control`. A probe (the state's `probe`, or the spacing probe
  below) reads: the textarea's `scrollWidth <= clientWidth` (nothing sideways); its height is at least two
  rows and at most the eight-row `max-height`; the textarea's last line holds the **file name end** of the
  stub's path (read the textarea's text against `getClientRects`-free means: after setting
  `scrollTop = scrollHeight` the caret-free check is `scrollHeight - clientHeight` smaller than one line, or
  simply that the textarea is wide enough that its content has no more than eight rows); at 1280 px the
  Browse button's top equals the textarea's top within 1 px and its right edge is inside the row; at 320 px
  the Browse button is under the textarea, not beside it, and wide as the row.
- **New state `model-profile-ple-browse`**: same `set`, opens the card, clicks
  `main .field:has(#model-profile-ple-control) button:has-text("Browse")`, waits for
  `dialog[open] h2:has-text("${S['browse-title-ple'] ?? 'Choose a per-layer table file'}")` and
  `dialog[open] fieldset fieldset input[type="radio"]`. Reads at 1280 and 320 px, light and dark: the same
  dialog checks as `model-browse` (no sideways scroll, actions in view).
- **Update the spacing probe** (`check.js` ~7150, the one with `starts`): add `textarea` to the
  `querySelectorAll('p, label, input, button, select')` list (the gap is measured from the last visible
  line under the Draft model picker; the textarea is now between it and the Project URL term), and add
  `['Per-layer table', pleLabel]` to `starts` **between** `Draft model` and `Project URL`, where `pleLabel`
  is `body.querySelector('label[for="model-profile-ple-control"]')` (its `.field-label` wrapper gives the
  top, as for `modelField`). Gaps wanted: 24 px Draft model to Per-layer table, 24 px Per-layer table to
  Project URL (the sheet already has `.field:has(+ dl.assets) { padding-bottom: 0 }` for the second). The
  "last line" of the ple field is its hint, error or changed text: all are `p`.
- A new text probe if the state names one: none; the existing text-line probes (R3, R7) already run.

**103.12** `fe/ux/stub.py`: **no new key is needed** (`ple=1` holds a 120+ character path; the stub's
`files=few` folder lists the rows Browse shows). Add one value: **`ple=2`** holding **two** long paths
joined by `,` (the second one after the first, no space), so the first part, a comma-wrapped path and the
textarea's third row are tested; its comment says so beside `"ple": "0"`. The state `model-profile-ple`
uses `ple=1`; a second state `model-profile-ple-two` (`ple=2`, same opens and probe) reads the list. If the
check budget matters, `model-profile-ple-two` may be the only added state besides the browse one, and
`model-profile-ple` the update of `model-profile-mtp-head`: say so in the test.

## Tests the tester turns

103.1 a textarea with the id, label, `rows="2"`, `aria-describedby` (hint, error, changed), no `<input>` of
that id; 103.2 the sheet's `max-height` and `overflow-wrap: anywhere` (read the CSS text, as
`FilePickersCss38F.test.ts` does); 103.3 Enter does not submit the form (a `submit` spy) and adds no line
break, a paste with `\n` yields the text without them; 103.4 the 101 cases against the textarea: saved text,
changed mark, three bodies, 422 with focus; 103.5 the hint text; 103.6 the Browse button's name and its Tab
order after the textarea; 103.7 the dialog opens with title `browse-title-ple`, lists every `.gguf` row of the
page's folder (including an `mmproj` one), has no "Show every" checkbox; 103.8 Choose on an empty field,
on a held text (appended with `,`, no space), on a path already listed (unchanged, status
`model-profile-ple-listed`); 103.9 and 103.10 names and `aria-describedby` (browser parts by the UX check);
103.11 and 103.12 by the UX check, not by vitest.

## Out of scope

A multi-select dialog, the removal or reordering of parts with buttons, a check that a listed file exists,
a listing of folders outside the models folder, the Strata profile's `ple-gguf` (a different field), and the
configuration page. `pai-config`'s `model-profile set ple` stays a plain comma text.

## For the bff

Nothing. `GET /api/node/model-files` and the `ple` save are as they are.
