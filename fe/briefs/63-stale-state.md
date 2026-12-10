# Brief 63: the stale-state line on polled pages (step 13f, slices SL1 to SL3)

The user's order of 2026-12-10: after the client URL (brief 60) and the keys (brief 61), "a stale-state
line on every polled page" ("could not read the state since <time>": Gateway, instance page,
downloads).

## The problem

Four places in the web UI follow a state on a timer, and every one of them keeps the last value it read,
silently, when a read fails (`fe/DESIGN.md` section 6, "Live state": "a failed read keeps the last state
silently"). When the manager stops answering, the page goes on saying "Running" (or "Downloading 41 %",
or "Waiting for approval") for as long as the tab is open, and nothing tells the user it is no longer
true. The timers (grep of `setTimeout|setInterval` in `fe/src`, 2026-12-10):

| Page | Code | Route polled | Cadence | A failed read today |
| --- | --- | --- | --- | --- |
| Settings > Gateway | `SettingsGateway.tsx` `pollOnce` (`POLL_MS`) | `GET /api/gateway/enabled` | 5 s after each answer, paused while hidden, during the Switch's action and the keys card's hold | silent, next read 5 s later (59 GL.7); 401 and 403 sign out (GL.8) |
| Instance page | `InstancePage.tsx` the `next` effect (`IDLE_MS`, `ACTION_MS`) | `GET /api/instances` (the shared store) | 5 s idle, 1 s while an action runs; not paused while hidden | silent (1c.41a); a 401 changes nothing (09 S1b.2) |
| Models > Download panel | `DownloadPanel.tsx` `read` (`setInterval` 2000) | `GET /api/downloads` | 2 s while the job shown runs or a start shows, paused while hidden | silent (48.20); a 401 stops the poll and says `download-poll-stopped` with Sign in |
| Node > Hugging Face account, the Waiting panel | `HfAccount.tsx` `schedulePoll` (`POLL_MS`) | `GET /api/hf/account` | 5 s while a device flow is pending | silent, the panel kept; a 401 or 403 signs out |

Not polled, so out of this brief: the Overview tiles (one read, then one fresh read after an action:
`run.ts` header), the node page's GPU memory (Read again and the tab's return, never a timer, 2.2.2), the
GPU card's probe (`GpuSplit.tsx`, one bounded read), the scroll and skeleton timers.

`pai` has no counterpart: every `pai` command reads once and prints, so a failed read is its error and
nothing goes stale. The GUI was retired. The web is first here.

## 1. Decisions

1. **One rule, one line, one string, on all four.** The pages differ in cadence and in what their
   session answers do, not in what the user needs to know, so the rule is shared and each slice only
   places the line and names the reads that count. One component (the coder names it, for example
   `StaleLine`) and one small piece of state per page: the moment of the last good answer and whether
   the line shows.
2. **When it shows: a failed read that ends 15 s or more after the last good answer.** Not a count of
   failures: the cadences differ (2 s, 5 s, 1 s during an action), and a count would show the line after
   4 s on the downloads and after 10 s on the Gateway. 15 s is three missed polls at 5 s and seven at
   2 s, so a manager restart of a few seconds passes without a word; it is also a `GET`'s time limit
   (`api.ts` `GET_LIMIT_MS`), so a read that hangs until it is aborted shows the line as it fails
   **(the 15 s is a preference: long enough to hide a blip, short enough that the page is not wrong for
   long)**.
3. **The time shown is the last good answer's**, the moment the state on screen was read: "Could not
   read the state since 14:02" then says exactly how old the state is. Not the first failure's.
4. **Where: right under the state it qualifies**, so the eye that reads "Running" reads the line next
   (Gestalt proximity: the line qualifies that value, not the page). Per slice below.
5. **Shape: a Notice** (`fe/DESIGN.md` 5.2: bordered, `triangle-alert` icon, one run of text), the
   existing pattern for "something you must know before you act on what you see". No new component
   style, no new class in the sheet: the wrapper is a `div` in block flow, so while empty it takes no
   space (its margins collapse through it).
