# Brief 17: the UX pass (slices U17a to U17g)

User direction (2026-11-21, translated): "In general use all the [React] features across the whole
GUI. At the moment it is very basic." This brief is the audit and the slices that follow from it. Build
them after C1 (brief 15) and before slice 17 of the plan, in the order of section 2. Each sub-slice has
at most 12 criteria, and test names cite them (`17a.3`). React features are a means, not a goal
(`fe/DESIGN.md` 5.3): a slice names the one it uses, or says none fits. Every accessibility rule of
`fe/DESIGN.md` stands.

## 0. How the audit was done

`npm --prefix fe run build`, then the UX stub (`fe/ux/stub.py`) driven by
`build/ux-review/ux17.js` in Chromium at 1280 px light and 320 px dark. Each page was shot settled and
while loading: every `/api/*` reply held 3 s, then every reply except `/api/session` held 3 s. The
shots are in `build/ux-review/ux17/`. The stub serves one model profile document, so the model
profile page was read in the code and in earlier shots (brief 14). Pages: sign-in, shell and nav,
Overview, instance page, Model profiles, model profile page, About, not found.

## 1. Findings, ranked by value to the user

1. **Loading shows nothing, or one line of text.** While the session read is pending, the whole page
   is the word "Loading…" under the header (`loading`). The Overview shows its heading and the
   "Instances" heading and nothing else: `Instances.tsx` returns `null` before its read answers, so
   that page has no Loading state at all, a gap against `fe/DESIGN.md` 6. The instance page, the list,
   the profile page and About each show one line ("Loading the model profiles…"), then jump to the
   full layout. On loopback this is a flash; on a slow manager (the server read waits on the manager)
   it is a blank page. **U17a.**
