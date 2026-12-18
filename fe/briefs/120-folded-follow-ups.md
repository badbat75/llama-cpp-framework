# Brief 120: the web UI follow-ups folded from PLAN.md (13c, step 31, step 33)

The user asked to close every open plan item except steps 38 and 39 (2026-12-18). This brief takes the open web UI
advice left in PLAN.md 13c, step 31 and step 33's "Later" lines, keeps what still helps a user, and drops the rest
with the reason. Criteria are `FU120.N` (no test in `fe/src` or `fe/ux` uses that prefix). Everything was measured
on the built page with the UX stub, in Chromium, at 1280 and 320 px (scripts and screenshots in
`build/ux-review/120/`: `measure.js`, `split.js`, `confirm.js`, `table.js`, `shots.js`).

## Slices, and which ship together

| Slice | Criteria | Files the coder touches | Ships with |
|---|---|---|---|
| **120a** Small layout | FU120.1 Devices checkbox centred; FU120.2 radios at 1.5rem; FU120.6 Show log on the state line; FU120.7 Save address under its controls; FU120.8 the configuration page with names unread | `fe/src/index.css`, `fe/src/InstancePage.tsx`, `fe/src/InstanceAddress.tsx`, `fe/src/InstanceProfileModelEntry.tsx`, `fe/src/strings/en_US.json` | one coder pass: separate files, one UX run |
| **120b** Strata pages | FU120.3 layer split value and track; FU120.4 one-build Backend as text; FU120.5 Dismiss hidden while the copy confirm is open | `fe/src/StrataPlacement.tsx`, `fe/src/StrataServerForm.tsx`, `fe/src/DownloadPanel.tsx` (and `PrepareDone`), `fe/src/index.css`, `fe/ux/stub.py` | one coder pass; independent of 120a, can run in parallel |
| **120c** What a switch brings | FU120.9 | `fe/src/Instances.tsx` (`readInstanceProfileIds`), `fe/src/InstanceProfileSection.tsx`, strings | alone, last: it changes a read three pages share |

## Dropped, with the reason

- **Step 33 / 90.31, reordering the instance page's settings** (Start at boot, Instance profile, Address, tags
  last). Since 90.31 was written, the page has its own `h2` sections, "Instance profile" and "Address", under the
  header block (screenshot `instance-1280.png`). Tags now read as part of the header facts, and the consequential
  settings each have a heading. The reorder would rewrite the tab-order tests of four suites for little gain.
- **Brief 89 advice at 320 px** (the server and count on one line above about 360 px; "No instance" kept on one
  line). R5 of the UX check (the table no wider than its box) forbids `white-space: nowrap` in that table at 320 px,
  as brief 89.4 measured. The 360 to 479 px band is not a width the UX check renders, so the change could not be
  verified. One line saved per row does not pay for that.
- **90b advice: a fixed Model column width at 700 to 1024 px.** The only name that runs to 4 or 5 lines is the
  stub's 64-character probe name (`table-1024.png`). Real names ("Qwen3-27B", "Swift-Flash-Next-Draft") take one
  or two lines. A fixed width cannot hold 64 characters in two lines at 1024 px with the menu, and the UX check
  does not render 700 to 1024 either.
- **90b advice: the Placement line's last two parts kept together at 320 px.** Today "CUDA0, ROCm0 ·" ends a line
  and "1 more" starts the next (`table-320.png`). The trailing "·" says the line continues, so it reads correctly.
  A `nowrap` span risks the R5 overflow again for a small gain.
- **90b advice: the repeated name** (a configuration named like its model). At 320 px the repeat is labelled
  ("Model: Qwen3-27B"), and at 1280 px it is a column of its own. It does not read as an error.

---

## 120a: Small layout

**FU120.1 Devices rows: the checkbox centred on its first line.** Server profile > Resources > GPUs, under "Only
these GPUs" (`.check-list.devices-rows`). Today each checkbox's centre sits 1 px above the centre of its text's
first line in Chromium (measured, `measure.js`; PLAN.md records 1 to 2.3 px across browsers). The model entry's GPU
rows (`.check-list.gpu-rows`) are already centred to within 0.2 px, by `margin-top: calc((1lh - 1.5rem) / 2)` on
the box with `align-items: flex-start`. The Devices rows take the same rule.
- Pinned: in the UX state `server-profile-devices`, every checkbox of `.devices-rows` has its centre within 1 px of
  the centre of its label's first line box, at 1280 and 320 px, 100 % and 200 % text, in the three browsers (new
  probe `choice-centred`).
- No visible text changes. ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships) is unaffected; this is
  alignment only.)

