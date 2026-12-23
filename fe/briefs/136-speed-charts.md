# Brief 136: the engines' speeds, live and over time (step 53, slice SH8)

Criteria are **LT136.n**; test names cite them so. Two page slices, no bff or gateway change:
- **SH8a, the live charts** (section 2, LT136.1 to .12), after SH5 and after LT5 + LT7, LT6b and LT8 (briefs 134, 135).
- **SH8b, the history window** (section 3, LT136.13 to .27), after SH4.

If SH8a goes out first, a configuration's name is plain text and there is no "Speed history" link: LT136.8 and .9 then come with SH8b. No link ever leads nowhere.
The data: `ARCHITECTURE.md`, "The history of the engines' speeds, and the live charts", (3) to (7). Read with briefs 130 (tile, window) and 134 (traffic window): what this one does not name stays as they say.

**The user's words (2026-12-23)**: "nel gateway a questo punto metti i grafici di prefill e generation degli ultimi 5 minuti ogni 5 secondi come nelle istanze. e cliccando sui
grafici si va allo storico" (in the gateway, charts of prefill and generation, the last 5 minutes, every 5 seconds, as on the node's page; a click on them goes to the history); "i grafici sono per configurazione" (they are per configuration).

## 1. Decisions

| Point | Decision, and why |
| --- | --- |
| **Where** | In the traffic window's box, **above the legend and the tree**, one compact row per configuration. Under the tree (1,300 px here) nobody would see them move; in the tree's rows a model stands under three paths, so each chart would come three times. Settings > Gateway keeps only its link |
| **Room** | Name on the left, the two charts beside it: about 70 px a row, 400 px for four with title and note (measured at the review with the CSS of LT136.12), and at 960 x 860 the tree's first path and its first model are in sight. With brief 135's Collapse all, charts and whole tree fit the window. The tree's own layout does not change |
| **Folding** | A folded branch hides rows of a path. The charts belong to no path: folding, Collapse all and what is remembered never touch them, and they have no fold of their own |
| **Which configurations** | Those that can write text and run now (silent ones too, with an empty chart), and any with a point in the last 5 minutes, stopped since or not. A stopped one leaves by itself when its last point does. Embedding and reranking models have no such speed: no row. A model on request that sleeps: no row, its history is in the list |
| **Scale** | Each chart its own, from 0 to a round number, written beside it. One shared scale would flatten a 40 tokens/s model under a 200 one, and prefill and generation differ by twenty times. To compare two models one reads the figures |
| **Two speeds on one page** | The tree's figure is the engine's, all its requests together; the chart's is **one request's**. With one request they agree, with two the tree says about double. Both are right, so the note under the charts says it |
| **Context** | In the history a third chart over the same times, the length of the conversations: a fall in speed under a rise in length explains itself. One plain sentence, no warning colour, no threshold. Live: the gateway sends none, so nothing is said there |
| **One link a configuration** | The name is the link and covers its row: a click on either chart opens one window that holds both. Two links to one place would double the Tab stops |
| **The history** | One window per configuration, and a list of all of them, deleted ones and stopped ones included, behind one "Speed history" link that is there with the gateway off too |
| **Range at arrival** | 24 hours, or the shortest longer one that holds the last answer: a click never opens an empty window while there is history. Not 1 hour, as the metrics have: work comes in bursts, and these figures are up to 2 minutes behind |
| **The session** | The live charts add nothing: the traffic window keeps it (LT134.17). The history window does not keep it, as the metric's: nothing is lost there while it is closed |

## 2. SH8a: the live charts

- **LT136.1 The section.** `section#gateway-speeds`, first in `div.traffic-content`, only while the tree is shown: `h2` `speeds-title`; the "Speed history" link (LT136.9) at the right end of the same line, wrapping under it; `ul.speed-list` (`role="list"`, named by the `h2`); `p.muted#gateway-speeds-note` (LT136.11).
- **LT136.2 Rows.** One `li.speed` per configuration, keyed by its id, joining the routes' instances by `config` (each once, whatever the number of paths). It has a row when one of its instances is `active` with `/v1/chat/completions` or `/v1/completions` in its `endpoints`, or when the 5-minute answer holds a point of it that is not `null`.
  An instance without `config` makes no row. Sorted by name, then id: never by activity, so rows do not trade places. Two configurations with one name are two rows. Two instances of one configuration are one row.
