# Brief 115: three small layout fixes (PLAN.md step 37, items 3 to 5)

The user ruled these three in (2026-12-18). Step 37 (3) and (4) are the designer's advice from briefs 102 to 104, and (5)
is step 31's advice about the "Add a model profile" form. Criteria are `CT115.N`; no test in `fe/src` or `fe/ux` uses
that prefix yet. **No new strings**: every text below exists already.

Measured before writing (Chromium and Firefox, stub `fe/ux/stub.py`, `fe/dist` built from the tree at 911ad611; the
scripts are in `build/ux-review/115/`):

- **(3)** At 320 px the Configurations table gives the Configuration column 122 px (106 px of content). The cells
  next to it are Enabled (60 px) and the actions cell (104 px: two 40 px buttons side by side, 88.12). As a result,
  `CUDA0, ROCm0` takes two lines, and the six-id list of `placement=long` takes six lines, one id per line.
- **(4)** A tile says "Strata instance" or "llama.cpp instance" in the same muted line (`p.tile-engine`, brief 102).
  The words are the only difference between the two kinds of tile.
- **(5)** The form is already placed right under the table: the `+` follows the table, and the form opens right after
  the `+`. The real problem is that it opens **out of view**. On the long page (`placement=long`, viewport
  1280 x 900), the `+` ends up near the bottom of the window after the press. The form (208 px tall) then shows only
  its top 20 px, and Add and Cancel are below the fold. At 320 px it is the same (form 289 px, 20 px in view). The
  focus stays on the `+`, as 83.1 pins. So the fix is "bring the opened form into view", not "move it".

## Part A. The Configurations table at 320 px (step 37 (3))

**CT115.1 The actions cell stacks below 480 px.** At widths under 480 px (`max-width: 479px`, the breakpoint of brief
96.10), each row's actions cell shows its two icon buttons one above the other:

- the copy button (`<row id>-another`) on top, then the minus;
- `--space-2` (8 px) between them;
- both against the cell's right edge (right edges within 1 px of each other);
- both still 40 by 40 px.

