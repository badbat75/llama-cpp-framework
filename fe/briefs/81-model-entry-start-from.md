# Brief 81: the add model form's "Start from" choice and source picker (slice S17e)

Criteria are numbered **81.n**; test names cite them so (`81.4`). One slice, 12 criteria. It is the
web slice of `PLAN.md` step 17 (copy another model entry's settings when adding a model, user
2026-12-14); the design record is `ARCHITECTURE.md` "Copy another model entry's settings when adding a
model (`PLAN.md` step 17, user 2026-12-14)", which fixes the wire: `POST /api/profiles/instance/{id}/models`
keeps its path and its 201 affected answer, its body gains `fromProfile` and `fromModel` (both present is
a copy, both absent the plain add, one-sided or non-string 400 `instance-profile-malformed`), and a source
the pool has no section for is 422 naming it and marking the `from` field. The bff route (S17c) lands
under the same record; the fe stubs `fetch`, so S17e does not wait for it. The settled choices
(`PLAN.md` step 17): add time only, the whole entry, this node's entries until step 14's hub mode, the
same copy as a `pai` flag (`pai instance-profile add --from-profile --from-model`, S17d): the picker
lists the same pairs `pai instance-profile list` prints, in the pool's order. The removed configurator
had no copy at add time, so there is no GUI text to match; the wording follows this UI's own Start from
family (briefs 22 C, 26 CP). No em-dashes anywhere.

## 0. What exists (main at a7a7f287)

- The add form: `fe/src/InstanceProfilePage.tsx` 1231 to 1340. The `+` under the Model profiles table
  opens it (26.8): an `h3` "Add a model profile", the names status `p[role="status"]`, `NamesFailed`,
  then the one field: label "Model profile", the select of the unlisted model profiles (28 V2b.3: a
  profile with no name is not offered), the check's and the refusal's `FieldError`, and the Add and
  Cancel buttons in a `.save-actions` div inside the field's `.field-control` (the IP6b review's place).
  `add()` (944 to 1021) sends `POST {model}`, maps the refusals (966 to 985: `no-model-profile-named`
  field `model`, the 409 `instance-profile-model-listed` with `reread`, `models-dir-not-writable` in the
  alert), closes on 201 with the status `instance-profile-model-added` and the focus on the new row's
  link, and marks a `field: "model"` refusal's select. `closeAdd()` (935 to 940) clears the choice and
  the words, moves no focus. The model pool read (`GET /api/profiles/model`) runs at the page opening
  and after each sign-in renewal (338 to 348).
- `refusalOf` (144 to 168) special-cases `no-instance-profile-named` (the target profile gone): the
  words of the URL's profile, no field. A refusal whose body names a `field` in the keys map marks that
  control (160 to 166).
- The Start from components, `fe/src/StartFrom.tsx`: `StartFromRadios` (15 to 65), the `fieldset.field`
  named "Start from" (`model-profile-start-from`) with its two native radios, the copy radio only while
  `showCopy`; and `CopyField` (83 to 141), the `.field` with its label, About toggle, hint, select
  (first option the choose words), `aria-invalid` and the error under it, mounted behind `hidden` while
  its choice is unchecked so each choice keeps its value. The server and instance profile create forms
  use both (brief 26 CP.1, CP.2); the New model profile form has the three-radio family (brief 22 C).
- The pair read: `GET /api/profiles/instance` answers `{rows: [{id, name, server, models: [model id…],
  usedBy}]}` in pool order, the models in the file's order (`fe/briefs/api-contract.md` IP4; the row
  shape the fe parses at `fe/src/InstanceProfiles.tsx` 60 to 88, its own `name` winning, the names
  store otherwise, 28 V2a.5). The names store (`fe/src/names.ts`, `GET /api/profiles/names`) maps each
  pool's ids to names; `nameOf` is null when the map has none.
- The test helper: `fe/src/test/bff.ts` 3843 to 3849: `GET /api/profiles/instance` answers only where a
  test names `instanceProfiles`, and "rejects as an unknown one does" where it names none, so a test
  that never lists instance profiles sees nothing.