**FU120.2 Radios at 1.5rem, like the checkboxes.** Since brief 108 the drawn checkbox is 24 px (`1.5rem`); every
radio is still 20 px (`1.25rem`: `.field-control label > input[type='radio']` and `.dialog-wide fieldset label >
input[type='radio']`, measured 20 px in `measure.js`). One target size for every choice control.
- Both rules become `width: 1.5rem; height: 1.5rem; margin-top: calc((var(--lh) * var(--fs-body) - 1.5rem) / 2)`,
  so the radio stays centred on its first line. The `.strata-prepare fieldset input[type='radio']` rule keeps only
  its margin and takes the size from the general rule: add a `width`/`height` of `1.5rem` there too if it does not
  match one of the two rules.
- Side effect, wanted: the bind and Bootstrap interface address lines (`.devices-rows > li > p`) are indented by
  `1.5rem + --space-2`, which already assumes a 24 px control. With 20 px radios they sat 4 px right of the radio's
  text ("lo" over "loopback, the default"). They now line up.
- Pinned:
  - (1) `fe/src/HearthTokens.test.ts` **H1a.12** is amended by name: the radio rules carry `width` and `height`
    of `1.5rem`.
  - (2) Probe `choice-centred` also checks every radio in `.field-control` and `.dialog-wide`: 24 px within
    0.5 px, its centre within 1 px of its first line. It runs on the states `server-profile-devices`,
    `instance-page` (the Address radios) and `model-profiles-new` (the source `.radio-list`).
  - (3) No `target-size` finding anywhere in the full check
    ([2.5.8 Target Size (Minimum)](https://www.w3.org/TR/WCAG22/#target-size-minimum)).

**FU120.6 "Show log" on the state line** (was 90.32). The instance page's header has "● State: Running" on one line,
the run buttons on the next, then "Show log" alone 40 px under them (`instance-1280.png`). The link belongs with the
state it explains.
- The `a.instance-show-log` (icon and text unchanged) moves into the state line's row, after "State: Running",
  `--space-4` from it. When the row is too narrow, it wraps to the next line at the row's start, never overlapping.
- The failure reason (`p.instance-failure`, brief 67 SF.2) stays right under that row. The run group follows. The
  review's D6 (Show log never between Remove and its reason) still holds, because the link is now above the run
  group.
- The state `p` keeps its own text and classes (`.instance-state`, `.muted` while stale); the link is a sibling in
  a wrapping row, not inside the `p`, so the state's words stay one paragraph for a screen reader.
- **Focus order** ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
  [1.3.2](https://www.w3.org/TR/WCAG22/#meaningful-sequence)): Edit name, the address link, Copy, **Show log**, Start, Stop,
  Restart, Remove, then the rest as today. The tests that pin the header's tab order change accordingly.
- Pinned:
  - (1) In `instance-page` at 1280 px, the link's top is within 4 px of the state `p`'s top, and its left is right
    of the state text's right edge.
  - (2) At 320 px it is on the same row or directly under the state, never under the run buttons.
  - (3) A unit test: in DOM order the link comes after `.instance-state` and before the Start button.

**FU120.7 "Save address" under its controls** (was 90.33). At 1280 px the button sits at x 288, in the label column.
It is the only action on the page that does not sit under its controls (at x 552): Switch profile, the tag `+`
and the checkboxes all do (`instance-1280.png`).
- From 45em up, the button's left edge is the field controls column's left edge (the same as Port's "Dynamic"
  box), under Port, `--space-2` below the field. Below 45em nothing changes (one column).
- The simplest way that follows the grid when the column width changes: put the button in a `.field` row of its
  own whose label cell is empty and `aria-hidden`, the button in `.field-control`. A fixed margin is fragile,
  because the label column is `min(15.5rem, 45%)`.
- Pinned: in `instance-page`, at 1280 px the button's left is within 1 px of the Port checkbox's left; at 320 px
  within 1 px of the section's content left. Focus order unchanged.

**FU120.8 A UX state for a configuration page with the names unread** (step 31). Today only
`profiles-names-failed` (the server profiles list) covers the names store failing. On a configuration page
(`#/profiles/instance/default/models/Qwen3-27B`, stub `names=failed`) the page shows the names notice and Read
again correctly, then "A configuration of Name not read in the instance profile Name not read, on the server
profile Name not read." (`cfg-names-failed-1280-top.png`). One thing is wrong: the `h1` reads **"Model profile"**
(`model-profile-heading`) on a page whose subject is a configuration, and whose summary line says
"configuration".
- Its fallback `h1` (the two branches at `InstanceProfileModelEntry.tsx` ~565 and ~573 that give
  `model-profile-heading`) becomes a new key, **`instance-profile-entry-heading`: "Configuration"**. A
  configuration whose own name the entry route gives (`doc.name`, a named Shadow) still shows that name.
  Rationale: the page title says what the page is
  ([2.4.6 Headings and Labels](https://www.w3.org/TR/WCAG22/#headings-and-labels)), and the model profile page
  keeps "Model profile" for itself.
- Tests that pin `model-profile-heading` on an **entry** page (grep it in `NamesPagesV2b*.test.tsx`,
  `InstanceProfiles3.test.tsx`) switch to the new key. The model profile page's own tests are unchanged.
- New UX state **`configuration-names-failed`**: `set: 'session=admin&names=failed'`,
  `hash: '#/profiles/instance/default/models/Qwen3-27B'`. Expect:
  - `main h1` with text "Configuration";
  - the names notice (`[role="status"]` with the text "Some names could not be read", as `profiles-names-failed`
    expects; key `names-failed`) and its Read again;
  - `#instance-profile-entry-summary` containing `S['name-unread']`.

  It runs at both widths and themes, with axe.

Strings (120a):

| Key | English |
|---|---|
| `instance-profile-entry-heading` (new) | Configuration |

---

## 120b: Strata pages

**FU120.3 The layer split: its value given weight, the track on its own line** (brief 109 advice). On a Strata
configuration with two cards, the Layer split row reads "First layer on card 0 26 2 ━━●━━ 47" on one line at
1280 px (`f-layer-set-1280.png`). The value 26 runs into the card number and into the slider's minimum, so "card 0
26 2" can read as one phrase. Ticking Default changes the value to "Strata chooses when it starts". That longer text
pushes the track to the next line, so the slider jumps from x 779 (335 px wide) to x 596 (518 px wide): the control
the user just looked at moves (`split.js`).
- **The value** (the `span` after the label in `.range-block`, `StrataPlacement.tsx` ~477) takes a class
  `range-value`, drawn at `font-weight: 600` with `--space-2` before it. It is the setting's value, the same weight
  whether a number or "Strata chooses when it starts". No string changes and no colon: the label's text is the
  slider's accessible name, pinned by the 109 tests, and stays as it is.
- **The track** (`.range-block > .range-track`, min, slider, max) always takes a line of its own under the label
  and value (`flex-basis: 100%`), at every width and in both box states. Ticking or unticking the box moves
  neither the track nor its ends.
- The Expert cache row (number field, then the track) is not a `.range-block` with this label and value shape. It
  did not move in the measurement and is unchanged.
- Pinned:
  - (1) New probe `split-track-steady` on `strata-gpu-split-109`, before and after clicking the Default box,
    measured relative to the fieldset (the click scrolls the page):
    - the track's x and width stay within 1 px, at 1280 and 320 px;
    - its y stays within 1 px at 1280 px;
    - at 320 px the track keeps its distance under the value, within 1 px, and the value may wrap.

    The track's top is below the value's bottom, and the value's computed `font-weight` is 600 or more.

    *Amended in review (2026-12-18).* The first text asked for y within 1 px at 320 px too. That cannot hold
    there: in 190 px of content the bold value "Strata chooses when it starts" always wraps to a second line,
    so the track drops one line (26.4 px, measured in all three browsers). The defect this criterion targets
    is the sideways jump, the track's x and width changing (x 779 to 596 at 1280 px before the fix), and that
    is gone at both widths.
  - (2) The existing 109 unit tests stay green unchanged. ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships):
    the value stays programmatically after its label;
    [1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow): no sideways scroll at 320 px.)

**FU120.4 A Strata Backend with one build is plain text, not a one-option select** (108a advice). Strata server
profile, Backend: with one build installed (the stub's `backends: ["hip"]`, the usual node) the field is a select
whose only option is "AMD (HIP)" (`strata-server-1280.png`). A select with one choice looks like a choice that
cannot be made.
- When `doc.backends` has exactly one build **and** the draft's Backend is empty or that build, the control is the
  build's name as text (`backendName(build)`, the existing keys `strata-backend-hip` / `strata-backend-cuda`), in a
  `p` with the control's id, in the control column. Label, About and hint are unchanged. The draft is unchanged:
  nothing is sent for Backend that was not sent before.
- With two or more builds, or when the file names a build that is not installed (the save is then refused with
  `api-strata-backend-not-installed`, "The Strata build {0} is not installed on this node."), the select stays as
  today, so the user can fix it.
- Precedent: Allowed host names already shows its default as text in the same column.
- Screen reader: the GroupField's label names the group; the text is read after it ("Backend, AMD (HIP)"). There is
  no control to focus, so the field leaves the tab order. That is right, because there is nothing to change
  ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)).
- **Stub:** a new switch `strbuilds=two` makes `strata_doc()` answer `backends: ["hip", "cuda"]` (default `one`).
  This also gives the two-build state PLAN.md 13c lists as missing.
- Pinned:
  - (1) Unit tests: with one build there is no `combobox` in the Backend group and the text "AMD (HIP)" is there;
    with two builds the select has "Choose" plus two options; with one build and Backend "cuda" in the file the
    select stays (the save's refusal, `api-strata-backend-not-installed`, marks it).
  - (2) UX: `server-profile-strata` expects no `select` in the Backend field and the text `S['strata-backend-hip']`.
    A new state **`server-profile-strata-two-builds`** (`set: 'session=admin&engines=two&strbuilds=two'`, same
    hash) expects the select with 3 options.

**FU120.5 Dismiss hidden while the copy question's confirm is open** (107b advice; the choice is mine, see below).
On a Strata done row that offers to delete the llama.cpp copy, pressing "Delete the llama.cpp copy" opens the
confirm: the question, "This cannot be undone.", then Delete and Cancel at the right. Dismiss stays under them at
the row's left (`confirm-1280.png`, `confirm-320.png`), 56 px under Delete. The confirm is the one moment a stray
click matters most, and Dismiss is the third button in a cluster of three.
- **Chosen: hide it.** While the confirm is open, Dismiss is not rendered. Cancel, or a finished delete, brings it
  back in its place.
- **Not chosen: an x in the panel's heading row.** That would be a new control shape (an icon-only close)
  used nowhere else in the UI, for a row that is shown once per prepare. Dismissing a panel in the middle of a
  question is not something the user needs. Answering or cancelling the question comes first.
- Focus: unchanged. The confirm takes the focus as today; Cancel returns it to the offer's button. Dismiss is never
  focused while hidden, so nothing is lost.
- Pinned:
  - (1) Unit test: after clicking the offer's delete button, there is no button named `download-dismiss` in the
    panel; after Cancel it is back, and it is still the panel's last control (107.9).
  - (2) UX: the state `prepare-copy-confirm` gains `{ gone: 'main section.download-panel
    button:text-is("Dismiss")' }` after its open step.

Strings (120b): none new.

---

## 120c: What a switch brings (was 90.30)

**FU120.9** On the instance page, the Profile in use field offers other instance profiles by name only. The pool
read (`GET /api/profiles/instance`) already answers each row's `server` and `shadowCount` (bff README; brief 89.1).
`readInstanceProfileIds` drops them.
- Under the field's hint, one muted line for the profile **currently chosen in the select**, updated as the
  selection changes:
  - "Server profile {0}, {1}." `{0}` is the server profile's name as a link to its page (the names store,
    `nameOf('server', id)`, else `name-unread`); `{1}` is the existing count keys
    `instance-profiles-configurations-count` / `-one`.
  - With a count of 0: "Server profile {0}, no configurations."
- Shown only while the select is shown (there is another named profile); when the read has no row for the chosen
  id, the line is absent.
- Not a live region: it follows the user's own selection, and the select's change is already read. It is
  connected to the select by `aria-describedby` with the hint, so a screen reader reads it with the select
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)).
- `readInstanceProfileIds` keeps `servers: Record<id, string>` and `counts: Record<id, number>` beside `names` and
  `engines`. Its other callers (the New instance form, the instance profile page) ignore them. Their tests must
  stay green unchanged.
