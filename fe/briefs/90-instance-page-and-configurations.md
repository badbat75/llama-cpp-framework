# Brief 90: one select for the instance's profile; "configuration" on the instance profile page (user proposals, 2026-12-16)

Criteria are numbered **90.n**; test names cite them so (`90.3`). No em-dashes anywhere. Three slices that
ship apart, in this order: **90a** the instance page (90.1 to 90.8), **90b** the instance profile page's
table and the word "configuration" (90.9 to 90.18), **90c** the same unified select for the server profile
on the instance profile page (90.19 to 90.21, right after 90b, same file), **90f** the list is always
drawn (90.22 to 90.29, user ruling 2026-12-16, after 90c). Proposals for later are 90.30 to 90.33 (not
part of any slice; they were 90.22 to 90.25 before 90f took those numbers; no test cites them).
Screenshots of the pages as they are now: `build/ux-review/90/` (`instance-*`, `ipage-*`, `fold-*`,
measured with `build/ux-review/90/measure*.js`).

The user's word (2026-12-16): a Shadow is a **configuration** in the UI ("1 configuration",
"Configurations": brief 89, already built that way, its keys renamed `instance-profiles-configurations-*`).
`ARCHITECTURE.md` and the code keep "Shadow" and the keys `instance-profile-shadow-*`; only the English
values change (decision below).

## Decisions (the user, 2026-12-16; the open questions of the first draft are closed)

1. The label over the unified select is **"Profile in use"** (`instance-profile-switch-label`). Decided.
2. **No confirmation** on the switch, as today: the press is the confirmation. Decided.
3. The word **"configuration" replaces "Shadow"** on every page of the UI (90.14 as recommended: the
   instance profile page, the entry page, the model profile page). Decided.
4. The **Placement fold moves from 480 to 640 px** (90.12): the coordinator took the designer's
   recommendation.
5. The Server profile switch on the instance profile page gets the same select: slice **90c** (90.19 to
   90.21; 90.19 and 90.20 were free, 90.21 is the number the proposal already had).

## Slice 90a: the instance page's Instance profile section

### 0. What exists (`fe/src/InstanceProfileSection.tsx`, mounted by `InstancePage.tsx` ~line 736)

Under `h2` "Instance profile" (`instance-profile-title`): a `p` with the profile the instance runs as a
link to its page (`instanceProfileHref`), then a `.field` "Switch to" (`instance-profile-switch-label`)
with a select of every OTHER named profile (first option `instance-profile-switch-choose`) and the button
"Use this instance profile" (`instance-profile-switch`, `aria-disabled` until a choice), the hint
`instance-profile-switch-hint`, a `role="status"` line, the not-converged rows, the alert and Sign in.
Measured at 1280 px: section 174 px tall, link 22 px at y 702, field row 40 px at y 750; at 320 px the
select (235 px) and the button (214 px) stack. Wire, unchanged: `PUT /api/instances/<id>/profile`
`{instanceProfile}`; the pool from `GET /api/profiles/instance` (`readInstanceProfileIds`: `id`, `name`).
No API field is missing. Today there is **no confirmation step** on the switch (the press is the
confirmation, and a switch back is one more press); this brief adds none (decision 2).

### The design (the designer's)

Two controls say one thing twice: the name above ("default") and the select that does not contain it.
One select does the job: it lists every profile, the one the instance runs is selected, changing the
choice switches the button on. The link to the profile's page, which the name line carried, moves under
the hint as "Open this instance profile" (it is how a user reaches the profile's models; losing it would
cost a trip through the nav). Same number of lines in the section, one fewer decision for the user.

**90.1 Structure.** In place of the name `p` and the "Switch to" field: one `.field` whose label is
`instance-profile-switch-label` (value change, below), the select, the button, as today in one wrapping
`.field-control` row; then the hint (`aria-describedby` of the select, as today); then, when a profile is
shown, the link `instance-profile-open` to `instanceProfileHref(current)`; then the status, the
not-converged rows, the alert and the Sign in button, as today. The select lists **every** named profile of
the pool in the pool's order, the current one included in its place (not moved first); an option's value
is the profile id and its text the profile's name (`pool.names`, else the names store; a profile with no
name is not offered, 28 V2b.3). The selected option is the user's choice, else the current profile. No
option shows an id. (1.3.1 Info and Relationships:
https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships)

**90.2 The five cases.**
- (a) the current profile is named and in the pool: no "choose" option; its option is selected.
- (b) the instance names no profile (`current` null) or one the pool lacks: the first option is
  `instance-profile-switch-choose`, selected; the button is off; no "Open" link.
- (c) the current profile's name is unread (names store failed, 28 V2b.2): its option reads `name-unread`
  and is selected; `NamesFailed` with its Read again stays after the field, as today.
- (d) the pool failed to read, or no OTHER profile has a name to offer: no select, no button; the current
  profile is shown as today, its name (or `name-unread`) as the link, and `instance-profile-open` is not
  drawn (the name link is the same destination). Nothing to switch to is never a dead button.
- (e) the pool is still being read: nothing under the `h2`, as today (no flash of a state).

