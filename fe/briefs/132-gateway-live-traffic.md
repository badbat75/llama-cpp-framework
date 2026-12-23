# Brief 132: Settings > Gateway, the live traffic (step 49, slice LT4)

Criteria are **LT132.n**; test names cite them so. Three slices, in order, each shippable: **LT4a** the still tree (needs LT2 deployed),
**LT4b** the stream, the words and the tokens per second (needs LT1b and LT3), **LT4c** the waves. A tester reads sections 1 and 2 and the slice's own.
Built after brief 131 is committed: both change `GatewayRoutes.tsx`, and the Live updates label order is UL131.7's.

**Decided by the user (2026-12-23)**: the tree by path with wave lines, in place of the Models offered list; one "Clients" node, no client detail; no
list of requests; "N serving" as the concurrent sessions, with no "of M"; the tokens per second in each engine's box.

**The look**: `~/.cache/private-ai/release-2.99.8/traffic-sketch/index-2.html` (source `work/src2.html`), the chosen sketch with the tokens per second and
names as long as this node's. Its CSS and drawing code are the reference for what this brief does not write; its dashed bar, the "About this sketch" list and the simulated
data are not part of the page. The data: `ARCHITECTURE.md`, "The live traffic of each path (LT)".

## 1. Decisions on what the sketch left open

| Point | Decision |
| --- | --- |
| **"In" lit from the clients** | Yes. A line is the way of one request, so it is lit whole, clients to engine, while the request is `reading`; the words say "to the engine, no answer yet". A dark first stretch would say that nothing is under way. `receiving` has no model yet: lit from the clients to the path's node, no further |
| **A waiting request** | On the model's row when only one can be meant: the model has one row under that path, else the only one that is a switch's target or `activating`. With several stopped instances the gateway has not said which will start: it is drawn and said on the **path's node**, and moves to the row once known. `queued` is always on the path's node |
| **A model with several instances** | One row, line, number and speed each: a frame's row names the instance |
| **A request on a path the model is not listed under** | "What really happens wins": from its first traffic in this stream the row is added at the end of that path and stays until the page is left. An instance the routes answer does not know: on the path's node |
| **Paths not known** (`endpoints` `null` or empty) | A last block "Paths not known" with its rows; never under every path |
| **Older gateway** (422 on the stream, or `endpoints` `null`) | The still tree, one sentence, **no** number |
| **A number** | Exists only while a frame of the open stream is held. No frame: no "0 serving", no chip, no speed, still lines. With a frame, a row it does not hold is a true 0 |
| **Tokens per second** | On the row's second line, where the box has room. The row shows the figure that fits what it is doing, reading or answering, or both for a whole answer. Without a live figure the last answer's, labelled and muted; without that, nothing: no dash, no 0. No total on the gateway's node: the figures belong to a model, repeat under each path, and different models' speeds do not add up to anything |
| **Live updates and the stream** | One Switch stops both, the poll and the stream. Off: the tree and "Updated at" stay, the numbers go and the lines are still: a frozen "2 serving" would be false a second later |
| **Animation** | A second Switch: it stops only the motion, the numbers go on. On at each arrival, Off when the system asks for reduced motion; the user may still turn it on. Not stored, as Live updates |
| **Many models** | Every row is shown, nothing folded: 20 text models are 60 rows, about 4,900 px, and it holds. A fold would hide the row that starts to serve. If a node ever has that many, a filter is the next step |
| **The model's word** (Available, On request, Not available) | Gone: a row is one instance, so its own state says it. On request stays, on the row. Reasons, blocked and switching stay as they are |
| **Tags** | Not on this page today, so nothing to keep |

**One change of the row's shape from the first sketch**: with 27-character names, a link, the service and a speed, one line of 42 px does not hold them (the sketch's
name column is 120 px, `Swift-Qwen4-35B-A3B-Q8_K_XL` needs about 245). The row has two lines, 64 px at 1280 px: the same facts, in the same order. The instance's
name stays as the link to its page, since the reasons call instances by that name.

## 2. What stays

Section `#gateway-routes`, its `h2` and its place; the off, starting, loading, empty and first-read-error states (GS111.2, .3, .9, .10, 111b GS111.13a); the 5 s
poll, `hold`, the hidden tab, the stale line (GS111.13 to .18); the on-request hint (GW10.26); the reasons and their order (GW10.17, .20, .22); the one sentence when a
model's availability changes (GS111.19, GW10.21), computed as today from all the paths, drawn or not; the client base URL with Copy, untouched.

