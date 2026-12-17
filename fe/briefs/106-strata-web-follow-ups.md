# Brief 106: the Strata web follow-ups (PLAN.md step 13c; user 2026-12-17: close every open 13c item)

Criteria **106.n**; test names cite them. No em-dashes. Edit no code here. Three sub-slices, each red then green on its
own, in this order (each under 12 criteria, the tester's size):

- **106a** (106.1 to 106.9): the prepare card's look and one move of its refusal. Brief 99 A, S8d6a.
- **106b** (106.10 to 106.20): the Download panel's and `PrepareDone`'s loose ends. Briefs 99 B and 99b.
- **106c** (106.21 to 106.23): the New model profile form's single radio. Brief 98.5.

Reads first: `99-strata-prepare.md` (99.3 to 99.9, 99.12, 99.16 to 99.19), `99b-strata-delete-copy.md`,
`105-strata-follow-ups.md` (105.9 to 105.11), `98-strata-web-ui.md` (98.3, 98.5). Every item the PLAN.md 13c line lists
for the web UI is decided in section 4: what is taken, what is dropped and why.

## 1. 106a: the card (items a and b)

Why: the card has no style of its own today (`index.css` has no `.strata-prepare` rule), so it reads as loose
paragraphs inside the Add form, the build's title is said three times (the `h3`, the status "Strata found {0} to
prepare.", the single-build `p`), each found file is "role name size" on one wrapping line where the name, the only
thing the user needs to recognise, comes second, and the list of derived files repeats what the sentence under the
switches already says. The fix reuses what exists: no new token, no new component.

Structure and order of the card (a `div.strata-prepare`, unchanged DOM root, no new element kinds):

1. `h3` `prepare-title`; on the model page the muted `prepare-saved-note`.
2. The `p role="status"` (unchanged: scanning, scanned, scanned-many).
3. With two or more builds the radio fieldset (99.4, unchanged); with one build **no line of its own**.
4. `prepare-custom` (muted, unchanged, only for a `custom` build).
5. Found (106.3, 106.4); the missing Notice (99.6, unchanged words); the two switches (99.7); the writes sentence
   (106.5); the name field and the adds-to line (99.9); the cannot-start line; the `.save-actions` row; a start
   refusal's alert (99.11, unchanged place: after the buttons).

- **106.1 The surface.** `.strata-prepare` is drawn as the Download panel's box (48.21): `border: 1px solid var(--line)`,
  `border-radius: var(--radius)`, `padding: var(--space-4)`, `background` the page's, **no shadow** (it sits inside the
  Add form, which is inside a card: a `.card` here would be a shadow in a shadow), `margin-top: var(--space-3)` from the
  select above it in the Add form and `var(--space-4)` below the summary on the model page; its direct children are
  spaced `var(--space-3)` (a flex column with `gap`, or `> * + *` margin, either; one rule). Tests: the rule is in
  `index.css` with those declarations (the tester reads the sheet as `HearthTokens.test.ts` does); the UX check probe
  of 106.9 measures it. (1.4.11: the border is `--line`, the page's own non-text contrast token; the card is also
  named by its `h3`, so the border carries no information alone.)
- **106.2 No title line for a single build.** With exactly one build the card draws no `p` holding `build.title`
  (today `{builds.length === 1 && <p>{build.title}</p>}`): the title is already in the `h3` and in the status
  sentence. Two or more builds keep the radio fieldset with each title and the muted `family` (99.4). A test for one
  build asserts the title appears once in the card's text outside the status sentence's own `{0}`, i.e. no element
  whose text is exactly the title. (3.3.2 is unaffected: the status names it.)
- **106.3 Found is a caption.** The `p` of `prepare-found` ("Found") is a muted, small caption: `className="muted"` and the
  `--fs-xs` size (the class the page's other captions use; if none exists the coder adds the one rule
  `.strata-prepare .caption { font-size: var(--fs-xs); }` and uses it, nothing else new). It stays a `p` directly
  before the `ul`, and the caption is the list's visible name through `aria-labelledby` (give the caption an id;
  1.3.1, read as "Found, list, 3 items").
