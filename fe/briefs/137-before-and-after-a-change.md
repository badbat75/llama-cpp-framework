# Brief 137: before and after a change (step 53, slice SH10b)

Criteria are **BA137.n**; test names cite them so. One page slice (`fe/src/SpeedHistory.tsx`, its styles, strings, the UX check), after SH10a; no bff change.
The data: `ARCHITECTURE.md`, "The history of the engines' speeds, and the live charts", (10). It amends LT136.23 and LT136.27 of brief 136; all else there stays.

## 1. Decisions

| Point | Decision, and why |
| --- | --- |
| **Shape** | One table under `Changes`, its columns named once; each change is a group of three rows: what changed, **Before**, **After**. The figures to compare stand one over the other. A line of text per side would leave six figures to find by eye; Before and After as columns would make each change five rows high |
| **One table at every width** | At 320 px it fits with smaller text and padding (measured, section 6), so nothing is laid out twice and the table keeps its meaning for a screen reader |
| **One length, not two** | The wire gives a length per phase. The page shows generation's, prefill's where generation has none, as its length chart does (LT136.19): two nearly equal columns would be noise |
| **The count beside the side's name** | It says how much the row is worth, and it is there when the averages are not |
| **No judgement** | No difference, percentage, arrow, sign, colour or bold on a figure, in the table or in a name read aloud (architecture, (10) (d)). The sentence above the table says what a difference can tell |
| **Repeated figures** | After of one change is Before of the next. Both are kept: with two instances the neighbour in the list may be another one's, and a change must be readable alone |

## 2. The section

- **BA137.1 When.** With at least one mark in the range whose `before` or `after` is an object, the section is: `h2` `speeds-changes`; one `p`, in the text's colour, not muted: `speeds-changes-note`, a space, `speeds-changes-scope` (review: what the figures can tell comes first); the table. With none (absent or `null` everywhere: an old observer or bff) it is **today's list, unchanged**, with neither sentence. No marks: nothing, as today. A side that is no object, or whose `answers` is no number, is `null`.
- **BA137.2 The table.** The `h2` names it: `div.table-scroll`, `role="region"`, `tabindex="0"`, `aria-labelledby` the `h2`, as Figures' ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard)). Head row: an empty `td`, then three `th scope="col"`: `speeds-prefill` with `(tokens/s)`, `speeds-generation` with `(tokens/s)`, `speeds-changes-length` with `(tokens)`; each unit in a span that never breaks. Units stay in the code.
- **BA137.3 A change** is one `tbody`, newest first, in LT136.23's order. Its first row is one `th scope="rowgroup"` over the four columns: the number (`strong`, `aria-hidden`, as today), the time, what changed at weight 600, and the instance's name under today's condition (All, two instances or more).
- **BA137.4 Two changes at one moment.** Marks of the same `t` **and** the same `instance` are one group, in words `speeds-change-both` with the version; its sides are the first of the two that is not `null`. Same `t` but two instances: two groups. The numbers over the plots do not change.
- **BA137.5 The sides.** Then a row Before and a row After, always in this order. Row header, `th scope="row"`, at weight 400 (review: only what changed is bold, so the eye finds the changes): the side (`speeds-before`, `speeds-after`), then, muted, `speeds-answers` with the count grouped in the browser's locale (`speeds-answers-one` for 1).
- **BA137.6 Still growing.** The After of the newest change **of its instance** among those shown reads `speeds-after-growing`; every other one `speeds-after`. Two instances: one each.
- **BA137.7 Figures.** Speeds by the page's `rate` (`790.2` is `790`, `43.1` is `43.1`), the length whole and grouped (`40,100`): generation's `context`, else prefill's.

| The side | Its three cells |
| --- | --- |
| both phases `null` | one cell over the three columns, muted: `speeds-side-few`. The count alone says how few; the page holds no 20 |
| one phase `null` (Swift on Strata: generation alone) | that cell alone reads `speeds-side-none`, muted. It says neither why (nothing was read, or the engine does not tell) nor 0 or a dash. The column stays even if every row says it |
| the side `null`, the other not | the row header without a count, one cell over the three columns, muted: `speeds-side-unknown` |
| both sides `null`, another change has some | the group is its first row alone |

- **BA137.8 Live.** An answer changes the figures in place: the groups are keyed by instance and `t`, the box keeps its focus and scroll, nothing is announced ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages) asks for no status here: nobody waits for it). Failures, the session's end, the range and the instance choice are as today. The sides do not depend on the range.
- **BA137.9 Reading order.** Heading, the two sentences, then the table: "3" is not read; time, change, instance; then for each side its name with the count and each figure under its column's name with the unit ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships), [1.3.2](https://www.w3.org/TR/WCAG22/#meaningful-sequence)). Tab: as LT136.27, then the table's box, last ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)), with the usual focus ring.

## 3. Layout (a browser checks it: jsdom has no layout)