---

# LT4a: the still tree

`GatewayRoutes.tsx` keeps the reads; the tree is a component of its own (proposed `GatewayTree.tsx`), the lines' geometry a module with no React and no DOM (proposed `gatewayLines.ts`).

**LT132.1 Data.** An instance also has `endpoints` (a list of texts; missing, or of another shape: `null`) and `service` (a text; missing: `null`); a path has `answeredByGateway` (missing: `[]`).
An answer without them is still good: every model falls under Paths not known.

**LT132.2 The frame.** After the hint, the live line, the stale line and the status, one `div.gateway-board` (the container query's box, with the table box's lift) holding `div.gateway-tree`. In it, in
DOM order: `svg.gateway-lines` with `aria-hidden="true"` and `focusable="false"`; `div.gateway-node` "Clients" (`gateway-traffic-clients`); `div.gateway-node` "Gateway" (`settings-gateway-title`) with
the answer's `path` in a `code`; then one `div.gateway-path` per endpoint, in the answer's order. No model on any path: the empty Message (GS111.9) and no board.

**LT132.3 A path.** `div.gateway-path` holds a node with an `h3` whose text is the endpoint without its path's prefix, in a `code` (`/chat/completions`; shown whole when it does not start with it), and a
`ul` with `role="list"` named by the `h3` (`aria-labelledby`), its rows inside. Headings give a screen reader the way from path to path ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- An endpoint in `answeredByGateway`: one `li`, `gateway-traffic-self`, no link, no state.
- An endpoint no instance has: one `li.muted`, `gateway-traffic-none`.

**LT132.4 Which rows, in what order.** Under an endpoint, one `li.gateway-leaf` per (model, instance) whose `endpoints` holds it; models by name as today, then the instances in the answer's order. Keyed by
model, engine and id: an answer that changes nothing keeps every element (GS111.16). Two engines serving one name can stand under different paths.

**LT132.5 Paths not known.** Rows whose `endpoints` is `null` or empty stand once, in a last block with the `h3` `gateway-traffic-unknown-paths` (no `code`) and under it `p.muted` `gateway-traffic-unknown-paths-hint`. No such row, no block.

**LT132.6 A row**, in DOM order, which is the reading order:
1. `span.gateway-leaf-name.mono`: the model's name, whole.
2. `span.gateway-leaf-state`: the state, LT132.7.
3. `span.gateway-leaf-who`: the link to `#/instances/<id>`, text `instanceName`, then `service` in `span.mono.muted` when not `null`. The engine's word beside a labelled instance (GS111.7) goes: the service begins with it.
4. Only with a reason: `span.gateway-routes-reason`, on a line of its own across the row.

**LT132.7 The state.** `inactive` with `startable` and no `switching`: `gateway-routes-on-request` with the hollow circle in `--success` (`data-word="on-request"`, as today). Else `StateShape` and `stateLabel`
of the state: a `failed` one that a request starts reads Failed.

**LT132.8 The reason.** GW10.20's, with one change: `gateway-routes-startable` shows only where the word is not On request (a `failed` row), since the word already says it.