- **106.4 One name line per file, the role and size under it.** Each `li` of `files` is two lines in one block:
  line 1 the file name (`span.mono`, `overflow-wrap: anywhere`), line 2 a muted `span` reading the new key
  `prepare-file-meta` ("{0} · {1}": the role's words by `prepare-role-<role>` and `fileSize(bytes)`); with `bytes`
  null only the role's words (no separator, no "size unknown"). The two lines are `display: block` spans of one `li`
  (no table, 99.5). Reading order for a screen reader: name, role, size (1.3.2). `li` have no bullets inside the box
  (`list-style: none; padding: 0`) and `var(--space-2)` between two items. Long names wrap with no sideways scroll at
  320 px or 200 % text (1.4.10, 1.4.4).
- **106.5 What will be written is one muted sentence.** The `ul` of `prepared` items (`what` and name) is **removed**.
  The muted `p` of `prepare-writes` (99.8, unchanged text and rule) is followed, **inside the same `p`**, by one
  more sentence when `prepared` is not empty: new key `prepare-writes-what` ("Strata writes {0}.", {0} the items'
  `what` words joined by ", ", the file names dropped: the user does not choose them). With the size unknown (the
  `prepare-writes` sentence not drawn) and `prepared` not empty, the `p` holds `prepare-writes-what` alone. With
  `prepared` empty and no size, no `p`. The paragraph is not a live region.
- **106.6 The missing Notice's spacing.** The Notice (99.6) is a direct child of the card, so it takes the card's
  `var(--space-3)` gap above and below it at every width; inside, its text, list, line and `Scan again` button keep
  their column (the inner `div`), the button `margin-top: var(--space-2)` from the line above. The Notice's own padding
  and icon are the page's existing `.notice` (no override). At 320 px the Notice is as wide as the card's content box
  (no sideways scroll, 1.4.10) and its icon stays on the first line (`.notice > .icon` rule, existing).
- **106.7 A scan refusal is drawn where the builds would be.** When the scan is refused (99.12: `scan.kind ===
  'refused'`) the card's `p role="alert"` and its `Scan again` button (for `strata-scan-failed`, `strata-scan-nothing`
  and 503; none for a 422 about the profile, 401's Sign in button where 99.12 has it) come **right after the status
  line (step 2), before the `.save-actions` row**, so the order in the DOM is: h3, status, alert, retry or sign-in
  button, `.save-actions` (Cancel). A start refusal (99.11) keeps its place **after** the buttons and the focus on
  Prepare, unchanged. The alert is mounted with its text (4.1.3); no focus moves on a scan refusal (as today); Tab
  order follows the DOM: retry, then Cancel (2.4.3, 1.3.2). Test: DOM order by `compareDocumentPosition`, for the three
  retry cases and a 422 without one.
- **106.8 Strings.**
  ```json
  "prepare-file-meta": "{0} · {1}",
  "prepare-writes-what": "Strata writes {0}."
  ```
  Nothing else changes: `prepare-found`, `prepare-writes`, `prepare-role-*`, `prepare-missing*` keep their text.
- **106.9 The UX check (106a).** Changed states: `prepare-add-ready` (its expect keeps `prepare-found`; add the probe
  `prepare-card-geometry`), `prepare-add-missing` (the same probe), `prepare-add-two`, `prepare-add-failed`,
  `prepare-model-page` (the probe too). New probe `prepare-card-geometry` in `check.js`, read at 1280 and 320 px, light
  and dark, three browsers: (1) the card's box has a 1 px border and padding 16 px, computed; (2) the vertical gaps between
  consecutive direct children are 12 px (+-1) and the Notice's gap above and below equals them; (3) no element whose
  text is exactly the build's title sits in the card besides the status sentence and the `h3` (single build); (4)
  each `li` of Found has the name's box above the muted line's box and both left-aligned within 1 px; (5) at 320 px the
  card's `scrollWidth` equals its `clientWidth`. `prepare-add-failed` also asserts the alert's top is above the Cancel
  button's top. Stub: nothing new (`scan=ready|missing|two|failed` exist; the ready reply needs one build with a `prepared`
  list of two or more items and a file with `bytes` null, so 106.4 and 106.5 are seen; add them if missing). Axe clean as
  every state.

## 2. 106b: the panel and the done row (items d and e, brief 99b's later note)

### 2.1 The instance page's discard sentence (item d, first half)

`InstanceProfilePage.tsx` keeps the Download panel's `onStatus` words in `panelStatus` and never clears them: after a
discard, a later prepare, a done row and any other action, the old "The partial files of {0} were discarded." is still
in the page's live region. The model page already empties its line (105.10).