The DOM order, and with it the Tab order, is unchanged: copy, then minus. From 480 px the pair stays side by side, as
88.12 has it. The measured CSS goes in the existing `max-width: 479px` block, after the base rule
`.instance-profile-models .ot-add.ot-another` (the playbook's pitfall: a media block above its base rule loses):

```
.instance-profile-models td:last-child > button.ot-another {
  display: flex;
  margin: 0 0 var(--space-2) auto;
}
```

The cell is `white-space: nowrap` and there is no whitespace between the two buttons in the JSX, so letting the text
wrap would not stack them. The copy button has to become a block.

WCAG:
- [2.5.8 Target Size (Minimum)](https://www.w3.org/TR/WCAG22/#target-size-minimum): the 40 px boxes stay.
- [1.3.2 Meaningful Sequence](https://www.w3.org/TR/WCAG22/#meaningful-sequence): the reading order is unchanged.

**CT115.2 What that buys.** At 320 px with 100 % text:

- **Column widths.** The actions cell is 56 px wide (40 px plus 8 px padding on each side) and the Configuration
  column at least 166 px. Measured with the CSS of CT115.1 injected: 170 px in Chromium, 169 px in Firefox (122 px
  before).
- **Short GPU list.** In the Placement copy under the name, the two-id list (`CUDA0, ROCm0`, as in the coder
  profile's rows) is one line.
- **Long GPU list.** The six-id list of `placement=long` breaks only at the space after a comma, so no id is split
  across lines. It takes at most 3 lines (measured: 3; it was 6).
- **Row layout.** The stacked pair is centred in its row by the cell's `vertical-align: middle`: the pair's centre is
  within 1 px of the row's centre.
- **No sideways scroll**, at 320 px and at 200 % text.

WCAG: [1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4 Resize Text](https://www.w3.org/TR/WCAG22/#resize-text).

At 200 % text the column still narrows (the Enabled header word grows to 115 px). Measured with the fix: no sideways
scroll, nothing clipped. Shrinking it further is out of scope.

**CT115.3 What changes in the existing pins.**
- Brief 88's 88.12 says the pair "stays on one line at 320 px". It now holds from 480 px only. Also update the CSS
  comment of `.instance-profile-models .ot-add.ot-another`.
- Brief 87.8's `placement-stacked` probe is unchanged; its six-id list "may wrap" still holds.
- New probe `configurations-actions-stacked`, added to state `instance-profile-placement-long` (it keeps its own
  probes):
  - at 320 px:
    - the copy button is above the minus, with an 8 px gap (within 1 px);
    - their right edges match within 1 px;
    - the first column is at least 166 px wide;
    - every `.placement-part` that holds no id wider than its line keeps each id on one line (a `Range` over each id
      has a single client rect);
    - the two-id part of row 2 (`Qwen3-27B`) is one line;
  - at 1280 px: the two buttons share a top (within 1 px);
  - at both widths: no sideways scroll.
- `fe/src` test: jsdom applies no CSS, so the unit test reads the rule in `index.css`: it is inside the
  `max-width: 479px` block and after its base rule (the 87.5 way).

## Part B. A Strata mark on the Overview's tiles (step 37 (4))

**CT115.4 The mark.** On a Strata instance's tile, the engine line starts with a new icon, `Icon name="mountain"`
(lucide-static 1.74.0 `icons/mountain.svg`, ISC; one path, `m8 3 4 8 5-5 5 15H2L8 3z`). It is followed by the
unchanged words of `instance-engine` filled with the engine name: "Strata instance". Rules:

- A llama.cpp tile's line is unchanged: no icon.
- The line shows, as today, only when the node has two engines (`engines`).
- The icon is decorative, like every `Icon`: `aria-hidden`, `focusable="false"`, and the words beside it carry the
  meaning ([1.1.1 Non-text Content](https://www.w3.org/TR/WCAG22/#non-text-content), decorative). A screen reader
  still hears "Strata instance".
- Its colour is `currentColor`: the line's `--muted`, and under forced colours the system text colour, as `fe/DESIGN.md`
  "Icons" says.
- The icon is a second cue beside the words, never the only one
  ([1.4.1 Use of Color](https://www.w3.org/TR/WCAG22/#use-of-color) does not apply to a shape, but the same idea holds).

Why `mountain` (a preference): strata are rock layers, and a mountain is how a person draws them. `layers` already
means Model profiles in the nav, so a second meaning there would mislead.

**CT115.5 Layout.** The CSS goes after the `.tile-engine` rule:

```
.tile-engine:has(> .icon) {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}
```

Measured with this injected, in Chromium at 1280 and 320 px, light and dark, and at 200 % text:

- the line keeps its height (23 px at 100 %, 47 px at 200 %);
- the icon is 1.25em (19 px; 38 px at 200 %), and its centre is within 1 px of the text's centre;
- the gap is 8 px;
- no sideways scroll.

New probe `strata-tile-mark` in the existing states `instances-strata-tiles` and `instances-strata-pair`:

- the Strata tile's `.tile-engine` has `svg.icon[aria-hidden="true"]` as its first element child;
- no llama.cpp tile's line has one;
- at 100 % text the Strata line's height equals a llama.cpp line's height within 1 px;
- the icon's centre is within 1 px of the text's centre;
- no sideways scroll.

A `fe/src` test pins the icon on a Strata tile, its absence on a llama.cpp tile, and the line's text, unchanged.
`fe/src/Icon.tsx` gains `mountain`. Every test that lists the icon set or checks its path data gains it (the
HearthIcons family, `HearthH8a.test.ts`): name them in the report.

## Part C. The add form opens in view (step 37 (5), from step 31)

**CT115.6 Scrolled into view, focus kept.** When the `+` (`#instance-profile-models-add`) opens the form, the page
scrolls the form into view once, with `form.scrollIntoView({ block: 'nearest' })`, right after the form is in the
DOM (the `flushSync` of `openAdd`). This applies to every branch of the form: the select, add-none, the unnamed
branch, a failed read, and loading.

- **When the form fits the viewport:** after the press, the whole form is in view, its Add and Cancel row included.
  A form already in view does not move (`nearest`).
- **When it does not fit** (200 % text on a short window): its top meets the viewport's top.
- **Focus.** It stays on the `+` (83.1, unchanged). Tab from it reaches the form's first control, which is in view.
- **Repeat presses.** A press while the form is open does nothing (81.8, unchanged), and scrolls nothing.
- **Closing.** Cancel and Escape close as today, with no scroll call; the focus goes back to the `+` (88.28).
- **No smooth scrolling:** the page sets no `scroll-behavior`, so the jump is instant. That also honours a reduced
  motion preference: [2.3.3 Animation from Interactions](https://www.w3.org/TR/WCAG22/#animation-from-interactions)
  is AAA, but it costs nothing.

Why: a press that changes nothing the user can see reads as a dead button, and the form's own buttons are below the
fold ([3.2.2 On Input](https://www.w3.org/TR/WCAG22/#on-input) asks for no surprise; this removes one).

**CT115.7 Tests.**
- **`fe/src`** (jsdom has no layout): stub `Element.prototype.scrollIntoView` with a spy (as
  `BindChoice66e.test.tsx` does) and check that:
  - it is called once at the open, on the `form` named by `instance-profile-models-add-title`, with
    `{ block: 'nearest' }`;
  - a second press of the open `+` does not call it again;
  - Cancel does not call it;
  - the focus is still on the `+` (83.1's own test keeps passing unchanged).
- **UX check:** new state `instance-profile-add-long`, with `set: 'session=admin&placement=long'`,
  `hash: '#/profiles/instance/coder'`, and `opens: [{ click: IP_ADD, then: 'main form select' }]` (the add form's
  first select). It gets the probe `add-form-in-view`:
  - when the form's height is at most `innerHeight`, its top is at least 0 and its bottom at most `innerHeight` + 1;
  - otherwise its top is between -1 and 1;
  - `document.activeElement` is `#instance-profile-models-add`;
  - no sideways scroll.

  It runs at 1280 and 320 px, both themes, and the text modes.

## Out of scope

- Step 37's other leftovers (none left: (1) and (2) were done by brief 112).
- **(Proposal for a later slice.)** The same out-of-view open happens to every other form that opens in place at the
  end of a long page: New server profile, New instance profile, New model profile at the end of their lists, and the
  row's Add another Shadow form. If the user agrees, the fix of CT115.6 would become the rule of `fe/DESIGN.md` 5.2
  "Create form in place".
- The Strata mark anywhere but the Overview's tiles: the nav's instance links (all `box`), the instance page, the
  instance profile list.
- The Enabled column's width at 200 % text.

## Files

- `fe/src/index.css`: CT115.1, CT115.5.
- `fe/src/Icon.tsx`: `mountain`.
- `fe/src/Instances.tsx`: CT115.4 (the tile's engine line, about line 896).
- `fe/src/InstanceProfilePage.tsx`: CT115.6 (`openAdd`, about line 1409).
- Tests:
  - a new `fe/src/SmallLayout115.test.tsx`;
  - the icon set tests;
  - `fe/ux/check.js`: the probes `configurations-actions-stacked`, `strata-tile-mark` and `add-form-in-view`, and the
    state `instance-profile-add-long`.
- No stub change: `placement=long`, `engines=two&list=many` and `list=strata` exist.

## fe/DESIGN.md at review (proposed lines)

- **5.2 "Icon buttons of a list":** below 480 px, a table row's two icon buttons stack in their cell (copy above
  minus, `--space-2` apart, right-aligned), giving the name column the width (brief 115).
- **Icons:** `mountain` marks a Strata instance's tile, beside its engine words (brief 115).
- **5.2 "Create form in place":** an in-place form that opens below the fold is scrolled into view (`nearest`), the
  focus staying where the form's pattern puts it (brief 115; the instance profile's add form only, until the user
  rules on the rest).