- The UX stub already serves both reads: `fe/ux/stub.py` `INSTANCE_PROFILES` (671 to 675: three
  profiles, four entries between them) and the names map (1803 to 1820: every id named). The state
  `instance-profile-add` (`fe/ux/check.js` 1173 to 1195, `IP_ADD` 154) opens the form on `office`.
- The strings today: `instance-profile-models-add*` (124 to 129), `instance-profile-model-added` (130:
  "{0} added. It runs with llama.cpp's defaults until you set its placement."),
  `model-profile-start-from` (662), `field-error-choose` (678), `api-no-instance-profile-named` (199:
  "The instance profile was deleted elsewhere."), `api-no-instance-profile-model` (201: "This instance
  profile no longer lists {0}: it was removed elsewhere."). The ` · ` pair separator is this UI's
  (the nav's `default · qwen-27b`, brief 20 decision 5; the list's `coder · 3 models`).

## 1. The design

### 1.1 The choice: the "Start from" fieldset after the Model profile field

The form gains the Start from fieldset between the Model profile field and the buttons:

```
h3  Add a model profile
p[role=status]  (the names status, as today)
[NamesFailed]
.field        Model profile (the select, as today)
fieldset      Start from:  ( ) llama.cpp's defaults   ( ) Another model's settings
.field        Model entry to copy (the CopyField select, hidden while defaults is checked)
.save-actions Add  Cancel
```

- The fieldset is `StartFromRadios`, reused unchanged: the legend "Start from"
  (`model-profile-start-from`) in a `span.field-label` the fieldset names by `aria-labelledby`, the two
  radios native in a wrapping row. New strings for the two labels (section 3); the component takes them
  as props.
- **Checked on open:** `llama.cpp's defaults`, the plain add, so the form's first half is what it is
  today for everyone who never copies.
- **The copy radio shows only when the source list holds at least one named pair** (1.2), the CP.1
  rule: no empty chrome (principle 4), no control that cannot act.
- The `.save-actions` row moves to the form's end, after the fieldset and the CopyField: the buttons
  stay last whatever the choice shows. That is the create forms' place for them (brief 22: Create and
  Cancel at the form level); today's inline place was one field deep. The read of 1.2 is issued at the
  opening and the node's bff answers it in well under a second, so the radio and the buttons settle
  once, right after the form opens; the review measures that nothing moves after that.
- No new component, class, token or size: the `.field` grid, the wrapping radio row (the Radio group
  rule: a short group runs in a row and wraps) and the shared focus ring do the work, as in the two
  create forms.

### 1.2 The source list: one read of the pool, at each opening of the form

- **When:** each time the `+` opens the form, one `GET /api/profiles/instance`, issued on its own: it
  joins no other read and no other read waits on it (the model pool read keeps its page-opening
  place). Closing
  the form (Cancel, Escape or success) drops the list; the next opening reads again. No re-read after
  the page's own writes: an opening is always the moment of use, so a list can only be stale inside an
  open form, and the manager's 422 on a gone source (1.4) is the backstop, as the 409's re-read is
  today's.
