# Brief 96: enable or disable a configuration (user, 2026-12-16)

Criteria are numbered **96.n**; test names cite them so (`96.3`). No em-dashes. Edit no code here; the tester and
coder work from this. Two sub-slices for the tester: **A** (96.1 to 96.13: the Switch, its write, the table) and **B**
(96.14 to 96.25: the entry page, the model profile's Used by, the UX-check states).

User request (Italian, 2026-12-16): a toggle in the web UI to enable or disable each configuration (an instance
profile entry). Disabled, it is no longer visible to clients (llama-server does not serve it, the gateway does not list
it); its settings stay; enabling restores it. Like every configuration change it applies at the instance's next
restart, with the existing restart offer.

## 0. What exists (screenshots of the stub, 1280 and 320 px, 2026-12-16)

- `#/profiles/instance/<p>`, section "Configurations" (`InstanceProfilePage.tsx` ~1658): table **Configuration |
  Model | Placement | actions** (a copy icon and a minus, each a 40 px circle, right aligned). Below 640 px Model and
  Placement fold under the name as muted lines (briefs 87, 90b); at 320 px the first cell is ~140 px wide already.
- `#/profiles/instance/<p>/models/<m>` (`InstanceProfileModelEntry.tsx`): the "Name clients select" field, the split
  sentence, "Copy settings from another entry", then the cards with the sticky Save bar. Every field there waits for Save.
- `#/profiles/model/<id>` "Used by" table (brief 93): Configuration | Instance profile, from `doc.shadows`.
- The write side: a write that a running instance applies only at its next start answers `running: [ids]`, and
  `useRestartOffer` draws the offer (`RestartOffer.tsx`, `fe/DESIGN.md` 5.2). Every entry write already does this.
- `pai-config` (the GUI) has no instance profiles or configurations: the web is first, as for briefs 88 to 95.
- Backend (the architect, in parallel): an entry key written by the manager, **absent = enabled**. This brief does
  not name the route or the key. See section 5 for what the page needs from it.

## 1. Decisions (the designer's)

- **A Switch, written at once** (`fe/DESIGN.md` 5.2 "Switch": a state with its own immediate write, named by a
  thing, not a sentence). Not a checkbox plus Save: a Save bar holds "n changed" edits that Discard undoes, and
  enabling is not one of them; the user's word was "toggle". Preference, not a standard.
- **Two places, one control**: the table row (the common task is one click from the profile page, principle 7:
  shortcut on the row) and the configuration's own page (where the user who is already editing its settings finds
  it). The same component, the same write, the same texts.