- **BA137.10 Wide.** The paragraph and the box are at most 48rem wide, at the left: over the whole 1,248 px a figure would be 350 px from the next. Figures and their column names end at the same right edge, `tabular-nums`; the muted sentences of BA137.7 start at the left of their cell, `speeds-side-none` ends at the right like a figure. Cells `vertical-align: top`. A `--line` rule between two groups, none inside one; the head's `--control` rule spans all four columns, the empty cell too. Inside a group a row has no padding under it, but the last; the first row's items stand `--space-3` apart and wrap whole (review). At 1280 and 960 px a side is one line and a group about 112 px high.
- **BA137.11 Narrow** (below 45em, the window's own step). The table in `--fs-sm`, `--space-1` at the sides of each cell; the count drops under the side's name. At 320 px and 100 % text the box does not scroll sideways, with `12,038 answers`, `1,204`, `41.7`, `127,350` and the longest words.
- **BA137.12 200 % text at 320 px.** The table may scroll in its box, never the page ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), which excepts data tables). A change's first row is not cut there: its content is at most as wide as the box (`100cqi` less its padding: `.table-scroll` is a size container) and stays at the box's left while the figures scroll (`position: sticky`). No word or figure breaks inside itself but an instance's name or a version longer than the line.
- **BA137.13 Forced colours.** The rules between groups are real borders, so they stay; no meaning is in a colour ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)). Muted text is `--muted` on `--bg`, already AA.

## 4. The axis top (one fix beside)

- **BA137.14** In `SpeedChart` the unit after the axis top's number is a span with `white-space: nowrap`, for both units; the text stays `1,500 tokens/s`. In the 5.5rem column it then reads `1,500` over `tokens/s` in every browser (Firefox broke it after the slash); below 45em it stays one line. The plots' edges do not move.

## 5. Strings

| Key | English |
| --- | --- |
| `speeds-changes-scope` | `Each average covers all the answers from one change to the next, also outside the range shown.` |
| `speeds-changes-note` | `Speeds can differ by a third with nothing changed, and by more when the answers are few. Only a bigger difference, at a similar length, suggests that the change caused it.` |
| `speeds-changes-length` | `Length` |
| `speeds-change-both` | `Settings changed, engine version {0}` |
| `speeds-before` | `Before` |
| `speeds-after` | `After` |
| `speeds-after-growing` | `After, so far` |
| `speeds-answers` / `speeds-answers-one` | `{0} answers` / `1 answer` |
| `speeds-side-few` | `Too few answers for an average` |
| `speeds-side-none` | `no figure` |
| `speeds-side-unknown` | `Not recorded` |

Reused unchanged: `speeds-changes`, `speeds-change-settings`, `speeds-change-version`, `speeds-prefill`, `speeds-generation`, `speeds-length-note` (it already says that a long conversation is slower: not said twice).
"A third" is the measurement in (10): on this node nine pairs in ten of 100 answers stayed under 35 % for generation, 43 % for prefill; hence "can" and "by more when the answers are few".

## 6. Tests and `fe/ux/check.js`

- Vitest: BA137.1 to .9 and the span of .14. The tests of LT136.23 send no sides, so they stay green unchanged: they pin the old observer's list.
- The stub gains `speeds=hist-sides`, All of two instances. `hist` stays without sides. Its changes, newest first: a version (Before 412 answers `790.2`, `43.1`, `40100`; After 7, both phases `null`); settings and version at one moment (Before 12,038 answers `1204`, `41.7`, `127350`; After 412); on the other instance, settings (Before 1 answer; After 2,448, prefill `null`, `92`, `61020`); its earlier one, with `before: null`.

| State or probe | Checks |
| --- | --- |
| `speeds-changes` (new, `hist-sides`), 1280 and 320 px, light and dark, axe, three browsers | the table, four groups, `speeds-side-few`, `speeds-side-none`, `speeds-side-unknown`, `speeds-after-growing` |
| probe `speeds-changes` | BA137.10: figures and column names share right edges within 1 px, box at most 48rem, side rows one line at 1280 and again at 960 px; BA137.11: at 320 px `scrollWidth` is not above `clientWidth`; BA137.12: with the text at 200 % each change's first row lies inside the box before and after it is scrolled to its end, and the page does not scroll sideways |
| probe `speeds-plots` (amended) | BA137.14: each axis top's unit is on one line, in the three browsers |
| `speeds-one` (unchanged) | today's list |

By eye at the review: forced colours, and this node's own page once it has a change (at SH10's design it had none).

Measured with a mock in the built page, Chromium and Firefox, three groups: 505 px high at 1280 and 960 px, 980 px at 320 px with the box at 286 of 286 px; at 320 px and 200 % text the table is 527 to 529 px in a 286 px box, the page 320. WebKit not measured.

## 7. Out

A verdict or a difference in any form; comparing over several changes; which setting changed; the two phases' own lengths; how many answers are enough (the observer's rule); the averages on the plots.

Sources: `ARCHITECTURE.md` (10); WCAG 2.2, https://www.w3.org/TR/WCAG22/; `SpeedHistory.tsx`, `index.css`, `fe/ux/check.js` and `stub.py` as of 2026-12-23. Preferences: 48rem, the words, Before over After.
