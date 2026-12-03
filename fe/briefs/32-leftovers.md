# Brief 32: the leftovers of milestone 13a

The small advice the last reviews left (`PLAN.md` step 10, items 6 and 13a), triaged on 2026-12-03 at
6ce46a27. Measured on a build of `fe` against `fe/ux/stub.py` in Chromium, Firefox and WebKit
(Playwright's; real Safari not run). Web UI only; no new text, no new class but L3's `gpu-rows`. Criteria: `32 L1.n`, `32 L2.n`, `32 L3.n`.

## 1. Do

| Advice | Why (measured) |
|---|---|
| WebKit's fieldset legend | It is not floated: the label takes a row of its own, so a field is 104 px high for 64 and the control starts 40 px under its label. Every fieldset field at 1280 px: 14 of 14 on a server profile, 19 of 19 on a model entry, 27 of 27 on a model profile. |
| The label column in rem | A plain `15.5rem` is worse: at 1280 px and 200 % text the control column of a model profile is 0 px wide. But 248 px is broken too: in Firefox with a 32 px default text size it is 118 px, 27 controls overflow it ("llama.c / pp"), since the column and the rail follow the window in px and the text does not. In `em` queries both move with the text: section 2, L1.4. |
| Sign in under its alert on the Tags field | At 1280 px the status and Sign in sit in the label column (x 288), the alert in the control column (x 552), on both pages; Sign in is stretched to 248 px (288 px at 320). |
| Auto and Even of the GPUs list (new, this triage) | Same cause: they sit in the label column, 264 px left of the list they act on. `fe/DESIGN.md` section 4 "Field grid" says everything but the label is in the control column. |
| The stale `entryKey` of a same-address arrival | True (`App.tsx`, `onHash`, the `next === hash` branch): after an old bookmark typed for the page shown, the next page's leave stores its position under the wrong entry. One line. |

## 2. Slice L1: every field's label and control, in every engine and text size

1. **32 L1.1** Each `.field` fieldset that has a legend keeps its `fieldset` and `legend`; the legend
   loses the class `field-label` and holds one `span.field-label` with what it held (words, About). Files:
   `Field.tsx` (GroupField), `ServerForm.tsx`, `ModelProfilePage.tsx` (Model), `GpuSplit.tsx`,
   `TensorPlacement.tsx` (Rules, not the "Rule n" legends), `NewModelProfile.tsx`, `StartFrom.tsx`,
   `ModelSource.tsx`. A `span`, since a legend
   takes phrasing content ([HTML](https://html.spec.whatwg.org/multipage/form-elements.html#the-legend-element));
   the class makes it `flex`.
2. **32 L1.2** The sheet: `.field > legend { display: contents }` replaces `legend.field-label { float }`.
   So the label is a grid item in each engine: measured, the three engines then place label and control
   as Chromium does today (1280 and 320 px), and `role="group"` is not needed.
3. **32 L1.3** The group's name stays its label, now by `aria-labelledby` on every fieldset of L1.1 (as
   GroupField does), since a `display: contents` legend may name nothing in some engine: the words only,
   never "About" ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
   [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)). `aria-describedby` is unchanged. Ids come
   from `useId` or the page's existing prefix.
4. **32 L1.4** In the sheet the two `@media (min-width: 720px)` become `(min-width: 45em)`,
   `(min-width: 1280px)` becomes `(min-width: 80em)`, `(max-width: 1279.98px)` becomes
   `(max-width: 79.99875em)`, and the two label columns (`.field`, `.assets`) `15.5rem`. The nav's
   `.layout` column (248 px) and the 960 and 480 px queries stay. Why together: `em` in a query is the
   browser's text size ([Media Queries 4, 1.3](https://www.w3.org/TR/mediaqueries-4/#units)), so the
   form at 200 % is the 100 % form scaled, or stacked when it does not fit. At 16 px nothing moves.
   Measured (Firefox, default text size 24 and 32 px, 1280 and 1920 px, five pages): no control overflows,
   narrowest control column 318 px, tallest label 53 px (159 before)
   ([1.4.4](https://www.w3.org/TR/WCAG22/#resize-text), [1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).
5. **32 L1.5** In the 45em block, `.field > :not(.field-label) { grid-column: 2 }` replaces `.field-after`,
   the two `#model-profile-gpu-devices > ...` selectors and `#model-profile-ot-rules > div`; the list
   `.field-control, .full-value, .field-hint, .field-error` stays only if one of them is not a child of a
   `.field`. Measured at 1280 px over nine pages and forms: only Auto and Even and the Tags status move,
   0 -> 264 px, no y changes.
6. **32 L1.6** `.tags-sign-in { justify-self: start }`: the button is as wide as its words (84 px), under
   the alert, at every width. Status, alert, Sign in keep their DOM and Tab order.
7. **32 L1.7** `fe/ux/check.js` near line 358: `fieldset legend` becomes `fieldset legend .field-label`
   (a `display: contents` legend has no box, so Playwright calls it hidden). The full check stays at 0.

States, texts, focus order and announcements: unchanged. Red first: the sheet tests below; L1.3's names
by role in `ServerDevices27.test.tsx`, `ChangedMarks17eE2.test.tsx` and `ModelProfilesNew1.test.tsx`
(jsdom names a fieldset from its legend already, so pin `aria-labelledby` itself).

**Tests to change:**

| File | Change |
|---|---|
| `HearthTokens.test.ts`, `Reflow.test.ts` (10 R1.8) | none expected (no class added; run them) |
| `Reflow.test.ts` 19 LS1 review D1, 21 TP1 review D1, 17 U17e.9 | the block is 45em, the column `15.5rem`, the one `:not(.field-label)` rule instead of the ids |
| `ModelProfilesNew2.test.tsx` (22C1 review D1) | same, for `.field-after` |
| `NodePage.test.tsx` near 1210 | its list of id selectors loses the two GPU ones |
| `HearthH2a.test.ts` (H2a, `.field-label` min-height, two places) | 45em |
| `HearthH9b.test.ts`, `HearthH10.test.ts` (WIDE, NARROW, the fixture sheet) | 80em, 79.99875em |
| `ChangedMarks17eE2.test.tsx` 17 U17e.17 | `.field-label` is inside the legend |
| tests that read a legend's text | none: the text is the same |

The designer re-measures at the review: three engines at 1280 and 320 px, Firefox with a 32 px default
size (an injected `html { font-size }` does not move an `em` query, so the check's 200 % pass cannot see
L1.4), forced colours, the Tags field with a 401. After the slice `fe/DESIGN.md` (section 4 Forms and
Field grid, the jump rail, Rule list) says 45em, 80em, 15.5rem and the legend's markup (the designer's).

## 3. Slice L2: the entry key of a same-address arrival

1. **32 L2.1** In `onHash`, the `next === hash` branch sets `entryKey.current = currentEntryKey()` before
   it returns. Nothing else of 05b 5b.13 changes: no focus move, read, title or guard.
   Test (`ScrollRestore17d.test.tsx`): on `#/profiles/model` at entry A, `#/models` arrives as entry B
   (the bar is rewritten); scroll to 600; go to `#/about` (entry C); Back to B restores 600. Red today:
   the position is under A. No test changes. It can run in L1's round.

## 4. Slice L3: radios, GPU rows, units

Advice of the L1 and L2 review, measured on 2026-12-03 at a355ee06 (Chromium, Firefox, Playwright's WebKit;
1280 and 320 px; Firefox also at a 32 px default text size), today and with the rules below injected.
No new text. One new class, `gpu-rows`. Sheet rules, plus one wrapper in `GpuSplit.tsx`.

| What | Today | With L3 |
|---|---|---|
| Radio size (Chromium, Firefox, WebKit) | 13, 14, 12 px; 14 px at a 32 px default | 20 px; 40 px at 32 |
| Radio's centre against its first text line's | 0, 0, 2 px high (WebKit, 1280 and 320 px, not only 320); 7.7 px high at 32 | at most 0.2 px |
| "MiB" under its input (not beside) | Cache RAM at 1280 px on a model entry; at 320 px all three entry units and Memory margin; three engines, not only WebKit | beside it everywhere, 320 px at a 32 px default included |
| GPU rows at 1280 px on a model entry | CUDA0 and ROCm0 differ: Move up sits beside the range on one, under it on the other; Vulkan0's memory is at its right | every row: name, memory and Blocks, slider, range, Move buttons, all from the same left edge |

1. **32 L3.1** `.field-control label > input[type='radio']` is `1.25rem` wide and high, as the drawn checkbox
   (`input[type='checkbox']`), and its `margin-top` becomes
   `calc((var(--lh) * var(--fs-body) - 1.25rem) / 2)`; `margin: 0` stays. It stays the native radio with
   `accent-color`, so forced colours keep its drawing
   ([1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)). The comment's "about 1em" goes.
2. **32 L3.2** A text input with a unit after it takes a small basis and grows, so the unit stays beside it:
   `.field-control > input:has(+ .unit) { flex: 1 1 4rem }` and
   `.field-control > input.number:has(+ .unit) { max-width: 10ch }`. `min-width: 0` alone does not do: a wrapping row breaks by the
   basis ([Flexbox 9.3](https://www.w3.org/TR/css-flexbox-1/#algo-line-break)). Both come after the
   `input[type='text']` and `input.number` rules. Measured: at 1280 px only Cache RAM's input changes width
   (266 to 226 px), at 320 px the narrowest is 106 px; numbers stay 110 px at 1280. `input.number` itself is unchanged.
3. **32 L3.3** The GPUs list of `GpuSplit.tsx` is `ul.check-list.gpu-rows`. Under it each `li`'s name label
   (`.check`), `.blocks-slider` and range text (`.blocks-slider + span`) take a full line (`flex-basis: 100%`); the memory line
   and the Blocks or Weight group share a line and wrap. Today's `flex` grow and shrink stay. Nothing else with `.check-list`
   (the server profile's radios and devices, the rule list) moves.
4. **32 L3.4** Move up and Move down sit in one `span.check-list-actions` (the class of Auto and Even) that
   is the last child of the `li`, full line under `.gpu-rows`; it renders only when the two buttons do.
   Names, `aria-disabled` ends, Tab order and focus after a move: unchanged
   ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
5. **32 L3.5** `.gpu-rows` has `gap: var(--space-4)`, and `.field > .check-list-actions` (Auto and Even)
   `margin-top: var(--space-2)`, so a row reads apart from the next (today 4 px, 8 px inside a row).
6. **32 L3.6** The message of `Reflow.test.ts` near 627 says "the mount point" once (words only, no red).

**Tests to change or add** (a rendered row is the designer's to measure, jsdom has no layout):

| File | Change |
|---|---|
| `Reflow.test.ts` 22 22C2 re-check (D2, note a, 1129 to 1214) | stay; add 32 L3.1: width, height, the margin's `1.25rem` |
| `Reflow.test.ts` R1.8 (the class list near 537) | `gpu-rows` joins; the message near 627 (L3.6) |
| `NodePage.test.tsx` near 1209 (18 AN.8) | its list of selectors naming a gpu gains the `.gpu-rows` ones |
| `HearthTokens.test.ts` | `.gpu-rows` and `1.25rem` declare no min-height or min-width: run it, none expected |
| `HearthH2a.test.ts` H2a.2 | none: `input.number` stays 10ch, `0 1 10ch`; run it |
| `InstanceProfiles4.test.tsx` | add 32 L3.3 and L3.4: the list's class; a checked row's last child holds its two Move buttons in order; none with one checked row |
| `Reflow.test.ts` (new) | 32 L3.2, L3.3 and L3.5 read from the sheet |

The designer re-measures the table at the review and the weight-field rows, with the full UX check at 0, and
updates `fe/DESIGN.md` 5.2 (GPU list, Reorder buttons, Radio group).

## 5. Drop

| Advice | Why |
|---|---|
| Fields as `role="group"` with a label `div` | L1.2 gives the same layout and keeps `fieldset` and `legend`; `role="group"` would touch about 15 test files. |
| Keep open cards with the position (U17d) | Already so: `useCardMemory` keeps the closed cards per page kind in `localStorage` and reads them before the first paint, so Back finds the same heights. About disclosures and create forms start closed, as on any arrival. |
| The entry key after a refused Back, Keep editing, then Forward to the same address | No `hashchange` fires there; the cost is one page that opens at its top. Needs a second listener. |
| NC: "Name not read" twice in a row | Needs an instance the page's list does not hold (a failed list, or one made elsewhere in between); the words are true and the next read names it. Another sentence per reason is not worth it. |
| Advice 5 and 7 of brief 30's review | Not recorded in brief 30, `PLAN.md` or the commits: nothing to triage. |
| A Models list filter, a collapsible Tags card (item 6) | Built with MT3 (31 A, B); the plan's words are old. |
| Expand all and Collapse all with the same chevron (K1) | Not so when rendered: Collapse all's points up. |
| Radios in the browser's blue, the copy refusal's words, the missing bad-source string (CP3) | Fixed since (`input[type='radio'] { accent-color }`, `api-no-server-profile-named`); bad-source is a request the form cannot send. |
| Address save: no text for 409 `stale-revision`, 400 `address-malformed` (IP6) | "The request did not go through. Try again." is right: the service reads the revision at each press, and the page cannot send a malformed body. |
| A Read again that ends after a navigation focuses the new page's h1 (A7) | The arrival already put the focus there; only a user who moved on within one read sees it. |
| Shortcut text says Ctrl+S on a Mac | Ctrl+S works there too. |
| The host check accepts `a..b` | The manager refuses it, with its text on the field. |
| Code shape only: `keep()` inside an updater, CARD_OF ids, StartFrom's radios, class names, `onFolder` | Not seen by a user. |

## 6. Out of scope

Text in the nav column at a large default size (the words go under the icon, readable), the px caps of
`main`, per-GPU memory meters (a bff and manager change).