- **The word beside the Switch (On / Off) carries the state**, never colour alone (1.4.1:
  https://www.w3.org/WAI/WCAG22/Understanding/use-of-color). The column is named **Enabled**, the Switch's accessible
  name is `Serve {name}` ("Serve Qwen3-27B": a name that does not change with the state, as APG says of a switch).
- **A disabled row stays whole and editable**: its name is still the link to its page, the copy icon and the minus
  still work (a user may duplicate or remove a disabled one), its text turns `--muted` and nothing else changes
  (no strike-through: it reads as deleted, and it is not). The "Off" word is the information; the muted row is the
  reinforcement.
- **No new Notice for the restart**: the existing restart offer, the sentence the add and the remove of a
  configuration already leave (26.12). The user sees one pattern for every configuration change.
- **A profile whose configurations are all disabled** says so in one line under the table, because clients then see
  no model from it and nothing else on the page says so (96.12).
- Better than the ask, and why: the Switch also appears where the user already is (the entry page), and the
  disabled state is visible in the model profile's Used by table, so a user who wonders "why does this model not
  answer" finds it from the model's side too, in one more place than the request named.

## 2. Texts (keys of `fe/src/strings/en_US.json`)

| Key | English text |
| --- | --- |
| `instance-profile-models-column-enabled` | Enabled |
| `instance-profile-model-enabled-switch` | Serve {0} |
| `instance-profile-model-enabled-on` | On |
| `instance-profile-model-enabled-off` | Off |
| `instance-profile-model-enabled-hint` | A disabled configuration is not served: llama-server does not load it and the gateway does not list it. Its settings are kept. A change applies when the instance starts again. |
| `instance-profile-model-enabling` | Enabling {0}… |
| `instance-profile-model-disabling` | Disabling {0}… |
| `instance-profile-model-enabled-done` | {0} is enabled. |
| `instance-profile-model-disabled-done` | {0} is disabled. |
| `instance-profile-models-all-disabled` | Every configuration here is disabled: clients see no model from this instance profile. |
| `instance-profile-model-disabled-tag` | (disabled) |
| `instance-profile-entry-enabled-label` | Enabled |
| `instance-profile-entry-enabled-note` | Written at once, not with Save changes. |

`{0}` is the configuration's name (`rowName`), never its id. Refusals use the existing `failureText` keys (96.9); the
restart sentence is the existing one (96.6), no new key.

## 3. Part A: the Switch and the table

**96.1 The column.** In the Configurations table of an instance profile page, a column `th scope="col"` with
`instance-profile-models-column-enabled`, placed after Placement and before the actions column, one cell per row
holding exactly one Switch and its word. One Switch per row in the DOM, at every width (no hidden duplicate: a hidden
control would double the tester's count and the screen reader's).

**96.2 The Switch.** The native control of `fe/DESIGN.md` 5.2: `<input type="checkbox" role="switch">`, `checked` =
the entry is enabled (the key absent reads as enabled), accessible name `instance-profile-model-enabled-switch` filled
with the row's name, via a visually hidden label or `aria-label` (4.1.2:
https://www.w3.org/WAI/WCAG22/Understanding/name-role-value). Its word (`...-enabled-on` / `...-enabled-off`) sits
beside it, `aria-hidden` (the role already says it), and the Switch and word are one flex item (they never wrap
apart). The same 44 by 24 px track, the knob, the dashed inactive look and the forced-colours rules as the existing
Switch; no new token.

**96.3 Keyboard.** Tab reaches the Switch once per row, in the row's order: name link, Model link, the Switch, copy,
minus. Space toggles it (the native checkbox); Enter does nothing special. The focus ring is the page's (2.4.7, 2.4.13).
After a write the focus stays on the same Switch (3.2.2: https://www.w3.org/WAI/WCAG22/Understanding/on-input).

**96.4 The write.** A toggle shows the asked state at once (optimistic, `fe/DESIGN.md` 5.3), sends one write for that
configuration only, and the Switch is `aria-disabled` until the answer arrives or a minute has passed (the handler
cancels the toggle meanwhile, as the Gateway Switch does). The other rows' Switches, the add, the copy icons and the
minus stay usable (two rows may be toggled in turn; a second toggle of the same row waits). The write goes through
**one function**, `setEntryEnabled(profile, entry, enabled)`, in one module, so that the route the architect settles
changes one place only (section 5).

**96.5 Status.** While the write is out, the section's status line (the page's existing `role="status"` region of the
Configurations section) says `instance-profile-model-enabling` or `...-disabling`; at the answer, `...-enabled-done`
or `...-disabled-done`. The status is announced politely once per write (4.1.3:
https://www.w3.org/WAI/WCAG22/Understanding/status-messages); the word beside the Switch is not in a live region.

**96.6 The restart offer.** When the answer names `running` instances, the offer of 26.12 stands right after the
status line, with the sentence and buttons the add and the remove already use, no focus move, and the existing rules
(hides at the next edit, one button per instance, brief 56). When `running` is empty, no offer and no sentence about a
restart. `notConverged` rows draw as the other writes of this page draw them.

**96.7 The row after the answer.** The row keeps the answered state; the table is not re-read for it, the page keeps
the answer's new revision if the page holds one, and the rows do not reorder (the file's order stands).

**96.8 A disabled row.** While the entry is disabled: the word reads Off, the Switch is unchecked, and the row's text
(name link included, Model link, Placement) is `--muted` against the card surface at 4.5:1 or more in light and dark
(1.4.3: https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum; the existing `--muted` token is that in both
schemes, so no new colour). Links keep their underline (1.4.1), the buttons are unchanged. The accessible name of the
row's links is unchanged: nothing says "disabled" there; the Switch states it.

**96.9 Errors.** A refused or failed write puts back the last read state of that Switch, moves the focus to it, and
shows the refusal in the section's existing alert (`role="alert"`, the page's `failureText`), per the contract's
`{key, args}`: 401 `session-required` with the Sign in button the page already keeps (the Switch shows the last
read state, as the Gateway's does); 403 (not in `pai`) its
existing key; 404 `no-instance-profile-model` (the entry went: the page reads again and the row goes); 409
`instance-profile-model-several` (the route takes no revision, so there is no `stale-revision` here; the key's text
`api-instance-profile-model-several` names the cause: two configurations share the name; the Switch goes back); any 422 or 5xx its key
or the generic failure. Nothing is written twice and no row changes but the refused one.

**96.10 320 px.** At 320 px and 100 % text: no sideways scroll of the page (1.4.10:
https://www.w3.org/WAI/WCAG22/Understanding/reflow); the Switch (44 by 24 px) and the two icon buttons each keep a
24 by 24 px target with the spacing of 2.5.8 (https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum); the
configuration's name still wraps (anywhere) and is never cut. The design asks for the Switch and its word to sit on
their own line **inside the actions cell above the two buttons** below 640 px if the three do not fit in one line
(the coder measures; the first cell must stay at least 120 px wide); the word may be hidden below 480 px since the
role and the knob carry the state, but then the Switch keeps its accessible name. Measure, do not guess (the
playbook: a media block above its base rule loses). At 200 % text (1.4.4) the same.

**96.11 Dark and forced colours.** In dark mode the Switch is the existing dark one; a disabled row's text is the
dark `--muted` (4.5:1 or more on the card: read the real pair for
`--muted` on `--surface` from the token table and state it in the UX-check notes). Forced colours: the knob stays `CanvasText` as the
existing Switch.

**96.12 All disabled.** When every row of the table is disabled, one `p` (`instance-profile-models-all-disabled`,
`--muted`) follows the table, before the add button, in the section's flow; it is not an alert and not a live region
(it states a standing fact; the status line says the change). It goes at the first write that enables one, and it is
there at arrival when the read says so.

**96.13 What does not change.** The Configurations count of the instance profiles list (brief 89) counts every entry,
disabled or not (**ask the user, 5.2**); the copy icon and the minus on a disabled row work as on any row; the add
form's "(listed)" marks and its Shadow naming read every entry, disabled or not.

## 4. Part B: the entry page, Used by, UX check

**96.14 The field on the entry page.** In the page head, right after the "Name clients select" field and before the
split sentence: a field row (a `.field`, the label column and the control column of the other fields) labelled
`instance-profile-entry-enabled-label`, holding the same Switch component (96.2) with its word, accessible name
`instance-profile-model-enabled-switch` filled with the entry's name (as on the table row, so a user hears the same
name in both places), and under it two lines of `--fs-sm` `--muted` text: the hint
`instance-profile-model-enabled-hint` and the note `instance-profile-entry-enabled-note`, both in the Switch's
`aria-describedby` after the state word. One column wrapper holds Switch, word and the two lines (the playbook's
`.field-control` pitfall).

**96.15 Not part of Save.** The Switch writes at once with the same write as 96.4 (the same function), is not in the
Save bar's "n changed" count, is not undone by Discard, and a toggle with unsaved edits in the form neither loses nor
saves them: the page takes the answer's new revision for the form's own save and keeps every edit (the entry save
sends `revision`, so a stale hash would be 409; the page reads the revision from the answer or, if the route gives
none, reads the entry again and re-applies the user's edits as it does after a `stale-revision`, brief 41).

**96.16 Its status, offer and errors.** The same status words (96.5), the same restart offer after the Switch's line
(96.6: the entry page already has the offer's place under its Save bar's status; the offer for this write stands
beside the field's lines and is not the bar's), and the same refusals (96.9), the focus back on the Switch; 404 on
this page is the page's existing "entry not found" state.

**96.17 Heading outline and focus order.** No new heading. Tab order of the head: the way back link, Read again if
shown, the name input, the Switch, the split sentence's links, Copy settings, then the cards (2.4.3:
https://www.w3.org/WAI/WCAG22/Understanding/focus-order). The sticky Save bar never covers the focused Switch
(2.4.11: https://www.w3.org/WAI/WCAG22/Understanding/focus-not-obscured-minimum), tested at 320 px by tabbing.

**96.18 The disabled page.** The form stays fully editable and saves as today. No banner: the Switch's word and the
hint are the information. The page's `document.title`, `h1` and "On this page" list do not change.

**96.19 Used by, on the model profile page.** In the Used by table (brief 93), a configuration that is disabled shows
`instance-profile-model-disabled-tag` ("(disabled)") after its name in cell 1, inside the same link text so the link
keeps one name ("Qwen3-27B_cp01 (disabled)"), `--muted` with the whole row (96.8's colours). The table has no Switch
(out of scope: one place to write per surface is enough; the link leads to the entry page, two clicks from the model).
A disabled configuration still references the model, so **Delete stays blocked** as brief 93 has it: the reason text is
not changed.

**96.20 Unread or older replies.** An entry with no enabled flag in a reply (an older bff, or the key absent) reads as
enabled everywhere: the Switch on, no tag, no muted row. A reply whose flag is not a boolean is treated as enabled and
logged to nothing (no crash, no blank).

**96.21 The model profiles list and the instance page** are not changed: the list's Used by column names instance
profiles, not configurations, and the instance page names its profile only.

**96.22 UX-check states** (`fe/ux/check.js`, Chromium, Firefox and WebKit at 1280 and 320, light and dark, axe, no
sideways scroll; add after the existing instance profile states, never before them: `then:` picks the first match):
1. `ip-enabled-table`: `#/profiles/instance/coder` where the stub lists one disabled entry among the others: the
   Enabled column, one "Off" word, the all-disabled line absent.
2. `ip-enabled-all-off`: a stub profile whose entries are all disabled: the all-disabled line shows (the stub needs a
   profile that lists entries: `default` or `coder`, not `office`).
3. `ip-enabled-offer`: from state 1, click the enabled Switch of a row on a running instance profile; the "is
   disabled." status and the Restart offer show (the stub's write answers `running`).
4. `entry-enabled`: the entry page of a disabled entry: the field, its Off word and the two lines.
5. `used-by-disabled`: the model profile page whose Used by lists one disabled configuration: the "(disabled)" tag.
Each state names its `expect` text (a strings key with `?.`, the playbook pitfall) and a probe that `scrollWidth <=
clientWidth` of the table's scroll box; the 320 px shot of 1 is looked at by the designer for the Switch line.

**96.23 Stub.** `fe/ux/stub.py` answers the new flag in the entry list (`GET /api/profiles/instance/{p}`), the entry
(`GET .../models/{m}`) and the model profile's `shadows`; its write answers the new revision and `running`; a
`/__set?enable=refuse` makes it answer 403 or 422 for the error state. Names settle when the route is known.

**96.24 Strings lint.** Every text above is a key; none is in code; none holds an em-dash; the tag is `(disabled)` with
its parentheses in the string (they are language, not code).

**96.25 Guards.** Amend `fe/src/HearthTokens.test.ts` H1a.12 only if the coder adds a min-width or min-height to the
sheet (the column or the Switch line); name it in the report. Adding a column ripples into the tests that pin the
Configurations table's header order (`InstanceProfileModels*`, brief 90b and 87 tests: the column count 4 becomes 5,
the Confirm row's `columns={4}` becomes 5): the tester finds them with `grep -rn "columns\|th" fe/src/InstanceProfile*`.

## 5. What the page needs from the backend (for the coordinator and the architect)

Whatever the route is, the page needs: (a) a boolean `enabled` (absent = true) on each entry of the instance profile
page's read (the rows' `values` already carry the other keys, so the key may be read from `values` as the Placement
column does), on the entry's GET, and on each item of the model profile document's `shadows`; (b) one write that
enables or disables one entry, answering as the entry writes do (`revision`, `running`, `notConverged`) and refusing
as they do (401, 403, 404 `no-instance-profile-model`, 409 `instance-profile-model-several`; no revision, so no `stale-revision`); (c) that the key is not one of the entry
form's editable keys, or, if it is (it is a key in `values`), that the entry's Save never sends it back as a stale
value: the form must not overwrite an enable written a moment ago by the Switch. The tests pin the contract through
`setEntryEnabled` and a stubbed fetch until the route is fixed; the coordinator tells the tester the route.

## 6. Out of scope

Enabling or disabling a model profile or an instance profile; a bulk "disable all"; a Switch in the Used by table;
the gateway's own view (the gateway shows what the manager serves); a count of disabled entries on the profiles list;
the model profile page's Delete reason; `pai` command line (`pai config` has no configurations yet).

## 7. Choices for the user

1. **Count on the instance profiles list** (96.13): leave "3" counting disabled ones (recommended: it is the number of
   entries the profile holds), or show "3 (1 disabled)".
2. **Switch in the table row as well as on the entry page** (recommended, 96.1 and 96.14), or only on the entry page
   (simpler, but two clicks and a page load to turn a configuration off).
