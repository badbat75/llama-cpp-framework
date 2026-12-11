# Brief 65: System saves the node's models folder (step 13f, slice NS6c)

The Settings > System page (`fe/src/SettingsSystem.tsx`, read only since NS3b, brief 36) gains one
save: the node's models folder (`node.models-dir`, `manager.ini` `[Node] ModelsDir`). It is the
Section save of the Network page (brief 55, `fe/DESIGN.md` 5.2 "Section save"), reused, with three
differences this brief settles: a 409 that is not the clash, a note on what a change leaves behind,
and a Windows view with no control.

Grounded in: `ARCHITECTURE.md` "NS6 as designed on what NS4, NS5 and CM built" (what a save changes:
nothing restarts, no instance is listed, the answer is a plain 204; the files of the old folder:
nothing moves; the checks in order: an empty value removes the line and is not probed,
`node-models-dir-refused` `[value]`, `node-models-dir-missing` `[value]`, `node-models-dir-busy` `[]`,
the access probe as `private-ai` bounded at 5 s, `node-models-dir-no-access` `[folder, account]`,
`expected` against the file's line, `Changed`; Windows `not-on-this-os`; NS6b's mapping: the
refused, missing, no-access and `not-on-this-os` keys as 422 with `field` `node.models-dir`, busy as
409, success 204); the user's decisions of 2026-12-10 (the folder must be listable and writable by
`private-ai`, a probe that refuses with the reason; Windows refused for now); the manager as built by
NS6a (`crates/core/src/checks.rs` lines 78 to 81, `crates/core/strings/cli.toml` lines 591, 694, 795,
796); brief 55 (NS4c.2 to NS4c.12, every rule this brief points to); `fe/src/SettingsNetwork.tsx`
`SaveSection` (lines 306 to 770) and `fe/src/Settings.tsx` (`settingIn`, `Row`, `Notice`).

`pai node set models-dir <path>` and `pai node set models-dir ""` (NS6b) write the same line through
the same verb, so the web and the CLI refuse alike. Differences on purpose: `pai` has no Default box
(its `""` is the ticked box here), and the web texts below end with the next step on the page, where
the CLI's are one clause (`cli.toml` 795, 796).

## 1. Decisions

The user's answers (2026-12-11): the recommended option to all three: the Windows view is the read-only value plus the by-hand sentence (the bff adds `readOnly: true` on that row), the note is always visible, the busy alert is text only.

1. **Reuse the Network page's section, do not copy it.** `SaveSection` moves out of
   `SettingsNetwork.tsx` into a module both pages import (the coder picks the file; `Settings.tsx`
   already holds the shared row helpers). It gains what this setting needs, each one optional so the
   Network page's three sections render and behave as today: a note after the field's notes (2), the
   saved sentence (4), the refusal texts of this key (NS6c.5) and the busy 409 (NS6c.6). One section
   on the page, so no Save bar (`fe/DESIGN.md` 5.2: a Save bar for one setting would be a section
   save with more chrome).
2. **The page says what a save leaves behind, before the save, always.** One paragraph inside the
   field, after the input and its notes, before Save: nothing moves, profiles keep their paths, those
   files leave the picker and a delete keeps them. Visible at all times (not only while dirty), so the
   section does not grow under the user's cursor while typing, and it is read in order right before
   Save. It is in the description of the box and the input, so a screen reader hears it on the field
   (preference; the alternative is decision 2 for the user).
3. **The default is the Default box** (brief 55 decision 2): ticked, the input shows the read's
   `default` (`/var/lib/private-ai/models` on Linux) disabled, and Save sends `""`: the manager removes
   the line and probes nothing, so going back to the default always works (ARCHITECTURE.md rule 1).
4. **The saved sentence names the folder in use and what did not happen.** After a 204 the page reads
   again (brief 55 decision 4) and says, with the fresh `effective`, that new downloads go there,
   that nothing restarted and that no file moved. "Nothing restarted" answers the question a user of
   the Network page has learnt to ask (its gateway save restarts a service).
5. **The busy 409 is not the clash.** The page picks by key, never by status
   (`fe/briefs/api-contract.md`): 409 `node-models-dir-busy` is a failure that names no field, so it
   goes in the section's alert with the value kept and no read; only 409 `node-setting-changed` (and,
   as today, any other 409 key) is the clash. This amends brief 55 NS4c.9 ("any 409") for every
   section, harmless on Network, whose PUT answers no other 409.
