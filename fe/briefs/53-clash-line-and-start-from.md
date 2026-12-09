# Brief 53: the clash line's size and place, the create form's choices stacked, the models folder refusal's words

Criteria are numbered **53.n**; test names cite them so (`53.4`). No `53.` id exists in `fe/src`
(grep, 2026-12-09). One small slice, 9 criteria, no bff change. `PLAN.md` 13f "Next: follow-ups in
one small slice": the design advice 3 to 5 of the 19d-F1 review (brief 41) and the two leftovers of
DL1 (brief 39, section 7).

## 0. What exists (main at 9cb23721, measured in Chromium at 720, 900, 1024, 1100, 1280 and 320 px)

- **The clash line** (`fe/src/Field.tsx` `ElsewhereLine`, 124 to 156): `p.field-hint.field-elsewhere`,
  then the `.secondary.field-elsewhere-use` button "Use this value". `field-hint` sets `--fs-sm`
  (14 px), so the value in it, a path or `key = value` the user compares with the control right
  above it (`--fs-body`, 17 px, monospace), reads three sizes smaller than the control
  (`build/ux-review/f1/shots/chain-1280.png`). The other lines of the same pickers (the folder's count
  status, `model-file-kept`, `draft-plain-kept`, the GPUs card's read lines) are body size.
- **Under the button**: the field's after-block children are grid items 4 px apart (`.field` row gap
  `--space-1`, `fe/src/index.css` 1796). In the file pickers the next line is the folder's count
  status ("4 files in the models folder match.", `fe/src/ModelSource.tsx` 879), 4 px under Use this
  value (`build/ux-review/f1/shots/pick-1280.png`), so the status reads as the button's caption.
  Browse sits 8 px under its combobox, the lines after a radio group 16 px.
- **The GPUs field** (`fe/src/GpuSplit.tsx` 655 to 808, the entry page only since IP3b): its clash
  line is the fieldset's last child, after every row, the checked ones first and then the unchecked
  ones, Auto and Even, the errors and "Changed, not saved." With three GPUs and one checked, "Changed
  elsewhere to ROCm0." sits under the two unchecked rows, 150 px from the checked row it is about
  (`build/ux-review/f1/shots/entry-chromium-1280-light.png`).
- **The create form's Start from** (`fe/src/NewModelProfile.tsx` 626 to 665): three radios, "A model
  file", "A Hugging Face repo", "A copy of another model profile" (the last only while the pool holds
  a profile), in one wrapping row. Measured: one row at 1280 px; **two plus one** at 720, 1024 and
  1100 px (labels 117, 184 and 263 px wide in a 616 px column less two 12 px gaps at 1024 with the
  nav beside); one per line at 320. At 1024 and 1100 the legend is centred in the label's 40 px
  min-height while the first radio line is 26 px high: the same 7 px offset DL1 fixed on the pickers.
- **The stacking rule DL1 added** (`fe/src/index.css` 1920 to 1928,
  `.source-picker > fieldset.field:not(.hf-quants) > .field-control:has(> label:nth-child(3))`)
  matches nothing since brief 49: the draft picker has two choices (None, A model file). The
  create form never matched it (its picker is not in a `.source-picker`).
- **`pai`'s text** (`crates/core/strings/cli.toml` 591, `node-models-dir-refused`): "ModelsDir =
  `{0}` is refused: it must be an absolute path with no ;. The manager uses ...". The bare `;` before
  a full stop is the stray punctuation DL1 removed from the web's twin. Both texts name the semicolon
  only, while the check also refuses `#` (`crates/core/src/checks.rs` 1780 to 1796, `node_models_dir`:
  `value.contains([';', '#'])`).

## Items dropped or changed since PLAN was written

- None dropped. Brief 49 removed the page's Hugging Face choices but not the clash line on the three
  file pickers (DESIGN.md 5.2 "Clash line"), the GPUs field or the create form's three choices, so all
  five items still apply.
- **Changed premise, item "stacked as DL1 stacks the draft's"**: the draft no longer stacks (two
  choices since brief 49), and the dead rule above is removed by this slice; the create form's three
  choices stack by a rule of their own (53.5). They no longer wrap at 1280, but they do at 1024 and
  1100, widths a laptop has.

## Design choices (and why)