- Pinned:
  - (1) Unit tests: the line for the running profile; it changes when the select changes; the link's `href` is
    the server profile's page; the 1 and 0 forms.
  - (2) UX: the state `instance-page` expects the line's text for `default` ("Server profile default, 2
    configurations.") at both widths.

Strings (120c):

| Key | English |
|---|---|
| `instance-profile-switch-brings` (new) | Server profile {0}, {1}. |
| `instance-profile-switch-brings-none` (new) | Server profile {0}, no configurations. |

---

## Out of scope

- Steps 38 and 39 (on hold), and every item named under "Dropped".
- The instance profile page's own Server profile select (the same idea as FU120.9 could show the server profile's
  device count there; nobody asked).
- Any change to the names store or to the bff.

## UX check summary (new or changed)

| State | Change |
|---|---|
| `server-profile-devices`, `instance-page`, `model-profiles-new` | probe `choice-centred` (FU120.1, FU120.2) |
| `instance-page` | Show log row (FU120.6), Save address column (FU120.7), switch line (FU120.9, slice 120c) |
| `configuration-names-failed` (new) | FU120.8 |
| `strata-gpu-split-109` | probe `split-track-steady` (FU120.3) |
| `server-profile-strata` | no select in Backend (FU120.4) |
| `server-profile-strata-two-builds` (new, stub `strbuilds=two`) | the select (FU120.4) |
| `prepare-copy-confirm` | Dismiss gone while the confirm is open (FU120.5) |

After each slice the designer runs the full UX check and reviews screenshots at 1280 and 320 px.