- **106.10** The instance page's status paragraph empties when a prepare is started from its Add form (the card's
  `onPrepared`, including the unsure `null` start) and when the panel shows a new job (the panel's start count `signal`
  grows), as 105.10 does for the model page: same wiring, no new prop on the panel. It is empty at load. The paragraph
  stays mounted (a region that is mounted empty announces the text put in it, 4.1.3) and takes no room while empty.
  A page-level word that follows (a read-again failure, `instance-profiles-failed`) still wins, as today.

### 2.2 A prepare that finished while the user was away (item d, second half)

Today the panel draws a done row only for a job this visit saw running (48.17). A Strata prepare of a big model takes
long; the user leaves the page, comes back after it ended and sees nothing: no "Open {0}" link, and not the one-click
offer to delete the llama.cpp copy (99b), which is the reason the done row exists. Decision: **take it**, with a rule
that cannot nag (99b advice 2).

- **106.11** A Strata job `done` that the panel never drew as a done row **in this page load** is drawn as the done row
  (`PrepareDone`: status `prepare-done`, the links, the 99b offer) the first time a panel mounts and reads it, on any
  page that mounts the panel (Models list, the Strata instance profile page, the llama.cpp model profile page). The panel
  records the job id in a module-level `Set` (no browser storage: the web UI has none, and a reload resets the set, so
  a reload shows it once more, once per load) at the moment it draws that row, whether it got there by seeing the job run
  or by the read on mount. A panel that mounts later in the same load does **not** draw that job again (leaving the page
  and coming back shows nothing), exactly as 48.17's "until the page is left". A llama.cpp done job keeps the 48.17 rule
  (not drawn unless seen running). A `failed` or `cancelled` job is drawn as today (always, 48.15, 48.16). A `done` job
  with `profile` null is not drawn (nothing to open).
- **106.12** The row mounted this way takes no focus and announces once (the status is mounted with its text, 4.1.3, as
  99.18); the panel above the page's content is read in order. No new key.
- **106.13 The test seam.** The module-level `Set` is cleared by the test helper that already resets the panel's
  `offered` start between tests (the coder names it in the slice report), never by production code.

### 2.3 The offer after signing in again (item e)

`PrepareDone` draws `session-ended-retry` with a Sign in button when a read or the delete answers 401, and
the panel's dialog signs the user in, but `PrepareDone` is never told: its alert and button stay until the next action.

- **106.14** The panel passes `PrepareDone` a number that grows at each successful sign-in of its dialog
  (`signedIn` in `DownloadPanel.tsx`); a change of it **clears the alert and its Sign in button and repeats the reads**
  (the same repeat as `again`, 99b.2), whichever of the reads or the delete had the 401. After the re-read the offer,
  the kept line or the gone line is what the reads say (99b.3 to 99b.5), and the focus goes to the offer's button when
  one is drawn (the refused control, 2.4.3, 3.2.2); with none drawn the focus stays where it is. A 401 that comes again
  shows the alert again. The panel's own alert logic (`setAlert(null)` in `signedIn`) is unchanged.
- **106.15** While the re-read runs the last answer stays on screen (99b.8's rule), so the button does not flicker.

### 2.4 The confirm says the size and drops the sentence it repeats (brief 99b's later note)

While the confirm is open the offer sentence and the question both name the model and both speak of the file. Fold:

- **106.16** `prepare-copy-question` gains the size and is the only sentence while the confirm is open. New text (args:
  `{0}` the llama.cpp profile's name, `{1}` the size as `fileSize`, the "up to" of 99b.3 because a split model keeps a
  shard Strata names): "Delete the llama.cpp model profile {0} and its model file, up to {1}? {0} will then run only
  on Strata. This cannot be undone." The tests that cite the key pass both arguments.
- **106.17** While the confirm is open (`asking` true) the offer's `p` `prepare-copy-offer` is **not drawn** (not hidden:
  removed, so a reader does not meet the model twice). When the confirm closes (Cancel, Escape, a refusal) it is drawn
  again and the focus returns to the offer's button as 99b.6 says. The blocked line (`prepare-copy-blocked`) and the
  kept line are never drawn together with the confirm (the confirm opens only when neither applies), so they are
  unchanged. The `muted` `prepare-copy-also-kept` line stays inside the confirm. The confirm's group stays labelled by
  its question (1.3.1); Escape and the focus rules are 99b.6's.