1. **The whole clash line at body size, still `--muted`**, not the value alone. It is an action line
   the user must read and compare with the value right above it, not an About hint; a 17 px value in a
   14 px sentence would give the line two sizes. The pickers' other lines are already body size, so
   the box reads as one column of body text (**preference**). Contrast: `--muted` already passes 4.5:1
   at the smaller size ([1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum)); the UX check's axe
   pass confirms it.
2. **8 px under Use this value**, as Browse sits under its combobox: a button and the text after it
   then read as two things, not as a button and its caption
   ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships), the visual grouping matching the
   structure; **preference** for the size).
3. **The GPUs clash line above the rows**, after the card's read lines (detecting, as of, blocks)
   and right before the list, whose checked rows lead it: the sentence sits next to the rows it is
   about, and Use this value comes right before the first checkbox, the control its press focuses
   (F1.7), so the focus moves one step, never back up the page
   ([2.4.3 Focus Order](https://www.w3.org/TR/WCAG22/#focus-order)). Why not between the checked and
   the unchecked rows: the list holds GPU rows and nothing else (GD1.4), and an item inside it would
   be announced as a list item.
4. **The create form's source choices stack, always**, three or two (the pool empty): a choice that
   decides which block of the form follows is a list to scan, and one per line never wraps two plus
   one at any width or text size (DESIGN.md "Radio group"). The server and instance profile create
   forms' Start from (two short choices, `StartFrom.tsx`) keep their row. The legend sits on the first
   line from 45em, as on the pickers (DL1 decision 4).
5. **The refusal says the rule the check applies**: a semicolon or a number sign, in words, `#` named
   in parentheses where no punctuation follows it; the web text and `pai`'s keep their own form (the
   web's sentence with the section and file, `pai`'s `key = value`), the same rule.

## 53. Criteria

53.1 **The clash line's size.** Each clash line (`p.field-elsewhere`, every field of the model profile
     page and the entry page: the generic fields, the three file pickers, the GPUs, the Tensor rules)
     drops the class `field-hint` and keeps `field-elsewhere`; its text and its monospace value render
     at `--fs-body` (computed 17 px at 100 % text), colour `--muted`, its margins as today. jsdom: the class; the UX check: the size (section 3).

53.2 **8 px under Use this value.** Wherever a visible box follows Use this value inside the same
     field or picker box (the folder's count status with text, `model-file-kept` or another kept line,
     Retry, Sign in, an error, the GPUs list), its top is 8 px (within 1 px) below the button's bottom.
     Where the button is the field's last visible box, the next field's top does not move (within
     1 px of today). An empty status line takes no room (38 F.11). UX check (section 3).

53.3 **The GPUs line above the rows.** On the entry page with a clash on the GPUs field, the clash
     line `#model-profile-device-elsewhere` and its Use this value button are the two siblings right
     before `ul.gpu-rows`, after every read line of the card (`model-profile-gpu-detecting`, the as-of
     line, the blocks lines), and nothing of the line follows the list. Tab order: Use this value,
     then the first row's checkbox. Pressing it still sets the fresh value, removes the line and
     focuses the first row's checkbox (F1.7). The fieldset's `aria-describedby` is unchanged
     ("Changed, not saved." then the line's id, F1.6).

53.4 **The GPUs line in the control column** (UX check). At 1280 px the line's and the button's left
     x equal the first row checkbox label's left x (within 1 px); at 320 nothing scrolls sideways.

53.5 **The create form's choices stack.** On the New model profile form, the Start from fieldset's
     `.field-control` carries the class `radio-list`; with the pool holding a profile (three choices)
     and empty (two), each label is on its own line, the labels share one left x (within 1 px) and two
     label boxes are 8 px apart (within 1 px), at 1280, 1024 and 320 px. The rule
     `.source-picker > fieldset.field:not(.hf-quants) > .field-control:has(> label:nth-child(3)) > label`
     is removed (it matches nothing since brief 49); the new rule is `.radio-list > label` with
     `flex-basis: 100%`. Radio labels stay at least 24 px high
     ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).

53.6 **The legend on the first line** (UX check). From 45em, the Start from legend's
     `span.field-label` centre y equals the first radio label's centre y (within 1 px) at 1280 and
     1024 px, by the padding DL1 decision 4 gives a picker's radio row
     (`calc((var(--control-h) - var(--lh) * var(--fs-body)) / 2)`), applied to `.radio-list` too.