**LT132.9 The lines.** One `path.gateway-line` per path node and per row, `d` from the pure module, given the boxes: from the bottom of Clients down the trunk, a 12 px rounded corner into the path's node; for a row, on from the node's
bottom down a second trunk, the same corner, to the row's left edge, at half its height. The trunk stands midway between the left edge of the box above and that of the box it enters, so no breakpoint is written in the code. The nodes cover the lines
(`position: relative; z-index: 1` over the svg). Unit tests give boxes and read `d`: a corner, two rows under one node, a `d` that begins at Clients.
They are computed again after a layout change (`ResizeObserver` on the tree, `document.fonts.ready`, a new answer), once per frame at most. Without `ResizeObserver` (jsdom) the page works and draws once. Elements are made with
`createElementNS`, never `innerHTML` (the page's Trusted Types rule), and sized with attributes, never inline `style` (its `style-src`).

**LT132.10 The sheet.** Classes above; tokens only, no new one. `.gateway-board { container-type: inline-size }`.
- The tree: padding `--space-5`; paths indented 52 px, rows 52 px more; 44 px between Clients and Gateway, 28 px to the first path, 22 px between paths, 8 px between rows. Nodes: `--border-w` `--control` border, `--radius`; a path's on `--surface`, the others on `--bg`.
- The row: a grid `minmax(0, 1fr) 6.5rem 10.6rem 4.75rem`, column gap 10 px, padding 5 px 12 px. Name, state, chips, number on the first line; who in column 1, speed from column 2 to the end on the second.
- `@container (width < 45rem)`: padding `--space-4` 10 px, indents 26 and 24 px, the row a wrapping flex: name (`flex: 1 1 50%`) with the number at its top right (`align-self: start`), who, state with the chips, speed, each on its own line. The container's own width, not the window's: at an 800 px window the grid squeezed the name (rows of 104 px).
- `overflow-wrap: anywhere` with `min-width: 0` on the name, the service, the link, the path's `code` and the reason ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)); the link keeps `min-height: 24px` ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
- `@media (forced-colors: active)`: the lines and the chips' icons in `CanvasText`: an svg stroke keeps the page's colour there. Shape and words already carry the meaning.
- Removed with their markup: `ul.gateway-routes`, `.gateway-routes-head`, `-available`, `-path`, `-instances`, `-endpoints`.

**LT132.11 Focus.** GS111.17 holds, by the row's key: when an answer removes the row whose link has the focus, the focus goes to the `h2`; when the same (path, model, instance) stays, nothing moves. Tab: Copy, Live updates, (LT4c: Animation,) the links
in reading order, Address and limits.

### LT4a: tests replaced

| File | Change |
| --- | --- |
| `GatewaySynopsis111.test.tsx` | GS111.1 to .3, .9, .10 hold (new title; the empty Message once, no `h3`). GS111.4 becomes LT132.2, .3; .5 and .6 LT132.4, .7; .7 and .8 LT132.6, .7; .11 LT132.10. The string test follows section 6 |
| `GatewaySynopsisLive111b.test.tsx` | The fixtures gain `endpoints`; .12 to .15, .18, .19 hold; .13b's per-path empty Message goes (no board at all); .16 and .17 read `li.gateway-leaf`; .20 LT132.11 |
| `GatewaySwitching10c.test.tsx` | GW10.19 becomes LT132.7; GW10.20's first case expects no reason, its second (`failed`) stays; the rest reads rows; GW10.22 also: no `endpoints` |
| `GatewayFinish124.test.tsx` | GS124.1 to .3 (endpoints line, list name, path gap) go; .4 to .6 hold |
| `Reflow`, `HearthTokens`, `HearthH2b` | their lists of classes and of min sizes |
| `SettingsGatewaySwitch58`, `SettingsSystemGateway36b`, `test/bff.ts` | the title and the strings |

---

# LT4b: the stream and the words

**LT132.12 One reader.** `logStream.ts`'s reading of server-sent events (headers 15 s, 45 s with no byte, the parsing) becomes a shared function that both streams use; the log's tests stay green unchanged. The new `gatewayTraffic.ts` opens
`GET /api/gateway/traffic` and raises each `traffic` event as a frame. A frame of another shape is ignored; a row of another shape is dropped; `engines` missing or `null` is "no speed known", and a rate that is not a finite number of 0 or more is `null`.

**LT132.13 When it is open.** Exactly while: the unit is `active`, a first good routes answer is held with a model in it, Live updates is On, the page is visible. Any of them ending aborts it and its timer; the page hidden is one of them (each open stream
takes one of the 4 of the session and of the 6 connections a browser gives an address). Back again: one new stream at once. `hold` does not touch it.

**LT132.14 Trying again.** After an end or a failure: 1 s, doubled to 30 s, the first wait again after a stream that stayed open 30 s. After 429 `gateway-traffic-full` and 422 `gateway-traffic-unsupported`: every 30 s (a
restarted gateway may be a newer one). 401, 403 and 422 `gateway-not-installed` do what the poll's do.

**LT132.15 What a lost stream leaves.** The last frame stays for **3 s** after the end, so one quick reconnection does not blink; no new frame by then: every number, chip and speed goes and the lines are still. Live updates Off, or the unit no longer `active`: at once.
The first frame of each stream is the zero of the comparisons (LT132.19): it makes no pulse and no "answered".

**LT132.16 Saying it.** `div#gateway-traffic-note` with `role="status"`, always there with the live part, right after the stale line, empty while a frame is held or Live updates is Off. Its text, set once per kind: 429 `api-gateway-traffic-full`; 422 unsupported
`api-gateway-traffic-unsupported`; anything else `gateway-traffic-lost`, only when LT132.15's 3 s have passed, or 3 s after the first try began ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). While the poll's stale line is shown it stays empty: one fault, one sentence.

**LT132.17 Numbers.** `serving` = `reading` + `working` + `answering`. `span.gateway-serving`, `gateway-traffic-serving` with the number in a `strong`: on each row its own; on a path's node the sum of all the frame's rows of that path; none on `/models`, on Gateway or on Paths not known's node. 0 in `--muted`.

**LT132.18 Chips.** `span.gateway-chips`, one `span` per kind with a count above 0, in this order, each an `aria-hidden` icon and its words in the text colour:

| Kind | Counts | Key | Icon colour |
| --- | --- | --- | --- |
| in | `receiving` + `reading` | `gateway-traffic-in` | `--accent` |
| working | `working` | `gateway-traffic-working` | `--accent` |
| out | `answering` | `gateway-traffic-out` | `--success` |
| waiting | `queued` + `held` | `gateway-traffic-waiting` | `--warning` |

On Gateway: the sums of the whole frame. On a row: its own, `held` placed by section 1. On a path's node: only what no row carries (`queued`, `receiving`, a `held` with several candidates, an instance not known). The four shapes are the sketch's; the arrows point right for in, left for out,
so colour is never alone ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).