- **106.18** Strings: the changed `prepare-copy-question`; `prepare-copy-offer` unchanged. `fe/ux/check.js`
  `prepare-copy-confirm` builds its markers on `S['prepare-copy-question']` through `?.replace`/`.slice` (the playbook's
  rule: an absent key fails its state, never the module); it reads the question up to `{0}` and asserts the offer's
  words are absent while it is open.

### 2.5 The UX check (106b)

- **106.19** New states, each at 1280 and 320 px, light and dark, three browsers, axe clean, with `downloads=spdone`
  (stub, exists): `prepare-row-done-return` on `#/profiles/model` (the done row is drawn on the first mount: status
  `prepare-done`, the link; then a `click` on the nav's Instance profiles link and back to Model profiles proves the row
  is **not** drawn the second time); `prepare-row-done-return-instance` on `#/profiles/instance/strata-ip` (the row is
  drawn there too). With `downloads=spcancelled`: `instance-prepare-discard-clears` on
  `#/profiles/instance/strata-ip`: click the panel's Discard, the sentence `prepare-discarded` is in the page's status,
  open the Add form, choose the llama.cpp profile, press Prepare (stub `POST /api/strata/prepare` answers 202, exists),
  and the sentence is gone (106.10).
- **106.20 Not UX-checkable, unit only** (the stub has no way to expire a session mid-state): 106.14 and 106.15 are
  pinned by Vitest with a mocked 401 and the real `SignIn` dialog, as `PrepareCopy99b.test.tsx` does its 401s. Say so in the
  test header.

## 3. 106c: the single Start from radio (item f, brief 98 advice)

`NewModelProfile.tsx` ~662: with Strata checked and **no Strata model profile in the list** the Start from fieldset
holds one radio, "Start from defaults", checked. A radio group of one asks no question and costs a legend, a Tab stop
and a line of height.

- **106.21** With the engine Strata and `copyRows` empty (the list holds no Strata model profile) the Start from
  fieldset is **not drawn**: no legend, no radio; Create sends `{engine, name}` as today (98.5). With one or more Strata
  model profiles the fieldset is drawn as 98.5 says (defaults checked, "Copy of an existing profile"). A llama.cpp
  engine is unchanged: its fieldset always has "A model file on this node" and "A Hugging Face repo". Changing the
  engine from llama.cpp to Strata and back keeps what 98.4 keeps; the focus stays on the engine radio (it is the
  control the user pressed, 2.4.3). The note `model-profile-strata-note` stays under Name in either case (it says where
  the files are named), spaced as a form row (`--space-3`) with no gap where the fieldset was.
- **106.22** The same rule for the server profile form (`ServerProfiles.tsx`) and its Strata choice: **check first**
  (coder): if its Strata Start from also reduces to one radio when no Strata server profile exists, apply 106.21 there
  with the same tests, else leave it. The brief does not assume it.
- **106.23 The UX check (106c).** `model-profiles-new-engine` (exists: Strata checked) asserts the Start from legend is
  **absent** (`fieldset:has(> legend :text-is("Start from"))` count 0) with the stub's default model list, which has no
  Strata row; a new state `model-profiles-new-engine-copy` with the new stub knob `stratamodels=one` (the model list
  `GET /api/profiles/model` carries one row `strata-a`, engine `strata`) asserts the legend is present with its two
  radios. 1280 and 320 px, light and dark, three browsers, axe clean. The stub knob is the only stub change of this
  slice besides 106.9's fixtures.

## 4. Decisions on each item (what is in, what is dropped, why)

