# Brief 138: where the speeds and the live traffic are found (step 53, slices PL1, PL2, PL3, SH11g)

Criteria are **SP138.n**; test names cite them so. Approved by the user on 2026-12-23 (`PLAN.md` step 53, "Where they are shown"). Four slices:

| Slice | What | Needs |
| --- | --- | --- |
| **PL1** (.1 to .4) | the link to the live traffic on the Overview | nothing: buildable now, alone |
| **PL2** (.5 to .15) | the speeds on the node page; the traffic window without its charts | SH11e and section 5 |
| **PL3** (.16 to .21) | an instance's own speeds on its page | PL2 |
| **SH11g** (.22 to .28) | the words: who counts, from when, what is not recorded | SH11c, SH11e and section 5; with PL2 |

What this brief does not name stays as briefs 130 (the node's tiles), 132, 134, 135 (the traffic window), 136 and 137 (the speeds) say. The data: `ARCHITECTURE.md`, "The history of the engines' speeds, and the live charts", (11).

## 1. Decisions

| Point | Decision, and why |
| --- | --- |
| **Two questions, two places** | "How fast is it?" is about the engines of this node and needs no gateway: node page and instance page. "Who is asking, and what waits?" is the gateway's: the traffic window. |
| **The switch goes above what it stops** | The node page's Live updates now stands inside System, which would be under the charts it also stops. Its row moves above Speeds: one switch for Speeds, System and GPUs. The instance page has none, so its section brings one ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide)) |
| **Off keeps the figures** | On these two pages "Updated at" stands beside the switch and says how old they are, as for the System tiles. The traffic window dropped them |
| **The session is not kept** | The observer makes the 5 minutes from the engines' journals: after a sign-in the charts are full again, with no gap for the time away. There is nothing to protect by staying signed in |
| **No gateway in the page's sums** | Names, states and links come from the speeds' route and `/api/instances`. Nothing here reads `/api/gateway/routes` |
| **An empty chart must not lie** | When an instance's speeds are not being recorded, or not all counted yet, the page says so by name: a silent chart under a busy engine is what made the user ask |

## 2. PL1: the Overview's link (now)

- **SP138.1 (PL1)** The Instances section starts with one row, `div.instances-head`: the `h2` as it is (the host's name, else `instances-title`), then `TrafficLink` (`WindowLink.tsx`, unchanged: `gateway-show-traffic`, icon `waypoints`, `#/traffic`, target `private-ai-traffic`, 860 high). The link is beside the heading, not in it. The same target as Settings > Gateway's: a second click from either page brings the one window forward.
- **SP138.2 (PL1)** It shows when the app's one read of `GET /api/gateway/enabled` a session (the menu's: `gatewayAnswer` in `App.tsx`, as the instance page gets it) is `true`; the Overview sends no read of its own.

| That read | Link |
| --- | --- |
| pending | none |
| `installed: false` | none |
| installed, whatever its state (off, starting, failed) | yes: the window says it is off, with the way to its settings (LT134.11) |
| the read failed | yes, as the menu's entry: the window says what is wrong |

  It does not depend on the list of instances: it stands there while that loads, when it failed and when it is empty.
- **SP138.3 (PL1)** Settings > Gateway keeps its link, in both its places. **Changed by the user, 2026-12-24:** the link leaves Settings > Gateway, from both
  its places; the Overview's is the only way to the traffic window (built with PL2). The stale line of the list stays the next thing after the row.
- **SP138.4 (PL1)** Layout: `.instance-state-row`'s flex row (centred, wrapping, `--space-4` between), the link right after the name, not at the far end; the room above and under the `h2` is the row's, so the tiles do not move against today. A long host name breaks anywhere; at 320 px and 200 % text the link goes under it, whole. Tab: the link, then the tiles.

No new text.

## 3. PL2: the node page

- **SP138.5 (PL2) Order.** Host list, the live row, **Speeds**, System, GPUs, Hugging Face account, engines. The live row is today's `div.usage-updated` moved out of System, unchanged: "Updated at" (the sample's `readAt`) and the Live updates Switch. It shows whenever the metrics are not `unavailable`; with no sample, or a failed first read, it is the Switch alone. The stale line and `node-charts-note` stay in System.
- **SP138.6 (PL2) The section** is brief 136's (LT136.1 to .8 and .12): `h2` `speeds-title` with the `speeds-history` link at the right end of its line, the list of rows, the note under it. Same row, tiles, figure, scale, sort, link to `#/speeds/<config>`, focus rule. It has no text about the gateway and shows the same with a gateway off, not installed or on another host.
- **SP138.7 (PL2) Rows.** One per configuration that
  - has a point that is not `null` in the answer; or
  - has `use` `text` and, in `current` (section 5), an instance that `/api/instances` says is `active`. This one may be silent: empty frames, `speeds-figure-none`.

  `use` `embedding` or `rerank`, or none said: a row only with a point. The name is the answer's. The muted line, and the hidden words of the link, name the instances of `instances` by `instanceName` from the app's list; the id for one the list does not have, or before it answers.