6. **Announced once, politely.** The Notice sits inside a wrapper `div` with `role="status"` that is
   always in the DOM, empty until the line shows (a region added with its text is not reliably
   announced: the "Copy a value" rule of 5.2). The text is set once per stale period and does not
   change while the reads keep failing (the time is the last good answer's, which does not move), so it
   is said once ([4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages)). Not
   `role="alert"`: nothing the user did failed, and the state may well still be right. No focus move,
   no Tab stop.
7. **It clears at the next good answer, silently.** The region empties; the state the answer brings is
   on screen, and where the page already says a change (the Gateway's GL.5, the downloads' outcome
   sentences, the Hugging Face panel's closing words) it says it as today. An "it is current again"
   sentence would be a second announcement for a return to normal **(preference)**.
8. **No Read again in the line.** The poll already retries every 2 or 5 s; a button would only send the
   same read sooner and add a Tab stop **(preference)**. The pages' existing Read again (a failed first
   read, in place of the content) is untouched: the line only exists once the page has shown a state.
9. **The session answers keep their own handling.** Where a poll's 401 or 403 signs out (Gateway,
   Hugging Face) the page leaves and the line with it; where it stops the poll with its own words
   (downloads' `download-poll-stopped`) those words win and the line goes; where the page keeps polling
   after a 401 (the instance page, 09 S1b.2) the 401 is a failed read like any other: the state is
   just as unread.
10. **The time format** is the `<time>` pattern in use (`NodePage.tsx` `WithTime`, `GatewayKeys.tsx`
    `CreatedLine`): the string split on its `{0}`, the `time` element's text the local moment, its
    `dateTime` the moment as an ISO 8601 UTC string (`toISOString()`). The text is the time alone when the
    moment is on today's local date (`toLocaleTimeString(undefined, { timeStyle: 'short' })`), and the
    date with the time otherwise (`toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short'
    })`, as `GatewayKeys.tsx` `moment`): a tab left open overnight must not say "since 14:02" for
    yesterday's 14:02.

## 2. Strings (`fe/src/strings/en_US.json`)

| Key | English |
| --- | --- |
| `stale-state` | Could not read the state since {0}: what this page shows may be out of date. |

`{0}` is the `time` element of decision 10. One key for the four places: "the state" covers a unit's
state, an instance's, a download's progress and a device flow's, and one text per rule is the section 7
rule. No other string changes.

## 3. Acceptance criteria (prefix `63 SL.`; no test in `fe/src` or `fe/ux` uses it today)

Tests use fake timers and the stubbed `fetch` (`fe/src/test/bff.ts`). A "good answer" and a "failed
read" are defined per page below; "the line" is the `stale-state` text in the page's `div.stale-state`.

### SL1: the shared rule, and Settings > Gateway

**SL.1 The region.** The Gateway page (installed view) holds, right after `div.gateway-switch` and before
`p#settings-gateway-hint`, one `div.stale-state` with `role="status"`, always present, with no text while
the state is fresh. ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**SL.2 When the line shows.** At a failed read that ends 15 000 ms or more after the last good answer,
the region gains one `p.notice` holding the `triangle-alert` icon and one `span` with `stale-state`, its
`{0}` a `time` element. Not before: with good answer at 0 and failed polls at 5 s and 10 s the region
stays empty; the failed poll at 15 s shows the line. The Switch, its word and the state keep the last
good values (as GL.7).

**SL.3 Said once.** While the reads keep failing (20 s, 25 s, 60 s) the `p.notice` is the same node with
the same text (the test keeps the node and compares), so the region is not re-announced; nothing takes
the focus; the page's status line and alert are unchanged by it.
([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**SL.4 The time.** The `time` element's `dateTime` is the last good answer's moment, `toISOString()`;
its text is `toLocaleTimeString(undefined, { timeStyle: 'short' })` of that moment when it falls on
today's local date, else `toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })` (the
test sets the system time across midnight for the second case).

**SL.5 It clears.** The next good answer empties the region (no `p` left in it) and becomes the last good
answer; a later stale period shows the line again with the new moment.

**SL.6 What counts on the Gateway page.** Good answers: the page's first draw (the `GET /api/settings`
answer it is drawn from), every idle poll `GET /api/gateway/enabled` that `pollIn` reads, every
read-back after the Switch's 200 (`readUnit`: `GET /api/settings`, as the first draw) whose body
`unitIn` reads, and the Switch's `PUT` 200. Failed reads: an idle poll `GET /api/gateway/enabled` that
rejects (network, the 15 s abort), answers a status other than 2xx, 401, 403 and the 422
`gateway-not-installed`, or a 2xx `pollIn` cannot read (the five failures of GL.7); a read-back
`GET /api/settings` that rejects, answers a status other than 2xx, 401 and 403, or a 2xx `unitIn`
cannot read. (Amended 2026-12-10: the first text named `GET /api/gateway/enabled` for the read-back
too; the read-back has read `GET /api/settings` since GS.5, `SettingsGateway.tsx` `readUnit`.) A 401 or 403 signs out as GL.8 and the not-installed
view replaces the page as GL.9: the line goes with the page. While the keys panel holds the poll
(61 GK.11) nothing is read, so nothing changes; the first poll after Done that fails, with the last good
answer minutes old, shows the line at once.

**SL.7 Unchanged elsewhere.** `fe/DESIGN.md` 6 "Live state" as amended by this brief; no other page
changes in SL1. The region holds nothing a screen reader reads while empty.

### SL2: the instance page

**SL.8 Place and reads.** In `.instance-header`, one `div.stale-state` (`role="status"`, always present)
right after the state paragraph (`StateShape` and `instance-state`) and before the unfit Notice, the run
buttons and the run status. Good answer: an answer of `GET /api/instances` that lists this instance (the
page's first read, every idle and action read the page sends).
Failed read: any other answer of the reads the page sends (a rejection, a status other than 2xx, a 401,
which the page does not sign out on (S1b.2), and a 200 list without the id). SL.2 to SL.5 apply as on the
Gateway page, with the idle poll's 5 s: failed reads at 5 s and 10 s show nothing, the one at 15 s shows
the line.

**SL.9 With the page's own words.** The line stands beside the run status and the run alert, never
replacing them: an action's timeout text (`run-timeout`) and a stale line can both show. A run click's
2xx is not a good answer (only a read settles an action, 41c); the read that settles it is.

### SL3: the downloads and the Hugging Face Waiting panel

**SL.10 Download panel: place and reads.** In `section.download-panel`, one `div.stale-state`
(`role="status"`, always present while the panel shows) right after the figures paragraph
(`download-progress` or `download-progress-starting`) and before Cancel. Good answers: each 2xx of
`GET /api/downloads` the panel reads, and the start's 202 that shows the starting panel (brief 50, 50.1).
Failed reads: a rejection or any status other than 2xx and 401. With the 2 s poll: failed reads at 2 s
to 14 s show nothing, the one at 16 s shows the line. The line shows only while the panel polls (a
running job or a start); a done, failed, cancelled or gone job empties the region. A 401 stops the poll
with `download-poll-stopped` as 48.20, and the region empties: that sentence says the same thing with
its Sign in.

**SL.11 Waiting panel: place and reads.** In `div.hf-wait`, one `div.stale-state` (`role="status"`,
always present while the panel shows) after `p` `hf-wait-note` and before Cancel. Good answers: the
Connect answer that opened the panel and each `GET /api/hf/account` read the page shows (`settle`'s ok).
Failed reads: a rejection or a status other than 2xx, 401 and 403 (those sign out, E2.7), and a body
`flowOf` cannot read. When the panel closes (approved, ended, cancelled) the line goes with it.

**SL.12 Layout (all slices, the review measures it).** The empty region adds no height (the gap between
its neighbours is what it is without it, within 1 px); the Notice keeps the 5.2 rules (icon on the first
line, text wrapping beside it, `overflow-wrap: anywhere`); at 320 px and 200 % text the line wraps inside
its container and nothing scrolls sideways
([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text));
the state is said in words, the icon only adds to them
([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)); the Notice's border and icon keep 3:1 in both
themes and in forced colours as every Notice
([1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)).

### What a screen reader announces (summary)

Once per stale period, politely: "Could not read the state since 14:02: what this page shows may be out
of date." Nothing at each later failed read, nothing when it clears (a change the page already says is
said as today). No focus moves, no new Tab stop.

## 4. Tests that change

- `fe/src/SettingsGatewayLive59.test.tsx` "59 GL.7" (line ~568): stays green (one failed read, then a
  good one at 10 s: under 15 s, no line). Its title "says nothing" stays true; the tester adds SL.2's
  15 s case beside it, not into it.
- `fe/src/RunControls.test.tsx` "1c.41a: a failed poll, or a list without the id, changes nothing"
  (line ~754): its checks at 5 s and 10 s stay true; its last read at 15 s now shows the line (two
  id-less lists after a 503, the last good answer at 0). It asserts nothing after that read today; if the
  tester adds an assertion there it is SL.8's line, and the title gains "(the line of 63 SL.8 from 15 s)".
- `fe/src/SessionEnded.test.tsx` "09 S1b.2: on the instance page, the polled GET /api/instances
  answering 401 changes nothing" (line ~563): stays green (one read at 5 s; its `noticeTexts` sees no
  Notice before 15 s).
- `fe/src/Downloads48b.test.tsx` "48.20: a failed poll keeps the panel as it was, silently" (line ~697):
  stays green (one failed read at the second poll).
- The Hugging Face tests (`HfConnect33*.test.tsx`): no failed-read test reaches 15 s today; none changes.
- No frozen-sheet test changes: the slices add no class, rule, size or `overflow-wrap` to the sheet
  (`Reflow.test.ts` R1.1 and R1.8, `HearthTokens.test.ts` H1a.12). `fe/src/strings.test.ts` checks the
  one new key is used.

## 5. The UX check (`fe/ux/stub.py`, `fe/ux/check.js`)

- Stub: one knob `stale=on` (default `off`): `GET /api/gateway/enabled`, `/api/instances`,
  `/api/downloads` and `/api/hf/account` each answer as today to the first request after the `/__set`
  that carried it, and 503 `{"key": "client-unavailable", "args": []}` to every later one.
- States, one per slice: `settings-gateway-stale` (SL1), `instance-stale` (SL2), `downloads-stale` and
  `hf-wait-stale` (SL3), each with `stale=on` and the page's existing knobs (a running download, a
  pending flow). Each expects `div.stale-state[role="status"] .notice` count 1 with the text of
  `stale-state` before `{0}`, a `time[datetime]` inside it, and the page's state unchanged.
- Waiting 15 s of real time per state and variant would add minutes to the run (4 states x 1280/320 x
  light/dark per browser). Prefer Playwright's clock: `page.clock.install()` before `goto`, then
  `page.clock.fastForward(5000)` (2000 on the downloads) once per poll until the line shows, which fires
  the due timers and moves `Date.now` with them (https://playwright.dev/docs/clock,
  https://playwright.dev/docs/api/class-clock). If the check's step runner cannot take that, a `wait` on
  the marker with a 25 s timeout is the fallback, and the report says the added time.

## 6. Out of scope

- The Overview tiles, the node page's memory, the GPU card's probe (not polled).
- A Read again in the line (decision 8), an "up to date again" sentence (decision 7).
- The brief 59 leftover (the poll's status sentence visually hidden when the note says the same): a
  later polish.
- Pausing the instance page's idle poll while the tab is hidden (DESIGN.md 6 notes it predates the
  rule): unchanged here.

## 7. Questions only the user can answer

None blocking. The 15 s threshold (decision 2) and the silent clear (decision 7) are the designer's
preferences; the user may want a different delay.
