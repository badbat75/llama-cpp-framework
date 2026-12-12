# Brief 70: the node page's live figures and their history (M6)

Criteria are numbered **MT.n**; test names cite them so (`MT.4`). No `MT.` id exists in `fe/src` (grep
`MT\.[0-9]`, 2026-12-12). The design is `ARCHITECTURE.md` "Always running, and the node's metrics"
(slice 9, M6; the user's choices of 2026-12-11 under "Decided by the user"). Brief 69 is taken, so this
is 70.

**Two slices.** Part A (MT.1 to MT.13) is the live section and its poll; part B (MT.14 to MT.27) the
history. Each is one tester run. Part B needs part A's readers (MT.1) and section placement (MT.3).

---

## 0. What exists (main at 55d6d4ca, M5 uncommitted in the tree)

- **`GET /api/node/metrics`** (M5, `crates/bff/tests/m5_metrics.rs` header): session *peeked* (a poll
  leaves the idle deadline where it was). 200 answers
  `{readAt, gpus: [{pci, totalMib, usedMib} | {pci, reason}], ram: {totalMib, usedMib} | null, ramReason,
  cpu: {busyPermille} | null, cpuReason}`. Before the observer's first sample: `readAt` `null`, `gpus`
  `[]`, the four others `null`. A present value has a `null` reason. Reasons: `memory-no-source`,
  `memory-read-failed` (a card), `ram-read-failed`, `cpu-read-failed`, `cpu-no-baseline` (the first
  sample: the load needs two reads a second apart). The cards come in bus order and every display-class
  PCI device is listed (amdgpu with a reading, any other driver `memory-no-source`).
- **`GET /api/node/metrics/history?range=1h|4h|24h|7d|30d`**: session *current* (it renews the idle
  deadline, so it may **not** be polled: `fe/DESIGN.md` 6, Live state). 200 answers
  `{range, step, series: [{name, points: [{t, min, avg, max} | null]}]}`; `t` the bucket's start in
  epoch seconds, a `null` point a gap (no sample in that bucket). Series names: `cpu` (per mille),
  `ram` (MiB used), `vram:<pci>` (MiB used) for each card with a reading, in name order. Each range is
  one tier: 1 h of 5 s buckets, 4 h of 20 s, 24 h of 2 min, 7 d of 15 min, 30 d of 1 h, so about 720
  points a series (672 for 7 d).
- **Errors of both routes**: 503 `metrics-unavailable` (observer down, or no answer within 2 s live, 10 s
  history; **always** on Windows, without connecting), 400 `metrics-bad-range` (history only), 401
  `session-required`, 403 `session-not-administrator` (the session is ended), 502 `client-other`.
- **The page today** (`fe/src/NodePage.tsx`): `h1`, the "Read at" line, Read again and Copy this page,
  the host list (Host name, OS, Kernel, Private AI Framework, Gateway), the Hugging Face account, Engines,
  GPUs (one `h3` and `dl` per card), and last the **GPU memory** section of brief 52: *live* when
  `GET /api/node`'s rows carry `memory` (LM4), else the engine probe's rows from `GET /api/node/devices`
  labelled "Measured by the engine's probe at ...". No timer; one silent re-read of `/api/node` when the
  tab returns (52.10).
- **M7 (after M6 is deployed)** removes `memory`, `memoryReason` and `memoryReadAt` from
  `GET /api/node`. So M6 stops reading them: from this brief on, the live figures come from
  `/api/node/metrics` only, and M7 can delete the types with no page change.
- **`pai`** shows no live CPU, RAM or VRAM of the node and no history: the web is first. Units stay MiB
  (brief 23, 52) and the CPU a percentage.

## 1. Design choices (and why)

1. **One section, "Usage", right after the host list** (question 1). The live figures are what an
   administrator opens this page for most often, so they come before the slower facts (Hugging Face,
   engines, drivers). It holds CPU load, system memory, then each GPU's memory, all as the same row
   (label, text, meter) brief 52 built, so the page grows one known shape, not a new one. The old "GPU
   memory" section at the page's end goes; its probe fallback moves into Usage, in the GPUs' place.
2. **The history is its own section, "Usage history", right after Usage**: a range picker and one small
   chart per series, two to a row from 45em. One chart per series (small multiples), because the series
   have different units and scales (per cent, MiB of 64 GiB, MiB of 32 GiB): one shared axis would
   flatten the smaller ones.
3. **Polled every 5 s while visible, with a Live updates switch** (question 2). The user chose a poll
   (ARCHITECTURE question 3). Auto-updating figures beside other content need a way to pause them
   ([2.2.2 Pause, Stop, Hide](https://www.w3.org/TR/WCAG22/#pause-stop-hide)), which brief 52 avoided by
   not polling. The Switch component exists; On at every arrival. 5 s is every other poll's cadence on
   this UI (`fe/DESIGN.md` 6); the sample is newer each second, so a faster poll is possible (question 2).
4. **The history is read, never polled**: at arrival, at a range change and at Read again. Its route
   renews the session, so a timer would keep an idle tab signed in forever (`fe/DESIGN.md` 6).
5. **The chart is a drawing; the text is the data.** Each chart has a visible one-line summary (average,
   lowest, highest) and its full figures as a table behind a native disclosure. The drawing is
   `aria-hidden`: everything it shows is in that text, so a screen reader hears it once
   ([1.1.1](https://www.w3.org/TR/WCAG22/#non-text-content), W3C tutorial "Complex images":
   https://www.w3.org/WAI/tutorials/images/complex/). No hover tooltips (the table carries the values;
   preference, and no 1.4.13 surface).
6. **Average as a line, lowest to highest as a band.** The line is `--accent` 2 px, the band's two
   edges `--control` 1 px with an `--accent-soft` fill between them. Every mark that carries a value
   meets 3:1 ([1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)); the fill is decoration.
   Each bucket is drawn as a step across its own width, so a bucket alone between gaps still shows.
   **A gap is drawn as nothing**: the line and the band stop and start again, never bridging it, so "no
   data" never reads as "zero".
7. **Unavailable is said once, and the history section is left out.** On Windows the route is always
   503; a "Usage history" heading over "not available" would be empty chrome (`fe/DESIGN.md` principle
   4). Usage says it in one sentence and shows the probe's GPU rows (LM's fallback, as ARCHITECTURE
   asks).
8. **A GPU is named as on the rest of the page**: the metrics' `pci` joined with `/api/node`'s `gpus`
   by PCI address, so "GPU 2: AMD Radeon AI PRO R9700 (0000:07:00.0)" is the same number as its `h3`
   below.

## 2. Strings (`fe/src/strings/en_US.json`)

New keys:

| Key | English |
| --- | --- |
| `node-usage-title` | `Usage` |
| `node-usage-updated` | `Updated at {0}` |
| `node-usage-live` | `Live updates` |
| `node-usage-live-on` | `On` |
| `node-usage-live-off` | `Off` |
| `node-usage-cpu` | `CPU load` |
| `node-usage-cpu-busy` | `{0} % busy` |
| `node-usage-cpu-no-baseline` | `Not measured yet: the load needs two readings a second apart.` |
| `node-usage-cpu-failed` | `The CPU load could not be read.` |
| `node-usage-ram` | `System memory (RAM)` |
| `node-usage-ram-failed` | `The system memory could not be read.` |
| `node-usage-gpu-pci` | `GPU at {0}` |
| `node-usage-no-sample` | `No figures yet: the observer service has just started. They appear within a few seconds.` |
| `node-usage-unavailable` | `Live figures and their history are not available: the observer service did not answer. On Windows there is none yet.` |
| `node-usage-failed` | `The live figures could not be read.` |
| `node-history-title` | `Usage history` |
| `node-history-range` | `Range` |
| `node-history-range-1h` | `1 hour` |
| `node-history-range-4h` | `4 hours` |
| `node-history-range-24h` | `24 hours` |
| `node-history-range-7d` | `7 days` |
| `node-history-range-30d` | `30 days` |
| `node-history-loading` | `Reading the history…` |
| `node-history-empty` | `No history for this range yet: the observer keeps it from its first start.` |
| `node-history-failed` | `The history could not be read.` |
| `node-history-summary-cpu` | `Average {0} % busy, lowest {1} %, highest {2} %.` |
| `node-history-summary-mib` | `Average {0} MiB used, lowest {1} MiB, highest {2} MiB.` |
| `node-history-no-samples` | `No samples in this range.` |
| `node-history-figures` | `Figures` |
| `node-history-time` | `Time` |
| `node-history-min` | `Lowest ({0})` |
| `node-history-avg` | `Average ({0})` |
| `node-history-max` | `Highest ({0})` |
| `node-history-gap` | `No sample until {0}` |

Reused unchanged: `node-gpu-memory` (also for RAM: its text names no GPU), `node-gpu-memory-host`,
`node-gpu-memory-host-unnamed`, `node-gpu-title`, `node-gpu-title-unnamed`, `node-gpu-memory-no-source`,
`node-gpu-memory-read-failed`, `node-gpu-memory-live-failed`, `node-gpu-memory-probed`,
`node-gpu-memory-device`, `node-gpu-memory-none`, `node-failed`, `read-again`, `node-read-again-done`,
`stale-state`.

Removed (no longer used, `strings.test.ts`): `node-gpu-memory-title`, `node-gpu-memory-live`.

Not text, so not keys: the numbers, `%`, `MiB`, the PCI address, `CPU` inside a key's own text, the times.

## 3. Part A: the Usage section (MT.1 to MT.13)

- **MT.1 The readers** (`fe/src/node.ts`, beside `readNode`). `readMetrics()` GETs
  `/api/node/metrics` and answers one of: `{ok, sample}`; `unavailable` (503 with key
  `metrics-unavailable`); `ended` (401); `revoked` (403); `failed` (anything else: another status or key,
  a malformed body, a network failure, the 15 s GET limit). The sample: `readAt` text or `null`; `gpus`
  the array's object items in order, each `{pci, reading: {totalMib, usedMib} | null, reason}` (a
  reading only when both are finite numbers of at least 0, `reason` text or `null`), items without a
  text `pci` left out; `ram` the same pair or `null`, `ramReason` text or `null`; `cpu` `busyPermille`
  when a finite number in 0..1000, else `null`, `cpuReason` text or `null`. `readHistory(range)` GETs
  `/api/node/metrics/history?range=<range>` and answers `{ok, history}`, `unavailable`, `ended`,
  `revoked` or `failed` as above (400 `metrics-bad-range` is `failed`); the history: `step` a positive
  number, `series` the items with a text `name` and an array `points`, each point `{t, min, avg, max}`
  when all four are finite numbers, else `null` (a gap). A body without `series` or `step` is `failed`.
- **MT.2 Arrival.** The page sends `GET /api/node`, `GET /api/gateway/enabled`, `GET /api/node/metrics`
  and `GET /api/node/metrics/history?range=24h` together, before any answers. The page skeleton (17a.4)
  holds until the first three answered (not the history: MT.16). `GET /api/node/devices` is sent only
  after the metrics answer, and only when the GPU part is in probe mode (MT.7): the answer is
  `unavailable` or `failed`, or a sample with a `readAt` whose `gpus` has no reading. A sample with
  `readAt` `null` sends no probe read. The page no longer reads `memory`, `memoryReason` or
  `memoryReadAt` from `GET /api/node`.
- **MT.3 Where and in what order.** After the host list (`dl.assets`) and before the Hugging Face
  account: `h2` `node-usage-title`; then one row holding the line `node-usage-updated` (MT.11) and the
  Live updates switch (MT.12); then the Stale state line (`fe/DESIGN.md` 5.2); then the CPU row (MT.4),
  the RAM row (MT.5) and the GPU part (MT.6 or MT.7). Then the history (part B), then the Hugging Face
  account, Engines and GPUs as today. The old GPU memory section at the page's end is gone. Every row is
  a `div.memory-row` (52.6): label `p` bold, then the text `p`, then the meter, or the label and one
  `p.muted` reason with no meter.
- **MT.4 CPU row.** Label `node-usage-cpu`. With `cpu`: text `node-usage-cpu-busy` with
  round(busyPermille / 10), and a `role="meter"` named by the label, `aria-valuemin` 0, `aria-valuemax`
  100, `aria-valuenow` that percentage, `aria-valuetext` the row's text, fill the same share. With `cpu`
  `null`: `p.muted` `node-usage-cpu-no-baseline` for `cpu-no-baseline`, else `node-usage-cpu-failed`.
  Example: 250 reads "25 % busy".
- **MT.5 RAM row.** Label `node-usage-ram`. With `ram`: text `node-gpu-memory` with free = max(0, total
  minus used) and total, and the meter as 52.4 (max the total, now the used clamped to 0..total). With
  `ram` `null`: `p.muted` `node-usage-ram-failed`. Example: total 65536, used 4096 reads "61440 MiB free
  of 65536 MiB".
- **MT.6 GPU rows, live mode.** When at least one card of the latest sample has a reading: one row per
  card of the sample, in its order, as 52.4 (a reading) and 52.6 (a reason, `memory-no-source` its own
  text, any other or missing reason `node-gpu-memory-read-failed`). The label as 52.5, with n the place
  (from 1) of the `/api/node` row whose `pci` equals the card's: `node-gpu-memory-host` (n, name, pci),
  `node-gpu-memory-host-unnamed` (n, pci) when that row has no name; `node-usage-gpu-pci` (pci) when no
  `/api/node` row has that address or `/api/node`'s `gpus` is `null`. No probe row shows.
- **MT.7 GPU part, probe mode.** Otherwise (a sample whose cards have no reading, `unavailable`,
  `failed`): the probe's rows exactly as 52.7, after the RAM row: `node-gpu-memory-live-failed` first
  when any card of the sample has `memory-read-failed`, then the `node-gpu-memory-probed` line, then the
  rows, `node-gpu-memory-none` for an empty probe, `node-failed` with Read again for a failed probe read.
  A later poll whose sample has a reading turns the part live (and the reverse, reading the probe then if
  the page holds none).
- **MT.8 No sample yet.** A sample with `readAt` `null`: under the `h2`, one `p` `node-usage-no-sample`
  and nothing else of the section (no Updated line, no switch, no rows); the poll runs (MT.11). The next
  sample with a `readAt` fills the section, announcing nothing.
- **MT.9 Unavailable.** `unavailable` at arrival: under the `h2`, one `p` `node-usage-unavailable`, no
  Updated line, no switch, no CPU or RAM row, then the GPU part in probe mode (MT.7), and no history
  section at all (MT.24). No poll starts; Read again tries again. `unavailable` from a later poll is a
  failed poll (MT.11): the figures stay.
- **MT.10 Failed.** `failed` at arrival: under the `h2`, one `p` `node-usage-failed`, then the GPU part in
  probe mode; the poll runs, and its first good sample fills the section. A paragraph, never an alert:
  nobody acted (`fe/DESIGN.md` 6).
- **MT.11 The poll.** While the switch is On, the tab visible and the section not in MT.9's state:
  `GET /api/node/metrics` 5000 ms after the previous metrics answer or failure, never with one in flight
  and never while Read again runs. Hidden tab: no read; on its return to visible, one read at once, then
  the cadence. A good sample replaces the figures and sets `node-usage-updated`'s `{0}` to a `time`
  whose `dateTime` is `readAt` as sent and whose text is the local time with seconds
  (`toLocaleTimeString`, `timeStyle: 'medium'`); left out when `readAt` does not parse. A failed poll
  (`failed`, `unavailable`) keeps the last figures and feeds the Stale state rule (`useStaleState`: the
  line after 15 s with no good answer, cleared by the next). 401 signs out (`ended`), 403 signs out
  (`revoked`), as the page's own read. The poll writes no status line and moves no focus. It replaces
  52.10: the tab's return no longer re-reads `GET /api/node`. With fake timers: 60 s visible and idle
  send 12 metrics reads and no `/api/node`, `/api/node/devices` or history read.
- **MT.12 Live updates switch.** The Switch of `fe/DESIGN.md` 5.2 (`input type="checkbox"
  role="switch"`) with visible label `node-usage-live` and its word `node-usage-live-on` / `-off`
  beside it, the switch, label and word one flex item; checked at every arrival. Off: the poll stops at
  once (a read in flight is let land, its answer shown) and no read is sent; the Updated line keeps its
  last time. On again: one read at once, then the cadence. It writes nothing to the server and is not
  remembered across visits. The Updated line and the switch sit on one line from 45em (the switch at the
  line's end, `--space-3` between them), wrapping to two below it; the switch's centre on the line's
  centre within 1 px.
- **MT.13 Read again, Copy, Tab order.** Read again re-reads `/api/node`, the gateway, the metrics and
  the history at the selected range (and the probe when MT.7 needs it), in parallel; `node-read-again-done`
  as today, only when `/api/node` answered; the poll's next read is 5 s after Read again's metrics
  answer. Copy this page copies the Usage section's label and text lines as they show (not the switch row:
  `data-copy="skip"`, not the meters) and nothing of the history (`data-copy="skip"` on its section). Tab
  order: Read again, Copy this page, Live updates, the range radios (one stop), each chart's Figures in
  chart order (and a table's scroll box when open and overflowing), then the Hugging Face controls.

## 4. Part B: Usage history (MT.14 to MT.27)

- **MT.14 Section and range picker.** After the Usage section: `h2` `node-history-title`, then the
  Radio group of `fe/DESIGN.md` 5.2 (`fieldset`, `legend` `node-history-range`, five radios
  `node-history-range-1h`, `-4h`, `-24h`, `-7d`, `-30d` in that order, a short group in one row that
  wraps), 24 h checked at arrival (question 3). The picker shows as soon as the section does, whatever the
  read's state.
- **MT.15 Reads.** At arrival with `range=24h` (MT.2); at each change of the checked radio with that
  range (an arrow key that moves the check reads too: a read, not a change of context,
  [3.2.2](https://www.w3.org/TR/WCAG22/#on-input)); at Read again with the checked range. Never on a
  timer. A read's answer is dropped when a later read was sent (a sequence number, as `readSeq`), and
  when the page was left.
- **MT.16 Loading.** While the section's read is open: the charts are gone, a `role="status"` visually
  hidden `node-history-loading` is there at once and, after 300 ms, one `.skeleton-box` per series of
  the last answer (two at arrival), in the charts' grid (`fe/DESIGN.md` Skeleton). The page skeleton never
  waits for this read.
- **MT.17 Which charts, in what order.** One chart per series of the answer, in its order, for the names
  `cpu`, `ram` and `vram:<pci>`; any other name is left out. Each chart is a `section` whose `h3` is
  `node-usage-cpu`, `node-usage-ram`, or the GPU's label of MT.6 for the `pci` after `vram:`.
- **MT.18 Axes.** CPU: values are per mille / 10, the axis 0 to 100 %. Memory: values in MiB, the axis 0
  to the total of the latest good live sample for that series (RAM's `totalMib`, the card's
  `totalMib`), else the highest `max` of the range (1 when that is 0). Labels as text outside the drawing,
  `--fs-sm`, `--muted`: the axis top (`100 %`, or `<n> MiB`) at the plot's top left, `0` at its bottom
  left; under the plot, the range's start (the first point's `t`) at the left and its end (the last
  point's `t` + `step`) at the right, each a `time` (`dateTime` the UTC ISO moment, text the page's
  `shown`: medium date, short time).
- **MT.19 The drawing.** An inline `svg` (`aria-hidden="true"`, with the labels of MT.18 in the same
  `aria-hidden` block), `viewBox="0 0 <points> 100"`, `preserveAspectRatio="none"`, every stroke
  `vector-effect="non-scaling-stroke"`; the plot 6rem high and the column's width. Point i spans x i to
  i + 1; y = 100 minus value / axis top x 100, clamped to 0..100. For each run of consecutive non-null
  points: the band (a closed step path along each `max`, back along each `min`) filled `--accent-soft`;
  the `min` and `max` step lines `--control` 1 px; the `avg` step line `--accent` 2 px. A `null` point
  draws nothing, so each run is its own paths. Two decorative lines in `--line` at y 0 and 100. Colours
  through classes and the tokens only, so both themes follow; under `forced-colors: active` the avg line
  is `CanvasText`, the edges `GrayText` and the band has no fill.
- **MT.20 The summary.** Under each `h3`, one `p`: CPU `node-history-summary-cpu` (the mean of the
  points' `avg`, the lowest `min`, the highest `max`, each per mille / 10 rounded to a whole per cent);
  memory `node-history-summary-mib` (the same, rounded to a whole MiB). Gaps are left out of all three.
  A series with no non-null point: `p.muted` `node-history-no-samples`, and no drawing and no Figures.
- **MT.21 Figures.** After the drawing, a native `details` whose `summary` shows `node-history-figures`
  followed by the chart's `h3` text in a visually hidden span (its name "Figures CPU load", so the
  summaries are told apart, [2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels),
  [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)). Closed by default; its table is rendered only
  while open. The table (`aria-labelledby` the chart's `h3`): columns `node-history-time`,
  `node-history-min`, `node-history-avg`, `node-history-max`, the last three with the unit (`%` or `MiB`)
  as `{0}`; one row per non-null point, oldest first, the time a `time` (medium date; medium time for
  1 h and 4 h, short for the rest), the three figures as in MT.20 (rounded the same way), right-aligned
  with tabular figures; a run of `null` points is one row: its first `t` in the time cell and one cell
  spanning the three, `node-history-gap` with `{0}` the run's end (last `t` + `step`) as a `time`. The
  table sits in `div.table-scroll`, which, holding no control, gets `tabindex="0"`, `role="region"` and
  the `h3` as its name (`aria-labelledby`), so a keyboard user can scroll it at 320 px
  ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard), [1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).
- **MT.22 Empty.** An answer with no series of the three kinds: `p` `node-history-empty` under the
  picker, no chart.
- **MT.23 Failed.** `failed`: `p` `node-history-failed` and the page's Read again component (`ReadAgain`)
  under the picker, which re-reads the history only. A paragraph, not an alert, at arrival; after a range
  change or this Read again the paragraph is `role="alert"` (the user acted, `fe/DESIGN.md` 6).
- **MT.24 Unavailable.** `unavailable` (any read): the whole section is left out, `h2` included, and
  MT.9's sentence speaks for it. A later Read again whose history answers brings the section back with
  the checked range kept. If the focus was in the section when it goes, it moves to the page's `h1`
  (`focusHeading`).
- **MT.25 Session.** `ended` and `revoked` sign out as the page's own read does.
- **MT.26 Layout.** The charts sit in a grid, `repeat(auto-fill, minmax(min(100%, 20rem), 1fr))`, gap
  `--space-5` across and down; two columns at 1280 px in the 880 px column, one at 320 px. `--space-4`
  between the picker and the grid. Inside a chart: `h3`, summary, drawing, Figures, `--space-2` apart. A
  GPU label of 256 unbroken characters wraps inside its chart (`overflow-wrap: anywhere`,
  `min-width: 0` on the grid item). No sideways scroll of the page at 320 px, at 200 % text, or with
  1.4.12 spacing; only an open table's box may scroll. If the coder sets a min-height or min-width, amend
  `fe/src/HearthTokens.test.ts` H1a.12 by name.
- **MT.27 UX states** (`fe/ux/stub.py`, `fe/ux/check.js`; the designer runs the check in the review). The
  stub's two routes and switches: `metrics=live` (default: `readAt` `2026-12-12T09:14:03Z`, the three
  cards of `node=live` by PCI address with 2210, 30100 and 391 MiB used, `ram` 65536 / 21000, `cpu` 250),
  `metrics=nosample`, `metrics=nvidia` (the cards of `node=mixed` but none with a reading), `metrics=down`
  (503 `metrics-unavailable`), `metrics=long` (32 cards with readings, for `node=long`); `history=ok`
  (default: the five series of 720 points, a run of 30 gaps in the middle, `step` 120), `history=empty`,
  `history=failed` (502 `client-other`), `history=down` (503). New check states, each at 1280 and 320 px,
  light and dark: `node-usage` (`node=live`), `node-usage-nosample`, `node-usage-unavailable`
  (`metrics=down&history=down&probe=node`), `node-usage-probe` (`metrics=nvidia&node=mixed&probe=node`),
  `node-history`, `node-history-empty`, `node-history-failed`, `node-history-figures` (the CPU Figures
  opened), and `node-long` with `metrics=long`. The existing states `node-gpu-memory`,
  `node-gpu-memory-live`, `node-gpu-memory-mixed` and `node-gpu-memory-read-failed` lose their
  `h2 node-gpu-memory-title` expectation for `node-usage-title` and take their figures from `metrics=`.

## 5. Every state, in one place

| State | Usage | Usage history |
| --- | --- | --- |
| Page loading | the page skeleton (MT.2) | not shown until the page shows |
| History loading | (as read) | picker, hidden status, skeleton boxes after 300 ms (MT.16) |
| No sample yet | `node-usage-no-sample`, poll runs (MT.8) | whatever its read answered (normally empty, MT.22) |
| Live, cards with readings | Updated line, switch, CPU, RAM, GPU rows (MT.4 to MT.6) | charts (MT.17 to MT.21) |
| Live, no card with a reading (NVIDIA, Intel, read failed) | CPU and RAM live, GPU part from the probe (MT.7) | CPU and RAM charts only |
| Unavailable (observer down, Windows) | `node-usage-unavailable`, probe rows, no poll (MT.9) | section left out (MT.24) |
| Failed (502, malformed, network) | `node-usage-failed`, probe rows, poll runs (MT.10) | `node-history-failed` with Read again (MT.23) |
| A poll fails | figures kept, Stale state line after 15 s (MT.11) | unchanged |
| Session ended (401) or revoked (403) | the sign-in page (MT.11) | the sign-in page (MT.25) |

## 6. Keyboard, focus and screen reader

- New Tab stops: the Live updates switch; the range group (arrows move the check, per native radios);
  each chart's Figures summary; an open table's scroll box. Nothing else takes focus; no focus moves on
  a poll or a read but MT.24's ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
- The switch's name is its visible label "Live updates"; its role announces on and off, the word beside
  it repeats it visually ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value), APG Switch:
  https://www.w3.org/WAI/ARIA/apg/patterns/switch/). It satisfies
  [2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide) for the polled figures.
- The poll is silent: no live region around the figures, the meters update their values, the Stale state
  line is said once per stale period ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). The
  history's loading text is a polite status; its failure after an action an alert.
- Each meter is named by its row's label; the CPU meter also carries `aria-valuetext` so it is read as
  "25 % busy", not "25" ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)). Figures are text beside
  every bar and chart, never colour alone ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