- **LT136.3 A row**: `p.speed-name`, the served name in `--mono` and `--fs-sm`, whole; `p.muted`, its instances' names (`instanceName`), comma separated, `--fs-sm`; then `div.speed-charts` with two tiles, Prefill first. A name the routes no longer give is the speeds answer's.
- **LT136.4 A tile**, `div.speed-tile`: one line, all in `--fs-sm`, wrapping by whole items, with the label (`speeds-prefill`, `speeds-generation`, weight 700), the figure, and at the right end, muted, `aria-hidden`, the scale `0–1,500`; under it the drawing.
- **LT136.5 The figure**, first that applies: the newest point that is not `null` among the last two (the last is still filling): `speeds-figure`, the number in a `strong`, `tabular-nums`; else the newest of the 60 that is not `null`: muted `speeds-figure-last`; else muted `speeds-figure-none`. Numbers as LT132.20, by the tree's own `rate` (`20` is `20.0`, `812.4` is `812`). Fixture: `[…, 41.72, null]` is `41.7 tokens/s`; `[…, 41.72, null, null]` is `last 41.7 tokens/s`.
- **LT136.6 The drawing**: NC130.20's (`svg.metric-plot`, 60 points, 3rem high, `aria-hidden`, average line filled to 0, moving one step at an answer with no transition). `null` draws nothing: no bridge, no 0. A real 0 is a line on the bottom. No point: the empty frame, the same size, and no scale text.
- **LT136.7 The scale's top**: the smallest of 1, 1.5, 2, 3, 5, 7.5 times a power of ten that is not below the highest of the chart's points, 10 at least. A pure function, used in section 3 too. 61.6 gives 75; 812 gives 1,000; 1,240 gives 1,500; 1,500 gives 1,500; 2 gives 10.
- **LT136.8 The link.** The name is a `WindowLink` to `#/speeds/<config>`, target `private-ai-speeds-<config>`, 860 high, with a visually hidden `speeds-history-of` (the instances' names) before the usual hidden words: "Swift speed history, NemoChonk Strata (opens in a new window)". Its `::after` covers the whole `li`, with NC130.23's hover (both frames) and focus ring; no figure in the name
  ([2.4.4](https://www.w3.org/TR/WCAG22/#link-purpose-in-context), [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name), [2.4.7](https://www.w3.org/TR/WCAG22/#focus-visible)). When its row leaves while it has the focus, the focus goes to the `h1`.
- **LT136.9 Speed history.** `WindowLink` to `#/speeds`, target `private-ai-speeds`, 860 high, words `speeds-history`. With no tree (off, starting, no model, unreachable) it stands alone under that state's message: the history does not need the gateway. Absent when not installed and while loading.
- **LT136.10 Reads.** `GET /api/gateway/speeds?range=5m&poll=1` goes out with every read of the routes, at arrival included, one at a time; the routes never wait for it, and it has no timer of its own. So Live updates Off, hidden, seen again, the session's end and the sign-in after it are LT134.14 to .16's.
  Until its first answer the rows LT136.2 takes from the routes show empty frames with no figure. Live updates Off or the session ended: the drawings stay as last read, the figures go with the tree's numbers, the line keeps its height. An answer replaces no element, moves no focus, announces nothing and never moves what is in sight in the box
  ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide): the switch stops it; [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). The Animation switch does not concern them.
- **LT136.11 The note and what fails.** One sentence, no role:

| Case | Note | Charts |
| --- | --- | --- |
| good | `speeds-live-note` | |
| good, no row at all | `speeds-live-none`, no list | |
| 422 `gateway-traffic-unsupported` | `speeds-live-unsupported`, no list; asked again 30 s later at the soonest | |
| 401, 403, 422 `gateway-not-installed` | as the same answer to the routes' read | |
| anything else | `speeds-live-failed`, until a good answer; the note as it was while the strip already says something (one fault, one sentence) | last drawings or empty frames, no figures |

- **LT136.12 Layout and Tab.** The section is its own query container. From 45rem a row is `17.5rem minmax(0, 1fr)` (a 27-character name and its icon on one line): name and instances left, charts right, `--space-4` between; rows `--space-3` apart; `--space-5` before the legend. Below, the name above its charts. `.speed-charts` is `repeat(auto-fit, minmax(min(100%, 8rem), 1fr))`: two side by side at 320 px, one under the other at 200 % text there. Only a tile under 18rem gives the figure a line of its own, in every state. `--space-2` between the list and the note.
  No card, border or shadow but the drawings' frames. Names break anywhere; no sideways scroll at 320 px and 200 % text ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)). In the box, Tab goes Speed history, each configuration, then the tree.

## 3. SH8b: the history window

- **LT136.13 Addresses.** `#/speeds`, the list; `#/speeds/<8 hex digits>`, one configuration; anything else under it: `speeds-unknown` and a link `speeds-all` to `#/speeds`, no request. Windows with no shell, as NC130.2 (no session: the sign-in page, then the same address).

**The list**

- **LT136.14** `h1` `speeds-history`. At arrival, together: `/api/gateway/speeds/configurations`, `/api/gateway/routes`, `/api/instances`. A `ul` (`role="list"`), the latest answer first, each `li`: the name, a link to its window's address in this same window; then a muted line of whole items: the engine (`engine-name-*`), the instances' names (the id of one that is gone), `speeds-last-answer` with the time, and
  `speeds-not-offered` when no routes instance has its `config`. That word only when the routes answered: with the gateway off nobody knows. It is not "deleted": an entry no instance uses looks the same.
- **LT136.15** The list waits for the first read only; the others fill in names. It is read once, with no timer or switch. Loading: the skeleton, `speeds-list-loading`. Empty: `speeds-list-empty`. 503 `metrics-unavailable` (Windows too): `speeds-unavailable`; other failures `node-history-failed`; both with Read again. 401, 403: the sign-in page.

**One configuration**

- **LT136.16 Who it is.** The same three reads first. `h1`: `speeds-title-of` with the name (the list's, else the routes'), focused once known, with the document title; under the bar one muted line as the list's, with `speeds-since` (the list's `first`) in place of the last answer, and the link `speeds-all` as its last item (review: a record begun this evening is a sliver at 7 days or 1 year, and the page must say why). In neither: LT136.13's unknown words. In the routes only (just started): the speeds are read at 24 hours as for any other, an empty answer gives LT136.22's `speeds-empty`, and the charts come by the timer.
- **LT136.17 Bar.** NC130.5's: `h1`, the ranges, Updated at, Live updates (On). The ranges are 1 hour, 4 hours, 24 hours, 7 days, 30 days, **1 year**. At arrival the shortest from 24 hours up that holds `last`. No 5 minutes: that is the traffic window's.
- **LT136.18 Instances.** Only when the configuration's `instances` are two or more: under that line a `fieldset` of radios, `speeds-instances`, with `speeds-instances-all` (checked) and one per instance; a change reads as a range change, with `instance=`. The charts of All are the mean over all their requests, not a total.
- **LT136.19 Charts.** Three `section`s with an `h2`, one under the other, as NC130.8, their plots on the same left and right: `speeds-prefill`, `speeds-generation`, `speeds-length`. Each: its sentence, the drawing, and the first two Figures. The line filled to 0, no band, LT136.7's top with its unit; a step without work draws nothing.
  The two times under each plot are the **range's** ends (from the answer's `start`, its `step` and the number of places, so they stand when every place is `null`), the same under all three, not those of the first and last work; at 1 year dates alone, in UTC as its steps are.
  - (Review) From 45em the sentence stands beside its `h2`, on one baseline, so at 960 x 860 with one instance the third plot is in sight: it explains the two above. Below, under it. The metric's window keeps its own layout. The line has square caps, so one step alone is still seen at 1 year.
  - The length is `context` of generation, prefill's where generation has none, in tokens.
