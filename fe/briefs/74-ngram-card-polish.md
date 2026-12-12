# Brief 74: the n-gram groups' polish (the three follow-ups of brief 43)

Criteria are numbered **NP.n**; test names cite them so (`NP.4`). One slice, 11 criteria. Builds on
briefs 42 (NG) and 43 (n-gram groups hidden while unticked) and 46 (the intro's drafter list). It
turns the "Follow-ups" at the end of `fe/briefs/43-ngram-card-follow-ups.md` into criteria. No bff or
API change: the save, its keys and its answers are as today.

## 0. What exists (main at cf07d2c6)

- `fe/src/ModelProfileCards.tsx`: the card `speculative-decoding` (1146) draws `introLines` from
  `model-profile-speculative-intro` (`p.intro`); its groups (`GroupRow`, drawn by `ModelProfileRow`
  2569 to 2620) are an `h4` then a `div role="group" aria-labelledby=<h4 id>`. In an n-gram group the
  first row is an `NgramUseRow` (`ngramUse`, 297) drawn by `NgramField` (2913) as a `CheckboxField`
  (`fe/src/Field.tsx` 614): a `fieldset.field` whose legend is `In use`
  (`model-profile-ngram-in-use`) and whose checkbox's own text is `draft with <type>`
  (`model-profile-ngram-use-toggle`). The rest of the group sits in the wrapper
  `#model-profile-group-<type>-fields` (`ngramGate`, 336).
- Measured on the built page (`build/ux-review/b74/m74.js`, the UX stub, Chromium, Firefox and
  WebKit, light): each In use fieldset is 64 px tall at 1280 px and 80.7 px at 320 px, under an `h4`
  26.35 px tall, 4 px above it; the box sits in the control column (x 577 at 1280 px) while the `h4`
  starts at x 313; the open card body is 1135 px tall at 1280 px and 1620 px at 320 px. The intro is
  622 px wide at 1280 px (17 px Atkinson Hyperlegible Next, line height 26.35 px) and runs **4 lines**
  at 1280 px and 11 at 320 px, in all three engines; at 1280 px its first line breaks inside
  `draft-` / `dspark`.
- A save refused on a field of an unticked group (the page's range check, or a 422 naming the field)
  shows the group, puts the error under the field and focuses the group's box (43 1.7,
  `ModelProfilePage.tsx` 2093 and 2271), whose `aria-describedby` names the field's error. Nothing on
  screen near the box says why the focus is there. After a mouse click on Save the box draws no focus
  ring: Selectors 4 tells the browser not to indicate focus on an element a script focuses when the
  element focused before did not indicate it
  ([Selectors 4, :focus-visible heuristics](https://drafts.csswg.org/selectors-4/#the-focus-visible-pseudo));
  so the user sees the group open, an error far below, and no link between them.

## 1. The design

### 1.1 The box goes into the group's heading (follow-up 1)

Each n-gram group's heading line becomes the group's switch: the checkbox, then the type, on one
line, where the `h4` is today. The `In use` legend row goes. One row less per n-gram group (five on
every card, six with an unknown entry): about 340 px less at 1280 px and 425 px less at 320 px
(estimate from the row heights measured above; the review measures it). The switch reads as the
group's own, and the name a screen reader hears for it is the name the user sees.

Markup of an n-gram group (the four known ones, `ngram-cache` and each unknown entry):

```
<div class="subgroup">
  <div class="group-head [changed]">
    <h4 id="model-profile-group-<key>">
      <label class="check">
        <input type="checkbox" id="model-profile-spec-type:<type>-control"
               aria-expanded aria-controls aria-describedby aria-invalid ...>
        <type>
      </label>
    </h4>
    [ngram-cache only: the About toggle, after the h4, outside it]
  </div>
  <div role="group" aria-labelledby="model-profile-group-<key>">
    [ngram-cache only: its hint panel, id model-profile-spec-type:ngram-cache-hint]
    [unknown only: p.note id model-profile-group-<type>-note]
    [the box's own error, p.field-error id model-profile-spec-type:<type>-error]
    [the refused line of 1.3, p.field-error id model-profile-group-<type>-refused]
    [ChangedText id model-profile-spec-type:<type>-changed (visually hidden)]
    [known types with fields: the wrapper #model-profile-group-<type>-fields, as today]
  </div>
</div>
```

- `<key>` is the group key of today (`ngram-mod` ... `ngram-cache`, `ngram-unknown-<type>`), so the
  `h4` ids do not move. An `h4` may hold a `label` and an `input` (its content model is phrasing
  content: [HTML, the h1 to h6 elements](https://html.spec.whatwg.org/multipage/sections.html#the-h1,-h2,-h3,-h4,-h5,-and-h6-elements)).
- The checkbox's **accessible name is the type alone** (`ngram-mod`), its visible label, so the name
  equals the visible text ([2.5.3 Label in Name](https://www.w3.org/TR/WCAG22/#label-in-name)); the
  intro (1.2) says what ticking does. The `h4`'s name and the group's name stay the type, not the type
  twice: checked on this markup with Playwright's `ariaSnapshot` in Chromium, Firefox and WebKit
  (`build/ux-review/b74/acc.js`: heading `ngram-mod`, checkbox `ngram-mod`, group `ngram-mod`). That
  is Playwright's own name computation, not a screen reader's; NP.1 pins it in jsdom too, and the
  review listens with Orca if one is at hand.
- Every id, `aria-expanded`, `aria-controls` and the wrapper of 43 1.4 stay as they are; the box's
  `aria-describedby` keeps today's ids and order, with the refused line's id (1.3) placed right
  before the field error ids 43 1.7 adds.
- `ngram-cache` keeps its About (`model-profile-ngram-cache-hint`), its toggle after the `h4` on the
  head line, outside the heading (so the heading's name stays `ngram-cache`), its panel the first
  thing under the line. No other n-gram group has an About (43.2).
- An unknown entry's order becomes: head line (box and type), then `p.note`, then the box's error.
  The box's `aria-describedby` still starts with the note's id (43.3).
- Changed, not saved: the head line carries the accent bar the `.field.changed` rule draws (same
  border, same place in the card's side padding), spanning the head line's height; the box's
  description ends with `model-profile-spec-type:<type>-changed` as today (17 U17e).
- **The Draft model group is unchanged**: a plain `h4` `Draft model` (its switch is the picker in
  Assets, 43 1.4).

Layout (preference, measured in the review):

- `.group-head`: a flex row, `align-items: center`, `gap: var(--space-2)`, `flex-wrap: wrap`; the
  `h4` keeps its type size, weight and margins, so the head line is as tall as today's `h4`
  (26.35 px at 100 %) and the gap from it to the next line equals the Draft model group's gap from
  its `h4` to its first fieldset (4 px measured; no token is assumed).
- The checkbox (20 px, in a `.check` label at least 24 px high) starts at the `h4`'s left edge today
  (x 313 at 1280 px, the card's content edge at 320 px); its centre is within 1 px of the type text's
  line centre. The type text follows at `--space-2`.
- 1280 and 320 px alike: one line (the longest known type, `ngram-map-k4v`, fits 238 px with room).
  At 200 % text the About of `ngram-cache` may wrap under the `h4`; nothing scrolls sideways
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).
- Light and dark: the shared checkbox drawing and focus ring (`fe/DESIGN.md` 5.1, 5.2); the type in
  `--text` at weight 600, the heading's own; a disabled look never applies (the box is never
  disabled).

### 1.2 The intro in 3 lines at 1280 px (follow-up 2)

New text for `model-profile-speculative-intro`:

`Draft model applies to the drafter picked in Assets. An n-gram drafter drafts from the context, needs no draft model and can run beside one: tick it to run it and show its settings; unticked, they are hidden and saved as they are.`

How it was measured: `npm --prefix fe run build`, then `build/ux-review/b74/m74.js` (Playwright with
`fe/ux/stub.py`, the stub's model profile, the card opened by its toggle) set each candidate as the
`p.intro`'s text and divided its box height by its computed line height, in Chromium, Firefox and
WebKit at 1280 and 320 px:

| Text | chars | 1280 px lines (Cr / Fx / WK) | 320 px lines |
|---|---|---|---|
| today's | 291 | 4 / 4 / 4 | 11 |
| brief 43's proposal (`draft-simple` list) | 267 | 4 / 4 / 4 | 10 |
| the drafter list kept, shortest tried | 248 | 3 / 3 / 3 | 9 |
| **adopted** | 230 | **3 / 3 / 3** | 8 |

The adopted text's third line ends 497 px (Chromium) and 449 px (Firefox, WebKit) into the 622 px
line: 125 px or more of headroom, so a browser's own metrics do not push it to 4. It drops the list
of drafter types: the Assets card's Drafter is where a drafter is picked and named, the list broke
across a line inside `draft-dspark`, and it is the part of the sentence that changes with llama.cpp
(brief 46 already had to change `draft-simple` to `draft-eagle3`). "Tick it" points at the box beside
each n-gram drafter's name (1.1); "In use" is no longer a word on the page. The last clause still
says why a hidden field counts as changed (43 1.6). The intro stays `p.intro`, `--muted`, the card
body's first element.

`model-profile-assets-read-only` names the `In use boxes`, which no longer exist: its last clause
changes (section 3).

### 1.3 After a refused save: a visible line under the box (follow-up 3)

**Option taken: the visible line, not a forced focus ring.** Why: the ring only says *where* the
focus is, and only to someone who looks for it; the line says *why* the group opened and what to do,
to every sighted user, mouse users included, who never needed the focus. A ring forced after a mouse
click also goes against the browser's own rule for script focus quoted in section 0, drawing a ring
the user did not ask for. The box keeps the shared `:focus-visible` ring unchanged.

- **When shown**: while the group's wrapper is shown because a field in it carries an error (43 1.7)
  **and** the box is unticked as edited. That is: after a range check or a 422 on a field of an
  unticked group. Ticking the box hides the line (the fields are enabled, the errors stay under
  them); unticking again while an error stands shows it again; the line goes with the errors (the
  next save clears them).
- **Markup**: `<p id="model-profile-group-<type>-refused" class="field-error">` with the
  `circle-alert` icon first (`fe/DESIGN.md` 5.2 Error), inside the `role="group"` division right
  under the head line (after the unknown note and the box's own error when present, before the
  wrapper). Not a live region: the bar's alert already speaks (`save-refused-at` or the check line,
  unchanged).
- **Text** `model-profile-ngram-group-refused`: `A setting below was refused: an unticked drafter's settings are still saved, so correct it or tick its default box.`
- **Screen reader**: the focus lands on the box as today; the box's `aria-describedby` names this
  line's id before the field error ids, so a reader hears the type, checkbox, not checked, expanded,
  this line, then the field's error text ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
  [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)). The box itself gets no `aria-invalid`
  (it is the switch, not the field: `fe/DESIGN.md` 5.2 Error, "the switch is never marked").
- **Layout**: one line under the head line at 1280 px, wrapping under its icon at 320 px (the
  `field-error` rule); `--danger` on the card background in both themes (its pair is measured in
  `fe/DESIGN.md` 5.1); the focused box stays out from under the sticky Save bar
  ([2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)).

### 1.4 What must NOT change

- The save: `spec-type` composition, the hidden fields' values sent as edited, no new key, no request
  on tick or untick (42 NG.4, NG.6; 43 1.5).
- Every id the page, its tests and the UX check use: `model-profile-spec-type:<type>-control`, its
  `-error`, `-changed`, the wrapper `model-profile-group-<type>-fields`, the `h4` ids, the unknown
  note's id; `aria-expanded` and `aria-controls` as 43.4.
- Focus: ticking moves none; a refusal on a hidden field focuses the box (43 1.7); a 422 on
  `spec-type` focuses the box 42 NG.8 picks.
- The changed count (43 1.6), the 409 rebase (43.9), the Draft model group (heading, off note,
  disabled fields), `ngram-cache`'s About text, the unknown note's text, the instance profile model
  entry page (no n-gram groups).

## 2. States

| State | What shows |
|---|---|
| read, type listed | head line: box ticked, `aria-expanded="true"`; fields shown |
| read, type not listed | head line only, box unticked, `aria-expanded="false"` |
| ticked or unticked, not saved | head line's changed bar; wrapper follows at once; no request |
| unknown entry held | head line (box ticked), the note, no About |
| check or 422 on a hidden field | group shown, box unticked, refused line under the head line, error under the field, focus on the box |
| the same, box then ticked | refused line gone, fields enabled, error still under the field |
| 422 on `spec-type` | the box's own error under its head line (42 NG.8) |
| 409 rebase | boxes per 42 NG.9, wrappers follow |
| loading | as today (no card body before the read) |

## 3. Texts (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `model-profile-speculative-intro` (changed) | `Draft model applies to the drafter picked in Assets. An n-gram drafter drafts from the context, needs no draft model and can run beside one: tick it to run it and show its settings; unticked, they are hidden and saved as they are.` |
| `model-profile-ngram-group-refused` (new) | `A setting below was refused: an unticked drafter's settings are still saved, so correct it or tick its default box.` |
| `model-profile-assets-read-only` (changed) | `The Project URL cannot be changed here yet; it stays as the file has it. The Drafter follows the draft model picked above, and the N-gram drafters follow the boxes beside their names under Speculative decoding.` |
| `model-profile-ngram-in-use` | removed |
| `model-profile-ngram-use-toggle` | removed |

Unchanged: `model-profile-ngram-cache-hint`, `model-profile-ngram-unknown-hint`,
`model-profile-draft-model-group`, `field-changed`, `save-refused`, `save-refused-at`. No em-dash.

## 4. Acceptance criteria

1. **NP.1 Head line.** With the card open (`spec-type = ngram-mod,draft-mtp`), each of the five known
   n-gram groups has an `h4` with its id of today whose only control is a checkbox with id
   `model-profile-spec-type:<type>-control`, inside a `label` in the `h4`; the checkbox's accessible
   name is exactly `<type>`; the `h4`'s name and its `role="group"` division's name are exactly
   `<type>`; no `fieldset` named `In use` and no text `In use` or `draft with` is anywhere in the card.
2. **NP.2 Attributes kept.** 43.4 holds with the new names: `ngram-mod`'s box has
   `aria-expanded="true"` and `aria-controls="model-profile-group-ngram-mod-fields"`, the three
   unticked known boxes `aria-expanded="false"` and their wrappers `hidden`; `ngram-cache` and an
   unknown box have neither attribute; the wrapper is a sibling after the head line, never inside the
   `h4`.
3. **NP.3 ngram-cache's About.** `ngram-cache`'s About toggle is a button outside its `h4` and on the
   same head line (its box's centre and the toggle's centre within 4 px vertically at 1280 px); it
   opens `model-profile-ngram-cache-hint` under the head line, and the box's `aria-describedby` names
   `model-profile-spec-type:ngram-cache-hint` as today. No other n-gram box has an About.
4. **NP.4 Unknown entry.** `spec-type = ngram-mod,ngram-foo` (43.3's case): group `ngram-foo` has
   the head line (box named `ngram-foo`, ticked), then `p.note#model-profile-group-ngram-foo-note`
   with `model-profile-ngram-unknown-hint`, in that document order; the box's `aria-describedby`
   starts with the note's id; after the 422 on `spec-type` (stub `specput=1`) the box's error
   `#model-profile-spec-type:ngram-foo-error` follows the note.
5. **NP.5 Changed bar.** Ticking `ngram-simple` puts class `changed` on its `.group-head` and ends
   the box's `aria-describedby` with `model-profile-spec-type:ngram-simple-changed`; unticking back
   to the read removes both; focus stays on the box; no request is sent (43.5).
6. **NP.6 Intro.** The card body's first element is `p.intro` with the text of section 3.
7. **NP.7 Refused line, check.** 43.8's range case (`0` typed in Lookup n-gram of `ngram-simple`,
   untick, Save): `#model-profile-group-ngram-simple-refused` is a `p.field-error` with the text of
   `model-profile-ngram-group-refused`, inside the group's `role="group"` division and before the
   wrapper; the focus is on `ngram-simple`'s box, whose `aria-describedby` names, in this order, the
   refused line's id and `model-profile-spec-ngram-simple-size-n-error`; the box has no
   `aria-invalid`; the line has no `role`.
8. **NP.8 Refused line, 422 and its life.** The same with a 422 `{field: "spec-ngram-simple-size-n"}`
   (43.8's second case): the line shows. Then ticking the box removes the line (and its id from the
   box's description) while the field's error stays; unticking shows it again; a successful save
   removes it. The line never shows in a group whose box is ticked, nor in a group with no error.
9. **NP.9 Untouched.** 43.6, 43.7 and 43.9 pass unchanged (values kept and sent, count, rebase); the
   Draft model group still has a plain `h4` `Draft model` with no checkbox in it.
10. **NP.10 Strings.** The keys of section 3 have those texts; `model-profile-ngram-in-use` and
    `model-profile-ngram-use-toggle` are gone from `en_US.json`, `fe/src/test/bff.ts` and the code; no
    em-dash.
11. **NP.11 UX check** (`fe/ux/check.js`, section 5): the four `model-profile-ngram*` states and the
    probe `ngram` as amended pass in Chromium, Firefox and WebKit at 1280 and 320 px, light and dark,
    axe clean, no sideways scroll.

## 5. UX check (the tester amends `fe/ux/check.js`)

States: the four of brief 43 section 5 stay, their selectors unchanged (the ids do not move). The
probe `ngram` (`ngramCard`, 5300) changes:

- **replaces** the 42 NG.12 "`.field-label` centre within 1 px of its checkbox" check: at 1280 px each
  n-gram box's centre is within 1 px of the vertical centre of its `h4`'s box, and its left edge is
  within 1 px of the Draft model `h4`'s left edge;
- **replaces** the "gap from the `h4`'s bottom to its first fieldset's top" check: in each shown
  wrapper the gap from the `.group-head`'s bottom to the wrapper's first fieldset's top equals the
  Draft model group's `h4`-to-first-fieldset gap within 1 px;
- **replaces** the unknown group's order check: `.group-head`, then `p.note`, tops increasing;
- **adds**: at 1280 px `p.intro`'s height divided by its computed line height is at most 3 (rounded);
- **adds**: in `model-profile-ngram-hidden-error`, `#model-profile-group-ngram-simple-refused` is
  displayed, its top below the head line's bottom and above the wrapper's top, and its right edge
  within the card body (320 px included);
- keeps the rest (hidden wrappers `display: none`, `aria-expanded` against the wrapper, focus on the
  box and not under the Save bar, the Draft model `h4` one line at 320 px).

## 6. Accessibility

- The switch is a native checkbox labelled by the visible type, inside the heading of the group it
  switches, so heading navigation lands on it and its name is what is seen
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name),
  [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)); `aria-expanded` on a checkbox is allowed
  ([WAI-ARIA 1.2](https://www.w3.org/TR/wai-aria-1.2/#aria-expanded)). Tab order per group: the box,
  `ngram-cache`'s About, then the shown fields ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
- Target: the `.check` label is at least 24 px high and activates the box
  ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
- The refused line is on screen and in the box's description (3.3.1, 3.3.3); the focus ring stays the
  shared `:focus-visible` one ([2.4.7](https://www.w3.org/TR/WCAG22/#focus-visible)).
- 320 px and 200 % text: no sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

## 7. Out of scope

A switch in the Draft model group's heading; a visible verb beside the type (`draft with`); naming
the refused field in the refused line (the field's own error is just below it, in the shown group);
a forced focus ring; the instance profile entry page; Assets beyond the one text of section 3.

## 8. Tests that change

`grep -l "draft with\|In use\|ngram-in-use\|ngram-use-toggle\|speculative-intro\|assets-read-only" fe/src`:
at main `fe/src/NgramDrafters42.test.tsx`, `NgramCard43.test.tsx`, `DraftersOnly46.test.tsx` (46.11
pins the intro), `ModelProfileCards5.test.tsx`, `ModelProfileSave16.test.tsx`,
`FocusScroll50Refusal.test.tsx`, `FilePickers38F.test.tsx`, `ModelSource22E.test.tsx`,
`NoHf49.test.tsx`, `DeleteFiles48c.test.tsx` (the last ones may only match the unrelated
`delete-file-in-use`: check each), `fe/src/test/bff.ts` (strings copy) and `fe/ux/check.js`. A box
queried by name `draft with <type>` is now queried by name `<type>` (exact). Criteria of earlier
briefs this one changes: 42 NG.1 and NG.12 (the `In use` group and its layout), 43.1 (the intro
text), 43.2 and 43.3 (box names, the unknown order), 43.10 (strings), 43.12 (the probe), 46.11 (the
intro text).

## Questions for the user

1. The intro drops the list of drafter types (`draft-mtp`, `draft-dflash`, `draft-dspark`,
   `draft-eagle3`) to fit 3 lines; the Assets card's Drafter remains where a drafter is picked
   (overnight default, to confirm).
2. The box's spoken name is the type alone (`ngram-mod`), the intro saying what ticking does, rather
   than a hidden `draft with` before it (overnight default, to confirm).