- A screen reader user meets, per chart: the `h3`, the summary sentence, then Figures and its table;
  the drawing is hidden because that text holds all of it
  ([1.1.1](https://www.w3.org/TR/WCAG22/#non-text-content), [1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
  Headings: `h2` Usage, `h2` Usage history, an `h3` per chart ([2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels)).
- Contrast, computed with WCAG's relative luminance from the tokens of `fe/DESIGN.md` 5.1 (the review
  measures them): avg line `--accent` on the band `--accent-soft` 6.0:1 light, 6.9:1 dark; band edge
  `--control` on `--accent-soft` 3.25:1 light, 3.24:1 dark; on `--page` 3.48 and 3.78 (5.1's table);
  axis labels `--muted` 5.55 / 6.45 ([1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum),
  [1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)). Forced colours: MT.19.
- Targets: the switch 44 by 24, each radio label at least 24 px high, the Figures summary at least 24 px
  high ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
- 320 px and 200 % text: everything wraps or, for an open table only, scrolls inside its focusable box
  ([1.4.4](https://www.w3.org/TR/WCAG22/#resize-text), [1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
  [1.4.12](https://www.w3.org/TR/WCAG22/#text-spacing)).

## 7. Existing tests that change (the tester updates them, citing MT.n)

- `fe/src/NodeLive52.test.tsx`: the live mode now comes from `/api/node/metrics` (MT.6), the `h2` is
  `node-usage-title`, the tab-return read of `/api/node` (52.10) is replaced by MT.11, and 52.11 "no
  timer" by MT.11's count.
- `fe/src/NodeMemory24.test.tsx`: the probe rows' `h2` (MT.3), "Read again reads both routes" (MT.13).
- `fe/src/NodeGateway64.test.tsx` line 181 (the `h2` name) and its `visibilitychange` case (190).
- `fe/src/NodeLive52Ux.test.ts` and the `node-gpu-memory*` states of `fe/ux/check.js` (MT.27).
- `fe/src/test/bff.ts` gains the two routes (default: MT.27's `metrics=live` and `history=ok` shapes, so
  pages that do not care see a normal node).

## 8. Out of scope

- M7 (the `/api/node` fields and types removed), the placement views (`GpuSplit.tsx`,
  `ServerForm.tsx`).
- Hover or pointer read-outs on the chart, zoom, a custom from-to range, a range remembered across
  visits, live points appended to the chart.
- Other series (GPU busy, GTT, swap, disk), NVIDIA or Windows live values.
- Folding each card's live row into its `h3` block in the GPUs section (brief 52 advice 1): see section 10.

## 9. Questions for the user (the coordinator takes the recommended option overnight)

Answered overnight 2026-12-12 with the recommended options (to confirm with the user): 1 (a), 2 (a), 3 (a).

1. **Where the live figures sit.** (a) **A Usage section right after the host facts, the history after
   it** (recommended: what is checked most comes first); (b) at the page's end, where GPU memory is today.
2. **Poll cadence.** (a) **every 5 s, with a Live updates switch** (recommended: the cadence of every
   other poll here, a calm screen); (b) every 2 s, with the switch; (c) every second (the sample's own
   rate), with the switch.
3. **Default history range.** (a) **24 hours** (recommended: the live rows already show now, so the
   history earns its place with the day's pattern); (b) 1 hour; (c) 7 days.

## 10. Advice for a next slice (ranked by what it saves the user)

1. Once M7 lands, fold each GPU's live row into its block in the GPUs section (one place per card, the
   name said once), and keep Usage for CPU and RAM plus a one-line "GPUs: 3 cards, 32.9 GiB free" that
   links down. Halves the page on this node.
2. Show the history's last hour on the Overview's node header as a tiny CPU and VRAM sparkline (one
   glance from the home page; needs a history read there, so a `peeked` variant of the route).
3. Keep the chosen range in the URL (`#/node?range=7d`), so a link to a week's view can be shared.