2. **The Model profiles list cannot be sorted.** It shows file order (switched-on profiles first,
   the GUI's order), filterable. With many profiles, finding one by engine or name means reading the
   whole table. **U17c.**
3. **The Overview tiles show tags as one comma-joined string.** Eight long tags make a tile a column
   of broken words (shot `overview-1280-light.png`), and these labels look nothing like the instance
   page's chips (brief 15). **U17b.**
4. **The Server form and the model profile page do not mark what changed.** The save bar says "You
   have unsaved changes." but not where. On the Server form, 25 fields over five cards, the user has
   to remember. **U17e.**
5. **Back loses the scroll position.** Every page change focuses the page heading
   (`App.tsx` ~202, ~385), which scrolls to the top. Back from a profile to a long list lands at the
   top, not on the row that was opened. **U17d.**
6. **About has no way to copy the versions** a bug report needs. They are monospace text to select
   by hand. **U17f.**
7. **No motion at all.** Content, chips and badges appear in one frame. That is calm, and also abrupt
   when a skeleton gives way to content. A short opacity fade, only under
   `prefers-reduced-motion: no-preference`, softens it. **U17g.**

Already good, so not changed: the sign-in page (art, intro, inline errors, pending button), the
filter (kept for the tab's life per user), the switches and Start at boot (already optimistic by
hand: `ModelProfiles.tsx` ~298, `InstancePage.tsx` ~656; moving them to `useOptimistic` would change
nothing the user sees, so it is a refactor for the coder's own time, not a slice), the run controls'
pending and timeout texts, the Unsaved changes dialog, the not-found page.

Asked and answered (section 4): Start/Stop on the Overview tiles, yes (U17h); code-splitting the
bundle with `React.lazy`, no.

## 2. Order

U17a, U17c, U17b, U17h (built). Left, refreshed 2026-12-03: brief 30 (N1, N2) first,
then U17e E1, U17e E2, U17d, U17f, U17g. File
overlaps: E1 before E2 (E2 uses E1's `Field` and `Card` parts; both touch `ux/check.js`); U17g after E1
(`index.css`); E1 and U17f both touch `en_US.json`, and E1, E2 and U17f `ux/check.js`; U17d
(`App.tsx`, `PageHeading.tsx`) overlaps none. The rest of this section is the first order.
Each stands alone. U17h follows U17b because both
change the tile and its tests; U17g comes last because it fades what U17a and U17b add.

## U17a. Skeletons while loading

React: none fits. The reads are not Suspense resources, so a 300 ms timer in state does the job.
**Rule** (`fe/DESIGN.md` 5.2 **Skeleton**, 6 Loading): while a page's first read is pending, the
page's loading text is its `role="status"`, rendered at once, now inside a `.visually-hidden` span.
After 300 ms pending, a skeleton in the page's shape shows (`aria-hidden="true"`). A fast reply
therefore shows no flash, and a slow one shows the layout to come. Blocks are `--surface` with a
transparent `--border-w` border (the edge forced colours draw) and `--radius`. They do not animate.

| Page | Status text (key) | Skeleton |
|---|---|---|
| Boot (session pending) | `loading` (kept) | in `main`: one `.skeleton` line 40 % wide (the heading), two `.skeleton-box` |
| Overview | `instances-loading` **new**: `Loading the instances…` | two `.tile` each holding three `.skeleton` lines |
| Instance page | `loading` (kept, the header's) and `server-loading` (kept) | three `.skeleton` lines (header), one `.card` holding a `.skeleton-box` |
| Model profiles | `model-profiles-loading` (kept) | three `.skeleton` lines in the table's place |
| Model profile page | `model-profile-loading` (kept) | two `.card` each holding a `.skeleton-box` |
| About | `about-loading` (kept) | four `.skeleton` lines |

CSS: `.skeleton { display: block; height: 1lh; max-width: 100%; background: var(--surface);
border: var(--border-w) solid transparent; border-radius: var(--radius) }`, plus
`.skeleton + .skeleton { margin-top: var(--space-2) }` and `.skeleton-box` the same with
`height: 8rem`. The 40 % width is `.skeleton:first-child` in the boot `main` only, or the coder's
equal. Heights in `lh` and `rem` follow text size (1.4.4).

1. **17a.1** `en_US.json` has `instances-loading` = `Loading the instances…`.
2. **17a.2** Overview with `GET /api/instances` pending: a `role="status"` holds
   `Loading the instances…` (inside a `.visually-hidden` element), and no tile shows.
3. **17a.3** Fake timers: before 300 ms no `.skeleton` or `.skeleton-box` is in the document; at
   300 ms the Overview's instances section holds two `.tile` elements each with three `.skeleton`,
   every skeleton element inside an `aria-hidden="true"` ancestor.
4. **17a.4** The same rule (status text at once, visually hidden; skeleton of section U17a's table
   after 300 ms) for the boot, the instance page, Model profiles, the model profile page and About,
   with each kept key's text unchanged.
5. **17a.5** When the read answers, whatever the answer (data, empty, each error key), the status
   text and the skeleton are gone in the same render, and `document.activeElement` is what it was.
6. **17a.6** No skeleton has a tab stop or text: `querySelectorAll('[aria-hidden="true"] *')` under
   the skeletons holds no focusable element and an empty `textContent`.
7. **17a.7** CSS: `.skeleton` and `.skeleton-box` declare the properties above; neither has an
   `animation` or `transition`; R1.8's class list gains `skeleton` and `skeleton-box`.

Tests that change: every test that finds a loading text by `getByText` keeps passing (the text is
still in the DOM). Tests that assert the Overview renders nothing while pending
(`Instances*.test.tsx`, if any) now expect the status. `fe/ux/check.js` gains a "loading" state
(replies held) for the UX check; the designer runs it.

### U17a review (designer, 2026-11-21)

- **Defect, the fill**: `--surface` (#f5efe6) on the page's `--page` (#f7f1e8) is all but invisible
  in light mode, so the boot skeleton, the instance header's lines and the Model profiles rows read
  as a blank page (dark mode shows them). The brief's token was wrong. Ruling: `.skeleton` and
  `.skeleton-box` take `--bg` (the card colour on the page); inside a `.card` or `.tile` (whose fill
  is `--bg`) they take `--surface`: `.card .skeleton, .card .skeleton-box, .tile .skeleton
  { background: var(--surface) }`.
- **Defect, the tiles**: the Overview's two skeleton tiles are not in a `.tiles` grid
  (`Instances.tsx` ~258), so they span the column, touching, and the answer replaces them with the
  grid of 15rem tiles: a jump in width and count. Wrap them in an element with class `tiles`.
- **Accepted**: the 40 % first line (`.skeleton:first-child`) everywhere `Lines` starts a shape. It is
  a heading in the boot, the instance header, a tile (the id) and About (the host), and reads as the
  table's head row in Model profiles. The heights (`1lh`, `8rem`): the content is always taller, so
  it grows downward from the same top and nothing above it moves. A jump downward is the
  content arriving, not a layout shift of what was read.
- Minor, coder's call: the instance header's last line touches the card box under it; a
  `margin-top: var(--space-2)` on a box after a line would match the lines' gap.

## U17c. Sort the Model profiles list

React: `useDeferredValue` for the filter text feeding the filtered and sorted rows (`memo` on the
table), so typing stays smooth on a long list ([react.dev](https://react.dev/reference/react/useDeferredValue)).
No criterion pins it; jsdom cannot see it.

**Rule** (APG sortable table, [APG](https://www.w3.org/WAI/ARIA/apg/patterns/table/examples/sortable-table/)):
the **Model profile** and **Engine** headers hold a native button with the header's text and an icon
(`arrow-up`, `arrow-down`, or `arrow-up-down` while unsorted, `aria-hidden`). The sorted column's `th`
has `aria-sort="ascending"` or `"descending"`; the others have none. Clicks cycle ascending,
descending, file order. Status is not sortable: switched-on first is already the file order's
grouping. Comparison: `localeCompare` with `{ sensitivity: 'base', numeric: true }`, ties in file
order. The sort is kept for the tab's life with the filter, and cleared at sign-out as the filter is
(`App.tsx` ~85, ~353). The filter's status line (`role="status"`, `.model-profiles-filter-status`)
announces the change; a later filter change replaces it with the count as today.

| Key | English |
|---|---|
| `model-profiles-sorted-asc` | `Sorted by {0}, A to Z.` |
| `model-profiles-sorted-desc` | `Sorted by {0}, Z to A.` |
| `model-profiles-sorted-file` | `In file order.` |

1. **17c.1** The three keys exist with that text; `Icon.tsx` gains `arrow-up`, `arrow-down`,
   `arrow-up-down` (lucide-static 1.74.0 path data, as the others).
2. **17c.2** The Model profile and Engine headers each hold one button named exactly
   `Model profile` / `Engine`; Status has none; no `th` has `aria-sort` at first; rows in file order.
3. **17c.3** One click on `Model profile`: rows by name A to Z (`Old-Coder`, `Qwen3-27B`,
   `Qwen3.6-35B-A3B-UD-Q4_K_XL`, `Swift-Flash-Next-Draft` for the stub's fixture, numeric
   collation); its `th` `aria-sort="ascending"`; status `Sorted by Model profile, A to Z.`; focus
   stays on the button.
4. **17c.4** Second click: Z to A, `aria-sort="descending"`, `Sorted by Model profile, Z to A.`.
   Third: file order, no `aria-sort`, `In file order.`.
5. **17c.5** Clicking `Engine` while sorted by name moves `aria-sort` to Engine's `th` (ascending)
   and removes it from the name's; ties keep file order.
6. **17c.6** Sort and filter combine (filter `qwen`, sorted descending: `Qwen3.6-…` before
   `Qwen3-27B`); typing in the filter shows the count text as today.
7. **17c.7** Switching a profile while sorted keeps the row where it is and focus on its switch.
8. **17c.8** Going to a profile and back keeps the sort; sign-out and a new sign-in start in file
   order.
9. **17c.9** CSS: `.model-profiles th button` is borderless, inherits the header's font and colour,
   at least 24 px high (H1a.12's list gains `.model-profiles th button: min-height: 24px`); no new
   class.

Tests that change: the list tests pinning the header cells' exact markup (`ModelProfiles.test.tsx`
column checks) now find the text inside a button.

### U17c review (designer, 2026-11-21)

In the browser (`build/ux-review/u17c.js`, `u17c-box.js`: Chromium, Firefox, WebKit, 1280 and 320
px, light and dark, 200 % text). Met: the two buttons and their names, the arrow icons
(`aria-hidden`), `aria-sort` and the cycle by click, Enter and Space, the numeric order on the stub's
fixture, Engine taking `aria-sort`, focus kept on the button with its ring, the status line (sort
sentence ahead of the count under a filter, the count alone after typing), 24 px buttons (43 px at
200 %), no page scroll sideways.

- **Defect, the width at 320 px**: the icon and its gap widen the nowrap header (`.model-profiles th`
  keeps `white-space: nowrap`), so at 100 % text the table, which fitted before, now overflows its
  scroll box by 12 to 15 px in all three engines: the Status switches are cut. Ruling:
  `.model-profiles th button { white-space: normal; text-align: start }`, so "Model profile" wraps
  above its arrow when the column is narrow. Checked: hiding the icon brings the overflow back to 0.
  **Fixed and re-measured**: overflow 0 at 320 px in all three engines, both themes, every switch
  whole; at 200 % the box scrolls 169 px, less than the 221 px of the table before U17c (a data
  table may scroll in its box, 1.4.10). Accepted.

## U17b. Tags as chips on the Overview tiles

React: none. **Rule**: the Tags fact of a tile (`.tile-facts dd`) holds a `ul.chips` (`role="list"`)
of fixed chips, the instance's own and the profile's alike (the tile does not tell them apart, as
today), in the order of `tags`. On a tile (`--surface`) a fixed chip is drawn with `--bg` fill and a
`--control` `--border-w` border (`.tile .chip`). Long tags follow brief 15 R3 (ellipsis, 15em wrap)
and R5 (the expanded pill on hover; a tile chip is not focusable: the tile's id link leads to the
page that shows them whole). Accessible text is unchanged in content: a list of the tags.

1. **17b.1** A tile with tags `edge, v2, gpu` shows in its Tags `dd` a list of three items `edge`,
   `v2`, `gpu`, no button inside; a tile with no tags shows no Tags row (as today).
2. **17b.2** No text `edge, v2, gpu` (comma-joined) remains on the tile.
3. **17b.3** CSS: `.tile .chip` declares `background: var(--bg)` and
   `border: var(--border-w) solid var(--control)`; the `.chip > span` rules of brief 15 R3 apply.
4. **17b.4** A 32-character tag on a tile at 320 px stays inside its tile (UX check state
   `overview-tiles`, no sideways scroll).
5. **17b.5** The tile's `dl` keeps its `dt`/`dd` pairs; the `dd` holding the list keeps
   `overflow-wrap: anywhere` (12 T1 layout).

Tests that change: `InstanceTags.test.tsx` T1.2 to T1.4 and `InstanceTiles.test.tsx`, which read the
joined text, now read the list items.

### U17b review (designer, 2026-11-21): accepted

Real browsers, `build/ux-review/u17b.js` against `fe/ux/stub.py` `list=many` and the built `fe/dist`:
Chromium, Firefox and WebKit at 1280 and 320 px, light and dark, 100 % and 200 % text (24 runs).
Every run: 13 `.tile .chip`, none past its tile, no sideways scroll, none focusable; fill `--bg`
and border `--control` in both themes (17b.3 met, `index.css` `.tile .chip`). The 31-character tags
are cut with the ellipsis in every run but the 1280 px 200 % ones, where the tile is wide enough.
Hovering a cut chip opens the pill in every run where one is cut: the whole label, wrapped
(`white-space: normal`), drawn over the next chip (`elementFromPoint` hits the pill), inside its tile
and the viewport, also at 320 px 200 % (236 by 168 px, three lines). So the gap the coder named, no
hover proof for `.tile .chip`, is closed. 17b.1, 17b.2 and 17b.5 are met by the tests
(`InstanceTileChips.test.tsx`) and `Instances.tsx` ~336, which uses `ChipList`/`Chip` from `Chip.tsx`.

Keyboard access to a cut tag on a tile, the reviewer's note: kept as briefed. A screen reader reads
every tag whole (the list item holds the full text; the ellipsis is CSS only), so nothing is lost
to it ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)). A sighted keyboard user
reaches the whole tags in one Tab and Enter on the tile's id link, on the instance page whose chips
take focus and open the pill. Showing the full text is not a function, so
[2.1.1](https://www.w3.org/TR/WCAG22/#keyboard) does not ask for it; making each tile chip a tab
stop would add up to 16 stops per tile before the next tile's link, which costs more than it gives
(designer preference).

## U17e. Mark the changed fields

Refreshed 2026-12-03 against main (8159daec). React: none. Criteria are cited `17 U17e.n` (brief 16
has its own 17d and 17f). Two slices: **E1** (shared parts, the server profile page, the label column)
then **E2** (the model profile page and the model entry page).

**Where**: the three pages with a Save bar, `ServerForm.tsx`, `ModelProfilePage.tsx` and
`InstanceProfileModelEntry.tsx`. **Not** the name forms (`NameEdit`), the instance page's address and
instance profile forms, the instance profile page's forms or the create forms: each holds one or two
fields beside its own button (designer preference).

**Rule**: a field is changed when it makes its form dirty, by the form's own comparison, never a
second one: `values` against the loaded ones per key in `ServerForm`, the keys of `changed()` on the
two others. Its `.field` gets the class `changed`, and its description ends with the hidden
`Changed, not saved.`. A field changed and set back loses both. So do all fields at Discard and at a
successful save; a refused or failed save keeps them, and an edit typed while a save runs stays
marked. Nothing is announced while typing: the description is heard on focus
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)). Several marks on one key, or one mark
for several keys:

| Field | Keys | Where the description goes |
|---|---|---|
| A Field of `Field.tsx` | its own | every enabled control (box, input, slider, select, checkbox), last |
| GPUs (server profile) | `Devices` | the `fieldset`, last |
| GPUs (entry, `GpuFieldset`) | `device`, `tensor-split`: one field | the `fieldset` |
| Rules (entry, `TensorPlacement`) | `override-tensor`: the Rules `fieldset` alone, not Rules as text | the `fieldset`, last |
| Model source (Assets) | `model`, `hf-repo`, `hf-file`: the source `fieldset` alone, also while the picker is dirty with nothing picked | the `fieldset` |

**Count**: a closed card with n changed fields shows `n changed` inside its toggle, after the title and
before the chevron, as `--muted` text at `--fs-sm`, weight 400, with a space before it (the toggle, and
the `h3` named by it, then read "Resources 2 changed"). An open card and a card with none show
nothing. Reason: the marks are in a hidden body, and a closed card is the one place an edit can be
forgotten.

| Key | English |
|---|---|
| `field-changed` | `Changed, not saved.` |
| `card-changed` | `{0} changed` |

**E1** (`Field.tsx`, `Card.tsx`, `ServerForm.tsx`, `index.css`, `en_US.json`, `ux/check.js`):

1. **U17e.1** `en_US.json` has the two keys above.
2. **U17e.2** Server profile page, editing Max models: its `.field` has `changed`; the text input's
   and the box's `aria-describedby` end with an id whose visually hidden element reads
   `Changed, not saved.`; no other `.field` has `changed`.
3. **U17e.3** Typing the saved value back, and ticking a box back, remove both.
4. **U17e.4** A checkbox (Web UI), a select (Log level) and the secret (API key) are marked the same
   way; with an error too, the error's id comes before the changed id.
5. **U17e.5** GPUs: choosing another radio marks its `fieldset.field` and puts the id last in the
   fieldset's `aria-describedby`; choosing the saved radio back removes both.
6. **U17e.6** Discard and a 200 save remove every mark; a 422, a 409 and a failed save keep them.
7. **U17e.7** Two edited fields in Resources, then Resources closed: its toggle's accessible name is
   `Resources 2 changed`; opened, `Resources`; Collapse all shows the counts; Discard while closed
   removes the count. The toggle keeps the focus throughout.
8. **U17e.8** CSS: `.field.changed` is `position: relative` and `.field.changed::before` draws the bar:
   `content: ''`, absolute, `inset-block: var(--space-3)`,
   `inset-inline-start: calc(-1 * var(--space-3))`,
   `border-inline-start: var(--ring-w) solid var(--accent)`. A border, so it survives forced colours
   with no rule of its own (H1a.12's count of forced blocks stays 5), and out of the flow, so no label
   or control moves. It sits in the card's 24 px side padding. It is a shape, not colour alone
   ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)); `--accent` on `--bg` is over 3:1
   ([1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)).
   `Reflow.test.ts` R1.8's class list gains `changed` and `card-changed`.
9. **U17e.9** The label column: both `200px` in `index.css` (`.field` and `.assets`, from 720 px) become
   `248px`. Measured 2026-12-03 (stub, all cards open): at 200 px About drops under its label on
   16 fields in Chromium (5 server, 7 model, 4 entry), 15 in Firefox, 7 in WebKit, at 1280 and 720 px;
   at 240 px on 2; at 248 px on none, in all three, with no sideways scroll. The control column loses
   48 px (entry page at 1280: 406 to 358 px). Cheaper than shorter labels or a smaller About. At
   320 px nothing changes (two labels still wrap About, allowed). Tests that change: `Reflow.test.ts`
   ~716 to 753 and the wording at ~818 and ~846, `ModelProfilesNew2.test.tsx` ~276 (comment).
10. **U17e.10** The 20x20 px Hostname checkboxes (`PLAN.md`, 2.5.8): **nothing to build.** They left
    with 26.14: Hostname is a text input (`InstanceAddress.tsx`). Every checkbox and radio left on the
    four form pages sits in a `label` whose smaller side is 26 px or more (measured, 1280 and 320 px,
    Chromium), and clicking the label activates the box, so the target passes
    [2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum). `.check` keeps `min-height: 24px`
    (H2a pins it). Close the plan's note.
11. **U17e.11** `fe/ux/check.js` gains one state, `server-profile-changed`: the `server-profile` page,
    Web UI toggled, Resources' Max models edited, then Resources collapsed; expects
    `.field.changed` and the toggle text `1 changed`.

**E2** (`ModelProfilePage.tsx`, `ModelProfileCards.tsx`, `InstanceProfileModelEntry.tsx`,
`GpuSplit.tsx`, `TensorPlacement.tsx`, `ux/check.js`):

12. **U17e.12** Model profile page: Temperature edited is marked as U17e.2; set back, Discard and a
    save clear it as U17e.3 and U17e.6. A field a rule locks while changed keeps its mark.
13. **U17e.13** Model profile page: picking another model file, or the other source with nothing picked
    yet, marks the source `fieldset`; the Assets card closed reads `Assets 1 changed`. A saved
    rename (NameEdit) marks nothing.
14. **U17e.14** Entry page: a number (Context size), a select (K-cache type) and a checkbox are marked;
    a field left blank where blank is the default is not (`blankIsDefault`).
15. **U17e.15** Entry page: unchecking a GPU, moving one, and typing a weight each mark the GPUs
    `fieldset` once; its card closed counts 1. Adding a rule marks the Rules `fieldset`, Rules as text
    not; removing it again clears the mark.
16. **U17e.16** `check.js` gains `instance-profile-entry-changed`: one GPU unchecked, Context size
    edited, the GPU card collapsed.
17. **U17e.17** (design review, 2026-12-03) The count takes one line and leaves the title its width:
    `.card-changed { white-space: nowrap; }` and `h3 button:has(> .card-changed) { flex-wrap: wrap; }`,
    after the toggle's base rule; the Assets toggle matches too. The entry page's GPUs `legend` has
    the class `field-label`, as its Rules neighbour.

Tests that change: those asserting a field's whole `aria-describedby` after an edit (`ServerSave*`,
`ModelProfileSave*`, `ServerDevices27`, `InstanceProfiles4`) gain the id at the end; those finding a
closed card's toggle by exact name while it holds edits.

## U17d. Scroll kept on Back and Forward

Refreshed 2026-12-03. Files: `App.tsx`, `PageHeading.tsx`, one new test file. No strings, no CSS.
Cited `17 U17d.n`. React: none.

**Rule**: positions are kept in memory, by history entry: `window.navigation.currentEntry.key` plus the
address. The key names the entry's slot and survives `replaceState`
([MDN](https://developer.mozilla.org/en-US/docs/Web/API/NavigationHistoryEntry/key), Baseline January
2026; checked in the three Playwright engines 2026-12-03). So `App` writes no `history.state`, and the
tests that count `replaceState` calls stay. A browser without `window.navigation` behaves as before:
no position is stored or restored, and `history.scrollRestoration` is left as it was.

- With `window.navigation`, `history.scrollRestoration` is set to `'manual'` at start **and at every
  arrival** (WebKit keeps it per entry): otherwise the browser scrolls before `hashchange` and the
  old page's position is lost.
- In `onHash`, before `setHash`, `window.scrollY` is stored under the entry being left (a ref holds its
  key, since `currentEntry` is already the new one).
- A new entry has no stored position: the heading takes the focus, as today. A known one: the heading
  takes it with `{ preventScroll: true }` and the position is restored.
- Pages arrive as a skeleton, so one `scrollTo` would be clamped. Restoring: `scrollTo(0, y)` at once,
  and again on each size change of `main` (`ResizeObserver`, when there is one), until the page is tall
  enough (`scrollHeight - innerHeight >= y`), the user scrolls or presses (`wheel`, `touchstart`,
  `pointerdown`, `keydown`), another page arrives, or 5 s pass.

1. **U17d.1** Overview at 600, open an instance by its link, press Back: after the Overview renders,
   `scrollTo(0, 600)` was called, the focus is on `#page-heading` and `focus` was called with
   `{ preventScroll: true }`.
2. **U17d.2** Forward to the instance page restores its own position the same way.
3. **U17d.3** A link to an address visited before, but as a new entry, restores nothing and calls
   `focus()` with no `preventScroll`.
4. **U17d.4** With the page too short at arrival, `scrollTo(0, y)` is called again when `main` grows,
   and never after it is tall enough.
5. **U17d.5** A `wheel` or `keydown` before that ends the restoring; so does a navigation.
6. **U17d.6** With unsaved edits, Back opens the dialog: no position is stored or restored, and Keep
   editing calls no `scrollTo`. Discard then goes on as a new entry, from the top.
7. **U17d.7** With `window.navigation` undefined: no `scrollTo`, `focus()` as before, no error, and
   `history.scrollRestoration` is never written.
8. **U17d.8** `history.length` is unchanged by all this, no `replaceState` is added, and
   with `window.navigation` `history.scrollRestoration` reads `manual` after start and after each
   arrival.

A reload loses the positions (memory only), which is accepted. The positions go at Sign out.
UX STATES: none (a state at rest); the designer drives it once in three engines (done
2026-12-03).

## U17f. Copy About and Node info

Refreshed 2026-12-03. Files: `About.tsx`, `NodePage.tsx`, one new component file, `en_US.json`,
`ux/check.js`. No CSS: `.secondary` and the `copy` icon (A4) exist. Cited `17 U17f.n`. React: none.

**Rule**: one secondary button **Copy this page** (icon `copy`, `aria-hidden` as every icon) on both
pages, shared by them. It writes the page's facts as plain text and says so in a `role="status"` line
that is always in the page while the button is, empty until then
([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). On About it follows the list; on Node info it
follows Read again, before its status line. The text is read from what the page shows, in page order,
so it cannot differ from it: the `h1`, then each `h2` and `h3` on a line of its own, each `dt`/`dd` as
`<dt>: <dd>`, each plain paragraph (Read at, As of, a GPU's memory) on its line; buttons, meters and
status lines are left out; white space in a line collapsed; joined by `\n`.

The web UI is served over plain HTTP, and `navigator.clipboard` exists only in a secure context
([MDN](https://developer.mozilla.org/en-US/docs/Web/API/Clipboard)), so from another machine it is
usually missing. Then the page **selects the facts** (`getSelection().selectAllChildren` on the element
that holds them) and says how to go on ([3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)).

| Key | English |
|---|---|
| `page-copy` | `Copy this page` |
| `page-copied` | `Copied.` |
| `page-copy-selected` | `Not copied: the text is selected, copy it from there.` |

1. **U17f.1** The three keys exist.
2. **U17f.2** About and Node info show the button once their read answered; not while loading, nor on
   `about-failed` or `node-failed`.
3. **U17f.3** About: `writeText` is called once with exactly the `\n`-joined lines of the fixture, from
   `About` through `Private AI Framework: <version>`, `License: GNU AGPL v3 or later` and
   `Source code: github.com/badbat75/llama-cpp-framework`.
4. **U17f.4** Node info: the same, with `Engines`, each engine's name and rows, `GPUs`, each `GPU n: …`,
   `GPU memory`, and for each memory row its label and its free and total line. A missing fact is its
   muted word.
5. **U17f.5** After it: status `Copied.`, the focus on the button. Pressed again, the status empties
   first and is set again.
6. **U17f.6** `navigator.clipboard` undefined, or `writeText` rejecting: the selection holds the facts,
   the status reads `page-copy-selected`, the focus stays on the button.
7. **U17f.7** `check.js`: `about` and `node` expect the button; no new state.

The host name and PCI addresses are in the copied text because they are on the page: the user sees what
they paste.
8. **U17f.8** (design review, 2026-12-03; it replaces "No CSS" above) Read again (Node info) and Copy
   sit in one `div.page-actions` (About: Copy alone), each status line right after it, outside.
   `.page-actions` is `display: flex; flex-wrap: wrap; gap: var(--space-2); margin-block: var(--space-3)`,
   its `button`s `display: inline-flex; align-items: center; gap: var(--space-2)`, and
   `.page-actions, .page-actions ~ [role='status']` have `user-select: none` (with the `-webkit-` form),
   so the fallback selection holds only the facts. R1.8's class list gains `page-actions`.

## U17g. Short fades, only when motion is welcome

Refreshed 2026-12-03. Files: `index.css`, the CSS tests below. No strings, no code. Cited `17 U17g.n`.
The least useful of the four (designer's view): it may be dropped with no loss to any task.

**Rule**: opacity only, 150 ms, `ease-out`, inside one `@media (prefers-reduced-motion: no-preference)`
([2.3.3](https://www.w3.org/TR/WCAG22/#animation-from-interactions), AAA, followed anyway). Targets cut
to elements that mount on their own and have a class today: `.skeleton`, `.skeleton-box`, `.chip-full`
and `.hint-tip`. Dropped from the first version: the content replacing a skeleton (a wrapper on every
page), a chip entering (it would fade every chip at each page load), the badge's change (nothing
mounts).

1. **U17g.1** One such block holds the sheet's only `animation`; the one `@keyframes` is
   `from { opacity: 0 }`; no `transition` anywhere.
2. **U17g.2** The block's selectors are exactly the four, with `150ms ease-out`, no fill mode, no
   delay, no iteration.
3. **U17g.3** Tests that change: `HearthTokens.test.ts` H1a.11 (exactly this block is allowed). The
   per-rule "no transition" tests (H2a, H4, H10, HearthTilesBoot, HearthAssets) stay as they are.
4. **U17g.4** The designer runs the UX check with `reducedMotion` at both values (its 400 ms settle is
   longer than the fade, so axe reads final colours). No new state.

## U17h. Start and Stop on the Overview tiles

User (2026-11-21, Q1): yes. React: none new. The tiles read the shared `InstancesStore`, and each tile
keeps its own run state. **Rule**: the instance page's run controls (`InstancePage.tsx` ~340 to 460,
brief 01 40a and on) brought to each tile, with the same states, cadence and refusals. The
differences: only **Start** and **Stop** (Restart stays on the instance page), and texts that name
the instance, because several tiles speak in one page. Under the tile's facts sits a
`div.run-actions` (the existing class) with two secondary buttons. Their visible text is `Start` /
`Stop` (`run-start`, `run-stop`); their accessible name, set with `aria-label`, is `Start <id>` /
`Stop <id>`, which begins with the visible text ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)).
After the buttons, the tile's own `p role="status"` (`.run-status`) and, on a failure,
`p role="alert"` (`.run-alert`) with a Sign in button when the session ended. Buttons that cannot act
are `aria-disabled` and keep focus ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). **One write
at a time per tile**: while a tile's action runs, both its buttons are `aria-disabled`; other tiles
stay usable. After a 2xx the list is re-read every `ACTION_MS` (1 s), as on the instance page, until
the tile's state settles or the deadline passes (a minute for Start, six minutes for Stop).

| Key | English |
|---|---|
| `tile-start` | `Start {0}` |
| `tile-stop` | `Stop {0}` |
| `tile-starting` | `Starting {0}…` |
| `tile-stopping` | `Stopping {0}…` |
| `tile-started` | `{0} started.` |
| `tile-stopped` | `{0} stopped.` |
| `tile-ended-failed` | `{0} is in the Failed state. Its log on the server says why.` |
| `tile-timeout` | `{0} did not reach the expected state within a minute. Its state keeps updating.` |
| `tile-timeout-stop` | `{0} did not reach the expected state within six minutes. Its state keeps updating.` |

`{0}` is the instance id. Failure texts are the instance page's, unchanged (its `failureText`).

1. **17h.1** `en_US.json` has the nine keys with exactly that text.
2. **17h.2** Each tile shows, after its facts, buttons with visible text `Start` and `Stop` and names
   `Start <id>` / `Stop <id>`; no Restart. Tab order in a tile: the id link, Start, Stop.
3. **17h.3** Inactive by state, as `inactiveIn`: `active` Start; `inactive` and `failed` Stop;
   `activating` and `deactivating` both; an unknown state neither. A click on an `aria-disabled`
   button sends nothing.
4. **17h.4** Clicking `Start coder` sends one `POST /api/instances/coder/start` with no body; that
   tile's status reads `Starting coder…` and both its buttons are `aria-disabled`; `Stop default`
   on another tile stays active and sends its own POST when clicked.
5. **17h.5** After 204, `GET /api/instances` is sent every 1 s; when `coder` reads `active` the
   status reads `coder started.`, the buttons follow the state, and focus has stayed on
   `Start coder` throughout. Stop works the same way with `coder stopped.` on `inactive`.
6. **17h.6** Reaching `failed` shows `coder is in the Failed state. Its log on the server says
   why.`; no settled state by the deadline shows `tile-timeout` (Start) or `tile-timeout-stop`
   (Stop) with `coder`, the buttons follow the state again, and the 1 s re-reads stop (the 5 s poll
   goes on).
7. **17h.7** Each refusal shows in that tile's `role="alert"` the instance page's text for the same
   reply (404 `instance-not-found` with the id; 503 `api-client-unavailable`; 403
   `client-not-authorized`; 422 unknown key `api-other`; 400, 502, a body that is not JSON and a
   network failure `request-failed`); the status is empty; the buttons follow the state.
8. **17h.8** 401: the alert `session-ended-retry` and a `Sign in` button; a sign-in that keeps the
   page removes the alert and puts focus back on the button that was clicked; nothing is resent.
   403 `session-not-administrator`: `session-revoked` with `Sign in`, as on the instance page.
9. **17h.9** Opening the instance page from a tile during a run shows the state the store read; the
   Overview unmounting stops that tile's re-reads (no request after the unmount).
10. **17h.10** Layout: no new class; the tile's buttons are `.run-actions` buttons; the UX check's
    `overview-tiles` state at 320 px and 200 % text has no sideways scroll.

Tests that change: tests of the tile's tab stops and content (`InstanceTiles.test.tsx`, the H6 tile
tests in `Overview*.test.tsx`), which expected the id link as the tile's only control; tests that
count `role="status"` regions on the Overview. `fe/ux/check.js` `overview-tiles` now has buttons in
each tile.

## 3. Accessibility (WCAG 2.2 AA), across the slices

- Skeletons are `aria-hidden` and the status text carries the state
  ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)); focus never moves for them
  ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
- Sort state is `aria-sort` on the header and a status text
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships), 4.1.3).
- The changed mark is a shape plus a description, not colour alone
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)), drawn as a border so it survives forced colours
  ([1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)).
- A restored position may leave the heading above the viewport while it holds focus (taken with
  `preventScroll`). That is allowed: 2.4.11 is about author content covering focus, and the heading is
  not a control the user then operates. The page is still announced through the heading.
- Motion only under `no-preference`.
- New targets: the sort buttons, at least 24 px high; Copy this page at `--control-h`
  ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).

## 4. Questions answered by the user (2026-11-21)

- **Q1** Start and Stop on each Overview tile: **yes**, U17h.
- **Q2** Split the bundle with `React.lazy` + `Suspense`: **no**, not for now.

## 5. Out of scope

New data or routes; the server profile pages (brief 16); dark mode or token changes; the GUI.
