# Brief 39: design leftovers of 38F and NS3b (slice DL1)

Criteria are numbered **DL1.n**; test names cite them so (`DL1.3`). One small slice, 8 criteria, no
bff change. It polishes built code: the Assets card's three source pickers (brief 38, 38F) and one
text of the Settings System page (brief 36, NS3b). `PLAN.md` 13f "Next".

## 0. What exists (read on main at 093489d0, measured in Chromium, Firefox and WebKit)

The Assets card (`fe/src/ModelProfilePage.tsx` 2046 to 2155) stacks three pickers: the model source
(its own fieldset, 2052) and two `OptionalPickerView`s (`fe/src/OptionalPicker.tsx` 182 to 268), the
projector (legend `MMProj`, the `MMPROJ` constant) and the draft model (legend `Draft model`). Each
is a radio `fieldset.field` followed by `ModelSourceFields` (`fe/src/ModelSource.tsx` 715 on), a
status line and an alert. Seen at 1280 and 320 px (`build/ux-review/38f/shots/vis-*.png`), four
weaknesses:

1. **The same label twice.** `OptionalPickerView` passes its legend as `fileLabel`, so the projector
   reads `MMProj` over its radios and `MMProj` again over its combobox, and the draft `Draft model`
   twice. The draft's repo label `Draft model Hugging Face repo` takes two lines in the 248 px label
   column at 1280 and in the 238 px column at 320 (measured 53 px high, 3 engines).
