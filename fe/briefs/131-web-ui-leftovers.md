# Brief 131: the web UI's small leftovers (step 13f, and step 10's 14 "After GW10c")

Criteria are **UL131.n**; test names cite them so. One slice, four independent parts. Seen on the built page with the UX check's stub, Chromium,
1280 and 320 px, and 320 px at 200 % text, with the proposed CSS injected (`build/ux-review/w131/`).

| Part | Verdict |
| --- | --- |
| 1. Changing a configuration's model | three built, **the save bar dropped** (section 1) |
| 2. Metric window | all four built |
| 3. The Overview's poll | always, every 5 s while visible; amends 1c.41 and GW10.16 |
| 4. `PrepareDone.tsx` | the wrong look-up removed |

## 1. Changing a configuration's model (amends brief 128)

Files: `ModelPick.tsx`, `InstanceProfileModelEntry.tsx`.

- **UL131.1 One hint.** The two hint sentences are one `p.field-hint`: `instance-profile-entry-model-hint`, then, where `showEngine(engine)` is true, a
  space and `instance-profile-entry-model-listed`. One element, one id in the select's `aria-describedby`. The strings do not change. On a node with one
  engine: the first sentence alone.
- **UL131.2 The loss is a Notice.** The line of CM128.6 is `p.notice.field-hint` with the `triangle-alert` icon and its words in one `span`, as the
  `unfit` lines of the same field. It keeps its place (last, after the kept and the layers lines), its id and its place in `aria-describedby`; it is not
  live (CM128.9's status says it once). The other lines stay plain `p.field-hint`: they lose nothing. The meaning is in the words, the icon is
  `aria-hidden` ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
- **UL131.3 One name, then "the new model".** The first line under the select that speaks of the picked model names it, the next say "the new model":

  | Line | Key | English |
  | --- | --- | --- |
  | kept (first when shown) | `instance-profile-entry-model-kept` | unchanged |
  | layers (only ever after the kept line) | `instance-profile-entry-model-layers` (**changed**, now two arguments: {0} the picked model's layers, {1} the saved one's) | `The new model has {0} layers; the old one has {1}.` |
  | removed, with no kept line | `instance-profile-entry-model-dropped` | unchanged |
  | removed, after a kept line | `instance-profile-entry-model-dropped-next` (**new**, {0} the settings) | `The new model does not take these settings, so Save removes them: {0}.` |

  The hidden status of CM128.9 gets the same texts. The line under the **name** field (`instance-profile-entry-name-other-model`) keeps both names: it
  is another field's description, read on its own.

**Dropped: "a save bar taller than half the view is not sticky".** Measured at 320 px after a save that did not fit (the tallest bar):

| Browser's text size | 100 % | 125 % | 150 % | 200 % |
| --- | --- | --- | --- | --- |
| Bar's height | 257 px | 416 px | 522 px | 930 px |
| In a 640 / 800 / 900 px view | 40 / 32 / 29 % | 65 / 52 / 46 % | static / 65 / 58 % | static in all three |

The rule for short views (`max-height: 31.98rem`) already covers 200 %: the case that prompted the advice exists only in the UX check, whose injected
200 % the media query does not see. In what is left (a phone at 125 to 175 %, after such a save) the bar would turn static just as its message arrives, and
the message would go to the end of a long form, away from the Save just pressed. Scrolling after it would fight the focus a refusal puts on its
field. The bar hides no focused field today: the page's scroll padding follows its height
([2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)). Not measured: several long instance names in one bar.

**Tests to amend**, `ConfigurationModel128.test.tsx`: CM128.1 (both hint tests: one line), the `layersLine` helper (two arguments), CM128.6 (the page with a
kept line expects `-dropped-next`; add one case without it, which names the model). `lines()` keeps reading the notice, still a `.field-hint`. Text table: `test/bff.ts`.

## 2. The metric window (amends brief 130; MT.18 of brief 70)

- **UL131.4 The axis labels when narrow.** Below 45em (`@media (max-width: 44.99875em)`, the bar's own breakpoint, so large text on a wide window counts
  too) the plot takes the chart's whole width: the top label above it, `0` under it, the times under the `0`. From 45em as today. No markup change.
  The block comes after the `.metric-chart .node-history-plot > svg` rule:

  ```css
  @media (max-width: 44.99875em) {
    .metric-chart .node-history-plot {
      grid-template-columns: 1fr;
      grid-template-rows: auto 1fr auto auto;
    }
    .metric-chart .node-history-plot > svg { grid-area: 2 / 1; }
    .metric-chart .node-history-axis-zero { grid-area: 3 / 1; }
    .metric-chart .node-history-times { grid-area: 4 / 1; }
  }
  ```

  Measured at 320 px: the plot goes from 192 to 288 px wide (104 to 288 at 200 % text), same height, no sideways scroll; the chart is about 44 px
  taller with two-line times, 22 once UL131.5 puts them on one line.
- **UL131.5 Times only at 1 h and 4 h.** When the drawn range is `1h` or `4h` **and** the chart's two moments fall on the same local day, both show the
  time alone (`timeStyle: 'short'`, no date). When they fall on different days, **both** show today's text (medium date, short time): a date on
  one end only would leave the other to guess. An end at exactly 00:00 is the next day. 24 h, 7 d and 30 d as today, even inside one day. `dateTime`,
  the Figures table and its times do not change. The last moment is right-aligned when it wraps: `.node-history-times > :last-child { text-align: right }`.
- **UL131.6 The strip's icon.** In both windows (`MetricScreen.tsx`, `LogScreen.tsx`) the icon goes **inside** the strip's `span[role="status"]`, before the
  text, as `.logs-alert` just below it does; with no text the span is empty, as today, so `:has(> span:empty)` still holds. The rule `.logs-alert > .icon`
  gains the selector `.logs-strip > span > .icon` (margin and `vertical-align`, nothing new). The icon then stands on the first line of its text at every
  width and size; today a text wider than the row drops under it (measured: icon at y 176, text at 201). The `aria-hidden` icon adds nothing to what
  is announced; the button stays a sibling of the span.
- **UL131.7 One order: label, Switch, word.** "Live updates", the Switch, On or Off. The node page (`NodePage.tsx`) changes, and so does Models offered
  on the Gateway page (`GatewayRoutes.tsx`), the third place with the same control; the metric window and the log window's Follow have it already. Why
  this one: the word is the Switch's state, so it stands beside it; today "Live updates On" reads as one phrase. In both files the text
  `node-usage-live` moves before the `input` inside the same `label.check`; the name, the id, the Tab order and `data-copy` do not change
  ([1.3.2](https://www.w3.org/TR/WCAG22/#meaningful-sequence)). Checkboxes keep box, then label.

**Tests to amend**: `NodeHistory70b` MT.18 (NH70c), whose fixture is on the 1 h range (expect times only; add 24 h, and a 1 h range across local midnight
with both dates); a sheet test for UL131.4; `MetricWindow130` 836 and 843 hold as written, add that the icon is in the span; the same in
`LogFollow129` or `LogWindow129`; `NodeUsage70` MT.12 and `GatewaySynopsisLive111b` GS111.12 gain the order (text, `input`, word). Fix the time zone or
build the moments from local parts, so midnight is local.

## 3. The Overview reads its list every 5 s (amends 1c.41 "The Overview is not polled", 41b, and GW10.16)

**Decision: always, not only during a switch or a start.** A poll "while something is under way" cannot answer the advice: the page must read to learn
that something began. Always also shows a crash, another person's Start or Stop, and an engine a request started.

**What it costs.** One `GET /api/instances` every 5 s per **visible** Overview: what an open instance page costs already, and less, since that one goes on
while hidden. It asks the manager for the list and each instance's state and boot flag, starts no engine, reads no GPU, and does not move the
session's idle deadline (`crates/bff/src/lib.rs` `instances`), so an open Overview keeps nobody signed in. As a proxy, `pai instance list` cost the
manager 6 ms of CPU a call here with four instances (40 calls): about 0.1 % of one core per open tab.

- **UL131.8 The poll.** Once the list is on screen, the next read goes **5 s after the last answer the page heard**, whoever asked for it
  (`store.watch`), good or failed; **1 s** while a listed instance has `switching` not null, as GW10.16. So a tile that follows its own run, once a second, holds the
  poll off and no read is doubled. One effect replaces the switch's.
- **UL131.9 Hidden, left.** No timer while the page is hidden; one read at once on its return. None after the page is left. None before the first
  good answer: the failed first read keeps its message and Read again.
- **UL131.10 Quiet.** An answer redraws the tiles in place: no skeleton, no announcement, no focus move, no element replaced (a tile stays the same
  node); the New instance form keeps what is typed, a tile its line and alert. GW10.18 stands.
- **UL131.11 Failed reads.** The tiles stay. The Stale state line of brief 63 (`StaleLine`, `useStaleState`, string `stale-state`) stands between the `h2`
  and the tiles, its region in the page whenever the list is: shown by a failed read that ends 15 s or more after the last good answer, gone at the next
  good one (63 SL.2 to SL.5). Every polled page has it. Good: an answer that is a list; failed: any other.
- **UL131.12 The session ends.** A 401 heard while the New instance form is closed signs out as the first read does (`onSignedOut('ended')`): the page holds
  nothing to lose, and tiles that can no longer be read are worse than the sign-in page. With the form open a 401 is a failed read like any other, the poll
  goes on, and what is typed stays; closed again, the next 401 signs out.

**Tests to amend** (the reads now expected; times from the last answer): `OverviewRun` 24 A1.2 Start and the 504 (10 s later: 4 reads, not 2, "no poll of its own" goes);
`StartFailure67` SF.8 (10 s after the outcome: `n + 6`) and SF.9's deadline (last answer at 59 s; at 70 s: `n + 61`); `Switching10c` GW10.16 (after the switch
the reads go on every 5 s: 20 s give 4). `StartFailure67` SF.9 (left) and GW10.16 (left, hidden) hold. Any other fake-clock test that counts the Overview's reads follows UL131.8.
The comments that cite 1c.41 in `Instances.tsx` and `OverviewRun.test.tsx` go with them.

## 4. The done row of a Strata prepare (107.13)

- **UL131.13** The configuration's link text is `row.shadowName`, and with none (`null`, absent or empty) the entry's id, `shadow.model`. The look-up
  `names.nameOf('model', shadow.model)` goes: `shadow.model` is an entry's id, and a model profile with the same id would lend it a wrong name. The link's
  target and `names.nameOf('instance', ...)` stay.
- Why not remove the fallback whole: the contract lets `shadowName` be `null`, and a link needs a text. The manager sets `shadow` and its name together
  (`strata_prepare.rs`), so no user should see the id.
- **Test**: the guard of 107.13 in `StrataPrepareDone107b.test.tsx` holds; add a case where the model names hold the entry's id with another name, and the link still
  shows the id (red today).

## 5. Strings (`fe/src/strings/en_US.json`, `fe/src/test/bff.ts`)

New: `instance-profile-entry-model-dropped-next`. Changed: `instance-profile-entry-model-layers`. Texts in UL131.3. Nothing else.

## 6. The UX check

Every state at 1280 and 320 px, light and dark, and at 200 % text, as always.

| State | Change |
| --- | --- |
| `entry-model-128` | one `p.field-hint` with both sentences |
| `entry-model-picked-128` | waits for the layers line's new words |
| `strata-entry-model-dropped-128` | waits for `p.notice.field-hint` with `-dropped-next` and an `svg.icon` |
| `metric-cpu`, `metric-ram` | probe: at 320 px the plot's left is the chart's left, the top label ends above it and the `0` starts under it; at 1280 px both labels are left of it |
| `metric-cpu-day` (new) | `#/metrics/cpu`, 24 hours chosen: the dated times, the widest case, inside the chart |
| `metric-lost`, `metric-session-ended`, the log window's strip states | probe: the icon's centre within the first line of the strip's text |
| `instances-stale` (new) | `stale=on` at `#/` (the stub fails `/api/instances` after its first read already): the tiles and, 15 s later, the Stale state line |

## 7. `fe/DESIGN.md`, by the designer at the review

- 6 Live state: the Overview's list among the polled pages; the Stale state line there; a page whose only edit is a form opened in place goes on polling with it open.
- 5.2 Switch: a visible label stands before the Switch, the On or Off word right after it; a checkbox's label stays after its box.
- 2.1 Overview and Metric window rows: this brief.

## 8. Out of scope

A Live updates switch, an Updated line or an announcement on the Overview; pausing the instance page's poll while hidden; the save bar (section 1);
a third moment on the time axis; the date in the metric window's Updated line and strip.

Sources: WCAG 2.2, https://www.w3.org/TR/WCAG22/. Label before Switch and 5 s are preferences, the second the instance page's own.