6. **Windows shows the value and says how to set it, with no control** (recommended; decision 1 for
   the user). A field whose every save is refused is a dead end the user meets only after acting
   (principle 6's "status beside its control" and the empty-state rule both say: show the way
   forward up front). The fe never guesses the OS from `GET /api/version`'s free-text `os.name`
   (principle 3), so the read says it: the `node.models-dir` row gains `"readOnly": true` on Windows,
   asked of NS6b (2). If the coordinator keeps NS6b as designed, the field shows on Windows too and
   the save's 422 `not-on-this-os` shows the same by-hand text under the field (NS6c.5): the page is
   correct either way, only one step longer.

## 2. The bff (Rust, `pai-bff`), asked of NS6b

- `PUT /api/settings/node.models-dir` `{"value", "expected"}` as ARCHITECTURE.md's NS6b: 204; 422
  `{key, args, field: "node.models-dir"}` for `node-models-dir-refused` `[value]`,
  `node-models-dir-missing` `[value]`, `node-models-dir-no-access` `[folder, account]`,
  `not-on-this-os` `[]`; 409 `node-models-dir-busy` `[]`; 409 `node-setting-changed` `[]`; 401, 403
  `session-not-administrator`, 503 `client-unavailable`, 504 `client-timeout` as brief 55 section 2.
- `GET /api/settings`: on Windows (`cfg!(windows)`), the `node.models-dir` row gains
  `"readOnly": true` (decision 6). Absent elsewhere. Additive: a page that does not know it ignores it.

## 3. What the user sees