**LT132.19 Short answers.** When a row's `answered` grows between two frames and the row has nothing `answering`: `gateway-traffic-answered` with the growth of the last 3 s, muted, last of the chips; on `/models` too, whose row has only totals. A total that goes down is a new zero.
Fixture: `answered` 10, 14, 15 a second apart: "4 answered", "5 answered", gone 3 s after the last growth.

**LT132.20 Tokens per second.** `span.gateway-leaf-speed`, there on every row of a model from LT4b on, one line high even when empty, so a figure moves nothing. Read from `engines` by (engine, id, model). What it holds, the first that applies:

| Case | Shown |
| --- | --- |
| the row has `reading` or `working`, and `readingRate` is not `null` | `gateway-traffic-speed-reading` |
| the row has `answering` or `working`, and `answeringRate` is not `null` (beside the one above when both) | `gateway-traffic-speed-answering` |
| neither, and `lastReadingRate` or `lastAnsweringRate` is not `null` (nothing served now; the first 2 to 4 s of a request, since a live rate needs two readings 2 s apart; an engine busy with others) | `gateway-traffic-speed-last`, or `-last-read` or `-last-answered` with one of the two; muted |
| none: embeddings, reranking, an engine that gives none, no frame | empty |

The number: from 100 a whole one, grouped; below, one decimal; both in the browser's locale; the live one in a `strong` with `font-variant-numeric: tabular-nums`. Fixture: 1240.4 is `1,240`, 41.72 is `41.7`, 0 is `0.0` (in `en-US`).

**LT132.21 Still lines that say something.** On the base line of a row or a path's node: `data-state="waiting"` (dashed, `--warning`) while it has a waiting request; else `"working"` (4 px) while `working`; else none. The row `data-state="waiting"` has a dashed `--warning` border; `"working"` an
`--accent` border on `--accent-soft`; the Gateway node is dashed while anything waits. In words: the chips.

**LT132.22 Legend.** Between the note and the board, `ul.gateway-legend` (`role="list"`) with the four icons and words, then `p.muted` `gateway-traffic-note-speed`. Always there with the board.

**LT132.23 What is not said.** The board is no live region and holds none: at up to 4 frames a second any would talk without end. Numbers, chips, speeds, states and lines are read when the reader goes there. Said: LT132.16, the stale line, and the availability sentence. A frame changes only the text that changed; it
replaces no element, moves no focus and scrolls nothing. A frame equal to the last one changes nothing (test: a `MutationObserver` on the board sees none).

---

# LT4c: the waves