- **SP138.8 (PL2) Reads.** `GET /api/gateway/speeds?range=5m&poll=1` and the app's list (`store.read()`) go out with every read of the metrics: arrival, the 5 s tick, On again, the tab seen again, Read again. One tick, no second timer; the next tick is armed once all have answered. Neither read moves the session's idle end.
- **SP138.9 (PL2) Arrival.** The page's skeleton holds for the speeds' first answer too, good or failed, as for the metrics: rows that came later would push System down under the reader's eye.
- **SP138.10 (PL2) The note and what fails.** One sentence, no role, as LT136.11:

| Case | Section |
| --- | --- |
| good, with rows | the rows, `speeds-live-note` |
| good, no row | `speeds-live-none`, no list |
| the metrics are `unavailable` (no observer; Windows) | **no Speeds section and no live row**: System's `node-usage-unavailable` already says it, once |
| 503 `metrics-unavailable` from the speeds alone | `speeds-unavailable`, no list, no link; asked again by the ticks |
| 401 `session-required`; 403 `session-not-administrator` (out of the group `pai`) | the session's end, as a 401 or 403 to the metrics' read |
| anything else | the last drawings, no figures, `speeds-live-failed` until a good answer; at arrival no rows, that sentence, the link |
| the node's own read failed at arrival | no Speeds section, as System |

- **SP138.11 (PL2) Off.** Live updates Off stops the speeds' read with the others. Drawings **and figures** stay as last read (LT136.10 dropped the figures: that rule goes). On reads at once.
- **SP138.12 (PL2) The session's end.** The page sends nothing that keeps the session. At the first 401 of a tick the sign-in page takes the whole page, as today: no chart stays on screen. After the sign-in the same page opens with full 5 minutes, those spent signed out included. Hidden, nothing is read; seen again, one read, no gap.
- **SP138.13 (PL2) The traffic window** loses `section#gateway-speeds`, its read of `/api/gateway/speeds`, and the Speed history link, under its messages too (LT136.9). In the box the legend and the tree come first, with their own tokens per second and token counts, unchanged. First stop in the box: the tree's first control. Its session is still kept while it is open (LT134.17).
- **SP138.14 (PL2) The history windows** (`#/speeds`, `#/speeds/<config>`) take what they took from `/api/gateway/routes` from `GET /api/gateway/speeds?range=5m&poll=1`: the name, engine and instances of a configuration with no history yet (so the link of a silent row never opens `speeds-unknown`), and SP138.27's words. As before, the list waits for its own read only, and a failure of this one says nothing.
- **SP138.15 (PL2) Tab** ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)): Copy this page, Read again, Live updates, Speed history, each row, then System's tiles. Copy this page takes the names and figures; the note is left out as System's is (`data-copy="skip"`). Widths, dark, forced colours and what is read aloud: as brief 136. Nothing new moves, so nothing for reduced motion.

## 4. PL3: the instance page

- **SP138.16 (PL3) Place.** Right after `div.instance-header` (state, Start, Stop, Restart, Start at boot), before Tags. Always there once the instance is known, whatever its state and engine, so Start and Stop never move anything under them but its rows.
- **SP138.17 (PL3) The section**: PL2's component with its `h2` and link, then a row `div.usage-updated` with "Updated at" (`node-usage-updated`, the time of the last good answer; absent before one) and a Live updates Switch of its own (On at every arrival, not remembered), the rows, the note. The Switch stops the charts alone; the page's state goes on as today.
- **SP138.18 (PL3) Rows**: SP138.7's, for this instance: of `GET /api/gateway/speeds?range=5m&instance=<id>&poll=1`. The figures are this instance's alone, also when the configuration runs on two. The muted line with the instance's name is left out: the page's `h1` says it. The link's hidden words still name every instance of the configuration, since the window opens on all of them (one click on its radio gives this one).
- **SP138.19 (PL3) Reads**: at arrival, then 5 s after each answer, only while visible and On; seen again or On again, at once. Never waited for by the page: the state and the buttons come first. Until the first answer the section holds one row's height (`Lines`, two), so the usual single row moves nothing. Another instance's page starts empty: an answer for the previous one is dropped.
- **SP138.20 (PL3) States**: SP138.10's, but with no observer the section stays and says `speeds-unavailable`, with no link, no row and no Switch; asked again 30 s later at the soonest. Stopped: rows leave as their last points do, then `speeds-live-none`. The session's end (corrected by the review, 2026-12-24): a 401 or 403 here changes nothing of the page, as for its own 5 s read (S1b.2): no sign-in page, no unsaved edit lost; the drawings stay with `speeds-live-failed`, asked again as after any failed read. Only the node page, which holds no edits, does as SP138.12.
- **SP138.21 (PL3) Tab**: after Start at boot, Speed history, Live updates, the rows, then Tags. An answer never moves the focus, touches an unsaved field or announces anything ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages): nobody waits for it). At 1280 and 320 px a one-row section is measured at the review; the row's own layout follows the section's width (LT136.12).

