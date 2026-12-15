# Brief 87: the instance profile pages' polish (PLAN.md step 30)

Criteria are numbered **87.n**; test names cite them so (`87.9`). No em-dashes anywhere. The user
ordered these items on 2026-12-15 after step 29 (brief 86): the designer's advice, now a brief. Six
sub-slices, small enough for the small coder: **87f** (the UX check's reset, first, 3 criteria),
then two chains that can run side by side, **87a then 87b** (the Models table and its alert, both in
`fe/src/InstanceProfilePage.tsx`) and **87c then 87d** (the entry page, both in
`fe/src/InstanceProfileModelEntry.tsx`), and **87e** (two hints, strings only) beside any of them.
Chains share `fe/src/index.css`, `fe/src/strings/en_US.json` and `fe/ux/check.js`: each sub-slice
edits its own rules, keys and states only.

## 0. What exists, verified

- The Models table (`.instance-profile-models`, `InstanceProfilePage.tsx` ~1650-1730): three
  columns, name (the id link), Placement (86b: `ctx 32768 · CUDA0, ROCm0 · 2 more`, parts split by
  an `aria-hidden` " · " and a visually hidden ", "), Actions (Duplicate, minus). Rules in
  `fe/src/index.css`: `th:last-child, td:last-child` is `width: 1%; white-space: nowrap; text-align:
  end` (~1042); `td.unlisted-cell` overrides it for the alert row (~1053); at <480 px
  `th:first-child, td:first-child` break anywhere (~1168); `td:nth-child(2)` is `overflow-wrap:
  anywhere` (~1176); at the narrow block the cells take `--space-2` padding (~866).
  The 86c screenshots (`build/ux-review/86b/placement-320.png`) show a long model name broken over
  six lines: the first column is what is left of 288 px after the Placement text and two buttons.
- The unlisted alert (`unlistedNotice`, `InstanceProfilePage.tsx` 1553-1582): a `p role="alert"`
  holding the sentence `instance-profile-duplicate-unlisted` with the copy's link and the reason
  `{1}`, and a Sign in button on a 401. The reason is the add's own words. Only one asks the user to
  act: `api-no-model-profile-named`, "The model profile was deleted elsewhere. Open the list of all
  model profiles again to see them as they are." (the same key serves the model profile pages, so it
  stays as it is there). The other reasons (`api-no-instance-profile-named`,
  `api-no-instance-profile-model`, `api-instance-profile-model-listed`,
  `instance-profile-duplicate-add-unknown`) state a fact.
- The entry page's cards: `EntryCards.tsx` `entryCards()` puts a Common card first (86d) with the
  keys of `COMMON_KEYS` in the order 86.21 gave (`ctx-size`, `parallel`, `batch-size`,
  `ubatch-size`, `cache-type-k`, `cache-type-v`, the GPUs fieldset `device`, `n-gpu-layers`); the GPU
  distribution card keeps the model file's facts line and Split mode, its intro is
  `instance-profile-entry-gpu-intro` (EntryCards 271). Cards fold; `reveal(key)` opens the card of a
  key (`InstanceProfileModelEntry.tsx` 1141); `jump(id)` focuses a heading (1148).
- The copy control (86e): `CopyControl` (`InstanceProfileModelEntry.tsx` 691-780), the panel is
  `div.confirm-group role="group"`. `.confirm-group` (`index.css` ~3468) is a margin and a sticky
  rule made for a table cell: it has no surface, border or padding, so the panel is a heading and
  fields floating on the page. Selects take their content's width (`index.css` ~2587).
- K-cache type and V-cache type (`model-profile-k-cache-type-hint`,
  `model-profile-v-cache-type-hint`, `en_US.json` 937 and 939) have a hint only; **no About** exists
  for them on the model profile page, nor did one in the history of the strings file (`git log -S`
  on `k-cache-type-about` finds nothing). A row's About does not exist at all: only cards have one
  (`CardFields.about`, `Field.tsx` `Hint`). Nothing was lost in the move to Common: the hint travels
  with the row.
- `fe/ux/check.js` `load()` (7163) resets a long list of stub keys before each state; `inst`,
  `key`, `pool`, `removable` and `unfit` are not in it, so a state that sets one leaks it to the next.
  Stub defaults (`fe/ux/stub.py` `STATE`): `inst=active`, `key=withheld`, `pool=short`,
  `removable=0`, `unfit=0`.

### Decisions (the designer's)

