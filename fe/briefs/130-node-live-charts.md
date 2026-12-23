# Brief 130: the node's live charts and the metric window (step 46)

Criteria are **NC130.n**; test names cite them so. Read with brief 70 (`MT.n`), 79 (`NM.n`) and 129 (`LW129.n`): section 6
says which of 70 and 79 stay, change or go. The data: `ARCHITECTURE.md` "GPU use, temperatures and the 5-minute charts" (GM1 to
GM3 come first). The user's words (2026-12-23, translated): on the node's page also the GPU's use, and the temperatures of CPU,
GPU, RAM and VRAM; no history charts there; inside the sections (System: CPU, RAM; GPUs: GPU, RAM) charts that update every 5 seconds
and keep the last 5 minutes; a click on a chart opens a new window for that metric with the history of its use.

**Two client slices**: A, the metric window (section 3, NC130.1 to .13), then B, the page (section 4, NC130.14 to .28). A is
built over brief 129's W1 and W2 and leaves the page as it is; B links to it and takes the history off the page, so the history is
always somewhere. Deployed together.

## 1. What exists

- `NodePage.tsx`: host list, Usage (Updated line, Live updates switch, CPU and RAM each a text and a meter), GPUs (a value list per card, Memory
  first, with a meter), Usage history (`NodeHistory.tsx`: range picker, one chart per series, Figures), Hugging Face, Engines.
- The poll reads `GET /api/node/metrics` 5 s after the last answer, while the tab is visible and the switch On.
- New on the wire: per card `busyPermille`/`busyReason`, `tempC`/`tempReason`, `vramTempC`/`vramTempReason`; on the body `cpuTempC`/`cpuTempReason`,
  `ramTempC`/`ramTempReason`; the history's `range=5m` (60 points of 5 s, the last still filling), `series=<name>` (one), `poll=1`.

## 2. Choices and why

1. **Four kinds of chart, none of a temperature, on the page.** The user named the charts: CPU, RAM, GPU, GPU
   memory. The temperature is a number beside the figure it belongs to. Charted too, two cards would mean ten drawings.
2. **The chart takes the bar's place.** Its scale is fixed and its area filled, so its right edge is the bar: how full, now. Bar plus chart would
   say one thing twice. The probe's rows, which have no chart, keep their bar.
3. **One line, the average**, filled to zero. The band of lowest and highest belongs to the window, where there is room to read it.
4. **No axis texts on the page**: one sentence says it for every chart (5 minutes, top edge 100 %).
5. **An absent sensor is not shown.** This node has no RAM temperature: a permanent "not available" is noise about something nobody can
   change here. A sensor that is there and *fails* is said.
6. **The label is the link, and the link covers the tile.** A click on the chart works; the figures stay plain text, which a
   link's name would hide or, repeated in it, change every 5 s under the reader.