| Item | Decision | Why |
| --- | --- | --- |
| (a) card hierarchy and alignment | **Taken**, 106.1 to 106.6, 106.8, 106.9 | The card has no CSS; the title is repeated; the name is not the first thing. All reuse existing tokens and the panel's box. |
| (b) the scan refusal after the Cancel row | **Taken**, 106.7 | 99.12 says "where the builds would be"; the code draws it after the buttons, so the reading order and the focus order are wrong (1.3.2, 2.4.3). |
| (c) the 202 handler's `chosenNow` guard | **Dropped as a criterion; coder removes it.** | The select is locked during a start (`onBusy`), so the choice cannot change before the 202. The guard is dead code and has no behaviour a test can pin; removing it changes no test. The coder deletes `chosenNow` and keeps `started !== null`, and says so in the report. No criterion. |
| (d) `panelStatus` never cleared | **Taken**, 106.10 | Same defect 105.10 fixed on the model page; a stale "discarded" sentence in a live region is wrong. |
| (d) done row on return | **Taken**, 106.11 to 106.13, 106.19 | A 40 GB prepare is exactly when the user leaves; the done row carries the link and the delete offer. Once per page load by a module `Set`, no storage, so a revisit does not nag (99b advice 2). |
| (e) the offer's 401 alert after sign-in | **Taken**, 106.14, 106.15, 106.20 | A stale alert plus a Sign in button after signing in is wrong (3.2.2: the page must not say the session ended when it is back). |
| (e) 99b's later note | **Taken**, 106.16 to 106.18 | The question and the offer say the same twice; the size belongs in the question the user is answering. |
| (f) hide the single Start from radio | **Taken**, 106.21 to 106.23 | A group of one asks nothing. |
| (f) remember the last engine choice per session | **Dropped.** | A preference, not a defect: it would pre-check Strata on the next form of a user who went back to llama.cpp work (a wrong-engine profile is a real cost), and it needs state shared by three forms and breaks 98.3's "first checked at start", which tests pin. The engine is chosen once per object, which is rare. Reopen if the user asks for it. |
| (g) the Discard sentence at 320 px | **Dropped (the move); a probe instead.** | The panel unmounts with the discard (`setDismissedAt`), so a sentence beside it would go with it: it cannot stay mounted there. And the Discard sets the focus on `#page-heading`, which scrolls the page to the top, where the sentence sits under the summary. The UX state of 105.11 gains a measure: after the Discard at 320 px the status paragraph's box is inside the viewport (top >= 0 and bottom <= innerHeight). If that fails in a browser, bring it back as a finding. |

## 5. The UX stub: what it needs for these states, and what it does not

- **A Strata model profile**: it **already exists** for the page (`strata_model_doc`, `strata-a`, the model page and
  the names). For 106c the model **list** has no Strata row: one knob, `stratamodels=one` (106.23).
- **A 201 or a 409 for a Strata configuration** (98d.5, 98d.6): **not needed** for any state here. No 106 state
  creates a configuration (the prepare's 202 is the stub's existing `POST /api/strata/prepare`). The stub's generic
  add (`POST /api/profiles/instance/{id}/models`) already answers 201 and the name's 409 `profile-name-taken`; it lacks
  the Strata `strata-one-model` 409. Those two stay a follow-up of 98d and rest on unit tests, as PLAN.md says.
- **A PUT for `strata-edge`** (98b section 5, 98d): **not needed**: no 106 state presses Save on a Strata server
  profile. The stub's PUT answers 404 for any id but `default` (stub.py ~2893); that stays a follow-up of 98b.
- The ready scan reply gains a `prepared` list of two items and one `files` entry with `bytes` null (106.9).

## 6. Accessibility summary (WCAG 2.2 AA, w3.org/TR/WCAG22)

1.3.1 (the Found caption names its list, 106.3; the confirm group is labelled by its question, 106.17), 1.3.2 (name,
role, size order, 106.4; the refusal before the buttons, 106.7), 1.4.4 and 1.4.10 (names wrap, the Notice and the card
do not scroll, 106.4, 106.6, 106.9), 1.4.11 (the card's border, 106.1), 2.4.3 (focus order and return, 106.7, 106.14,
106.17), 3.2.2 (the sign-in leaves no stale alert, 106.14), 3.3.2 (single build named once, 106.2), 4.1.3 (the done row
and the status mount with their text; the emptied status stays mounted, 106.10, 106.12). No new control kind, so
2.5.8 is the existing buttons'. Tab order of the card: select, (build radios), the retry or Sign in button of a refusal,
the switches, Name, Prepare, Cancel (2.1.1).

## 7. Out of scope

"Serve this one" (98d section 5); the stub's Strata 201/409/PUT (section 5); the free-space figure in the scan; a
second poll; storing anything in the browser; the engine memory (f, dropped).

## 8. Questions only the user can answer

1. 106.11: a done Strata row appears once per page load, also after a reload. Is that enough, or should a done row be
   dismissible (a close button) and stay until dismissed? (Default here: once per load, no button.)
2. (f) dropped: does the user want the last engine remembered anyway? (Default: no.)

## 9. For the coordinator, to carry into other files

- `fe/ux/check.js` `prepare-copy-confirm` and `PrepareCopy99b.test.tsx` cite `prepare-copy-question` with one argument:
  both change with 106.16.
- `InstanceProfilePage.tsx` `chosenNow` (item c): the coder removes it in 106b or 106a, whichever touches the file.