## 5. What the routes must supply (for the bff's tester and coder; PL2, PL3 and SH11g stand on it)

Today the page takes a silent configuration, its use, its instances and "is it running" from the gateway's routes. With no gateway the speeds' route must give them. At `range=5m`, beside what (7) says:

| Field | What | Why |
| --- | --- | --- |
| **which entries** | every configuration with a point, **and every one in some instance's newest run**, with 60 `null` when silent. (7) says "only those with a point": it changes. The newest run of each instance must be kept for this however old its last line is | a running, silent configuration has its row |
| `configurations[].name`, `engine`, `instances` | as today, for the silent ones too: `name` from the run's launch line, `instances` the ids | the row, its link's words |
| `configurations[].current` | the ids of the instances whose **newest run speaks for itself** ((11)(c)) and serves this configuration; `[]` when none | with the state from `/api/instances`: running now |
| `configurations[].use` | `text`, `embedding`, `rerank`, or `null` when not said | an embedder must not stand there as "none in 5 minutes". **The launch line of SH11a does not hold it**: it needs `"use"` per model, the manager's own `model_use` (Strata: `text`). Best before SH11a is installed, or each engine needs one more start |
| `unread` | an array of instance ids, at the top of the answer, `[]` when none | SP138.24 |

- `instance=<id>`: only the configurations that have a point **of that instance** or have it in `current`; the arrays are its own; `instances` and `current` stay whole; `unread` holds that id or nothing.
- `unread` also at the top of the other ranges and of `GET /api/gateway/speeds/configurations`.
- `rate`, places, `start`, refusals: as (7) and (11)(e). Two instances of one configuration are one entry with their tokens and seconds added, as today.
- **Not** asked of it: labels, ports and states. They are the manager's, from `GET /api/instances` (`id`, `engine`, `label`, `port`, `state`), which the page already holds.
- A field that is missing or of another shape: `current` and `unread` read as `[]`, `use` as `null`. The page then shows the rows with points and no notice.

The links need only ids: `#/speeds/<config>`; no field for them.

## 6. SH11g: the words

- **SP138.22 (SH11g) Who counts.** Under the history's charts `speeds-scope` says it, always, with the new text: every answer, benchmarks and direct requests too, from the instance's first start after the update.
- **SP138.23 (SH11g) Not all counted yet.** On the node page and the instance page, after the note, one muted line `speeds-not-yet` for each instance that is `active` in the list, is in no `current` and is not in `unread`; by name. Only on a good answer. It goes by itself at the instance's next start. Until then its answers through the gateway still give it a row.
- **SP138.24 (SH11g) Not recorded.** For each instance in `unread`, a `p.notice` with `triangle-alert`, the look of `instance.unfit`'s, between the section's head (on the instance page, its Switch row) and the rows: `speeds-unread` with its name. A row of which every `current` instance is in `unread` shows no figure where it would say `speeds-figure-none`: it answered, nobody wrote it down. On `#/speeds/<config>` the same notice stands above the charts for its own instances; the list has none.
  Not an alert and not announced: nobody on the page asked for it.
- **SP138.25 (SH11g) No data.** `speeds-live-none` says only what is known, so it is true with a stopped instance, an embedder and an engine not counted yet. `speeds-list-empty` and `speeds-empty` promise 2 minutes and name no gateway.
- **SP138.26 (SH11g) No observer, no permission.** `speeds-unavailable`, one text for the live charts and the history. No permission has no text here: the 403 ends the session, and the sign-in page says who may enter, as today.
- **SP138.27 (SH11g) `speeds-not-offered`** speaks of the gateway's offer. It becomes "not running now", said in the list and in the window when both SP138.14's read and `/api/instances` answered, no `active` instance is in the configuration's `current`, and none of its `instances` is one of SP138.23's (whose configuration nobody knows).
- **SP138.28 (SH11g)** No text of `speeds-*` names the gateway but `speeds-scope` for the past. `speeds-live-unsupported` is removed, with the wait of 30 s that went with it.

