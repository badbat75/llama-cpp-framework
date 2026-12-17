# Brief 107: the Strata web polish (PLAN.md step 13c, the advice bullets of 106a, 106b, 106c and 105; user 2026-12-17: close every open 13c item)

Criteria **107.n**; test names cite them. No em-dashes. Edit no code here. Three web sub-slices, each red then green on
its own, in this order (each under 12 criteria, the tester's size), and one bff item that only 107.13 waits for (it falls back):

- **107a** (107.1 to 107.6): the prepare card has one left edge and its writes sentence reads as prose.
- **107b** (107.7 to 107.15): the done row and the copy delete question: "cannot be undone" in strong on its own line, a
  Dismiss control, the configuration's name.
- **107c** (107.17 to 107.19): the Strata note under the Engine radio.
- **107B (bff, 107.16)**: the job row carries the configuration's name. Not a web criterion; section 5.

Reads first: `106-strata-web-follow-ups.md` (106.1, 106.5, 106.11, 106.16, 106.17, 106.21), `99-strata-prepare.md` (99.7,
99.19), `99b-strata-delete-copy.md` (99b.6), `98-strata-web-ui.md` (98.5). Section 5 says what is in and what is dropped.

## 1. 107a: the card (advice 106a)

Why: inside `.strata-prepare` the two switches and the name field are `.field` blocks, which at 720 px and wider are a
two-column grid (label column, control column): the switches sit in the label column's x or the control's, while the
sentences, the Found list and the buttons start at the card's edge. The card has two left edges. The writes sentence
today reads "Strata writes trunk view, draft view." (the stub's words); the real `what` words are Strata's own noun
phrases, e.g. "model view for the engine" (`crates/core/src/strata_prepare_tests.rs`, `crates/manager/src/tests/s8d2_strata_scan.rs`;
the bff passes `p.what` through, `crates/bff/src/strata_prepare.rs` 229): a bare comma list of such phrases is hard to
read, and the sentence has no verb object ("writes model view for the engine, draft view").

- **107.1 One left edge.** Every direct child of `.strata-prepare` starts at the card's content-box left edge at every
  width: the build radios, the two switches, the writes sentence, the name field (its label above its input), the adds-to
  line and the buttons. One scoped rule, `.strata-prepare .field { grid-template-columns: minmax(0, 1fr); }`
  (specificity (0,2,0), so it beats the media query's two-column `.field` at 720 px and up; verify in a browser, a
  media block earlier in the sheet or a lower specificity loses). No new class, no new token. The name field's label
  sits above its input, with the `gap` the grid already has. Tests: the rule is in `index.css` (the tester reads the
  sheet as `HearthTokens.test.ts` does); the probe of 107.6 measures it. (1.3.2 reading order is unchanged; 1.4.10 reflow:
  one column at 320 px as before.)
- **107.2 The switch's hint under its label.** In each switch field the muted hint (`prepare-mtp-hint`,
  `prepare-vision-hint`, `prepare-vision-none`) is on its own line under the switch's label, not beside it:
  `flex-basis: 100%` on that `p` inside `.field-control` (a wrapping flex row), with `min-width: 0` and
  `overflow-wrap: anywhere` (a long size text must not scroll at 320 px). Probe: the hint's top is at or below the
  label's bottom and the hint's left equals the label's left, within 1 px.
- **107.3 The writes sentence.** The `prepare-writes-what` text becomes "Strata makes these files from it: {0}." and
  {0} is the items' `what` words joined as a list with the English conjunction: "a", "a and b", "a, b, and c" (the
  browser's `Intl.ListFormat('en', { style: 'long', type: 'conjunction' })`; the word "and" is the formatter's, so no
  string key holds it, as a number format holds none). The `what` words are shown as Strata sends them, never
  reworded or capitalised by the page. With a single item: "Strata makes these files from it: model view for the engine."
  is wrong for one file, so the key has a one-item twin: `prepare-writes-what-one` "Strata makes this file from it: {0}.",
  used when `prepared.length === 1`. Rules unchanged from 106.5 (the `prepare-writes` sentence first, in the same
  muted `p`, nothing drawn with no size and no items, not a live region). Tests: one item, two ("a and b"), three
  ("a, b, and c").