2. **Uneven radio rows.** The draft's three radios wrap two plus one (`None`, `A model file` / `A
   Hugging Face repo`) at both widths. At 1280 its legend is centred in the label's 40 px min-height
   (`.field-label` in the 45em block, index.css 1918) while its first radio line is 24 px high, so the legend sits 6 px
   (7 in WebKit) below that line: legend centre y 360, radios 354. The one-line groups (Model, MMProj)
   line up because their control row is stretched to the same 40 px.
3. **The changed bar covers only the radio group.** `.field.changed::before` (index.css 1787) draws
   the bar inside the radio fieldset, so a changed picker is marked beside its radios and not beside
   the combobox, Browse, the repo field or the quants that are the change.
4. **Show quants is 4 px under its input.** Show quants and Search sit in the field's after-block
   (`ModelSource.tsx` 884), which follows the input's row at the field grid's `--space-1` row gap: 4
   px at 320 (input bottom 517, Show quants top 521), while Browse wraps in the input's own row at 8
   px and Search sits 8 px under Show quants. At 1280 the two-line label makes it 11 px. The two
   buttons need 358 px in a 358 px column (130 + 8 + 220), so they wrap at both widths; brief 38
   section 2's "one row of two buttons at 320 px" never held and is amended below.

And from the NS3b review: `api-node-models-dir-refused` reads "... which is not an absolute path or
holds a ;, so ..." and "... with no ;.", where a bare `;` before a comma or a full stop reads as stray
punctuation.

## 1. Decisions

1. **Each control names what it holds; the legend names the question** (preference, matching the main
   picker, `Model` over `Model file` and `Hugging Face repo`). The projector's combobox is labelled
   `MMProj file`. The draft's two text fields show the main picker's visible labels, `Model file` and
   `Hugging Face repo`, under their legend `Draft model`, and keep their full names for assistive
   technology, `Draft model file` and `Draft model Hugging Face repo`, by the pattern `fe/DESIGN.md`
   already uses for a link that needs context: the visible words in an `aria-hidden` span, the full
   name in a `.visually-hidden` span beside it, inside the same `label`. Every visible word stays in
   the name, in order ([2.5.3 Label in Name](https://www.w3.org/TR/WCAG22/#label-in-name)), and no two
   controls of the page share a name ([2.4.6 Headings and Labels](https://www.w3.org/TR/WCAG22/#headings-and-labels)).
   Both visible labels take one line at 1280 and 320 px (measured by injection: 26 px high, 150 px
   wide). Why not `Draft model file` visibly: it repeats the legend right above it, the duplication
   this slice removes.
2. **One box per picker.** Each of the Assets card's three pickers becomes one `div.source-picker`
   holding, in order, its radio fieldset, the host's note (the projector's `mmproj-from-repo` line),
   its fields, its status line, its alert and its Sign in. The changed mark moves from the radio
   fieldset to that box, so the bar runs beside the whole picker. "Changed, not saved." stays the
   last description of the radio fieldset (`aria-describedby`, `fe/DESIGN.md` Changed mark): only
   the bar moves. The create form keeps its picker unwrapped (it marks no field).
3. **A group of three radios stacks.** The draft's three choices take one line each at every width,
   `--space-2` apart, as the quants do (`fe/DESIGN.md` Radio group: a list to scan). The two-choice
   groups (Model, MMProj) keep their row, which wraps one plus one at 320. Why not keep all on one
   row: three choices never fit the 358 px column, and two plus one reads as two groups.
4. **The legend sits on the first radio line** (from 45em, where the label has its own column): the
   radio group's control row gets block padding of half the difference between `--control-h` and one
   body line, `calc((var(--control-h) - var(--lh) * var(--fs-body)) / 2)` (8 px). A one-line group
   is then exactly as tall as today (40 px); a stacked group's first line lines up with its legend.
   Scope: the radio fieldsets inside `.source-picker` only, so no other page moves. Below 45em the
   legend is above the radios and nothing changes.
5. **The Hugging Face buttons sit `--space-2` under the repo field**, as Browse does under the
   combobox: the after-block's button row gets `margin-top: var(--space-1)` (4 px, added to the grid's
   4 px row gap). Measured by injection with decisions 1, 3 and 4: Show quants 8 px under the input
   and Search 8 px under Show quants at 1280 and 320 in the three engines; legend centre equal to the
   first radio's centre at 1280 (Firefox 361/361, the others 360/360).
6. **The text** (preference): "contains a semicolon" and "without a semicolon" say the character in
   words. `pai`'s line (`crates/core/strings/cli.toml` 590, `node-models-dir-refused`) keeps its own
   wording with the backquoted value; the two differ on purpose only in form, not in the rule.

## 2. Texts (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `model-profile-mmproj-file` (new) | `MMProj file` (the projector combobox's label and name) |
| `model-profile-draft-model-file` (new) | `Draft model file` (the draft combobox's name, in the visually hidden span) |
| `model-profile-model-file` (kept) | `Model file` (also the draft combobox's visible label, `aria-hidden`) |
| `model-profile-hf-repo` (kept) | `Hugging Face repo` (also the draft repo field's visible label, `aria-hidden`) |
| `model-profile-draft-hf-repo` (kept) | `Draft model Hugging Face repo` (now only the draft repo field's name, in the visually hidden span) |
| `api-node-models-dir-refused` (text changed) | `ModelsDir in the [Node] section of manager.ini reads "{0}", which is not an absolute path or contains a semicolon, so the instances use the default models folder. Write an absolute path without a semicolon.` |

The copy of `api-node-models-dir-refused` in `fe/src/test/bff.ts` 261 changes with it.

## 3. Acceptance criteria

Testable in jsdom: DL1.1, DL1.2, DL1.7. Geometry (DL1.3 to DL1.6, DL1.8) is CSS, which jsdom does not
apply: the UX check measures it (section 5).

1. **DL1.1 Labels.** On the model profile page with the Assets card open: the projector's combobox is
   named `MMProj file` and its visible label reads `MMProj file`; the draft's combobox is named `Draft
   model file` and its label's visible (not `aria-hidden`) text is `Model file`; the draft's repo
   field (draft source `A Hugging Face repo`) is named `Draft model Hugging Face repo` and its visible
   text is `Hugging Face repo`. The three Browse buttons are named, in order, `Browse files for Model
   file`, `Browse files for MMProj file`, `Browse files for Draft model file`; the draft's Search
   button keeps `Search Hugging Face for Draft model Hugging Face repo`. The legends stay `Model`,
   `MMProj`, `Draft model`. No two textboxes or comboboxes of the page share an accessible name.
2. **DL1.2 One box per picker, the mark on it.** Each of the three radio fieldsets has a parent
   `div.source-picker` that also contains that picker's text fields, its Browse, Show quants and Search
   buttons and its `role="status"` line. When a picker is changed, its `div.source-picker` has the class
   `changed` and its radio fieldset does not; the fieldset's `aria-describedby` still ends with the
   `field-changed` text. Unchanged, neither has it. The closed card's count is unchanged (`Assets 1
   changed` for one changed picker, 17 U17e.13).
3. **DL1.3 The bar beside the whole picker** (UX check). With the draft picker changed (its Hugging
   Face choice picked, the status line empty), the bar's top is within 1 px of the top of its legend's
   `span.field-label` box, its bottom within 1 px of the bottom of the lowest visible box among the
   picker's text field, its buttons, its kept line and its quant list, and its x is the x of the
   other fields' bars (`calc(-1 * var(--space-3))` from the box's start), at 1280 and 320 px.
   Sketch, to be measured: `.source-picker.changed { position: relative }` and a `::before` as
   `.field.changed::before` with `inset-block: var(--space-3)` (the fieldset's top padding and the
   last field's bottom padding, with the empty status line taking no margin, 38 F.11).
4. **DL1.4 Three choices stack** (UX check). The draft's three radio labels share one left x (within 1
   px), each on its own line, the gap between two label boxes 8 px (within 1 px), at 1280 and 320. At
   1280 the two choices of the Model group share one top (within 1 px), and so do the two of the
   MMProj group (each group one row; the two groups are not compared with each other).
5. **DL1.5 The legend on the first line** (UX check). At 1280, for each of the three pickers, the
   centre y of the legend's `span.field-label` box equals the centre y of its first radio label's box
   within 1 px. The Model and MMProj control rows stay 40 px high (within 1 px).
6. **DL1.6 The Hugging Face buttons** (UX check). For the main model's and the draft's Hugging Face
   choice, at 1280 and 320: Show quants' top is 8 px (within 1 px) below the repo field's bottom, the
   same as Browse below the combobox when it wraps; Search Hugging Face is 8 px below Show quants when
   it wraps, or on the same top with 8 px between when the two share a row.
7. **DL1.7 The refused folder's text.** NS3b.5's Notice reads the new `api-node-models-dir-refused`
   text with the folder filled in, and the Notice shows no `;`.
8. **DL1.8 Nothing else moves** (UX check). 38 F.11's spacing probe still finds 24 px (within 1 px)
   between pickers and from the draft picker to `Project URL`; no state scrolls sideways at 320 px;
   axe finds nothing new.

## 4. Tests that change

- `fe/src/FilePickers38F.test.tsx`: the names `browseMm`, `browseDraft` (51, 52: `... for MMProj
  file`, `... for Draft model file`), the comboboxes looked up as `MMProj` and `Draft model` (192,
  195), 38 F.10's title and expectations (921: `for Model file, for MMProj file, for Draft model
  file`). The legend checks (270 to 273) and the Search name (250) stay.
- `fe/src/ChangedMarks17eE2.test.tsx` 17 U17e.13 (292 to 330): the mark is read on the picker's
  `div.source-picker`, not on the fieldset; the fieldset's description stays.
- `fe/src/SettingsSystemGateway36b.test.tsx` 36 NS3b.5 reads the key through `en()`: no change beyond
  the strings file and the `fe/src/test/bff.ts` copy.
- Any test that finds the draft's repo label by `getByText('Draft model Hugging Face repo')` now finds
  the hidden span; find it by role and name instead.

## 5. The UX check (`fe/ux/check.js`)

- A probe `picker-geometry` on the state with the draft's Hugging Face choice picked (the one that
  clicks `A Hugging Face repo` in the draft fieldset, 1416 to 1440), at 1280 and 320: DL1.3 to DL1.6,
  reading element boxes (`getBoundingClientRect`), never `Range` rects. The bar is a pseudo-element:
  read the box's rect and `getComputedStyle(box, '::before')` `top`, `bottom` and `left` in px, and
  the bar's edges as the box's edges plus those. Selectors per the playbook: the legend as
  `fieldset:has(> legend :text-is("Draft model"))`, a field by its `.field` block, not by the radio
  fieldset.
- The main model's Hugging Face choice for DL1.6 needs a state with the model source's `A Hugging
  Face repo` picked in the Assets card; if none exists, add it beside the draft one.
- The existing selectors `button:has-text("Browse"):has-text("MMProj")` and `...:has-text("Draft
  model")` still match the new names; the `picker-spacing` probe keeps its pairs.

## 6. Accessibility (WCAG 2.2 AA)

- Names: decision 1 ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name),
  [2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels),
  [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)); groups by legends
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- The changed state is still text in the fieldset's description, the bar its visual twin, a border so
  it survives forced colours ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
- Radio labels stay at least 24 px high ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum));
  320 px with no sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).
- Focus order unchanged: legend's radios, then the field, Browse or Show quants and Search, then the
  next picker ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)); the wrapper takes no Tab stop.

## 7. Out of scope

The create form's Start from group (three choices that also wrap two plus one at 1280: a later polish,
same rule if the user wants it); widening the label column so the two Hugging Face buttons share a row
at 1280; the dialog's layout; `pai`'s text; brief 35's port refusals (`PLAN.md` 13e note).