1. **(a) One DOM text twice, switched by CSS, not a table made of blocks.** Putting `display: block`
   on `td` or `tr` loses the table semantics in some engines (playbook: `display: flex` on a `td`).
   Below 480 px the Placement column (`th` and `td`) is `display: none` and the same text sits in the
   first cell under the name; from 480 px the in-cell copy is `display: none`. Exactly one is in the
   accessibility tree at any width (both `display: none` toggles). The column header a screen reader
   would lose is carried by a visually hidden prefix in the in-cell copy (the column's own words),
   so the line is read "Placement: ctx 4096, CUDA0, ROCm0" (1.3.1:
   https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships). The `th` is hidden with its
   `td`, so no header is left pointing at nothing. The alternative, a `grid` on `tr` with ARIA roles,
   is rejected: the roles must then be repeated on every row, and a rendering bug of one engine hides
   the table.
2. **(b) A part is an `inline-block`, not `nowrap`.** The user asked for `nowrap` parts. `nowrap`
   cannot wrap at all, so a list of eight GPUs (`CUDA0, CUDA1, ROCm0, ...`) would run out of the cell
   and the box would scroll at 320 px (1.4.10). An `inline-block` with `max-width: 100%` is whole
   while it fits (it moves to the next line as a block), and only when it is wider than the line does
   it wrap inside, at its ", " or anywhere (`overflow-wrap: anywhere`). Same look in every ordinary
   case, no overflow in the extreme one. (A reasoning from CSS 2.1 inline-block layout; the probe
   87.8 proves it in the three engines.)
3. **(c) The control is a link to the model profiles list, and the reason stops asking.** The page
   already re-reads its own data and the names when the add fails (`onChanged()`, `names.read()`), so
   a "re-read" button would do nothing the page has not done. What the user can usefully do is look at
   the model profiles, where the copy is or is not. The reason words for this one refusal are given
   by the page (a fact); a link row under the alert is the way out, for every unlisted alert.
4. **(d) Common's order and a summary, not a smaller card.** The card holds eight things the user
   changes most, so it is tall by purpose; what makes it harder than it must be is that GPU layers,
   the layer count, sits after the GPU list (the biggest block) and that the GPU card's sentence
   sends the reader to a card he cannot see from there. Layers moves up beside the numbers, a one-line
   summary makes the GPU card readable alone, and its intro links to the GPUs.
5. **(e) No new About.** The hints are the About of these rows (every row's text is its hint); a row
   About would be a new pattern for two rows. The one missing thing is the choices and their cost
   (87e adds one sentence to each hint, a proposal; see the question).

## 87f. The UX check resets five more stub keys (do this first)

**87.1** `load()` in `fe/ux/check.js` appends to its default query the five keys and their stub
defaults: `inst=active`, `key=withheld`, `pool=short`, `removable=0`, `unfit=0` (the order of the
string does not matter; each appears once).
**87.2** The new stub key of 87a (`placement`, below) is added to the same query with its default,
when 87a lands (the reset is part of its slice: "every new stub key resets in `load()`").
**87.3** After the change the whole matrix is run once: a state that relied on a leaked value fails
on its own text wait; each such state gets the key in its own `set` (never a default changed). The
report lists them.

## 87a. The Models table at 320 px: Placement under the name, parts whole

A state with a long name and a long GPU list is needed: the stub gains `placement=long` (default
`default`): the coder profile's first row is named with the 64-character `LONG_LABEL` and its entry
has `device` of six ids (`CUDA0, CUDA1, CUDA2, ROCm0, ROCm1, ROCm2`), `ctx-size 4096` and two more
keys, in both the page's reply and the entry route (`fe/ux/stub.py`).

**87.4 The in-cell copy.** The first cell of every data row holds, after the id link, a
`span.placement-inline` (a `block`-level box under the link, `--muted`, `font-size` as the cell's) with
the same parts as the Placement cell (one builder, not two), preceded by a `.visually-hidden` span
with the text of `instance-profile-models-column-placement` and ": " (no new key). A row with no keys
shows the muted `instance-profile-placement-default` there as the column does.
**87.5 The switch.** From 480 px (`min-width: 480px`): `.placement-inline` is `display: none`, the
column is as 86b left it. Below 480 px (`max-width: 479px`, as the existing rule): `th:nth-child(2)`
and `td:nth-child(2)` are `display: none` and `.placement-inline` is shown. Tests read the rules in
`index.css` (jsdom applies no CSS); the browser probe is 87.8. Both rules sit AFTER the base rules of
the same selectors (playbook: a media block above its base loses).
**87.6 Rows that span.** The confirm row, the Duplicate form row and the unlisted alert row (all
`colSpan={3}`) still span the whole table at 320 px (their cell's width equals the table's).
**87.7 The parts.** Each part (`ctx 4096`, the GPU list, `N more`) is `span.placement-part` with
`display: inline-block; max-width: 100%; overflow-wrap: anywhere`, in both copies. The separator
stays `aria-hidden`, written `U+00A0 · U+00A0` (a no-break space on BOTH sides of the dot: a plain space after it is collapsed at the end of an inline-block and the next part then touches the dot, measured in the three engines at 1280 px in the review): the
dot stays at the end of its line and a line never starts with it. The visually hidden ", " after each
part but the last stays. The cell text of 86b (`ctx 32768 · CUDA0, ROCm0 · 2 more`) is unchanged
but for U+00A0 before each dot: the 86b tests compare after replacing U+00A0 with a space (name them
in the report: `Placement86b*`).
**87.8 UX check and probe.** State `instance-profile-placement` (existing, `session=admin`,
`#/profiles/instance/coder`) keeps its text expectation; new state
`instance-profile-placement-long` (`set: 'session=admin&placement=long'`, same hash) with a probe
`placement-stacked`, run at 320 and 1280, in the three engines:
- at 320: the Placement `th` and `td` are not rendered (`getClientRects().length === 0`) and
  `.placement-inline` is; at 1280 the reverse;
- at 320: the first cell's id link has at most 4 lines (link height / line-height), a part that fits
  the cell's content width has ONE line (`ctx 4096` always; the six-id GPU list may wrap, each of its
  lines not wider than the cell), and no line of the cell starts with "·" (the first character of
  each line box via a `Range` over the text, or the dot span's `offsetLeft` greater than the part's
  left);
- the `.table-scroll` box's `scrollWidth <= clientWidth` (existing `instanceProfileModelsNarrow`).
Look at the 320 screenshot in the review: the text waits miss clips (86c).
**87.9 Accessible name.** A table-aware read at 320 (the `th` hidden with its column): axe passes
`td-has-header` and `th-has-data-cells` in the state (the existing axe pass of the check; name the
rule that fires if any, and say so in the report instead of weakening the CSS).
**87.10 Screen reader.** At 320 the first cell is read "<name link>, Placement: ctx 4096, CUDA0,
ROCm0, 2 more, <buttons in their cell>"; at 1280 the column header "Placement" announces the cell and
the in-cell copy is not read. (1.3.1.)
**87.11 Frozen pins.** `fe/src/Reflow.test.ts` R1.8's class list gains `placement-inline` and
`placement-part` (amended by 87), and R1.1's overflow-wrap list gains the `.placement-part` rule
(brief 87's reason in its text). Nothing else in the sheet changes.
**87.12 Out of scope.** The Actions cell stays nowrap/1% (`td:last-child`), its buttons keep their
size; no new column widths; the model profiles list's own table is not touched.

## 87b. The Duplicate's unlisted alert gets a control

**87.13 The reason stops asking.** In the page's second call of the Duplicate (the one with the
`no-model-profile-named` entry, `InstanceProfilePage.tsx` ~1503) its `words` are
`t('instance-profile-duplicate-gone')`; the shared `api-no-model-profile-named` stays as it is for
the other pages.
**87.14 The control.** After the alert's paragraph (and before the Sign in button when there is
one), inside the same `td.unlisted-cell` (or after the table, in the one place the alert shows,
86.15), a paragraph `p.unlisted-actions` with a link `instance-profile-duplicate-open-list` to
`#/profiles/model` (`route.ts` 36). It is a plain link, no button look: it navigates. It is always
there while the alert is, for every reason. Its id is `${fieldId}-copy-list`.
**87.15 The Notice look.** The alert paragraph becomes `p.notice[role="alert"]` with the
`triangle-alert` icon and ONE `span` holding the sentence and its link (`.notice` is a flex row: the
icon, one run of text; playbook trap), so it reads as the page's other notices
(`fe/DESIGN.md` Notice). The `td.unlisted-cell` rule keeps `white-space: normal; text-align: start;
width: auto`; the `.notice` does not add a second border inside a cell border at 320: if the
screenshot shows a double frame, the cell has `padding` only and the notice carries the frame (the
cell has none today, `td` only has the row line).
**87.16 Focus.** Unchanged: the focus goes to the copy's link (`${fieldId}-copy-link`) as before
(86.15); the new link is the next Tab stop, then Sign in. The alert's role stays on the paragraph
(4.1.3: https://www.w3.org/WAI/WCAG22/Understanding/status-messages); the link row is outside it, so
a screen reader reads the alert, then finds the link by Tab.
**87.17 Strings** (new):
- `instance-profile-duplicate-gone`: "The copy was deleted elsewhere."
- `instance-profile-duplicate-open-list`: "Open the model profiles list"
**87.18 320 px.** The notice wraps inside the cell; the link row wraps; no sideways scroll; the icon
stays on the first line of the text.
**87.19 UX check.** The existing `instance-profile-duplicate-unlisted` state also expects the link
`Open the model profiles list` inside the alert's cell; a new state
`instance-profile-duplicate-unlisted-gone` (stub `dup=gone`, which makes the second call answer 422
`no-model-profile-named`) expects the words "The copy was deleted elsewhere." and that the page has no
"Open the list of all model profiles" text. Reset `dup` is already in `load()`.

## 87c. The entry page's Common card, GPU layers before the GPUs, the GPU summary and its link

**87.20 Order.** `COMMON_KEYS` order becomes `ctx-size`, `parallel`, `batch-size`, `ubatch-size`,
`cache-type-k`, `cache-type-v`, `n-gpu-layers`, then the GPUs fieldset (`device` with
`tensor-split`). Reason: the layer count is a number like the five before it and one line; the GPU
list is the card's tallest block and goes last, so everything the user sets by typing is above the
long part. Nothing else about the rows changes (86.25). Tab order and the jump list follow.
**87.21 The one-line summary.** The GPU distribution card (after its intro, before Split mode) shows
`p.gpu-summary` with `instance-profile-entry-gpu-summary`: "Now: {0}", `{0}` built from the draft
as the form holds it (it follows every edit): the checked GPUs in their order, "CUDA0 60%, ROCm0
40%". Rules:
1. two or more GPUs checked and an explicit split: each id, a space and its share of the total, the
   shares rounded to whole numbers by the largest remainder so they add up to 100;
2. one GPU checked, or no explicit split: the ids only, joined by ", " ("CUDA0, ROCm0");
3. no GPU checked: the paragraph is not drawn (the Common row's own hint says what then runs);
4. the weights are the form's (the ratios, or the block counts under split mode layer: the share
   of the total either way).
The "%" and the ids are not language (they stay in the code). It is not a live region (no chatter
while typing); `aria-describedby` of the GPUs fieldset names nothing new.
**87.22 The intro's link.** `instance-profile-entry-gpu-intro` becomes "How this model is split
across the GPUs. Which GPUs, and how much each holds, are set in {0}." with `{0}` a button of the
class `text-link` (a NEW class: no border or background, `--accent` colour, underline, `font: inherit`,
min-height 24 px, `padding: 0`; a button because the route is a hash and `#id` cannot jump; 2.5.8
https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum, an inline sentence target is
exempt) whose text is `instance-profile-entry-gpu-intro-link`: "Common". Pressing it opens the Common
card (`reveal('device')`), scrolls to and focuses the GPUs fieldset's first checkbox (the first
control of the row; with no GPU in the list, the fieldset's legend, made focusable by `tabindex=-1`
only in that case). The sentence splits on `{0}`; the button's name is "Common" in its context
(2.4.4 https://www.w3.org/WAI/WCAG22/Understanding/link-purpose-in-context), the whole sentence is
the paragraph.
**87.23 Strings.** New: `instance-profile-entry-gpu-summary` ("Now: {0}"),
`instance-profile-entry-gpu-intro-link` ("Common"); changed value: `instance-profile-entry-gpu-intro`
(above). The two entry-page tests that read the GPU intro (`InstanceProfiles3.test.tsx` ~710-721,
`NamesPagesV2b2.test.tsx` ~469) are updated, not duplicated.
**87.24 Frozen pins.** `Reflow.test.ts` R1.8's class list gains `text-link` and `gpu-summary`.
**87.25 UX check and probe.** State `instance-profile-entry-common` (existing) gains, in a probe
`common-order`: the `n-gpu-layers` input's top is above the GPUs fieldset's top, and the summary
paragraph's text equals the expected (stub values: `S[...]` with `?.replace`); a new state
`instance-profile-entry-gpu-link` (click the link in the GPU card's intro, with the Common card
folded by a `script` step first: expect the Common heading's `aria-expanded` true and the focused
element is the first GPU checkbox, read after a `wait`).
**87.26 320 px.** The summary wraps, `overflow-wrap: anywhere` (a long id); the card keeps its width.

## 87d. The "Copy settings from another entry" panel has a container

**87.27 The box.** The panel (`div` of `CopyControl`) gets the class `entry-copy-panel` besides
`confirm-group` and the look of the Download panel (`.download-panel`): `--bg` surface, `1px solid
transparent` border (the edge that survives forced colours, brief 06), `--radius-card`, the card
shadow as the lifted boxes, `padding: var(--space-4)`, `margin-top: var(--space-3)`; `min-width: 0`.
Its children keep their spacing (`> * + * { margin-top: var(--space-2) }`) and its `h3` takes no top
margin. The `.confirm-group` sticky and `max-width: 100cqi` rules (a table cell's) do not apply: this
panel is in the page, so `.entry-copy-panel` sets `position: static; max-width: none`.
**87.28 The select.** `.entry-copy-panel select { min-width: min(16rem, 100%) }`, so an entry named
`a` is not a 3-character box; it never exceeds the panel (320 px: the panel's content box is
256 px, 16rem is 256).
**87.29 Unchanged.** Every behaviour, id, focus and string of 86e (86.28 to 86.37).
**87.30 Frozen pins.** `Reflow.test.ts` R1.8's class list gains `entry-copy-panel`.
**87.31 UX check.** State `instance-profile-entry-copy` (existing) expects, in a probe
`copy-panel-box`: the panel's computed `border-radius` is not 0 and its `padding-left` is at least
16 px, the select's width is at least 256 px at 1280 and equal to its parent's content width at 320,
and `scrollWidth <= clientWidth` of the document. Take both screenshots and look at them.

## 87e. The cache types say what the choices cost (strings only; needs the user's yes)

**87.32** `model-profile-k-cache-type-hint` and `model-profile-v-cache-type-hint` gain one sentence
each before their "Default:" line, the same words in both except for the half: "q8_0 takes about half
the memory of f16, q4_0 about a quarter." (sizes follow llama.cpp's block formats: 8.5 and 4.5 bits per
value against 16; the quality cost is not stated, it is the model's and the user's to measure). The
hint's other lines (V needs flash attention; Flag) are unchanged. The K and V cache rows are only on the
entry page of an instance profile's model (the model profile page no longer has them: found by the
tester), so only that page changes.
**87.33** The tests that pin these two strings (grep `k-cache-type-hint` in `fe/src`) are updated, not
duplicated; no markup or style changes.
(Source for the sizes: llama.cpp's `ggml` quantisation block sizes, `ggml-common.h`
(`block_q8_0`: 34 bytes per 32 values; `block_q4_0`: 18 bytes per 32); the coder checks them in the
clone `build/linux/llama.cpp` before the text is written, and says if they differ.)

## Order and parallelism

1. **87f** first (3 criteria; the others reset on top of it).
2. In parallel: chain **87a, then 87b** (`InstanceProfilePage.tsx`, 9 and 7 criteria); chain **87c,
   then 87d** (`EntryCards.tsx`, `InstanceProfileModelEntry.tsx`, 7 and 5 criteria); **87e** (2
   criteria) beside either.
3. One UX matrix run by the designer at the end (`check.js`, `timeout --foreground --kill-after=30
   3300`), and the review with screenshots at 1280 and 320.

Counts: 87f 3, 87a 9 (87.4 to 87.12), 87b 7 (87.13 to 87.19), 87c 7 (87.20 to 87.26), 87d 5 (87.27
to 87.31), 87e 2 (87.32, 87.33). The numbers run 87.1 to 87.33.

## Questions only the user can answer

1. 87.15 and 87.14: is a link to the model profiles list the right control? (Recommended: yes; a
   re-read button would do what the page has already done.)
2. 87e: add the memory sentence to the K and V hints? (Recommended: yes; it is the one fact that
   makes the choice. If no, drop 87e: there is nothing lost to restore.)
3. 87.7 uses `inline-block` parts, not `nowrap` as asked. Recommended: keep it; it differs only when a
   GPU list is too long for the line, where `nowrap` would overflow the table at 320.

## Out of scope

`moe-cache-mib` stays not editable; copying across instance profiles; showing `parallel` in the
Placement cell; a row About; a smaller Common card (it holds what is changed most); any bff change.