**LT132.24 The wave.** A pure function of (points, direction, time, stretch) giving `d`: a sine of 24 px length and 3.6 px height, in a lane 5.5 px to one side of the line for in and to the other for out, moving 70 px a second, in towards the engine, out towards the clients, flattening over the last 10 px of each end. Colour `--accent` in,
`--success` out; 2.2 px wide, 3.2 with more than one request. Filled arrowheads each 96 px along it, none on a corner. In and out together: both lanes. A **pulse** (LT132.25) swells to 1.5 times that height, 5.4 px, in its middle and is flat at both ends, as in the approved sketch: it still stays
on its own side of the line (5.4 under the lane's 5.5), and a short wave seen for a second needs the extra height to be noticed. Tests: the same time gives the same `d`; the phase moves the right way; no point leaves its lane.

**LT132.25 Which lines.** In: `receiving` (to the path's node) and `reading`. Out: `answering`. Waiting and working move no wave. When `sent` grows and the row has nothing `reading`, one **pulse** in; when `answered` grows and nothing is `answering`, one pulse out: an 80 px stretch of wave that crosses the line in 1.1 s; out starts
0.8 s after in when both come in one frame. At most one pulse of a direction on a line at a time: a burst reads as steady traffic, not as flicker.

**LT132.26 Working.** The row's frame breathes: `.gateway-board[data-motion="on"] .gateway-leaf[data-state="working"]::after`, a 3 px `--accent` ring 5 px outside, opacity 0.1 to 0.75, 1.6 s, `ease-in-out infinite`, keyframes `gateway-breathe`.

**LT132.27 The Animation switch.** In `.gateway-routes-live`, after Live updates: `label.check` with `gateway-traffic-animation`, `input#gateway-traffic-animation` (`type="checkbox" role="switch"`), then the word `node-usage-live-on` or `-off`, `aria-hidden` (order of UL131.7). At arrival checked, unless
`(prefers-reduced-motion: reduce)` matches; when the system's choice changes, it follows it; the user's click wins until then. It sets `data-motion` on the board. It is the way to stop motion that starts by itself ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide)); the numbers' own is Live updates. No `matchMedia`: checked.
Its label, and Live updates', wrap (`.gateway-routes-live > .check { flex-wrap: wrap }`): at 320 px with 200 % text and the [1.4.12](https://www.w3.org/TR/WCAG22/#text-spacing) spacing "Animation", its track and its word are 362 px on one line.

**LT132.28 Off.** Waves stand at time 0 with their arrowheads while something is in or out; a pulse is the whole line, shown still for 1.1 s; no ring. Words and still lines as in LT4b.

**LT132.29 Its cost.** `requestAnimationFrame` runs only with motion on, the page visible, and a wave or a pulse to move; the loop ends by itself with the last one, and with Live updates Off, the page hidden or left (test: count the requests: none after an idle frame, none while hidden). A line is redrawn only when it moves.
**A line's points are worked out from its own segments (straight stretches and corners), only when it first moves after a layout, and kept.** No `getTotalLength` and no `getPointAtLength`: the sketch samples every line at every layout with them, and measured here that takes 155 ms for this node's size and
3.3 s with 20 more models (Chromium; Firefox 3.7 s), against under 1 ms to draw three moving lines.

---

## 6. Strings (`en_US.json`, `test/bff.ts`)

| Key | English | Slice |
| --- | --- | --- |
| `gateway-routes-title` (changed) | `Live traffic` | a |
| `gateway-routes-intro` (changed) | `Who answers each path, and what each one is serving now.` | a |
| `gateway-traffic-clients` | `Clients` | a |
| `gateway-traffic-self` | `The gateway itself` | a |
| `gateway-traffic-none` | `No model answers here.` | a |
| `gateway-traffic-unknown-paths` | `Paths not known` | a |
| `gateway-traffic-unknown-paths-hint` | `The gateway does not say which paths these models answer.` | a |
| `gateway-traffic-serving` | `{0} serving` | b |
| `gateway-traffic-in` / `-working` / `-out` / `-waiting` / `-answered` | `{0} in` / `{0} working` / `{0} out` / `{0} waiting` / `{0} answered` | b |
| `gateway-traffic-legend-in` | `In: to the engine, no answer yet` | b |
| `gateway-traffic-legend-out` | `Out: the answer, on its way back` | b |
| `gateway-traffic-legend-working` | `Working: no direction known` | b |
| `gateway-traffic-legend-waiting` | `Waiting: not sent yet` | b |
| `gateway-traffic-speed-reading` / `-answering` | `Reading {0} tokens/s` / `Answering {0} tokens/s` | b |
| `gateway-traffic-speed-last` | `Last answer: read {0}, answered {1} tokens/s` | b |
| `gateway-traffic-speed-last-read` / `-last-answered` | `Last answer: read {0} tokens/s` / `Last answer: answered {0} tokens/s` | b |
| `gateway-traffic-note-speed` | `Tokens per second are the engine's for that model, all paths together. Requests sent straight to an instance's own port are not drawn.` | b |
| `gateway-traffic-lost` | `The live numbers are not arriving. The page keeps trying.` | b |
| `api-gateway-traffic-full` | `Too many live pages are open at once. Close another one: the numbers then start here by themselves.` | b |
| `api-gateway-traffic-unsupported` | `The gateway running now does not say what it is serving, so no numbers are shown.` | b |
| `gateway-traffic-animation` | `Animation` | c |