- **107.4 Strings.**
  ```json
  "prepare-writes-what": "Strata makes these files from it: {0}.",
  "prepare-writes-what-one": "Strata makes this file from it: {0}."
  ```
  `prepare-writes` ("About {0} will be written to this node's models folder for Strata.") is unchanged. Two sentences in
  one `p` read: "About 26 GB will be written to this node's models folder for Strata. Strata makes these files from it:
  trunk view and draft view."
- **107.5 Scan again beside Cancel (the 106a optional): dropped.** See section 5. No criterion.
- **107.6 The UX check (107a).** The probe `prepare-card-geometry` (106.9) gains, read at 1280 and 320 px, light and
  dark, three browsers: (a) the left of each direct child's first interactive or text box (the radio, the switch's
  label box, the writes `p`, the name input, the buttons) equals the card's content-box left within 1 px; (b) in each
  switch field the hint's top is at or below the label's bottom (107.2); (c) at 320 px the card's `scrollWidth`
  equals its `clientWidth` (as 106.9, kept). States: `prepare-add-ready`, `prepare-add-missing`, `prepare-add-two`,
  `prepare-model-page` (the probe is already there). The `prepare-add-ready` expect for the writes sentence becomes
  `S['prepare-writes-what']?.split('{0}')[0]` (the playbook's `?.` rule). Stub: change nothing; its two `what` words
  ("trunk view", "draft view") exercise the "a and b" case. Axe clean as every state.

## 2. 107b: the done row and the copy question (advice 106b)

### 2.1 "This cannot be undone." on its own line (107.7, 107.8)

Why: the one irreversible fact of the delete sits at the end of a long question, where the eye skips it. DESIGN.md 5.2
asks Confirm in place for what cannot be undone; the words that say it should be seen.

- **107.7** `prepare-copy-question` loses its last sentence and a new key `prepare-copy-undone` holds it. In the confirm
  group (99b.6, 106.17) the DOM order is: the question `p` (id `questionId`), then a `p` holding
  `<strong>{prepare-copy-undone}</strong>` (id `undoneId`), then the muted "also kept" line, then the buttons. The
  group's `aria-labelledby` is `"{questionId} {undoneId}"` (both ids; 1.3.1, a screen reader reads the group's name as
  the question and the warning, then the buttons are reached; 4.1.2). The `strong` carries the weight; it adds no
  colour (1.4.1). The two `p` have the page's normal paragraph spacing (no override).
- **107.8 Strings.**
  ```json
  "prepare-copy-question": "Delete the llama.cpp model profile {0} and its model file, up to {1}? {0} will then run only on Strata.",
  "prepare-copy-undone": "This cannot be undone."
  ```
  The tests and the UX state `prepare-copy-confirm` that cite `prepare-copy-question` keep one `{0}` marker; the state
  also expects `prepare-copy-undone` visible (`strong:text-is(...)` through `?.`). Every other `prepare-copy-*` key is
  unchanged.

### 2.2 Dismiss on the done row (107.9 to 107.12)

Why: a done Strata row stays on the Models list for the whole page load (106.11 draws it on first mount and the panel
keeps it) and pushes the table down, and the user cannot say "I have seen it". The 106 brief's question 1 asked this;
answered here by the advice: a Dismiss button, on top of once-per-load.