53.7 **Nothing else moves.** The server and instance profile create forms' Start from keep their one
     row (no `radio-list`); the model profile page's pickers keep DL1.5 and 38 F.11's spacing (the
     `picker-geometry` probe passes unchanged); no state scrolls sideways at 320 px; axe finds nothing
     new.

53.8 **The web's refusal text.** `api-node-models-dir-refused` reads the new text below with the
     folder filled in (NS3b.5's Notice, DL1.7), with no `;` and no `#` in it but inside the parentheses;
     its copy in `fe/src/test/bff.ts` 266 changes with it.

53.9 **`pai`'s refusal text.** `node-models-dir-refused` in `crates/core/strings/cli.toml` reads the
     new text below. A `pai-core` unit test pins it through `strings::fill("node-models-dir-refused",
     &["relative/models"])`: the result contains `relative/models` and `semicolon`, and no ` ;`.
     (`cli.toml` is the coder's file: the designer proposes the text only.)

## 1. Texts

`fe/src/strings/en_US.json`:

| Key | English |
| --- | --- |
| `api-node-models-dir-refused` (changed) | `ModelsDir in the [Node] section of manager.ini reads "{0}", which is not an absolute path or contains a semicolon or a number sign (#), so the instances use the default models folder. Write an absolute path without either.` |

`crates/core/strings/cli.toml`:

| Key | English |
| --- | --- |
| `node-models-dir-refused` (changed) | ``ModelsDir = `{0}` is refused: it must be an absolute path without a semicolon or a number sign (#). The manager uses the default models folder instead.`` |

No other text changes: the clash line's keys (`field-changed-elsewhere`, `field-changed-elsewhere-unset`,
`field-use-elsewhere`, `field-use-elsewhere-for`) and the Start from keys stay.

## 2. Keyboard and screen reader

- The clash line's words, name and description are unchanged; only the GPUs field's order moves:
  Tab reaches Use this value before the rows, and its press lands on the first row's checkbox, the
  next Tab stop (53.3, [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). A screen reader in browse
  mode reads the line before the rows it describes.
- The stacked Start from is the same fieldset and radios: arrow keys move between the choices as
  before; nothing new is announced ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- Text at 200 % and 320 px: the line at body size wraps anywhere in its value (the existing
  `.field-elsewhere .mono` rule), no sideways scroll
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).

## 3. The UX check (`fe/ux/check.js`)

No new state: the three exist.

- `model-profile-rebased` (the Model file clash, Chat kwargs clash): a probe `clash-geometry`, at 1280
  and 320 px: 53.1 (computed `font-size` of each `p.field-elsewhere` equals that of a body `p` of the
  page, e.g. the Assets card's note) and 53.2 (Use this value's bottom to the next visible sibling's
  top in its field: 8 px within 1, here the folder's count status), element boxes only, never `Range`
  rects.
- `instance-profile-entry-rebased` (the GPUs clash): the same probe, plus 53.4 (the line's and the
  button's x against the first `ul.gpu-rows` label's x at 1280; 53.2 between the button and the list).
- `model-profiles-new` (the form opened, the stub's pool not empty, three choices): a probe
  `start-from-stack` for 53.5 and 53.6 at the check's widths (`WIDTHS`, 1280 and 320); 1024 px is
  measured by the designer's review script, not the check (no new width in `WIDTHS`).

## 4. Tests that change

- `fe/src/Rebase41.test.tsx`: any expectation of the GPUs line's place after the rows, or of the
  class `field-hint` on the line (278 expects `field-elsewhere` only: unchanged).
- `fe/src/DesignLeftovers39.test.tsx` DL1.7 and `fe/src/SettingsSystemGateway36b.test.tsx` NS3b.5 read
  the key through `en()`: no change beyond the strings file and the `bff.ts` copy.
- Tests that read the create form's Start from (`fe/src/NewModelProfile*.test.tsx`, brief 22 C): the
  radios and their order are unchanged; only the class is new.

## Out of scope

- The order inside a file picker's after-block (the clash line before the suggestions list): it
  holds, the list being closed while the line shows.
- The server and instance profile create forms' Start from (two choices, a row).
- The other rules of `node_models_dir` (surrounding space, a control character, empty): rare, and
  "an absolute path" already excludes empty.
- The leftovers of 19e-B listed in `PLAN.md` 19e (see the report).