| Key | English | Slice |
| --- | --- | --- |
| `speeds-live-note` (changed: there is no tree beside it) | `The last 5 minutes, each chart on its own scale. With two requests at once, the speed of one.` | PL2 |
| `speeds-live-none` (changed) | `No model wrote text in the last 5 minutes.` | PL2 |
| `speeds-unavailable` (changed) | `The speeds are not available: the observer, which records them, does not answer or does not run on this system.` | PL2 |
| `speeds-live-unsupported` | removed | PL2 |
| `speeds-not-yet` (new) | `{0}: requests sent to its own port are counted from its next start.` | SH11g |
| `speeds-unread` (new) | `The speeds of {0} are not being recorded: its log does not hold them in the expected form. A setting that logs less (log-disable, log-verbosity) can do this, and so can a new version of the engine.` | SH11g |
| `speeds-not-offered` (changed) | `not running now` | SH11g |
| `speeds-list-empty` (changed) | `No speed is recorded yet. Each answer is added within 2 minutes.` | SH11g |
| `speeds-scope` (changed) | `The speed of one request, up to 2 minutes ago. Every answer of an instance counts, benchmarks and requests sent to its own port too, from its first start after the update that added this. Before it, only the answers that passed through the gateway.` | SH11g |

`speeds-scope` and `speeds-list-empty` are already right from SH11b's install: if PL2 is far behind it, these two texts may go out before the rest.

## 7. Pins that move

| Pin | Becomes | Slice |
| --- | --- | --- |
| `OverviewPoll131` (the `h2`'s next sibling is the stale region); the Overview's counts of links | the row's next sibling; one link more with a gateway | PL1 |
| MT.3, MT.12, NC130 (the live row inside System; the node page's requests; the skeleton) | SP138.5, .8, .9 | PL2 |
| `GatewaySpeeds136` | its rows, figures, scale and link tests move to the node page; its fixture is the speeds' answer and the list, not the routes | PL2 |
| `GatewayWindow134`, `GatewayTree132`, `GatewayFold135`, `GatewaySynopsisLive111b`: the Speed history link as first link, the speeds' read | gone; the tree's first control, no such request | PL2 |
| `SpeedHistory136`: reads the routes, `speeds-not-offered`, `speeds-scope` | SP138.14, .22, .27 | PL2, SH11g |
| The instance page's requests and Tab order | one more read, SP138.21 | PL3 |

## 8. `fe/ux/check.js`

| State | Shows | Slice |
| --- | --- | --- |
| `overview` (amended), `overview-no-gateway` | the link beside a long host name; none | PL1 |
| `node-speeds`, `-none`, `-failed` | today's `traffic-speeds*` with their probes, on `#/node` with the gateway **not installed**; `traffic-speeds*` removed | PL2 |
| `node-charts*` (amended), and the observer down | the live row above Speeds; no Speeds section when down | PL2 |
| `traffic-off` and a tree state (amended) | no `#gateway-speeds`, no `#/speeds` link | PL2 |
| `instance-speeds`, `-stopped`, `-unavailable` | one row; the sentence; no Switch | PL3 |
| `node-speeds-notices` | one `unread`, one `not-yet`, with 27-character labels | SH11g |

By eye at the review: node page at 1280 px with this node's four configurations, how much of System stays in sight; the instance page with one row, idle and busy; a benchmark sent to the port, seen moving; sign-out by idling and back.

## 9. Out

An instance's speeds window opened on that instance (an address of its own); speeds on the Overview's tiles; a link from the traffic window to the speeds; telling benchmarks apart ((11)(g)); the speeds of other nodes (step 14).

Sources: WCAG 2.2, https://www.w3.org/TR/WCAG22/; `ARCHITECTURE.md`; `App.tsx`, `Overview.tsx`, `Instances.tsx`, `NodePage.tsx`, `InstancePage.tsx`, `GatewaySpeeds.tsx`, `GatewayRoutes.tsx`, `SpeedHistory.tsx`, `gateway_speeds.rs`, `gateway_routes.rs`, `client.rs` (`GatewayModel`) as of 2026-12-23. Nothing here was rendered or measured yet.
Preferences: the link right after the name, the live row above Speeds, figures kept when Off.