Linux (and Windows if decision 6 is declined), top to bottom:

    Models folder                                   (h2, unchanged)
    The folder downloads go to and the file ...     (p.intro, reworded)
    Folder   [x] default  [ /var/lib/private-ai/models ]   (fieldset.field: legend, Default box, input .mono)
             Changed elsewhere to /srv/models-shared.      (only after a 409 clash, then its button)
             [Use this value]
             (!) <refusal>                                 (only after a 422: FieldError, role=alert)
             /!\ <the file's refusal>                      (Notice, only when the read's reason is set)
             Saving moves no file. Model files in the ...  (p.intro#settings-models-dir-note, always)
             [Save folder]                                 (button.secondary)
             Saved: new downloads go to /srv/models. ...   (p role=status, always in the DOM)
             <alert>                                       (p role=alert, a failure with no field)
             [Sign in]                                     (only after a 401)

Windows with `readOnly` (decision 6):

    Models folder                                   (h2)
    The folder downloads go to and the file ...     (p.intro)
    Folder   C:\ProgramData\private-ai\models (default)   (dl.assets, NS3b's Row, unchanged)
    /!\ <the file's refusal>                        (Notice, NS3b, only when the read's reason is set)
    The models folder cannot be changed from ...    (p.intro, settings-models-dir-by-hand)

The field grid as brief 55 section 3: from 45em everything after the legend starts at the box's left
edge (x = 552 at 1280 px), at 320 px at x = 16; Save at its own width, 12 px under the note.

Clicks from the Overview at 1280 px: System in the nav (1), untick default (2), type, Save (3); at
320 px, Menu first (4). The common case after the first save, a path already set: System, edit, Save.

## 4. Strings (`fe/src/strings/en_US.json`)

Reused: `settings-models-dir-title` "Models folder", `settings-folder` "Folder" (the legend),
`field-default`, `save-saving`, `save-saved`, `save-rebasing`, `field-changed-elsewhere`,
`field-changed-elsewhere-unset`, `field-use-elsewhere`, `field-use-elsewhere-for`, `settings-rebased`,
`settings-rebased-clean`, `settings-rebase-failed`, `settings-error-empty`, `session-ended-retry`,
`session-sign-in`, `api-client-unavailable`, `write-timeout`, `request-failed`, `api-other`,
`settings-default` (Windows view only).

New (no em-dash; each refusal ends with what to do,
[3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)):

| Key | English |
| --- | --- |
| `settings-models-dir-save` | Save folder |
| `settings-models-dir-note` | Saving moves no file. Model files in the current folder stay there: the model profiles that name them keep loading them, but the file picker no longer lists them, their download origin is no longer shown, and deleting such a profile leaves its files in place. To move them, move the files on the server, then pick the new path in each profile. |
| `settings-models-dir-saved` | Saved: new downloads go to {0}, and the file picker lists that folder. Nothing restarted and no file moved. |
| `settings-models-dir-invalid` | {0} is not a full path, or it holds a semicolon or a number sign (#). Write the folder's full path from the root, such as /srv/models, without either. |
| `api-node-models-dir-missing` | The folder {0} does not exist on the server, or is not a folder. Create it there, give the instance account read and write access to it, then save again. |
| `api-node-models-dir-no-access` | The account {1} cannot list and write {0}, or the folder did not answer in time, so downloads could not land there. Give {1} read and write access to the folder on the server, or choose another folder. |
| `api-node-models-dir-busy` | A download is running, and the folder cannot change until it ends. Wait for it, or cancel it in the Download panel of the Model profiles page, then save again. |
| `settings-models-dir-by-hand` | The models folder cannot be changed from the web UI on this operating system yet. Set ModelsDir in the [Node] section of manager.ini on the server by hand: the manager reads it at its next use, with no restart. |

Changed (each a text that says the instances read the folder, false since CM1):

| Key | English |
| --- | --- |
| `settings-models-dir-intro` | The folder downloads go to and the file picker lists (ModelsDir in the [Node] section of manager.ini). Instances do not read it: each model profile names its files by full path. |
| `api-node-models-dir-refused` | ModelsDir in the [Node] section of manager.ini reads "{0}", which is not an absolute path or contains a semicolon or a number sign (#), so the default models folder applies. Write an absolute path without either. |

`node-models-dir-refused` on a save is `settings-models-dir-invalid`, not `api-node-models-dir-refused`:
that one speaks of the file's line, which the user is replacing (brief 55's `settings-range-invalid`
precedent).

## 5. Acceptance criteria (prefix `65 NS6c.`; no test in `fe/src` uses it today)

Ids: the field `settings-models-dir`, as `DefaultBoxField` derives them (`-label`, `-box`, `-control`,
`-error`, `-elsewhere`), the note `settings-models-dir-note`, the button `settings-models-dir-save`.
Every rule this brief does not restate is brief 55's, with `node.models-dir` for the setting.

**NS6c.1 The read.** The page accepts a `node.models-dir` row with `readOnly` `true`, `false` or
absent; any other type fails the read as NS3.11 does. `default` as NS4c.1.

**NS6c.2 The field as loaded** (`readOnly` not `true`). Under the h1: the h2, the `p.intro` with the
new `settings-models-dir-intro`, then one `fieldset` named `settings-folder` (`getByRole('group', {
name: 'Folder' })`) holding the checkbox `field-default` and the `.mono` text input named `Folder`, in
that order; no `dl` on the page. Value `null`: box ticked, input disabled showing `default`. A value:
box unticked, input enabled showing it as sent. Inside the fieldset after the input: the read's Notice
(when `reason` is set, NS3b.5's text), then `p.intro#settings-models-dir-note` with
`settings-models-dir-note`, then Save (`settings-models-dir-save` "Save folder"), then an empty
`p[role=status]`. The note's id is in the `aria-describedby` of the box and of the input, after the
error's and the clash line's ids when those show. One h2 on the page.
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
[2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name),
[3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions))

**NS6c.3 Clean, dirty, the one check, the request.** As NS4c.3, NS4c.4 and NS4c.5: Save
`aria-disabled="true"` while clean or saving (a click sends nothing); `onDirty` and the tab-close
guard follow the section, so `App.tsx` passes `onDirty` and `onRenewed` to `SettingsSystem` as it
does to `SettingsNetwork`; unticked and empty, `settings-error-empty` under the field and the focus on
the input; a dirty Save sends exactly one `PUT /api/settings/node.models-dir` with
`{"value": <"" when ticked, else the trimmed text>, "expected": <the base, "" for null>}`. A ticked
box on a section loaded with a value sends `""`.
([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
[3.3.1](https://www.w3.org/TR/WCAG22/#error-identification))

**NS6c.4 Saved.** On 2xx the sent value becomes the base, the page sends one `GET /api/settings` and
takes from it this row only; the status says `settings-models-dir-saved` with the fresh row's
`effective` (the default's path after a ticked save). The read fails or has no `effective`:
`save-saved`. The focus stays on Save. No restart offer, no instance named.
([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**NS6c.5 A refusal under the field (422).** As NS4c.7 (FieldError `role="alert"`, `aria-invalid` and
the error id on the input, or on the box when ticked (and enabled: `fe/DESIGN.md` 5.2 Field, Error, 2026-12-11), the focus moved there after the text renders,
the status emptied, an edit clears it), texts by key: `node-models-dir-refused`
`settings-models-dir-invalid` `{0}` the value as sent; `node-models-dir-missing`
`api-node-models-dir-missing` `{0}`; `node-models-dir-no-access` `api-node-models-dir-no-access` `{0}`
the folder, `{1}` the account, both as sent; `not-on-this-os` `settings-models-dir-by-hand`; any other
key `api-other` with the key. The Network page's keys keep their texts there (one map per section, or
one map whose keys do not overlap).
([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
[3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion))

**NS6c.6 Busy (409 `node-models-dir-busy`).** The section's `p[role=alert]` says
`api-node-models-dir-busy`; the status is emptied; no `GET /api/settings` is sent; the field is not
marked (no `aria-invalid`, no clash line); the box and input keep what the user set and the section
stays dirty; the focus stays on Save. An edit that makes the section clean removes the alert silently
(NS4c.8's rule). Saving again after the download ends sends one PUT as NS6c.3.
([3.3.7](https://www.w3.org/TR/WCAG22/#redundant-entry),
[4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**NS6c.7 Changed elsewhere (409 `node-setting-changed`).** As NS4c.9: `save-rebasing`, one read, the
fresh value as the base, then `settings-rebased-clean`, or the clash line `#settings-models-dir-elsewhere`
(the fresh path in `.mono`, or `field-changed-elsewhere-unset` for null) with Use this value named
`field-use-elsewhere-for` with "Folder", the alert `settings-rebased`, the focus on the box; or
`settings-rebase-failed`. A 409 with any key other than `node-models-dir-busy` takes this path, on this
page and on Network (decision 5).

**NS6c.8 Other failures, in the section's alert.** As NS4c.8: 401 `session-ended-retry` with Sign in
(the dialog in place, the same user keeps the typed value and returns the focus to Save, another user
reads the page again); 403 `session-not-administrator` `onSignedOut('revoked')`; 503
`api-client-unavailable`; 504 `write-timeout` then one read (the write may have landed; the row's
notes follow it); anything else, 502 included (this setting restarts nothing), `request-failed`.

**NS6c.9 Windows (`readOnly: true`).** The page is NS3b's view, unchanged (NS3b.4 and NS3b.5: the
`p.intro`, the `dl.assets` row Folder with the path in `.mono` and `(default)` when `value` is null, the
Notice when `reason` is set), followed by one `p.intro` with `settings-models-dir-by-hand`. No
fieldset, no button, no note `settings-models-dir-note` (it describes a save that cannot happen),
nothing focusable in `main`; `onDirty` is never raised true.
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships))

**NS6c.10 Keyboard and screen reader.** Tab order: box, input (when enabled), Use this value (when
shown), Save, Sign in (when shown); the note and the alert take no focus. Enter in the input does not
save ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)). On the input a screen reader hears "Folder,
edit text", its value, then the error or the clash line when shown, then the note; on Save "Save
folder" and dimmed while clean; the status politely, the refusal and the alert at once.
([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard), [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**NS6c.11 Layout** (the designer's review measures it; jsdom does not). At 1280 and 320 px, light and
dark, three engines: Save's and the status line's left edges equal the box's (552 and 16 px, within
1 px); Save 12 px under the note (within 1 px) and as wide as its words; the note, a refusal holding a
path of 70 characters with no space, and the clash line wrap inside the control column with no
sideways scroll at 320 px (a path has no break opportunity but `/`, which browsers may not use: the
coder sets `overflow-wrap: anywhere` on the text that holds a path if the check finds a scroll, as
`fe/DESIGN.md`'s wrapping section says for flex and grid items); the note takes the control
column's width, as the loopback note does (`fieldset.field > p.intro`, no cap today). Every control at least 24 by 24 px
([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum); the 40 px control height covers it).
([1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
[2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum))

**NS6c.12 The UX check** (`fe/ux/check.js`, `fe/ux/stub.py`). Stub: `settings=windows` answers the
`node.models-dir` row with `readOnly: true` (the value `null`, `effective` and `default`
`C:\ProgramData\private-ai\models`); `settingsput=` gains `dirmissing` (422 `node-models-dir-missing`
`[sent]`), `dirnoaccess` (422 `node-models-dir-no-access` `[sent, "private-ai"]`), `dirbusy` (409
`node-models-dir-busy` `[]`), `notos` (422 `not-on-this-os` `[]`); `conflict` on `node.models-dir`
stores `/srv/models-shared` and answers 409 `node-setting-changed` once (as it does for the gateway's
line); `ok` stores the value as today (the next read's `effective` the value, or the default for `""`).
Amend `settings-system` (`main fieldset` count 1, `main dl.assets` absent, the box checked and the
input disabled with the default, Save `aria-disabled`, `#settings-models-dir-note` present) and
`settings-system-refused` (the Notice inside the fieldset, the input holding `models`;
`notice-spacing` measures it there). Add:
1. `settings-system-saved`: `settingsput=ok`; untick `#settings-models-dir-box`, fill
   `#settings-models-dir-control` with `/srv/models`, click `#settings-models-dir-save`, wait for the
   status with `settings-models-dir-saved`.
2. `settings-system-no-access`: `settingsput=dirnoaccess`; untick, fill
   `/mnt/shared-storage/llama-models/quantized-gguf-collection-2026-12`, save, wait for
   `#settings-models-dir-error`; probe the focus on `#settings-models-dir-control` (the 320 px wrap).
3. `settings-system-busy`: `settingsput=dirbusy`; untick, fill `/srv/models`, save, wait for the
   section's alert with `api-node-models-dir-busy`; `#settings-models-dir-error` absent.
4. `settings-system-clash`: `settingsput=conflict`; untick, fill `/srv/models`, save, wait for
   `#settings-models-dir-elsewhere` and the alert with `settings-rebased`; probe `clash-geometry`.
5. `settings-system-windows`: `settings=windows`; `main dl.assets` count 1, `main fieldset` absent,
   a `main p.intro` with `settings-models-dir-by-hand`, no `main button`.

Tests that change: `SettingsSystemGateway36b.test.tsx` NS3b.4 and NS3b.5 (the Linux row is now a
field; their `dl` assertions move to a body with `readOnly: true`, which is NS6c.9), the NS3b tests
that check the page's intro text; `ClashStart53.test.tsx` (~546) and `DesignLeftovers39.test.tsx`
(~290), which pin the old `api-node-models-dir-refused` text; `SettingsNetworkSave55.test.tsx` only
if a test sends a 409 with another key and expects the clash (it still does: decision 5 keeps that);
`src/test/bff.ts` (the row's `readOnly`); `App.tsx` passes `onDirty` and `onRenewed`. Code:
`SettingsSystem.tsx`, `SettingsNetwork.tsx` (the section moved out), `Settings.tsx` (`settingIn` reads
`readOnly`), `en_US.json`, `index.css` only if NS6c.11 finds a scroll.

## 6. Out of scope

Moving the models with the folder (ARCHITECTURE.md: waiting until asked); a folder browser on the
server; Windows saves (with CM's Windows path); a link from the busy alert to the Model profiles page
(proposed next, 7.2); listing the profiles that still name files in the old folder (proposed next,
7.1); the bind-address work (BL6).

## 7. Proposed next (ranked by how much they help the user)

1. **Say which profiles a change strands.** After a save (and on the page at any time), a line "3
   model profiles name files outside this folder", each a link to its profile, read from the
   profiles' paths against `effective` (a bff reply: the manager's `LinkedFilesAs` already answers
   `outside` per file). Today the note warns in general terms and the user must open each profile to
   find out.
2. **The busy alert links to the Download panel** (`#/profiles/model`), so the step it names is one
   click: criteria NS6c.6 plus a link after the text, `--space-2` under it.
3. **Free space of the folder in use**, as a number (principle 14: sizes as numbers, measured): the
   folder is where downloads of tens of GB land, and a full disk is the next failure after rights.
   Needs a field on `GET /api/settings` or `GET /api/node`.