7. **Use and its temperature in one window, two charts over one time axis.** That is the question a history answers ("was it hot because it
   was working?"). Never two scales in one plot.
8. **The window is live, at the pace of its range.** A new point exists once per bucket, so the bucket's step is the timer: 5 s at 1 h, 2 min at
   24 h. It arrives at **1 h**, live, so it goes on from the chart that was clicked (today's picker arrives at 24 h).
9. **Neither the page nor the window keeps the session** (settled; the user's exception is for followed logs). At its end the
   window keeps its charts and offers Sign in, as the log window does.

## 3. Slice A: the metric window

- **NC130.1 Addresses.** `#/metrics/cpu`, `#/metrics/ram`, `#/metrics/gpu/<pci>`, `#/metrics/vram/<pci>`; `<pci>` as `0000:03:00.0`, `:` or
  `%3A`. The bare `#/metrics` is rewritten in place to `#/node`. Anything else: the `h1` `metric-unknown-title`, the Message `metric-unknown`, the
  link `not-found-home`, and no metrics request.
- **NC130.2 No shell.** As LW129.8: one `main`, no skip link, banner, nav, session bar or footer. No session at arrival: the
  sign-in page, then the same address (LW129.27).
- **NC130.3 Name.** The `h1`, which takes the focus on arrival: `node-usage-cpu`, `node-usage-ram`, or `metric-gpu-use` / `metric-gpu-memory` with
  `{0}` the card's heading on the page (`node-gpu-title`, `node-gpu-title-unnamed`; `node-usage-gpu-pci` when no `/api/node` row has the address or that
  read failed). `document.title`: the `h1`, then ` | Private AI Framework`. For a card the Loading status holds until `/api/node` answered, so
  the name never changes after it is read out; `cpu` and `ram` do not ask `/api/node`.
- **NC130.4 Reads.** At arrival, together: `/api/node` (a card only), `/api/node/metrics` (`ram` and `vram` only, once, for the total), and two
  history reads at `range=1h`, without `poll`: `series=cpu`, `ram`, `gpu:<pci>` or `vram:<pci>`, and its temperature's `cpu-temp`,
  `ram-temp`, `gpu-temp:<pci>` or `vram-temp:<pci>`. Both history answers are taken together: the charts always cover one period.
- **NC130.5 Bar.** The log window's bar (LW129.11's row, padding, rule; LW129.12's long name), in this DOM and Tab order: the `h1`; the ranges
  (MT.14's radios and words, legend `node-history-range` visually hidden); `node-usage-updated` with the moment of the last good
  answer; the **Live updates** switch (`node-usage-live`), On at arrival, at the right end from 45em.
- **NC130.6 Charts.** The Chart of brief 70 (summary, axis, band, times, Figures: MT.18 to MT.21), as a `section` with an `h2`: `node-gpu-use-label`
  for `cpu` and `gpu`, `node-gpu-memory-label` for `ram` and `vram`; then, only if the temperature's answer holds a series, a
  second one, `metric-temperature`. The first answer with no series, or both with none: `node-history-empty` in its place.
- **NC130.7 Units.** Use: per mille / 10, whole %, axis 0 to `100 %`, summary `node-history-summary-cpu`. Memory: as MT.18. Temperature: whole
  °C, axis 0 to `120 °C` always, summary `node-history-summary-temp`, Figures with the unit `°C`. A value above the top is drawn at the top, and
  written as it is.
- **NC130.8 Layout.** `main` is a column at least `100dvh` high. The charts share what the bar leaves, equally, one under the other, their plots
  growing with the window, `8rem` high at least; then the page scrolls down. Padding `--space-4`, `--space-5` between them, no card or shadow. The two
  plots start and end at the same x (one axis-label column width). An open Figures grows the page, its table in its own 20rem box. No sideways scroll at
  1280 x 800, 960 x 640, 480 x 300 and 320 x 640, at 100 % and 200 % text ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
  [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).
- **NC130.9 Range change.** Both reads go again without `poll` (the user's act: it renews the session), with MT.16's skeleton, one box per
  chart shown before. A late answer of an earlier range is dropped (MT.15).
- **NC130.10 Live.** While the switch is On and the window visible, both reads go again with `poll=1`, the range's step (5, 20, 120, 900 or 3600 s)
  after the last answer, one pair at a time. The charts, summaries and Updated line change in place: no skeleton, no animation, no
  announcement, no focus move. Hidden: no timer; visible again: one read at once if a step has passed. Off: the timer stops; On: one read
  at once. With the switch Off, a range change still reads.
- **NC130.11 Figures.** Opening a Figures table with the switch On turns it **Off** and a visually hidden `role="status"` line says
  `metric-figures-paused`: rows would move under the reader every 5 s. Closing it changes nothing; the switch is the way back.
- **NC130.12 Failures.** At arrival, after a range change or a Read again: MT.23 (`node-history-failed` with Read again; an alert after an act); on 503
  `metrics-unavailable`, `node-usage-unavailable` with Read again (Windows, where no link leads here). No timer runs in
  either. A failed timer read keeps the charts, tries again after 30 s or the step, whichever is shorter, and shows in the strip (LW129.15's `div.logs-strip`, `role="status"`,
  with `triangle-alert`) `metric-lost` with the time of the last good answer, unchanged by later tries, so it is said once; the
  strip empties at the next good one.
- **NC130.13 The session ends.** A 401 once charts are held: charts, range and switch stay, the timer stops, the strip shows
  `metric-session-ended` and the button `session-sign-in` (LW129.28's dialog; the focus does not move by itself). After
  the sign-in the strip empties, both reads go, and the focus goes to the `h1`. The window becoming visible or focused tries once, as LW129.29. A
  403 shows the sign-in page.

## 4. Slice B: the page

- **NC130.14 Order.** `h2`s: `node-usage-title`, now **System**; `node-gpus`; the Hugging Face account's; `node-engines`. No Usage history, and no request to
  the history route but NC130.21's.
- **NC130.15 System.** The Updated line and the switch (MT.12), the Stale state line, `p.muted` `node-charts-note`, then a grid with two
  tiles: CPU (`node-usage-cpu`) and RAM (`node-usage-ram`). The probe's rows (MT.7), when shown, follow as today.
- **NC130.16 GPUs.** Per card: the `h3`; a grid with its tiles, `node-gpu-use-label` then `node-gpu-memory-label`; then the value list (Vendor, PCI
  address, driver, Vulkan driver), without its Memory row unless NC130.19 says so. A card of the sample that no `/api/node` row has (or `gpus`
  `null`) is a block after them: `h3` `node-usage-gpu-pci` and its tiles, no value list; it is no longer a row of the first section.
- **NC130.17 A tile.** `div.metric`, three lines `--space-1` apart:
  1. `p.metric-name`: the link (NC130.22), weight 700, underlined as links are, then the `external-link` icon;
  2. `p.metric-figures`: the figure and, `--space-4` after it, the temperature, `<n> °C`; tabular figures, wrapping when narrow. CPU and
     GPU: `node-usage-cpu-busy` (per mille / 10, rounded). Memory: `node-memory-used` (NM.2's clamping). CPU takes `cpuTempC`, RAM `ramTempC`, Use `tempC`, Memory
     `vramTempC`;
  3. the drawing, `aria-hidden`, 3rem high, the tile's width, a 1 px `--line` frame.
  No `role="meter"` in a tile.
- **NC130.18 The grid.** `repeat(auto-fill, minmax(min(100%, 20rem), 1fr))`, gap `--space-5`: two columns at 1280 px, so the System tiles and every
  card's stand on the same two columns and widths; one column at 320 px, and at 200 % text at 1280 px. One card, two or four are the same block
  repeated: nothing is laid out by their count.
- **NC130.19 What a figure looks like without a reading.** The words are `.muted`, in the figure's place, and the chart and the link stay
  (its last minutes and its history are still true) unless said:

  | Reading | Shown |
  |---|---|
  | `busyReason` `card-idle` | `node-gpu-idle` |
  | `busy-read-failed`, or an unknown reason | `node-gpu-use-read-failed` |
  | `sensor-pending`, or both fields `null` or missing | `node-sensor-pending` |
  | `busy-no-source` | no Use tile at all |
  | memory `memory-read-failed` | `node-gpu-memory-read-failed` |
  | memory `memory-no-source` | no Memory tile: the value list keeps NM.3's Memory row and words |
  | `cpu`, `ram` with a reason | today's words (`node-usage-cpu-no-baseline`, `node-usage-cpu-failed`, `node-usage-ram-failed`) |
  | a temperature `temperature-read-failed`, or an unknown reason | `node-temp-failed` beside the figure |
  | a temperature `temperature-no-source`, `card-idle`, `sensor-pending`, `null` or missing | nothing |

  A card's Use tile shows whenever the sample is live, in probe mode too; its Memory tile only in live mode (NM.5). A card with no tile has no grid.
- **NC130.20 The drawing.** The series' 60 points of `range=5m`, `viewBox="0 0 60 100"`, steps as MT.19: the average line (`.node-history-avg`,
  2 px `--accent`) and, from it down to 0, the fill (`.node-history-band`, `--accent-soft`); no edge lines. The scale is fixed: 0 to 100 % for CPU and Use, 0 to the sample's
  total for memory, so the height is comparable between cards. The last point is drawn as it comes (the average of its seconds so far); `null` there or
  anywhere draws nothing: no bridge, no zero. With no answer yet, no such series or no point: the empty frame, the same size. The
  chart moves one step at each answer, with no transition, so reduced motion has nothing to stop. Forced colours: the frame and the line in `CanvasText`, no
  fill.
- **NC130.21 One tick.** At arrival, at Read again and at each poll the page sends `/api/node/metrics` and `/api/node/metrics/history?range=5m&poll=1` together:
  one timer, armed 5 s after both have answered. MT.11's rules hold for the pair: nothing while hidden, with the switch Off or in the
  unavailable view; both at once on the return; one pair in flight at most. Neither renews the session: after 30 minutes with
  no other act the page's poll gets a 401 and shows the sign-in page, as today. The skeleton does not wait for the charts.
- **NC130.22 The link.** The component of LW129.1 and LW129.2 (same click, same size, no `rel`, one window per name; it takes the words and the first icon, none here), `href`
  NC130.1's address, `target` `private-ai-metric-cpu`, `-ram`, `-gpu-<pci>`, `-vram-<pci>` with `:` and `.` as `-`. Its words are the tile's
  label; visually hidden: for a card, `node-gpu-title-unnamed` (or `node-usage-gpu-pci`) before it; after it `node-chart-history` and
  `logs-opens-window`. Names: "CPU load history (opens in a new window)", "GPU 2 Memory history (opens in a new window)"
  ([2.4.4](https://www.w3.org/TR/WCAG22/#link-purpose-in-context), [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)). No figure is ever in the name.
- **NC130.23 The whole tile.** The link's `::after` covers the tile, so a click on the chart or the figures opens it. Hover: the frame turns
  `--accent`. Focus: the guide's ring around the whole tile, not only the words ([2.4.7](https://www.w3.org/TR/WCAG22/#focus-visible)).
  One Tab stop a tile.
- **NC130.24 Quiet.** A poll announces nothing, moves no focus, adds no live region and replaces no link element: focus on a tile stays through
  every answer ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). The switch is the way to stop the movement
  ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide)).
- **NC130.25 The charts' read fails** (any answer but 200 and the session's two) while the metrics answer: the figures go on, each chart keeps its
  last drawing or its empty frame, and `node-charts-failed` stands in place of `node-charts-note`, no role, until a good answer. A failed metrics
  read is the Stale state line's, as today.
- **NC130.26 Unavailable** (503: Windows, the observer down): under System `node-usage-unavailable` and the probe's rows as MT.9; no note, no tile, no link, no
  poll. No sample yet (MT.8) and failed at arrival (MT.10): their sentence, no tile, no note; the poll brings the tiles.
- **NC130.27 Copy this page**: each tile's label, its figure and its temperature as shown, none of its hidden words; not the switch or the
  note (`data-copy="skip"`).
- **NC130.28 Tab order.** Read again, Copy this page, Live updates, CPU, RAM, each card's Use and Memory, the Hugging Face controls
  ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).

## 5. The figures without the picture

The drawing repeats what text holds ([1.1.1](https://www.w3.org/TR/WCAG22/#non-text-content)): the current figure beside it, and its last 5 minutes, point by point at the
same 5 s step, in the window's Figures, whose 1 h range is the arrival one. The accent on the page's background keeps 3:1 in both
themes (the chart of brief 70, [1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)); no new colour or token. No tile changes colour when
hot or full: no threshold is known for every card, and none was asked.

## 6. What stays, moves and goes

- **Moves to the window** (slice A reuses, slice B removes from the page): the range picker, summaries, band, axes, Figures (MT.14, MT.16 to MT.21, MT.23), with
  NC130.7's units; the range at arrival becomes 1 h.
- **Goes with B**: MT.4's and MT.5's meters, NM.2's Memory row, NM.4's Usage rows, MT.2's and MT.13's history read, MT.22 and MT.24 on
  the page, `memoryTop`'s live sample from the page, `chartLabel`, the picker and grid of `NodeHistory.tsx`, `.node-history-grid` if unused.
- **Stays**: MT.3 (but the title), MT.7 to MT.12, NM.3 and NM.5 to NM.7 (the probe's rows keep their meters).
- **Tests**: `NodeHistory70b`, `NodeHistoryAlign78`, `NodeHistoryUx70` move to the window or go; `NodeUsage70`, `NodeGpuMemory79`, `NodeLive52`, `NodeLive52Ux`, `NodeMemory24`, `NodePage`
  (the `h2`s and the page's classes), `CopyFacts17f` and `HearthTokens` H1a.12 (the 8rem) are amended by name. `NodeProbeStatus` holds.
- The order of the page's rest, the probe and the Gateway row do not change.

## 7. Strings (`fe/src/strings/en_US.json`)

`°C`, `%` and numbers are units, in the code.

| Key | English | Slice |
|---|---|---|
| `metric-gpu-use` (new) | `Use of {0}` | A |
| `metric-gpu-memory` (new) | `Memory of {0}` | A |
| `metric-temperature` (new) | `Temperature` | A |
| `metric-unknown-title` (new) | `Metric` | A |
| `metric-unknown` (new) | `This address names no metric of this node.` | A |
| `metric-figures-paused` (new) | `Live updates are off now, so the figures stay still while you read them.` | A |
| `metric-lost` (new) | `No new figures since {0}: the history could not be read. It is tried again by itself.` | A |
| `metric-session-ended` (new) | `Your session has ended. Sign in to go on from here; the charts are kept.` | A |
| `node-gpu-use-label` (new) | `Use` | A |
| `node-history-summary-temp` (new) | `Average {0} °C, lowest {1} °C, highest {2} °C.` | A |
| `node-usage-title` (changed) | `System` | B |
| `node-charts-note` (new) | `Each chart shows the last 5 minutes. Its top edge is 100 %.` | B |
| `node-charts-failed` (new) | `The charts could not be read. They are tried again every 5 seconds.` | B |
| `node-chart-history` (new) | `history` | B |
| `node-gpu-idle` (new) | `Idle: not measured, so the card can sleep.` | B |
| `node-gpu-use-read-failed` (new) | `This card's use could not be read.` | B |
| `node-sensor-pending` (new) | `Not measured yet.` | B |
| `node-temp-failed` (new) | `Temperature not read` | B |

Removed with B: `node-history-title`, `node-gpu-memory-host`, `node-gpu-memory-host-unnamed`.

## 8. The UX check

The stub: the live cards, CPU and RAM gain the new fields, `sensors=ok` (default: Use 42 % and 98 %, 61 and 74 °C, VRAM 70 and 82 °C, CPU 58 °C, RAM
`temperature-no-source`, the third card without a VRAM sensor), `idle` (first card `card-idle`), `failed` (every new reading `*-read-failed`), `none`
(every one `*-no-source`), `pending`. The history honours `range` and `series`; `history=late` answers the arrival, then 502; `history=401` the arrival, then 401.

| State | Set, address | Expects |
|---|---|---|
| `node`, `node-gpu-memory-live`, `node-gpu-memory-mixed`, `node-long` (amended) | as today | `.metric` in place of the blocks' meters; `h2` System; no `node-history-title` |
| `node-charts` (new) | `node=live` | 8 `.metric`, 8 links, `61 °C`, no words for the RAM's temperature |
| `node-charts-idle`, `-failed`, `-none`, `-pending` (new) | `node=live&sensors=...` | NC130.19's rows; `none`: 5 tiles |
| `node-charts-gaps` (new) | `history=empty`, `history=failed` | empty frames of the same height; `node-charts-failed` |
| `node-usage-unavailable` (amended) | as today | no `.metric`, no link to `#/metrics` |
| `metric-cpu`, `metric-gpu` (new) | `#/metrics/cpu`, `#/metrics/gpu/0000:03:00.0` | bar, two charts, no `.banner`, no `.nav`, `1 hour` checked |
| `metric-ram` (new) | `#/metrics/ram` | one chart, no `metric-temperature` |
| `metric-figures` (new) | open the first Figures | the table, the switch Off, `metric-figures-paused` |
| `metric-lost`, `metric-session-ended` (new) | `history=late`, `history=401`, a 5 s wait | the strip, the charts still there |
| `metric-empty`, `metric-failed`, `metric-unavailable`, `metric-unknown` (new) | `history=empty`, `failed`, `down`; `#/metrics/none` | their words; no chart |

The old `node-history*` states go with B. The designer's review also opens real windows in the three browsers and measures, at 1280 px, that the tiles of every section
share their two columns' left and right edges.

## 9. Out of scope, and the user's question

- Out: a chart of the temperatures on the page; colours or alerts at a threshold; the current figure in the window; a readout under the pointer
  (Figures holds every value; the next thing to add if reading a moment off the chart proves common); a power or fan figure; NVIDIA; remembering a window's range or size.
- **The user's question**: a metric window left open and untouched stops after 30 minutes, when the session ends, and asks for the sign-in with its charts
  kept. Recommended, and built so: yes, stop. A followed log renews the session by his decision because lines would be missed; here nothing is lost, since the
  observer keeps the history and one sign-in brings it back, and every window that renews it is one more forgotten
  window that leaves the administration open. The other choice: an open, live metric window renews it too.
- Preferences, not facts: 120 °C as the top, 1 h at arrival, the average line alone on the page.

## 10. After the review (2026-12-23): proposed, not built

- **NC130.29 The frame.** `.metric-plot`'s border is `--control` in place of `--line`, `--accent` on hover as now: `--line` is about 1.2:1 on
  the page's background, so the tile does not read as one thing to click and an empty chart almost vanishes. Amends NC130.17.
- **NC130.30 Level charts.** `.metric-plot` takes `margin-top: auto`: when one tile's words wrap and its neighbour's do not, the two charts of a row
  keep the same top edge (measured 26 px apart with a failed use reading at 1280 px, 0 with the rule).
- The temperature under a long memory figure at 320 px stays: the pair is 290 to 301 px wide in 288 px, and nothing is cut or lost.