**90.3 Enable rule.** The button is `aria-disabled="true"` (never native `disabled`) while the select shows
the current profile (nothing chosen, or the choice put back) or while a write is in flight; pressing it
then sends nothing. A choice alone sends nothing: a closed native select fires `change` on every arrow key
(Chromium and Firefox), so only the button writes. While sending, the select is `aria-disabled` too, as
today. (4.1.2 Name, Role, Value: https://www.w3.org/WAI/WCAG22/Understanding/name-role-value)

**90.4 The switch itself does not change.** Same request; same refusals under the section's alert, each
as `refusalText` maps them today (`no-instance-profile-named`, `address-in-use` with the instance named,
`bff-port-in-use`, `gateway-port-in-use`, `client-no-instance`, `client-not-authorized`,
`client-unavailable`, `client-service-failed`, `client-timeout` as `write-timeout`,
`models-dir-not-writable` through `reasonWords`, a 422 with an unknown key as `api-other`, anything else
`request-failed`), 401 `session-ended-retry` with Sign in, 403 `session-revoked`. The manager's judgement
of the address the instance leaves (IA1, IA2: `ARCHITECTURE.md` "the instance profile switch judges the
address it leaves", `Manager::judge_switch`) is the bff's and the manager's: the page only shows its
409. Statuses: `instance-profile-switched`, `instance-profile-switched-restart` (a running instance runs
the profile), `save-saved-unfit` with the not-converged rows for this instance, the rows for others
kept; the restart line ends on a head run as brief 56 RO.14 says. No restart offer here (brief 26 R16).
(4.1.3 Status Messages: https://www.w3.org/WAI/WCAG22/Understanding/status-messages)

**90.5 After the answer.** On 2xx the select shows the profile just written from the moment the answer
arrives (no flash of the old one), the button is off, and the focus stays where it was (on the button,
which `aria-disabled` keeps focusable); the page's re-read then agrees. On a refusal the select keeps the
user's choice, the button stays on, the alert is under the section's controls and the choice is not undone.

**90.6 Words (strings).**

| Key | English | Change |
| --- | --- | --- |
| `instance-profile-switch-label` | Profile in use | value ("Switch to" read wrong over a select that shows the current one; the `h2` already says "Instance profile") |
| `instance-profile-switch` | Switch profile | value (the user's word; was "Use this instance profile") |
| `instance-profile-open` | Open this instance profile | new (the link of 90.1) |
| `instance-profile-switch-hint` | The instance reads its instance profile when it starts. | unchanged |
| `instance-profile-switch-choose` | Choose an instance profile | unchanged, case (b) only |
| `instance-profile-switched`, `-switched-restart` | unchanged | |

No key is retired (`strings.test.ts`).

**90.7 Keyboard, focus, screen reader, 320 px.** Tab order: the select, the button, the link, then the
Sign in button when it shows. A screen reader says the label then the select's selected name ("Profile in
use, combo box, coder"), then the hint as its description; the button "Switch profile, button, dimmed"
while off; the link "Open this instance profile, link". The status and alert are announced as today
(`role="status"` mounted empty, `role="alert"` with the refusal). The label and select and button keep
their 40 px boxes (2.5.8 Target Size (Minimum): https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum).
At 320 px the row wraps as today (select, then the button under it); no sideways scroll at 320 px and at
200 % text (1.4.10 Reflow: https://www.w3.org/WAI/WCAG22/Understanding/reflow; 1.4.4 Resize Text:
https://www.w3.org/WAI/WCAG22/Understanding/resize-text). The select has `max-width: 100%`.

**90.8 Tests, stub and UX check.**
- Tests to change (they find the link and the "others" list the old way): `InstanceProfiles5.test.tsx`
  (26.13: the select lists every profile, the current included, no choose option in case (a), and the
  "left out" assertion), `InstanceProfileSection35.test.tsx`, `NamesPagesV2b2.test.tsx` (V2b.2/V2b.3:
  the unread current is the selected option's text; the all-unnamed case), `NotConverged30Instance.test.tsx`,
  `Boot.test.tsx` and `DownloadRefusal44b.test.tsx` (they select an option by label then press the button:
  the button's name is now `instance-profile-switch`'s new value, read through `en()`),
  `InstancePageRestartLines56.test.tsx`, `InstancePage.test.tsx` (the list of keys at ~1163).
  New cases: 90.1 (every option, order, selected), 90.2 (a) to (e), 90.3 (off until a different choice, off
  again when put back, a choice sends nothing), 90.5 (the select after a 2xx and after a refusal), the
  link present in (a) and (c), absent in (b) and (d).
- Stub (`fe/ux/stub.py`, ~line 1862 and 2525): `PUT /api/instances/default/profile` records the profile so
  the next `GET /api/instances` answers it as `instanceProfile` (today the record stays `default`, so the
  select would jump back).
- UX check (`fe/ux/check.js`): `instance-page` keeps its expects. New `instance-profile-switch`
  (`session=admin`, `#/instances/default`): the select labelled `instance-profile-switch-label` has
  `default` as its selected option text (probe: `select.selectedOptions[0].textContent`), the button
  `aria-disabled="true"`, a link `instance-profile-open` to `#/profiles/instance/default`, and no `p` above
  the field that holds only a link. New `instance-profile-switch-done`: a `script` step sets the select to
  `coder` (prototype value setter and a bubbling `change`, the playbook's recipe), the button is enabled
  (`aria-disabled` absent), press it, wait the status text of `instance-profile-switched` before `{0}`
  (`S[key]?.replace(...)`, never a bare `.replace`), the select still showing `coder`, the button off.
  Both at 1280 and 320 px, light and dark, three engines, axe clean, no sideways scroll, with a
  `scrollWidth` vs `clientWidth` probe on the section at 320 px.

## Slice 90b: the instance profile page's table, and the word "configuration"

### 0. What exists (`fe/src/InstanceProfilePage.tsx` ~1580 to 1740, `fe/src/index.css` ~1160 to 1230)

Section `h2` "Models"; table `table.instance-profile-models` with columns Model, Placement, Actions
(`instance-profile-models-column-name`, `-placement`, `profiles-column-actions`). The first cell holds the
configuration's (Shadow's) name as a link to its entry page, then a muted `.shadow-of` line "Shadow of
{original}" (plain text), then `span.placement-inline`. Below 480 px the Placement column is hidden and
its copy shows in the first cell (brief 87.5). The row's data: `entry.name` (the Shadow's name) and
`entry.shadowOf: {id, name}` from `GET /api/profiles/instance/{p}` `models[]` (api-contract line ~202);
`originalOf(entry)` already resolves the original (`shadowOf.name`, else the names store, else the id).
`modelProfileHref(id)` builds the original's page link. **No API field is missing.**

### The design (the designer's)

The table says what a client selects (the configuration's name) and which model serves it (the original),
as two columns, in the user's order: **Configuration | Model | Placement | Actions**. The "Shadow of" line
goes (it was the same fact in a worse place, plain text with no link); the Model cell links to the model
profile, one click from here to the model's own settings (the page's intro already sends users there).

**Measured, because the fold depends on it** (`build/ux-review/90/measure2.js` injects the new column into
the real page, Chromium, the stub's four rows, one with the 26-character model name
`Qwen3.6-35B-A3B-UD-Q4_K_XL`; table width = content box): 1280 px: 878 px, rows 57 to 70 px, nothing
wraps. 1100 px: 770 px, same. 1024 px (nav column on, content 694 px): rows grow to 96 px, names wrap at
hyphens, readable. 960 px: 630 px, rows 70 to 96 px, readable. 720 px (no nav column): 686 px, readable.
600 px: 566 px, rows 70 to 96 px, readable (`fold-600` shows it fine). **480 px: 446 px, the Model column
shreds to five short lines ("Qwen3." / "6-35B-" / ...), one row 175 px**, `fold-480.png`. Below about
560 px of table the four columns do not fit, so the fold moves from 480 to **640 px** (viewport; the
narrowest content box that shows four columns is then 606 px, measured fine at 600).

**90.9 Columns.** The head reads, in order: `instance-profile-models-column-name` (value change:
"Configuration"), new `instance-profile-models-column-model` "Model", `instance-profile-models-column-placement`
"Placement" (unchanged), the Actions column with its visually hidden word (unchanged, 22 D4.23). Each a
`th scope="col"`. The `h2` `instance-profile-models-title` becomes "Configurations" (value change), so the
section is named by what its rows are. (1.3.1)

**90.10 The Configuration cell.** As 88.6 without the "Shadow of" line: the link whose text is the
configuration's `name` to `instanceProfileModelHref(p, <id>)`, the id `<row id>-link` unchanged, then (below
640 px only, 90.12) the inline lines. The row's ids, the Add another and remove buttons, the confirm and
the form rows (`colSpan` becomes 4) are as they are; the confirm and form rows span all four columns.

**90.11 The Model cell.** One link to `modelProfileHref(<original id>)`, its text the original's name:
`entry.shadowOf.name`, else `names.nameOf('model', shadowOf.id)`, else `name-unread` ("Name not read", the
link kept: the page it opens says `model-profile-gone` if the profile is not there; no id is ever shown,
28 V2b.1; today's fallback to the raw id in `originalOf` is wrong by this rule, and the Add another
button's name uses the same function, so it gets the same fix). An entry with no `shadowOf` (a row keyed
by a model id) shows its model's name the same way. The cell is vertically centred like the others
(`.instance-profile-models td { vertical-align: middle }`). A configuration named like its model
("Qwen3-27B" in both cells) is two links with one name to two pages: the column headers give the context
(2.4.4 Link Purpose (In Context), the cell and its header being programmatic context:
https://www.w3.org/WAI/WCAG22/Understanding/link-purpose-in-context), so no extra hidden text.
A row whose original is missing is not a state of its own: deleting an original is refused while a
configuration holds it (88.23, 409 `model-profile-assigned`), so only a hand-edited file gets here, and the
`name-unread` link is the honest answer.

**90.12 The fold below 640 px (amends brief 87.5).** Below 640 px the Model and Placement columns are
hidden (`display: none`, so out of the Tab order and the accessibility tree) and the first cell holds, in
this order: the configuration link, then a muted line `span.model-inline` with `instance-profile-model-inline`
"Model: {0}" where `{0}` is the same link as 90.11 (split the text on its placeholder as `Summary` does),
then the existing `span.placement-inline` (its visually hidden lead stays). From 640 px the in-cell lines
are `display: none` and the columns show. The reading order is the same in both layouts (configuration,
model, placement). The Model cell and `.model-inline` take `overflow-wrap: anywhere` like the Placement
cell (a long unbroken model name cannot widen the table, CSS Text 3 `overflow-wrap`); the first column's
`anywhere` below 480 px (85.12) stays. `.shadow-of` and its CSS rule are removed. The Placement fold
moves from 480 to 640 with the Model one: one fold, not two. (1.4.10 Reflow)
The rules to amend: `Reflow87a.test.ts` and `Placement87a.test.tsx` (87.5 names `min-width: 480px` and
`max-width: 479px` for `.placement-inline` and the `nth-child(2)` cell: the three rules now name 640 and
639, and the column count is 4), the probe `instanceProfileModelsNarrow` and the Placement probe in
`fe/ux/check.js` (~7199 to 7309: "from 480 px the column shows"), and `Reflow.test.ts`'s class lists
(`model-inline` is a new class, `shadow-of` goes). The `.instance-profile-models td:nth-child(2)`
rules at `index.css` ~1182 and ~1210 now address the Model AND Placement cells (`nth-child(2)` and
`nth-child(3)`), and the last-column rule (`width: 1%`, `white-space: nowrap`) stays on the Actions cell.

**90.13 320 px.** At 320 px a row reads, top to bottom in the one cell: the configuration link; "Model:
Qwen3-27B" (the link in the accent colour, the lead muted); the placement line; the two icon buttons in
their cell at the right, as today (`ipage-320-light.png`). A row with the shadow-of line was 5 lines in
the old fold; it is now the same height or one line less ("Model: X" is one line where "Shadow of X" wrapped
in the screenshot). No sideways scroll at 320 px and at 200 % text; the probe of 90.16.

**90.14 Words: "configuration" for "Shadow", everywhere the UI says it.** Values change, keys stay
(they name the design term; the strings lint only needs used keys). The coder replaces the words in the
values below and nowhere else.

| Key | English (new value) |
| --- | --- |
| `instance-profile-models-title` | Configurations |
| `instance-profile-models-intro` | The configurations every instance running this profile serves, in this order. A configuration is a model with its own context, GPUs, layers, batch and cache here: open one to set them, or use Add another configuration to serve the same model again with other settings. |
| `instance-profile-models-column-name` | Configuration |
| `instance-profile-models-column-model` | Model (new key) |
| `instance-profile-model-inline` | Model: {0} (new key; replaces `instance-profile-shadow-of`, retired) |
| `instance-profile-shadow-add-unknown` | The manager did not answer in time, so the configuration may or may not have been added. Read the list below. |
| `instance-profile-shadow-another-row` | Add another configuration of {0} |
| `instance-profile-shadow-another-title` | Add another configuration of {0} |
| `instance-profile-shadow-another-note` | {1} keeps its own settings. The new configuration starts with its context, GPUs, layers, batch and cache and serves the same model profile, so a change to {0} reaches both. |
| `instance-profile-shadow-another-button` | Add configuration |
| `instance-profile-models-copy-from` | Configuration to copy |
| `instance-profile-entry-summary` | A configuration of {0} in the instance profile {1}, on the server profile {2}. |
| `instance-profile-entry-name-locked` | Clients select it by the name {0}. The name is fixed when a configuration is added. |
| `instance-profile-entry-split` | This page sets this configuration's context, GPUs, layers, batch and cache. Its file, sampling, chat template and speculation are in the model profile {0}, shared by every configuration of it. |
| `instance-profile-entry-duplicate-hint` | To serve this model again here with other hardware settings, use Add another configuration in the list of {0}. |
| `api-model-profile-assigned` | {0} has configurations in {1}, so it cannot be deleted. Remove each configuration from its instance profile first. |
| `model-profile-placement-elsewhere` | Context, GPUs, layers, batch and cache are set for each configuration of this model, in the instance profile that holds it: |
| `model-profile-delete-blocked` | Cannot be deleted while it has configurations: remove each from its instance profile first, listed above. |

Why every page and not only this table (decided, user 2026-12-16): the entry page and the
model profile page link back to this table, and a user who reads "Configurations" here and "Shadow of" one
click away is reading two names for one thing. Unchanged on purpose: `instance-profile-models-add` and
`-add-title` "Add a model profile" (it names the action on the model profile, which is what the form
picks), `instance-profile-shadow-name` "Name clients select", `instance-profile-model-added`
("{0} added. ..."), `model-profile-shadows-item` "{0} as {1}". Brief 89's keys and values are already in the
new word and are not touched. In prose of the codebase, the briefs and `ARCHITECTURE.md` the term stays
Shadow; `fe/DESIGN.md` section 7 says which word the UI uses.

**90.15 Accessibility of the words and the table.** The table keeps its `th scope="col"` heads, so a
screen reader reads, per cell, "Configuration: Qwen3-27B_cp01" style context from the head (1.3.1); the
Add another button's name is "Add another configuration of Qwen3-27B, button, collapsed" (4.1.2) with the
same `title` as its name; the remove button's name is unchanged (`instance-profile-models-remove-row`,
the configuration's name). A screen reader hears a row as: configuration link, model link, placement text,
"Add another configuration of Qwen3-27B", "Remove Qwen3-27B_cp01 from this instance profile". Colour: the
Model link is a link (accent on `--surface`, as the first column's: contrast as the existing links, 1.4.3
https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum); in `.model-inline` it sits in a muted line,
and the link keeps the accent colour and its underline (a link never reads as muted text, 1.4.1 Use of
Color: https://www.w3.org/WAI/WCAG22/Understanding/use-of-color).

**90.16 Tests, stub and UX check.**
- Tests to change: the five that use `instance-profile-shadow-of` (`Shadows88a.test.tsx` ~845, 875, 1249;
  `Shadows88b.test.tsx` ~964; `Shadows88cUx.test.ts` ~65; and `fe/ux/check.js` ~1415, which waits on its
  text): they now find the Model cell's link text and, below 640 px, `.model-inline`. Every test that
  passes a literal "Shadow" instead of `en(key)` (grep `Shadow` in `fe/src/*.test.*`: `Wording85a`,
  `Duplicate85b`, `Reflow86c`, `ModelProfilePageIP5`, `ModelProfilesDelete1`, `ModelProfileDelete`,
  `NamesPagesV2b`, `Shadows88*`) follows the table of 90.14.
- New cases: 90.9 (the heads, in order, with the new `h2`), 90.10 (no `.shadow-of` in any cell; the first
  cell's link text is the configuration's name), 90.11 (the Model link's `href` is
  `#/profiles/model/<original id>` and its text the original's name; with an empty `shadowOf.name` and the
  names store holding it, the store's name; with neither, `name-unread` and the link kept; an entry with no
  `shadowOf`), 90.12 (the CSS text rules: `.model-inline` shown only below 640, the Model and Placement
  cells hidden below 640, the three rules and the `nth-child(2)`/`(3)` reach; the first cell holds
  `.model-inline` before `.placement-inline`), 90.14 (every value of the table, through `en()`).
- Stub (`fe/ux/stub.py`): the entries already answer `name` and `shadowOf` (88.30); add one row whose
  original's name is the long `Qwen3.6-35B-A3B-UD-Q4_K_XL` if the stub lacks it (the `coder` profile's first
  row has it as its own name today: make it a configuration named `Qwen3.6-35B-A3B-UD-Q4_K_XL` of the same
  model so the row is the wide case), and a row whose `shadowOf.name` is empty with the id absent from the
  names answer, for `name-unread`.
- UX check: the state `instance-profile-models` (or the existing Models-table state, found by its
  `instance-profile-models-title` marker) expects the three heads in order and, on the row
  `Qwen3-27B_cp01`, the Model cell link `Qwen3-27B` with the model page `href`; a new
  `instance-profile-models-fold` probe at the viewports 639, 640 and 480 sets `page.setViewportSize` and
  reads the computed `display` of the Model and Placement `th` and `td` and of `.model-inline` and
  `.placement-inline` (hidden/shown as 90.12), the table's `scrollWidth <= clientWidth` of its box, and that
  no cell is broken inside a word except where its text has no break point; and one at 641 px for
  `scrollWidth`. Existing states keep 1280 and 320, light and dark, three engines, axe clean, no sideways
  scroll, 200 % text; the Models table gets the `scrollWidth` vs `clientWidth` probe at 320 px as 88.30
  asks. Run the matrix once, at the end of 90b.

**90.17 Out of scope.** Renaming keys; the model profile list's own table; the ordering of rows; a
Model column filter or sort; a link from the Configuration cell to anything but its entry page; the
instance page (90a); any bff or manager change; the codebase's, `ARCHITECTURE.md`'s and the docs' word
"Shadow" (the `docs` agent updates `crates/bff/README.md` line ~1802 for the UI word if the coordinator
wants it).

**90.18 `fe/DESIGN.md`.** Changed in the same step by the designer: section 2.1's rows for the instance
page and the instance profile page, and a line in section 7 (Wording) fixing the UI word.

## Slice 90c: the Server profile switch of the instance profile page (user, 2026-12-16)

Right after 90b, same file (`fe/src/InstanceProfilePage.tsx`, the section at ~884 to 990, `h2`
`instance-profile-server-title`). Today: the name `p` as a link to the server profile (`serverProfileHref`)
or `instance-server-none` "None"; a `.field` "Switch to" (`instance-profile-server-switch-label`) with a
select of every OTHER server profile (first option `instance-profile-server-choose`) and the button
"Use this server profile" (`instance-profile-server-switch`, `aria-disabled` until a choice); the hint;
`NamesFailed`; the status, `NotConvergedRows`, the alert, Sign in, `RestartOffer`. Wire, unchanged:
`PUT /api/profiles/instance/<id>/server` `{server}`. The stub already records the new server in `row["server"]`
(`fe/ux/stub.py` ~2610), so no stub change is needed.

**90.19 Structure and cases.** The same design as 90.1 to 90.3, with the server profile for the profile:
- The name `p` goes; one `.field` whose label is `instance-profile-server-switch-label` (value change,
  90.20), the select and the button in the one `.field-control` row, then the hint (`aria-describedby` of
  the select, with the error id when there is one, as today), then, when a server profile is shown, the
  link `instance-profile-server-open` to `serverProfileHref(runs)`, then `NamesFailed`, the status, the
  not-converged rows, the alert, Sign in and the restart offer, as today.
- The select lists **every** named server profile of the pool in the pool's order, the one in use included
  in its place; an option's value is the id, its text the name (`names.nameOf('server', id)`, never an id;
  a profile with no name is not offered). The selected option is the user's choice, else the profile in use.
- (a) the profile uses a named server profile in the pool: no `instance-profile-server-choose` option, its
  option selected. (b) `runs` is empty (`instance-server-none` today) or names one the pool lacks: the first
  option is `instance-profile-server-choose`, selected, the button off, no Open link, and `instance-server-none`
  "None" is no longer drawn (the select's choose option says it). (c) the name of the one in use is unread:
  its option reads `name-unread` and is selected; `NamesFailed` stays. (d) the pool failed to read, or no
  OTHER server profile has a name to offer: no select, no button; the one in use shown as today as a link
  (or `instance-server-none`), `instance-profile-server-open` not drawn. (e) the pool is still being read:
  nothing under the `h2`, as today.
- Enable rule as 90.3: the button is `aria-disabled="true"` while the select shows the one in use or a
  write is in flight; a choice alone sends nothing; the select is `aria-disabled` while sending. After a 2xx
  (as 90.5) the select shows the server profile just written, the button is off, the focus stays on the
  button; after a refusal the select keeps the choice, the button stays on, the alert is under the
  controls. The request, the refusals (`no-server-profile-named` 422 with `field` server, the device and
  port checks as `refusalText` maps them today), 401 `session-ended-retry` with Sign in, 403
  `session-revoked`, `instance-profile-server-switched`, the not-converged rows and the restart offer do not
  change. Tab order: the select, the button, the link, then Sign in when it shows. 320 px: the row wraps as
  today; no sideways scroll at 320 px and at 200 % text (1.4.10, 1.4.4); controls keep their 40 px boxes
  (2.5.8). (1.3.1, 4.1.2, 4.1.3: the WCAG URLs of 90.1, 90.3, 90.4, 90.7.)

**90.20 Words (strings).**

| Key | English | Change |
| --- | --- | --- |
| `instance-profile-server-switch-label` | Server profile in use | value (was "Switch to"; the `h2` says "Server profile", so the label names the choice, parallel to "Profile in use" on the instance page) |
| `instance-profile-server-switch` | Switch server profile | value (was "Use this server profile") |
| `instance-profile-server-open` | Open this server profile | new (the link of 90.19) |
| `instance-profile-server-switch-hint`, `-choose`, `-switching`, `-switched` | unchanged | |
| `instance-server-none` | unchanged | still used by case (d) when the profile has no server profile |

A screen reader says "Server profile in use, combo box, fast", the hint as its description, "Switch server
profile, button, dimmed" while off, "Open this server profile, link". If a reviewer finds the label too
long at 320 px it wraps; it is not shortened. No key is retired.

**90.21 Tests, stub and UX check.**
- Tests to change (they read the name link and the "others" list the old way and press the button by its
  old name): `InstanceProfiles2.test.tsx` (26.6 at ~362 to 543: the select lists every server profile, the
  current included, the options list at ~459 loses nothing but gains the current one in case (a); the
  button name is `en('instance-profile-server-switch')`, already read through `en()`; the list of keys at
  ~190), `InstanceProfiles1.test.tsx` (~817), `NamesPagesV2b2.test.tsx` (~319 to 356: the unread current
  is the selected option's text), `NotConverged30Instance.test.tsx` (~194 to 214), `NamesPagesV2dRest.test.tsx`
  (~377). New cases: 90.19 (every option, order, selected; (a) to (e); off until a different choice, off
  again when put back, a choice sends nothing; the select after a 2xx and after a refusal; the Open link
  present in (a) and (c), absent in (b) and (d)).
- Stub: none (it records `server`). UX check (`fe/ux/check.js` ~1215, the state `instance-profile-page`
  with `#/profiles/instance/coder`): keeps `count: 1` for `main section select`; adds the selected option's
  text of that select is the server profile in use, the button `aria-disabled="true"`, a link
  `instance-profile-server-open` to its page, no `p` above the field that holds only a link. New state
  `instance-profile-server-switch-done`: a `script` step sets the select to another server profile
  (prototype value setter and a bubbling `change`), the button is enabled, press it, wait the status text of
  `instance-profile-server-switched` before `{0}` (`S[key]?.replace(...)`), the select still showing the new
  one, the button off. 1280 and 320 px, light and dark, three engines, axe clean, no sideways scroll, a
  `scrollWidth` vs `clientWidth` probe on the section at 320 px. Run the matrix once, at the end of 90c.
- Out of scope: any bff or manager change; the models table (90b); the profile rename and delete.

## Slice 90f: the list is always drawn (user, 2026-12-16)

User ruling, 2026-12-16: on this node there is one server profile, so the instance profile page showed the
name as a link and no select (90.19 case (d)); the user did not find the control and chose "Show the list
always". Extended the same day: "it holds for every list in the profile pages". The coordinator's call: the
instance page's "Profile in use" follows (one layout on both pages). The designer's reason: a control that
appears only when the pool grows teaches nothing about the product and hides where the switch will be; a
select with its one value selected and a dimmed button says "this is the choice, and it is the only one"
with no sentence (1.3.1 Info and Relationships:
https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships; 3.2.4 Consistent Identification:
https://www.w3.org/WAI/WCAG22/Understanding/consistent-identification).

**90.22 The rule.** A list that **switches a value the page already has** (a select with a current value, a
button that writes it) is drawn whenever its pool was read, whatever the pool holds: the select with the
current value selected, its action button `aria-disabled="true"` (never native `disabled`, 90.3), the link
that sat under it. Not drawn when the pool read failed, is still being read (case (e): nothing, no flash),
or holds no named profile at all and nothing is in use. A pool of one is therefore the same layout as a pool
of ten. The select itself stays enabled (it opens, shows the one option, closes); only a write in flight
makes it `aria-disabled`, as 90.3 says.

**90.23 Instance page (`fe/src/InstanceProfileSection.tsx`, `showSwitch` ~204, the name `p` at ~275).**
- `showSwitch` becomes: the pool was read (`'ids' in pool`) and the select would hold at least one option
  (a named profile, or the running one listed, its name unread included). Today it is `others.length > 0`.
- Cases that change: **(d) no other named profile**: the select shows the running profile selected (its name
  or `name-unread`), the button off, the hint, the link `instance-profile-open`; the name `p` link is not
  drawn. Also: the pool holds only unnamed others, or only the running one, or one named profile while the
  instance runs none (then the select holds that one with the choose option selected: case (b)).
- Cases kept: **(d) pool read failed**: as today (the running profile as its name link, no select, no button,
  no Open link). **(e)** pool pending: nothing. **(b)** and **(c)** unchanged. The stand-in rules of 90.2 and
  28 V2b (a profile with no name is not offered; the current one shows `name-unread`) are unchanged.
- The names-failed line for unnamed others (`unnamedOthers`, ~206) keeps its words and its condition ("no
  OTHER named profile is left to offer"), computed from `others.length === 0`, no longer from the select's
  absence; it still sits after the field.

**90.24 Instance profile page (`fe/src/InstanceProfilePage.tsx`, `showSelect` ~840, the name `p` ~929, the
select branch ~954).**
- `showSelect` becomes: the pool was read (`rows !== null`) and the select would hold at least one option.
  Today it is `rows !== null && others.length > 0`.
- Changed: **(d) no other named server profile** (one profile, or the others unnamed): the select shows the
  one in use selected, the button off, the hint, `instance-profile-server-open`; no name `p`. Also the
  pool of exactly the one in use when `runs` names a server profile the pool has.
- Kept: **(d) pool read failed** (the section's `failed` line, the in-use name link or `instance-server-none`
  as today); **(e)** pending (`awaiting`): nothing; **(b)** `runs` empty or not in the pool with one profile in
  the pool: the select holds that one with `instance-profile-server-choose` selected, the button off
  (unchanged: it was drawn already). `runs` empty and an empty pool: nothing is drawn but the failed or
  none line as today (`instance-server-none`), because the select would hold only a choose option.
- `unnamedLeft`/names-failed: as 90.23.

**90.25 Inventory of every list on the profile pages** (grep `<select` in `fe/src`, 2026-12-16).

| Where (file, component) | Today | 90f |
| --- | --- | --- |
| `InstanceProfileSection.tsx` Profile in use (instance page) | hidden with no other named profile, replaced by a name link | **changes**, 90.23 |
| `InstanceProfilePage.tsx` Server profile in use (~962) | hidden with no other named server profile, replaced by a name link | **changes**, 90.24 |
| `InstanceProfilePage.tsx` Add a model profile (~1870) | drawn with one option (the choose option plus it); with none the sentence `instance-profile-models-add-none` and a link | **no change**: it picks a thing to add, there is no current value, and with zero options there is nothing to select |
| `InstanceProfileModelEntry.tsx` Copy from (~767, in the copy panel) | the panel is offered only when another entry exists (`others.length > 0`, ~2056) | **no change**: the source must differ from this entry (copying onto itself is meaningless), so with no other entry the list would hold zero options |
| `Instances.tsx` Instance profile of the new-instance form (~1492) | drawn with one or more options; none: the sentence `instance-profiles-failed` or the pool's failure | **no change**: a first choice, no current value; one option is already drawn |
| `InstanceProfiles.tsx` Server profile of the new-instance-profile form (~1032) | drawn with one or more; none: `instance-profile-no-server` with the link | **no change**, same reason |
| `NewModelProfile.tsx` and `StartFrom.tsx` Copy from (new model profile, new instance profile, new configuration) | the Copy radio and its select are not drawn when no profile exists to copy (`rows.length > 0`, `showCopy`) | **no change**: a source other than none; zero options. With one it is drawn already |
| `Field.tsx` enum fields (model and server profile pages) | always drawn | no change |
| `TensorPlacement.tsx`, `HfSearch.tsx` | always drawn | no change |

**90.26 Where the rule does not apply, and why.** A list whose only purpose is to pick something **other
than** the current value (the copy sources) or to make a **first** choice (the add and create forms) and
that has **zero** options to offer is not drawn: the sentence that says why, with its way out, stays
(`instance-profile-models-add-none`, `instance-profile-no-server`, `instance-profiles-failed`). A
disabled select with no option says nothing a sentence does not say better, and "choose" over an empty
list is a dead end (1.3.1 and 3.3.2 Labels or Instructions:
https://www.w3.org/WAI/WCAG22/Understanding/labels-or-instructions). With **one** option these lists are
already drawn; nothing changes. The two switchers (90.23, 90.24) are the only lists that carry a current
value and a write.

**90.27 Words (strings).** No key is added, changed or retired: `instance-profile-switch-label`,
`-switch`, `-open`, `-hint` and the `instance-profile-server-*` keys are used as they are. The name `p`
and its link are gone in the cases of 90.23 and 90.24 (the Open link carries the destination).
**Hint on why the button is off with one profile: none.** The button is off in every pool whenever the
select shows the current value (90.3), so a line for one case would make the layouts differ, against the
user's ruling ("the same layout whatever the pool holds"); the select with one option already says there is
nothing else, and "Switch profile, button, dimmed" is what a screen reader says in every off state. If the
user finds it unclear after use, the proposal is one muted line `instance-profile-switch-only` "This is the
only instance profile." (and `instance-profile-server-switch-only` "This is the only server profile."),
shown only with one option, `aria-describedby` of the button; not part of 90f.

**90.28 Tests to amend (red first, then green).** Each pins the old (d); change to the new behaviour (the
select with its one option selected, the button `aria-disabled`, the Open link drawn, no name link) and keep
every pin of the failed and pending cases.
- `InstanceProfileSwitch90a.test.tsx`: `90.2 (d): with no other profile named...` (~333) rewritten as the new
  (d): select with one option, selected; button off, press sends nothing; Open link present; add a pool of
  exactly one profile and a pool with the running one plus unnamed others (names-failed stays after the
  field). The `pool failed` test (~322) stays.
- `InstanceProfiles5.test.tsx`: `26.13: the field shows only when another instance profile exists` (~455)
  becomes "the field shows with a pool of the one it runs".
- `InstanceProfileServerSwitch90c.test.tsx`: `90.19 (d): when no other server profile has a name` (~243)
  and `90.19 (d, the section line)` (~416: names-failed after the field, not after a name link). The pool
  failed test (~220) and (e) (~262) stay.
- `InstanceProfiles2.test.tsx`: `26.6, 17d2.3` (~485 to 512) becomes the pool-of-one select case.
- `NamesPagesV2dRest.test.tsx` (~377 to 425): the `90.19 (d)` block now expects the select, one option
  (the one in use), the Open link drawn, one Read again and one status line unchanged.
- Grep to find the rest, in `NamesPagesV2b2.test.tsx`, `InstanceProfileSection35.test.tsx`,
  `NotConverged30Instance.test.tsx`, `Boot.test.tsx`, `DownloadRefusal44b.test.tsx`: any fixture with a pool
  of one (`instanceProfiles: [POOL[0]]`, `serverProfiles: [SERVERS[0]]`, names null on the others) that asserts
  `queryByRole('combobox')` null or a name link in the section. New: 90.22 (one test per page: a pool of
  one draws the select, `selectedOptions` length one, the button `aria-disabled`, a press sends nothing, and
  the layout (label, select, button in one `.field-control`, hint, link) is the same as with three), and 90.22
  (the failed pool still draws the name link only).
- `InstanceProfileSwitch90aUx.test.ts` and `InstanceProfileServerSwitch90cUx.test.ts` (they pin the
  states' expects): add the new states below.
- The add and copy lists (90.25 "no change") get no new test; their existing pins must stay green.

**90.29 UX states, stub, `fe/DESIGN.md`.**
- Stub (`fe/ux/stub.py`, not touched by this brief: another tester is editing it for brief 91, so the 90f
  tester adds this after): a knob that makes `GET /api/profiles/instance` and `GET /api/profiles/server`
  answer one row each (the stub's `default` and the one the opened page uses), e.g. `/__set?pool=one`.
- UX check (`fe/ux/check.js`): two new states, `instance-profile-switch-one` (`session=admin`,
  `#/instances/default`, pool one: the select labelled `instance-profile-switch-label` has one option, the
  button `aria-disabled="true"`, the `instance-profile-open` link, no `section > p:has(> a)`) and
  `instance-profile-server-one` (`#/profiles/instance/coder`, the same with the server profile). Both at 1280
  and 320 px, light and dark, three engines, axe clean, no sideways scroll, a `scrollWidth` vs
  `clientWidth` probe on the section at 320 px, and a probe that the select's and the button's boxes equal
  those of the states with several profiles (same 40 px, same wrap). Existing states keep their expects.
  Run the full matrix once, at the end of 90f.
- Out of scope: any bff or manager change; the add and copy lists; the hint of 90.27's proposal.
- `fe/DESIGN.md`: rows 72 and 73 of section 2.1 say the select is drawn with one profile too (edited with
  this brief).

## Proposals for later (the designer's review of the instance page; not in 90a or 90b)

Ranked by what helps the user, from `instance-1280-light.png` and `instance-320-light.png`. What is already
good and to be kept: the gap above each section is the same 40 px (measured), the header's one-row actions,
the 40 px controls, nothing scrolls sideways at 320 px.

**90.30 (recommend later) Show what a switch brings.** The user picks a profile by a name only. The
pool read already returns `server`, `models` and `shadowCount` per row (brief 89.1) and
`readInstanceProfileIds` throws them away. One muted line under the hint, for the chosen profile: "Server
profile {0}, {1} configurations." (the server profile linked to its page), updating with the select. A
relation shown where the choice is made (principle 9) and a check before the press. Needs
`readInstanceProfileIds` to keep the rows (used by two other pages) and the three-engine pass.

**90.31 (recommend later) Order of the settings.** Today: header, Start at boot, Instance tags, Instance
profile, Address. What the instance runs and where it listens are the consequential settings; tags are
labels. Proposed: Start at boot (it sits with Start/Stop), Instance profile, Address, Instance tags last.
It is a pure reorder with no design risk but it rewrites the tab-order assertions of `InstancePage`,
`Boot`, `Instance*` tests; ship it alone.

**90.32 (later, small) "Show log" is alone on its line**, 40 px under the run buttons, at both widths.
It belongs with the state line ("State: Running" and "Show log" on one row, the link at the end), which
removes one row of the header and the orphaned link. CSS and one reorder in `InstancePage.tsx`.

**90.33 (later, small) "Save address" sits in the label column** (x 288), the one action in the page
that is not under its controls (x 552): the Switch button, the tag add and the checkbox are all in the
controls column. Move the button under the Port row in the controls column. CSS only.

Order: 90a, then 90b (where the user sees the new word), then 90c, then 90f; the proposals above when the page is
next opened for work.