- **107.9 The control.** A `button.secondary` "Dismiss" (key `download-dismiss`, "Dismiss") is the **last control of every
  done row**, Strata and llama.cpp alike (`shown.kind === 'done'`; the panel is one component and the rule is one rule),
  after the links and after the copy offer (the offer is an action on the row, so Dismiss ends it, DESIGN.md 6: an
  action after the links). Its own `div.save-actions` is not needed: it is one button under the row. Not drawn on a
  running, failed or cancelled job (those have Cancel or Discard). Tab order in the row: the Open link, the
  configuration link, the offer's button (or its confirm's), Dismiss (2.4.3, 1.3.2). Target size 24 px or more as every
  button (2.5.8).
- **107.10 What it does.** A click sets `dismissedAt` to the panel's start count (the same state the Discard sets,
  `DownloadPanel.tsx`), so the whole panel unmounts and a later start shows the panel again (48.16's rule). The job is
  already in the module `drawnDone` set (106.11 adds it when the row is drawn), so a panel mounting later in this load
  does not draw it again; nothing is stored in the browser and a reload shows it once more (106.11, kept). No request
  is sent. The page's status line says nothing (the row was the status; a dismissed row needs no announcement), the
  focus goes to the page heading as Discard does (`focusHeading`, 2.4.3, 3.2.2: the pressed button is gone). A dismiss
  while the copy offer's confirm is open is not possible (Escape closes the confirm first; the button is behind the
  confirm in Tab order and stays pressable, in which case the confirm goes with the panel: no write was sent, nothing
  is lost).
- **107.11 Cost, said plainly.** Dismissing the row also removes the delete offer for this load: the offer is the
  row's reason to exist. The user can still delete the llama.cpp copy from its model profile page (48.25's delete). The
  label stays "Dismiss", not "Close", because the job is kept by the manager and only the row goes.