- **The pairs:** every (row, model) of the read, rows in the pool's order, each row's models in the
  file's order; no sorting (the list's own rule) and no exclusions: the profile being edited and its
  own entries are sources like any other (copying within one profile is the common case), and a pair
  can never be the model being added (the add's check 3 refuses it).
- **Names:** the profile's is the row's `name`, else the names store's instance map; the model's is the
  names store's model map (28 V2a.5, V2b.3). A pair missing either name is not offered, exactly as the
  model select drops an unnamed profile: names, never ids (28, UR4/UL3). This is where the design
  record's "else its id" yields to the naming rule on purpose: an unnamed pair would break the rule and
  the form's own precedent, and dropping it costs nothing (the pair is still copyable once named).
- **While the read is pending, when it fails, on a malformed body, or with no named pair:** no copy
  radio and no CopyField; the form is exactly what it is today. A failed read shows nothing: the plain
  add is unaffected, and a line for an optional choice the page cannot offer yet is chrome (principle
  4; the ModelSource pattern of a failure line with Read again fits a picker that IS the form's
  content, not this one). Reopening the form is the Read again. A 401 or 403 on the read is treated as
  a failure the same way: the page's own reads own the session here, as the names read does.
- The list answers into the form's state; when the radio appears after the form is already open, it
  appears without moving the focus.

### 1.3 The picker: the CopyField select of the pairs

- The field is `CopyField`, reused unchanged: label "Model entry to copy", its About toggle with the
  hint (section 3), the select with the choose option first and one option per pair, the error under
  it. Mounted behind `hidden` while the defaults radio is checked (its `hidden` prop), so the pair
  survives a switch back and forth.
- **Option text:** `<profile name> · <model name>`, the ` · ` of U+00B7 with spaces around it, the
  separator this UI's pairs use. An option is plain text, so the nav's heard-phrase trick (brief 20
  decision 5) does not apply: the separator reads as punctuation and the label plus the legend carry
  the context ([2.5.3's Understanding](https://www.w3.org/WAI/WCAG22/Understanding/label-in-name.html)
  lets punctuation be left out of a name).
- **The value:** the selected option identifies the pair; the form keeps both ids and both names with
  it (the encoding is the coder's). The choose option's value is empty.
- The select follows the Model profile select in flight: `aria-disabled` while the add runs, editable
  meanwhile, its value kept on a refusal.

### 1.4 The checks, the body and the refusals

- **The checks, in DOM order,** the first failure stopping: the model select's (`field-error-choose`,
  as today), then, with the copy radio checked and the choose option, `field-error-choose` under the
  copy select, `aria-invalid` and described by it, the focus there once rendered (CP.3's rule).
- **The bodies:** defaults `{model}` (unchanged); copy `{model, fromProfile, fromModel}` with the
  selected pair's ids. Nothing else is sent.
- **The refusals with `field: "from"`** mark the copy select: the text under it (`FieldError`, as the
  model select's), `aria-invalid` and `aria-describedby`, the focus there once rendered, the radio
  still on copy and the pair kept, so the user picks another source or switches to the defaults:
  - `no-instance-profile-named`: `api-no-instance-profile-named` (no placeholder).
  - `no-instance-profile-model`: `api-no-instance-profile-model` with {0} the selected pair's **model
    name**, the name its option shows, taken from the form's kept pair, never from the bff's args: the
    manager answers `[from_profile, from_model]`, ids, and {0} is the profile there (the names rule;
    the remove flow's one-arg case is untouched).
  - any other key with `field: "from"`: `api-other` with the key (DESIGN.md section 7's rule).
  The target-profile special case (section 0's `no-instance-profile-named`, the URL's profile, no
  field) keeps firing only when the body carries no `field: "from"`, so a gone source never names the
  target.
- **Unchanged:** a `field: "model"` refusal marks the model select; the 409 `instance-profile-model-listed`
  re-reads and the open form stops listing it; every other refusal goes in the section's alert; the
  session handling as today.

### 1.5 Success and close

- **201:** the form closes as today; the status names the copy: `instance-profile-model-added-copied`
  ("{0} added from {1}.", {1} the pair name) instead of `instance-profile-model-added`, whose second
  sentence ("It runs with llama.cpp's defaults…") would be false of a copy. The focus lands on the new
  row's link, the NotConverged rows and the Restart offer answer as today (the copy is a
  re-rendering write like any).
- **Cancel or Escape:** the form closes as today and the choice resets to the defaults radio, the pair
  to none, both errors to none; no focus move (today's `closeAdd`).

## 2. States

| State | What shows |
|---|---|
| form open, source read pending | the form as today: no radio, no CopyField |
| read failed, malformed, or no named pair | the same; reopening retries (1.2) |
| read answered with pairs, defaults checked | the radio (defaults checked), the CopyField hidden |
| copy checked | the CopyField shown: choose option first, the pairs after |
| pair selected | the select shows the pair; the radio stays on copy |
| the empty check | `field-error-choose` under the copy select, marked, focused |
| 422 `field: "from"` | the refusal's words under the copy select, marked, focused; the pair kept |
| the add in flight | both buttons and the copy select `aria-disabled`; the model select as today |
| 201 with a copy | the form closed, the status `instance-profile-model-added-copied`, the focus on the row |
| 201 plain | as today (`instance-profile-model-added`) |
| Cancel / Escape | closed, everything reset, no focus move |

## 3. Texts (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `instance-profile-models-source-defaults` (new) | `llama.cpp's defaults` |
| `instance-profile-models-source-copy` (new) | `Another model's settings` |
| `instance-profile-models-copy-from` (new) | `Model entry to copy` |
| `instance-profile-models-copy-hint` (new) | `Every placement and memory setting of that entry is copied.` |
| `instance-profile-models-copy-choose` (new) | `Choose a model entry` |
| `instance-profile-model-added-copied` (new) | `{0} added from {1}.` |

Reused unchanged: `model-profile-start-from` ("Start from"), `field-error-choose` ("Choose one."),
`instance-profile-model-added`, `api-no-instance-profile-named`, `api-no-instance-profile-model`,
`api-other`. The two radio labels follow the family (`server-source-defaults` "llama-server's
defaults"; `instance-profile-source-copy` "A copy of another instance profile"): the first names the
source's state, the second the source's content. No em-dash.

## 4. Acceptance criteria

1. **81.1 The fieldset.** After the `+`, the form holds, in this document order: the Model profile
   field, the `fieldset` named "Start from" (`model-profile-start-from`, a `span.field-label` the
   fieldset names, holding the two radios), the CopyField, then one `.save-actions` row with Add (primary)
   and Cancel. The two
   radios are native, in a wrapping row, named by their visible labels: `llama.cpp's defaults` (checked
   on open) and `Another model's settings`; the copy radio is in the DOM only when the source list
   holds at least one named pair. `StartFromRadios` and `CopyField` are reused; no new component,
   class or token.
2. **81.2 The read.** Opening the form sends one `GET /api/profiles/instance`; closing sends none more,
   and reopening sends one again. While it is pending, after a failure or a malformed body (including a
   401/403), or when no pair is named: no copy radio, no CopyField, the form exactly as today, and no
   failure text anywhere. After a 201 or a remove on the page with the form closed, no read is sent
   until the next opening.
3. **81.3 The list and the select.** With rows A (models m1, m2) and B (model m3), all named: the
   select offers, in order, `A · m1`, `A · m2`, `B · m3` (names as the row's `name` else the names
   store's instance map; model names from the store's model map), the choose option
   `Choose a model entry` first with an empty value; a pair whose profile or model has no name is not
   offered. The select's label is `Model entry to copy`, its About opens the hint of section 3, and it
   is the `CopyField`: hint, error under it, `aria-invalid` with the error.
4. **81.4 Switching.** Checking the copy radio and picking a pair, then checking the defaults radio:
   the pair is kept (checking copy again shows it), no focus moves on either switch, nothing is sent,
   and the CopyField stays mounted behind `hidden` while the defaults radio is checked.
5. **81.5 The checks and the bodies.** Add with no model chosen: `field-error-choose` under the model
   select, focused after it renders, nothing sent (unchanged). Copy checked with the choose option:
   `field-error-choose` under the copy select, `aria-invalid`, `aria-describedby` it, focused after it
   renders, nothing sent; with a model unchosen as well, the model check wins (DOM order). A plain add
   posts `{model}`; a copy posts `{model, fromProfile, fromModel}` with the selected pair's ids and
   nothing else. While the add is in flight the copy select is `aria-disabled` and keeps its value on a
   refusal, as the model select.
6. **81.6 The source refusals.** A 422 `{key: "no-instance-profile-named", field: "from"}` shows
   `api-no-instance-profile-named` under the copy select, marks it (`aria-invalid`, described by the
   error) and focuses it once rendered; the radio stays on copy and the pair is kept. The same with
   `{key: "no-instance-profile-model", field: "from"}` shows `api-no-instance-profile-model` with {0}
   the selected pair's model name (not any arg the reply carries). Another key with `field: "from"`
   shows `api-other`. A `no-instance-profile-named` with no `field` still shows today's words for the
   target profile. The `field: "model"` refusal, the 409 re-read and the alert refusals behave as
   today.
7. **81.7 Success.** A 201 closes the form; a copy's status is `instance-profile-model-added-copied`
   filled with the model name and the pair name, a plain add's `instance-profile-model-added`; the
   focus lands on the new row's link; the NotConverged rows and the Restart offer answer as today.
8. **81.8 Close.** Cancel and Escape close the form and reset the radio to the defaults, the pair to
   none and both errors to none, with no focus move (today's `closeAdd`).
9. **81.9 Strings.** The six keys of section 3 exist with those texts and no em-dash;
   `fe/src/test/bff.ts` copies them; no added key is unused.
10. **81.10 Accessibility.** The fieldset is a group named by its legend and the radios are named by
    their visible labels ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
    [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value),
    [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)); arrow keys move between the two radios and
    switching moves no focus and submits nothing
    ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard),
    [3.2.2](https://www.w3.org/TR/WCAG22/#on-input)); the tab order is the model select, the radios,
    the shown copy select, Add, Cancel, the hidden select taking no tab stop
    ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)); the select has its visible label
    ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)); each error is text under its
    control with the control marked and focused
    ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
    [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)); the option texts are names, never ids
    (28).
11. **81.11 Responsive.** From 45em the legend sits in the label column and the two radios run in one
    row in the control column; below it the label sits above and the radios wrap; at 320 px the select
    is full width and a long pair name cuts in the closed select; no sideways scroll at 320 px and at
    320 px with 200 % text
    ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
    [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)); the review measures the rows and centres in
    the three engines at 1280 and 320 px.
12. **81.12 The checks and the old tests.** The UX state of section 5 passes in Chromium, Firefox and
    WebKit at 1280 and 320 px, light and dark, axe clean, no sideways scroll; the state
    `instance-profile-add` passes unchanged (its `main form select` is still the visible model select,
    first in the DOM); the 26.8 add tests of `fe/src/InstanceProfiles2.test.tsx` pass unchanged (their
    helper rejects the list route, so no radio renders).

## 5. UX check (`fe/ux/check.js`)

One new state after `instance-profile-add`, no stub change (the stub's pool and names already serve
the read):

- `instance-profile-add-copy`: `session=admin`, `#/profiles/instance/office`; expects the page heading
  `office` and the `+`; opens: click `IP_ADD`, then click `main form input[type="radio"] >> nth=1`
  (the copy radio), then `main form select >> nth=1` (the CopyField's select, shown once checked). The
  check reads it at 1280 and 320 px, light and dark, and at 320 px with 200 % text and 1.4.12, as
  every state.

`instance-profile-add` and `instance-profile-remove` keep their selectors and pass: the form's first
`main form select` is the visible model select, and the hidden CopyField is out of the accessibility
tree (axe) and out of the hit testing (the click chain).

## 6. Out of scope

A copy action on an entry that exists (add time only, `PLAN.md` step 17); a subset of the entry's keys;
entries of other nodes (step 14's hub mode); the entry page; a failure line or Read again for the
source read (1.2); the bff route (S17c), the CLI flag (S17d) and the docs (S17f); the New model
profile, server profile and instance profile create forms (their Start from is unchanged, 53.7).

## 7. Tests that change

New: `fe/src/InstanceProfiles81.test.tsx` (the 12 criteria; the pool rows and the names through
`fe/src/test/bff.ts`, `instanceProfiles` named). Changed: `fe/src/test/bff.ts` (the six strings'
copies). Unchanged and required green: `fe/src/InstanceProfiles2.test.tsx` (26.8), `fe/src/strings.test.ts`,
`fe/ux/check.js` beyond the one new state.

## Questions for the user (overnight defaults, to confirm)

1. The radio labels: "llama.cpp's defaults" and "Another model's settings" (the family's shape: the
   source's state, then the source's content), over "A copy of another model entry".
2. A failed source read shows nothing (the copy radio is simply absent; reopening the form retries)
   over a failure line with Read again: the plain add is unaffected and a line for a choice the page
   cannot offer is chrome.
3. The success line of a copy, "{0} added from {1}." with the pair name ("Qwen3-27B added from coder ·
   Qwen3-27B."), over keeping today's line, whose second sentence would be false of a copy.