- **LT136.20 Its sentence.** Prefill and generation: `speeds-summary`, the average speed and average length over the whole range (section 8, gap 1), never the mean of the points. A chart with no point: `node-history-no-samples` alone. The length: `speeds-length-note`, always, plain text: it is the page's only word on the matter.
- **LT136.21 Figures** (MT.21): Time, Speed (tokens/s), Conversation (tokens); a run of gaps one row, `speeds-gap`. Opening it turns Live updates Off, as NC130.11.
- **LT136.22 Nothing in the range**: `speeds-range-empty` when the range (or that instance in it) has no answer; `speeds-empty` when the configuration has no history yet. That sentence stands alone: no charts, no `node-history-no-samples` (review: one fact, said once). Under the charts, always: `p.muted` `speeds-scope`; and `speeds-untimed` when `untimed` is above 0, also when nothing else is there.
- **LT136.23 Changes.** Each of `marks` inside the range is a 1 px dashed vertical line, `--control`, at its step on all three plots, and a row in a list under them, `h2` `speeds-changes`, newest first: the time, then `speeds-change-settings` or `speeds-change-version`, and the instance's name when All shows two or more. None or no `marks` (before SH7): no line, no heading.
  (Review) The changes' places are numbered from 1, the oldest: the number stands over its line on every plot (`--fs-sm`, a 1.25rem row inside the `aria-hidden` drawing, only when there are marks) and opens its row in the list, weight 700, `aria-hidden`. Two changes at one step share a number; numbers nearer than 6 % of the plot's width are one label, `2–4`.
  The lines are inside the `aria-hidden` drawing; the list says it all ([1.1.1](https://www.w3.org/TR/WCAG22/#non-text-content)).
- **LT136.24 Live.** NC130.10 with one read (`poll=1`) and its own pace: the range's step, 1 minute at least (the observer adds once a minute) and 1 hour at most. Range and instance changes, and Read again, go without `poll`.
- **LT136.25 Failures and the session** as NC130.12 and .13, with the same words: `metric-lost`, `metric-session-ended`, Sign in, the charts kept; the retry after 30 s. 503 `metrics-unavailable` at arrival: `speeds-unavailable`.
- **LT136.26** At 1280, 960, 480 and 320 px, 100 and 200 % text: no sideways scroll; the six ranges wrap in the bar. Forced colours: line and marks in `CanvasText`, no fill.
- **LT136.27 Tab**: ranges, Live updates, Sign in (when shown), `speeds-all`, instances, each Figures ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).

The bar, strip, timer and session's end are `MetricScreen.tsx`'s: shared with it, not copied; its tests (`MetricWindow130`) stay green unchanged.

## 4. Strings

`{0}` numbers are grouped in the browser's locale. Reused: `node-history-*`, `metric-lost`, `metric-session-ended`, `metric-figures-paused`, `node-usage-live*`, `node-usage-updated`, `engine-name-*`, `logs-opens-window`.

| Key | English | Slice |
| --- | --- | --- |
| `speeds-title` | `Speeds` | a |
| `speeds-prefill` | `Prefill` | a |
| `speeds-generation` | `Generation` | a |
| `speeds-figure` | `{0} tokens/s` | a |
| `speeds-figure-last` | `last {0} tokens/s` | a |
| `speeds-figure-none` | `none in 5 minutes` | a |
| `speeds-live-note` | `The last 5 minutes, each chart on its own scale. The speed of one request: with two at once, the tree shows their total.` (one line at 960 px, as the failure's, so a failed read moves nothing there) | a |
| `speeds-live-none` | `No model that writes text is running, and none has answered in the last 5 minutes.` | a |
| `speeds-live-unsupported` | `The gateway running now does not keep the speeds of the last 5 minutes.` | a |
| `speeds-live-failed` | `The speeds could not be read. They are tried again every 5 seconds.` | a |
| `speeds-history` | `Speed history` | with the link |
| `speeds-history-of` | `speed history, {0}` | with the link |
| `speeds-title-of` | `Speed of {0}` | b |
| `speeds-all` | `All configurations` | b |
| `speeds-unknown` | `This address names no configuration with a history.` | b |
| `speeds-last-answer` | `last answer {0}` | b |
| `speeds-since` | `recorded since {0}` | b |
| `speeds-not-offered` | `not offered now` | b |
| `speeds-list-loading` | `Reading the configurations…` | b |
| `speeds-list-empty` | `No speed is recorded yet. Each answer that passes through the gateway is added within 2 minutes.` | b |
| `speeds-unavailable` | `The speed history is not available: the observer, which keeps it, does not answer or does not run on this system.` | b |
| `node-history-range-1y` | `1 year` | b |
| `speeds-instances` | `Instance` | b |
| `speeds-instances-all` | `All` | b |
| `speeds-length` | `Conversation length` | b |
| `speeds-summary` | `Average {0} tokens/s, in conversations of {1} tokens on average.` | b |
| `speeds-length-note` | `Every model is slower in a long conversation: a speed that falls while this line rises is normal.` | b |
| `speeds-column` / `speeds-length-column` | `Speed (tokens/s)` / `Conversation (tokens)` | b |
| `speeds-gap` | `No answer until {0}` | b |
| `speeds-range-empty` | `No answer in this range. Choose a longer one.` (at 1 year `speeds-range-empty-year`: `No answer in the last year.`) | b |
| `speeds-empty` | `No history yet. An answer is added within 2 minutes of its end.` | b |
| `speeds-scope` | `The speed of one request, for the answers that passed through the gateway, up to 2 minutes ago. Requests sent straight to an instance's own port are not counted.` | b |
| `speeds-untimed` | `Answers without timings, not in the charts: {0}.` | b |
| `speeds-changes` | `Changes` | b |
| `speeds-change-settings` | `Settings changed` | b |
| `speeds-change-version` | `Engine version {0}` | b |

## 5. Pins that move

| Pin | Becomes |
| --- | --- |
| LT134.6 (the window's requests), .9 (the content's children) | also `/api/gateway/speeds?range=5m&poll=1` (LT136.10); the section comes first |
| LT134.11, .12 (a state is one message) | the Speed history link under it (LT136.9) |
| LT134.19, LT135.7 (Tab) | in the box, LT136.12's first |
| LT135.6, .15: a press moves no scroll place, a folded tree | hold; the charts above are not touched |
| NC130.5's five ranges, `RANGES` in `node.ts` | unchanged for the metrics; the speeds have their own six |
| `GatewayWindow134`, `GatewayTree132`, `GatewayTraffic132b`, `GatewaySynopsisLive111b` | their stubs answer the new read, and counts of requests name the route they count; first link of the box |
| `HearthTokens`, `Reflow`, `test/bff.ts`; the route list's test | new classes `speed-*`, strings, `#/speeds` |

## 6. `fe/ux/check.js`, states of these two pages only

At 1280 and 320 px, light and dark, three browsers, axe, no sideways scroll. The stub's routes gain `config`; a new `speeds=` shapes the answers.

| State | Shows |
| --- | --- |
| `traffic-speeds` (a) | four configurations with names as long as this node's, one silent, one on request with recent points (`last …`), one with gaps; no row for the embedding |
| `traffic-speeds-none`, `-failed`, `-old` (a) | their sentences; `-failed` keeps the frames |
| `traffic-off` (amended) | the link under the message |
| `speeds-list` (b) | three, one `not offered now`; `speeds-list-empty`, `speeds-unavailable` |
| `speeds-one` (b) | three charts, gaps, a mark on each and its row, `untimed` |
| `speeds-two-instances`, `speeds-figures`, `speeds-range-empty`, `speeds-ended`, `speeds-unknown` (b) | the radios; the table and the switch Off; the words; the strip over the charts |

Probe `speeds` (a): at 1280 px every Prefill frame shares its left and right edges, and every Generation frame too, within 1 px; a row at most 80 px high with one-line names; at 320 px the two frames side by side with level tops. In (b) the three plots share left and right within 1 px.
By eye at the review, on this node: 960 x 860 with four configurations (the tree's first path in sight), all branches folded, 200 % text, forced colours; a row that comes or goes while the box is scrolled, in the three browsers; a real chat, then two at once beside the tree's figure; a click on each chart, twice.

## 7. What `fe/DESIGN.md` must gain (by the designer, at the review)

- 2.1: rows for `#/speeds` and `#/speeds/<config>`; the Traffic window's row gains the charts and the link.
- 5.2, Metric tile: the speed row, one link over two charts; a scale of its own, on the ladder of LT136.7, **written** where it is not fixed. Chart: "the scale is fixed" gains this exception; a series with gaps shows the range's ends; marks; an average over the range comes from the sums, never from the points.
- 5.2, Traffic tree: the charts stand above it and no fold hides them. 6, Live state: the speed windows do what the metric's does.

## 8. Gaps the architect must close, and what is out

1. **SH4: the range's averages.** An average of points weighs a second of work as an hour. The answer needs, per configuration (or instance), the sums' own: proposed `"average": {"prefill": {"rate", "context"} | null, "generation": …}`. Without it LT136.20 shows no sentence rather than a wrong one.
2. **SH4, SH7: the shape of a mark**, today only `[]`. Proposed `{"t", "instance", "kind": "settings" | "version", "version"}`, one per change; an unknown kind is not drawn.
3. **SH4: each point array holds the whole range** (as many places as steps, `null` where there was no work), or the ends of LT136.19 cannot be worked out.
4. (7) speaks of the routes' **models** gaining `config`: it must be on each **instance** of a model, since one name can be two configurations. `crates/bff/tests/gs111b1_gateway_routes.rs` already pins that; the text of (7) should say so.

Out: comparing two configurations in one drawing, a total per engine or card, colours or alerts on a slow speed, a readout under the pointer, the live context, deleting a history, an export, remembered ranges, Windows' live charts (GW8e).

Sources: WCAG 2.2, https://www.w3.org/TR/WCAG22/; `ARCHITECTURE.md`; `MetricScreen.tsx`, `NodeHistory.tsx`, `NodeTiles.tsx`, `GatewayRoutes.tsx`, `WindowLink.tsx` as of 2026-12-23. Measured: the tree's 1,319 px (brief 134). Estimates, to measure at the review: 75 and 380 px, 16rem for this node's longest name.
Preferences: above the tree, own scales, 24 hours at arrival, the ladder. Unverified: that every browser keeps what is in sight still when a row comes above it (scroll anchoring).