Removed in LT4a: `gateway-routes-endpoints`, `-available`, `-unavailable`, `-served-by`. The rest of `gateway-routes-*` stays.

## 7. What only the UX check or eyes can see

Each state at 1280 and 320 px, light and dark, three browsers, axe, no sideways scroll, 200 % text. The stub's `gwroutes=` answers gain `endpoints`, `service`, `answeredByGateway`; a new `traffic=` shapes the stream: `idle` (one frame, zeros; the default), `mix`, `wait`, `last`, `lost`, `full`, `old`.
The existing `settings-gateway-routes*` states move from `ul.gateway-routes > li` to `li.gateway-leaf`, and their `expect`s with it.

| State | Slice | Shows |
| --- | --- | --- |
| `settings-gateway-routes` (and `-down`, `-multi`, `-on-request`, `-blocked`, `-wait`, `-stop`, `-start`, `-long`, `-flip`, `-stale`) | a | the tree; `-multi`: one model on two instances |
| `settings-gateway-routes-many` (`gwroutes=many`, 20 text models) | a | 60 rows, no sideways scroll |
| `settings-gateway-routes-unknown` (`gwroutes=old`, `traffic=old`) | a, b | Paths not known; b: the sentence, no `.gateway-serving` |
| `settings-gateway-traffic-mix` | b, c | in, out, working and both live speeds at once; the Animation switch Off for the picture (what Off shows is awaited in `opens`: `expect` is read before the click) |
| `settings-gateway-traffic-wait` | b | one held on its row, one on the path's node (two stopped instances) |
| `settings-gateway-traffic-last` | b | nothing served, the last answer's speed |
| `settings-gateway-traffic-lost`, `-full` | b | the sentence, no number |
| `settings-gateway-traffic-reduced` (reduced motion) | c | the switch Off, the waves still |

Probe `gateway-tree`, in place of `gateway-routes`: tree and rows `scrollWidth` within `clientWidth`; at 1280 px a row without a reason is 64 px high (within 2) and the numbers' right edges agree within 1 px; at 1280 px the name, state, chips and number are centred on one line within 1 px; every link at least 24 by 24 px; each line ends at its row's left edge within 1 px.
By eye, on this node, with a real chat and a real embedding: in, then out; the pulses; the ring; the line's place after fonts load, a resize and a new row; no jump of the rows when a speed comes at 1280 px, at most one line at 320 px; `forced-colors`; the CPU of an idle visible page as before.

## 8. `fe/DESIGN.md`, by the designer at the review

- **1, Motion**: "Nothing moves or scales; nothing loops" gets one exception: the live traffic of Settings > Gateway, whose motion is the fact shown, moves while something is served, only with its Animation switch On (Off at arrival under reduced motion), and costs nothing when idle. `Fades17g.test.tsx` U17g.1
  is amended in LT4c: two `animation` declarations and two `@keyframes`, the second allowed only under `[data-motion="on"]`, outside the media block since a user may turn it on; still one `prefers-reduced-motion` block.
- 2.1, the Settings > Gateway row; 5.2, a new "Traffic tree" (node, row, chip, line) and the two Switches of a live line; 6, Live state: a stream closes while the page is hidden, and a number not being followed is not shown.

## 9. Out of scope

Requests one by one, clients, a history, a filter or a fold, a total of the speeds, "of M" places, the engine's own queue, any action on the board, Windows (GW8), layout B and the beads.

Sources: WCAG 2.2, https://www.w3.org/TR/WCAG22/; the page's CSP, `crates/bff/src/lib.rs`; the data, `ARCHITECTURE.md` LT. Measured: the sketch, `work/perf2.cjs` and `work/shot2.cjs`. Preferences: the 3 s of LT132.15, .16 and .19, the 45rem of LT132.10.