- **107.12 Strings and UX states.** `"download-dismiss": "Dismiss"`. New states, 1280 and 320 px, light and dark, three
  browsers, axe clean, `downloads=spdone` (stub, exists): `prepare-row-done-dismiss` on `#/profiles/model`: the done row is
  drawn; click Dismiss; the panel is gone (its heading `prepare-panel-title` or the row's `prepare-done` text count 0),
  the focus is on the page heading, and a click on the nav's Instance profiles link and back to Model profiles does
  not draw it (as `prepare-row-done-return`). `prepare-row-done-dismiss-instance` the same on
  `#/profiles/instance/strata-ip`. Unit only: a start after a dismiss shows the panel again (a second 202 raises the
  count); the llama.cpp done row (seen running) shows Dismiss; Dismiss is absent on running, failed and cancelled.

### 2.3 The done row names the configuration (107.13 to 107.15)

Why: "Added to Qwen on the node as a1b2c3d4." shows a bare Shadow id, which means nothing to the user. `PrepareDone.tsx`
looks the id up with `names.nameOf('model', ...)`, which only knows model profile ids, so a Shadow id never resolves.
What the bff sends today: `shadow` is `"<instance profile id>/<shadow id>"` and nothing else
(`crates/bff/src/downloads.rs` 272, README "Downloads"). The Shadow's name is not in the row.

- **107.13 The row's `shadowName`.** The `Job` type gains `shadowName: string | null` (bff item 107.16). When it is a
  non-empty string, the link text of the configuration's link in `prepare-done-shadow` is that name; when it is null or
  absent (an older bff, a job that has not reported it) the link text is what it is today (the name of a model profile
  of that id, else the id). The link target is unchanged (`instanceProfileModelHref(profile, model)`). No second read in
  the page: the name must come from the row, never from a read of the instance profile (one more request per poll of
  a finished job, a 401 path and a race for no gain).
- **107.14** The text is unchanged: "Added to {0} as {1}." with {0} the instance profile's name and {1} the link. With
  the name it reads "Added to Production as Qwen 27B." (name `Qwen 27B` the configuration's, as the instance profile page
  lists it, 98d). The name wraps anywhere (`overflow-wrap: anywhere` on the link, 1.4.10 at 320 px).
- **107.15** Tests with the `Job` fixture carrying `shadowName` (shows the name, link href unchanged), with `shadowName: null`
  (shows the id as today) and with it absent. The UX stub's done row (`downloads=spdone`) gains `shadowName` once the bff
  item lands; until then the UX state keeps asserting the link by its href, not its text.

## 3. The bff item (107.16)

- **107.16 (bff, with the manager if it does not hold it)** `GET /api/downloads` rows gain `"shadowName": "<the
  configuration's name>" | null`, null on a llama.cpp row and on a Strata row until the job reports a shadow. The job
  already holds the Shadow (`shadow`, S8d5); the manager created it with a `name` (README `POST
  /api/profiles/instance/{id}/models`: the Shadow takes the model profile's served name, or the first free
  `<name>_cpNN`), so the name is known where the Shadow is made. If the manager's job record keeps only the id, the
  manager must keep the name beside it (an extra field of the job and of `ListDownloads`), and the bff `downloads.rs`
  row (line 272) passes it. `api-contract.md` "GET /api/downloads" and `crates/bff/README.md` (row list, line 167 and
  "Downloads", line 1584) add the field. Done when a done Strata row carries the name of the configuration the prepare
  added, with `crates/bff/tests/downloads.rs` and the manager's `s8d3` test asserting it. This is the only bff or
  manager change of the brief; 107.13 to 107.15 are written to fall back, so the web can ship before it.

## 4. 107c: the Strata note in the control column (advice 106c)

Why: under New model profile the Strata note (`model-profile-strata-note`) is a `p.note` that spans the form's whole
width, while every field sits in a label column and a control column. It is the explanation of the Engine choice that
the user just made, so it belongs under that choice, in the control column.

- **107.17 Placement.** With the engine Strata checked, the note is drawn **inside the Engine fieldset's
  `.field-control`**, after the radios (a `p.field-hint`, the existing muted small class, `flex-basis: 100%`,
  `min-width: 0`, `overflow-wrap: anywhere` since the control is a wrapping flex row), not as a direct child of the form.
  `EngineRadios` takes an optional `note` (text) and draws it; `NewModelProfile.tsx` passes it when `strata` and no
  longer draws the bare `p.note` after the Start from fieldset. With llama.cpp checked nothing is drawn (as today). The
  server profile form passes no note (it has none today). The fieldset gets `aria-describedby` naming the note's id only
  while it is drawn (1.3.1: the group's description; 4.1.2); the radios' names are unchanged. At 1280 px the note's
  left equals the radios' left (the control column's x) within 1 px; at 320 px it is under the radios at the form's left
  edge, no sideways scroll (1.4.10). The note's text is unchanged (`model-profile-strata-note`); no new key.
- **107.18 Spacing.** The note is `var(--space-2)` below the last radio (the flex gap already does it) and the next field
  keeps the form's normal rhythm: no extra gap where the old `p.note` was. With Strata checked and nothing to copy (106.21)
  the Start from fieldset is absent: the note is still under the Engine radios and the Create button follows.
- **107.19 The UX check (107c).** `model-profiles-new-engine` (Strata checked) additionally asserts: the note's left
  equals the Engine radios' left at 1280 px (within 1 px), the note's top is below the last radio's bottom, and the note
  is not a direct child of the form (no `form > p.note` holds the Strata note's words: the form's own intro `model-profiles-new-note` is a direct `p.note` and stays, so a bare count of 0 would fail on correct code; `fieldset:has(> legend :text-is("Engine")) .field-hint` holds the note's words, via `S['model-profile-strata-note']?.slice(0, 20)`). 1280 and 320 px, light and dark, three
  browsers, axe clean. Unit: with llama.cpp checked the note is absent; after switching to Strata and back it comes and
  goes; the focus stays on the engine radio (106.21).

## 5. Decisions on each item (what is in, what is dropped, why)

| Item | Decision | Why |
| --- | --- | --- |
| 106a: switches single-column | **Taken**, 107.1, 107.2, 107.6 | Two left edges in one card; one scoped CSS rule, measured, no new component. |
| 106a: the writes sentence | **Taken**, 107.3, 107.4 | The real `what` words are noun phrases ("model view for the engine"), not single words: they need "and" and a verb that takes them as files. Joined by the browser's list formatter, so no string holds "and". |
| 106a optional: Scan again beside Cancel | **Dropped** | Scan again belongs to a refusal or a missing-files Notice (99.6, 106.7) and sits next to the words that say why a scan again is wanted, not in the Cancel row of a ready card where it would have nothing to answer. Moving it separates it from its reason and gives the `.save-actions` row a control that sometimes is there. |
| 106b: "cannot be undone" own line, strong | **Taken**, 107.7, 107.8 | The irreversible fact is the last, skipped words of a long sentence. Two ids on the group's `aria-labelledby` keep a screen reader reading both. |
| 106b: name not bare id | **Taken as web fallback plus a bff item**, 107.13 to 107.16 | The bff does not send the name today (`shadow` is `profile/id` only), and a second read in the page is worse than one field in the row. The web falls back to the id, so the slices are independent. |
| 106b: Dismiss on the done row | **Taken**, 107.9 to 107.12 | A one-click "seen it"; costs the delete offer for the load (107.11), which is said. Answers the 106 question 1 (a close button) the other way from "once per load, no button". |
| 106c: the note in the control column | **Taken**, 107.17 to 107.19 | The note explains the choice just made; one optional prop of `EngineRadios`. |
| 105 follow-up: the Discard sentence beside the panel | **Dropped, again** | The panel unmounts with the Discard (`setDismissedAt`), so a sentence beside it would go with it; the focus goes to the page heading, so the sentence under the summary is where the eye is. 106 section 4 (g) already added the probe; there is no new design to do. |

## 6. Accessibility summary (WCAG 2.2 AA, w3.org/TR/WCAG22)

1.3.1 and 4.1.2 (the confirm group named by the question and the warning, 107.7; the Engine fieldset described by the
note, 107.17), 1.3.2 (one column in the card, 107.1; Dismiss last in Tab order, 107.9), 1.4.1 (the warning is weight,
not colour, 107.7), 1.4.10 (the hints and the note wrap anywhere, the card does not scroll at 320 px, 107.2, 107.17,
107.6), 2.4.3 (the focus goes to the page heading after Dismiss, 107.10), 2.5.8 (Dismiss is a normal button, 107.9),
3.2.2 (a dismissed row leaves no stale content; the focus is placed, 107.10). No new control kind except one button.

## 7. Out of scope

Storing a dismissal in the browser (there is none in the web UI, 106.11); a second read of the instance profile for the
configuration's name (107.13); the free-space figure in the scan; the "Serve this one" action (98d section 5); moving the
Discard sentence (section 5); any Windows work.

## 8. For the coordinator, to carry into other files

- `fe/ux/check.js`: `prepare-add-ready` (writes expect), `prepare-copy-confirm` (marker and the `strong` expect),
  `model-profiles-new-engine` (note placement) change; two new states `prepare-row-done-dismiss`,
  `prepare-row-done-dismiss-instance`. A stub `shadowName` on the `spdone` row only when 107.16 lands.
- Tests that cite `prepare-copy-question` (`PrepareCopy99b.test.tsx`, `StrataPrepareDone106b.test.tsx`) and
  `prepare-writes-what` (`StrataPrepareCard106a.test.tsx`) change with 107.3 and 107.8.
- `fe/DESIGN.md` is not changed: nothing here is a lasting rule beyond what 5.2 and principle 6 already say (the card's
  one-column rule is scoped to `.strata-prepare`, a component's own style).
- Questions only the user can answer: none blocking. Default taken: Dismiss on every done row, not only Strata's.
