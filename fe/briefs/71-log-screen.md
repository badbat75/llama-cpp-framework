# Brief 71: the log screen (LV7)

Criteria are numbered **LG.n**; test names cite them so (`LG.4`). No `LG.` id exists in `fe/src` (grep
`LG\.[0-9]`, 2026-12-12). The design is `ARCHITECTURE.md` "LV: the log screen, read by a small observer
service" ("The bff: routes, follow, download"; the user's decisions of 2026-12-11 under "Decided by the
user"). Brief 70 is taken, so this is 71.

**Three slices, one tester run each.** Part A (LG.1 to LG.12): the route, the nav entry, the picker, the
tail and its states, how a line looks. Part B (LG.13 to LG.20): the filter and Download. Part C (LG.21 to
LG.33): Follow. B and C each need A; B and C do not need each other.

**Blocker for part C, found while grounding this brief (section 0, last point):** on a quiet log the
stream answers 503 after 10 s. Part C's tests run on a stub and pass anyway; the real screen needs the
fix first.

---

## 0. What exists (main at 1543d5c3)

- **`GET /api/logs/{log}`** (LV4, `crates/bff/src/logs.rs`, `crates/bff/tests/lv4_logs.rs`): `{log}` is
  `instance/<id>`, `gateway`, `manager` or `web`. Session *current* (opening or switching a log is the
  user's act). 200 answers `{lines: [{time, text}], cursor, truncated}`: the last **500** lines, oldest
  first; `time` the UTC text `2026-12-11T09:14:03Z` or `null`; `cursor` a string, `null` for an empty log;
  `truncated` true when the observer's caps or its 5 s kill cut the read. **The route takes no line count**:
  500 is a constant (`SCREEN_LINES`); the observer's 1 to 10 000 is for the bff's own two reads (500, and
  10 000 for the download). So the screen has no "lines" control (question 4 offers one for later).
- **`GET /api/logs/{log}/download`**: session *current*; `text/plain; charset=utf-8`, `Content-Disposition:
  attachment; filename="<log>-<host>-<UTC stamp>.log"` (`instance/<id>` written `instance-<id>`),
  `Cache-Control: no-store`; one line per log line, `<UTC time> <text>`; at most 10 000 lines or 5 MiB, a
  last line saying so when cut (`log-download-cut`, the bff's own text from `cli.toml`). The whole bounded
  log, never the filtered view (user, 2026-12-11).
- **`GET /api/logs/{log}/stream`** (LV5, `crates/bff/tests/lv5_stream.rs`): session *peeked* (never moves
  the idle deadline, so a followed log does not keep an idle tab signed in; the stream ends with the
  session). `text/event-stream`. Events: `lines` with `id:` the batch's last cursor and `data:
  {"lines": [{time, text}]}` (batched over 250 ms); `gap` with `data: {}`, sent before the newest lines when
  more than 1 000 lines piled up for a slow browser; a comment line every 15 s (heartbeat). The request
  header `Last-Event-ID` is the cursor to resume after; without it the stream sends only lines written
  from now (`journalctl -n 0 -f`, `crates/manager/src/observer/mod.rs` `follow_argv`).
- **Errors** (all three routes): 401 `session-required`; 403 `session-not-administrator` (the session is
  ended: the existing "removed from the group" path); 404 `log-unknown` (a name that is none of the four,
  an instance id the manager's list does not hold; on Windows `gateway` and `web` until they have a file);
  503 `log-unavailable` (the observer is not running or did not answer within 10 s); 502 `client-other`.
  The stream adds 400 `log-bad-cursor` (a `Last-Event-ID` the bff or the journal refuses) and 429
  `log-streams-full` (2 streams per session, 8 per bff). An instance read the manager cannot answer
  keeps that read's own failures (503 or 502).
- **What a line holds**: masked, cleaned text, cut at 2 048 characters; debug lines of the engine
  dropped (`ARCHITECTURE.md` "The lines"). No level field: the journal's `PRIORITY` is read by the
  observer but not passed on, and an engine line carries llama.cpp's own `I`/`W`/`E` letter inside its
  text. So this brief shows no level column (question 3).
- **`pai`** has no log command for these four (it reads `llama-server.log` only where it runs llama-server
  itself, on macOS): the web is first. The download's file name and `<UTC time> <text>` lines are the
  bff's.
- **The instance page** says "llama-server is in the Failed state. Its log on the server says why."
  (`run-ended-failed`) and has no way to that log (`fe/DESIGN.md` 2.1 says "Logs later").
- **Found while grounding, blocks part C on a real node.** The bff reads the observer's *first* frame
  before it answers the stream (`logs.rs` 410-414), within `OBSERVER_TIMEOUT` (10 s, `lib.rs` 86). On a
  quiet log the observer's first frame is its heartbeat, which `follow_loop` sends only 15 s after the
  start (`FollowSchedule::new` sets the last heartbeat to the start, `HEARTBEAT_SECS` 15). So Follow on a
  log with no new line within 10 s (the manager's and the web service's logs, most of the time; any log
  opened with the tail's cursor) is 503 `log-unavailable`. Read in the code, not run. Fix for the
  coordinator (not this brief's): the observer sends a heartbeat frame at once when a follow starts, or
  the bff starts the answer without waiting for a line. The tests of LV5 script the first frame, so none
  caught it.
- **Strings**: no `log`/`logs` key exists in `fe/src/strings/en_US.json`; `log-unavailable`,
  `log-unknown`, `log-streams-full`, `log-bad-cursor` are in neither strings file (`ARCHITECTURE.md` asks
  for them in `checks.rs`'s list and both files: a leftover for LV8 or the coordinator).

## 1. Design choices (and why)

1. **One nav entry, "Logs", in the last list before About** (question 1). The four logs are the node's,
   not a profile's or a setting's, and an administrator goes to them to diagnose, from anywhere. A
   separate unlabelled list right above About's would look like one list with a stray gap, so both share
   it. In hub mode (step 14) the route gains the node; not designed here.
2. **The log is in the URL** (`#/logs/manager`, `#/logs/instance/<id>`): a link from the instance page
   opens its log in one click, and the browser's Back returns. So choosing a log is **navigation**, and
   the picker is a row of links, not a `select` (a `select` that navigates on change breaks
   [3.2.2 On Input](https://www.w3.org/TR/WCAG22/#on-input), and a closed `select` fires `change` on each
   arrow key: playbook pitfall). With 1 to 6 instances plus 3 framework logs, a wrapping row of pills is
   one click to any log and shows them all at once.
3. **The heading names the log** ("Manager log", "qwen-27b log"): every route change moves focus to the
   `h1` (`fe/DESIGN.md` 2.3), so a screen reader hears which log opened, not only "Logs".
4. **The lines scroll in their own box**, sized to the window, so the toolbar (filter, Follow,
   Download) stays on screen above them without a sticky bar (principle 6), and "at the end" has one
   meaning for Follow. The box wraps long lines instead of scrolling sideways: at 320 px a sideways
   scroll would hide most of every line ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).
5. **A line is a time column and the text**, monospace. The time is local, `HH:MM:SS`, 24 h, the same
   width on every line; a date row is put before the first line and wherever the local date changes, so
   the column stays narrow (8 characters) at 320 px. The text is as sent; nothing is coloured (no level
   is sent, and colouring by guessing at llama.cpp's letter is fragile: question 3).
6. **Follow is Off at each arrival** (question 2). The tail is what most visits need; Follow is the
   user's act, so nothing updates by itself ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide)
   asks only for a way to stop content that starts by itself; Off at arrival needs none, the switch gives
   one anyway), and each followed log costs one of the session's two streams.
7. **Follow keeps the reader's place.** New lines go to the end; the box scrolls with them only when it
   was already at the end. Scrolled up, the view stays and a "Jump to newest" button counts what came.
   Turning Follow off closes the stream; turning it on again resumes after the last line held (the
   cursor), so nothing is missed in between (up to the bff's 1 000-line buffer, past which the `gap` row
   says so).
8. **No line is announced.** Lines are content, not status. The page's one status line says only what
   the user's own acts caused (Follow on, a filter's count, a download), once each
   ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)); a screen reader user reads the lines in the
   box. A `role="log"` would read every batch aloud.
9. **The filter is the page's**, case-insensitive substring over the lines held, as you type, with the
   Model profiles filter's look, status and Clear (brief 02 2b.4, 2b.5). Download ignores it (the
   user's decision), and the page says so while a filter is set.
10. **Download fetches, then saves.** A plain link with `download` would leave a refused download to the
   browser's download bar ("Failed"), with no reason; fetching first lets the page say why (the
   observer is down, the session ended) and show that it is working (up to 10 s).
11. **The instance page links to its log** ("Show log"), so the instance's Failed reason and its log are
   one click apart: two clicks from the Overview (principle 7).

## 2. Strings (`fe/src/strings/en_US.json`)

Added (all used; `strings.test.ts`):

| Key | English |
|---|---|
| `nav-logs` | `Logs` |
| `logs-title` | `{0} log` |
| `logs-name-manager` | `Manager` |
| `logs-name-web` | `Web service` |
| `logs-name-gateway` | `Gateway` |
| `logs-name-instance-unknown` | `Instance` |
| `logs-intro` | `The newest lines of each service's log on this node. Passwords, keys and prompts are never shown.` |
| `logs-picker` | `Choose a log` |
| `logs-loading` | `Reading the log…` |
| `logs-lines` | `Lines of the {0} log` |
| `logs-empty` | `This log has no lines yet. Turn Follow on to see new ones as they are written.` |
| `logs-truncated` | `Older lines could not be read in time: the log starts later than it should here.` |
| `logs-dropped` | `Older lines are no longer shown here. Download log has the whole log.` |
| `logs-failed` | `The log could not be read.` |
| `api-log-unavailable` | `The log reader of this node did not answer. It starts with the manager; if the manager runs, restart it.` |
| `api-log-unknown` | `This log is not kept on this node.` |
| `api-log-streams-full` | `Two logs are already followed in this session, in other tabs or windows. Turn Follow off there, then try again.` |
| `logs-filter-label` | `Filter lines` |
| `logs-filter-hint` | `Any part of a line; case does not matter.` |
| `logs-filter-clear` | `Clear filter` |
| `logs-filter-count` | `Lines shown: {0} of {1}.` |
| `logs-no-match` | `No line matches the filter.` |
| `logs-download` | `Download log` |
| `logs-download-pending` | `Preparing…` |
| `logs-download-done` | `Download started: {0}.` |
| `logs-download-filter-note` | `Download log saves the whole log, up to 10 000 lines or 5 MiB, not only the lines shown.` |
| `logs-download-failed` | `The log could not be downloaded. Try again.` |
| `logs-follow` | `Follow` |
| `logs-follow-on` | `On` |
| `logs-follow-off` | `Off` |
| `logs-follow-started` | `Following: new lines appear at the end.` |
| `logs-follow-stopped` | `Not following.` |
| `logs-follow-lost` | `Following stopped: the connection was lost. Turn Follow on to try again.` |
| `logs-follow-failed` | `Following could not start. Try again.` |
| `logs-gap` | `Some lines were skipped here because the page fell behind. Download log has them.` |
| `logs-jump` | `Jump to newest` |
| `logs-jump-count` | `{0} new` |
| `instance-show-log` | `Show log` |

Reused: `read-again`, `session-*` (the sign-in and "removed" paths), the instance's display name rules
(`instance-unnamed`). `api-log-bad-cursor` is not added: the page recovers from it without a word
(LG.27). Numbers stay out of the strings except in `logs-download-filter-note`, whose figures are the
bff's fixed caps (the same figures `log-download-cut` fills; if they ever change, both change).

---

## 3. Part A: the route, the picker, the tail (LG.1 to LG.12)

- **LG.1 Route.** `#/logs/manager`, `#/logs/web`, `#/logs/gateway` and `#/logs/instance/<id>` show the
  screen for that log; the API path is the route's rest (`/api/logs/instance/<id>`). `#/logs` alone is
  rewritten in place (no history entry, as 05b 5b.8) to the first instance's log in the nav's order, or
  `#/logs/manager` when the nav has no instance. Any other `#/logs/...` shows the screen with the
  Message `api-log-unknown` and no request.
- **LG.2 Nav entry.** "Logs" (`nav-logs`, Lucide `scroll-text` icon, added to `Icon.tsx` from
  `lucide-static` 1.74.0) is the first `li` of the last unlabelled `ul`, before About. It has
  `aria-current="page"` on every `#/logs...` route (each log is the Logs page). Tests that list the nav's
  links in order change: `App`, `HearthNav`, `NodeNav`, `ProfilesNav`, `HearthIcons`, `ModelProfiles`,
  `NodesMenu1`, `NodesMenu2`, `SettingsGatewayMenu62` and any other that asserts About is alone in its
  list (grep `nav-about`).
- **LG.3 Heading and title.** `h1` (`tabindex="-1"`, focused on arrival as every page) is `logs-title`
  filled with the log's name: `logs-name-manager`, `logs-name-web`, `logs-name-gateway`, or the
  instance's display name from the nav's instance list (label, else `<engine> :<port>`, else
  `instance-unnamed`); an id the list does not hold (or before the list is read) `logs-name-instance-unknown`.
  `document.title` is the `h1` text then ` | Private AI Framework`. Under the `h1`, `p.intro` `logs-intro`.
- **LG.4 Picker.** After the intro, a `nav` named `logs-picker` (`aria-label`), holding a `ul` of links,
  in this order: one per instance from the nav's list (its display name), then Gateway (only when the
  shell's one read says the gateway is installed, the same rule as the Settings menu, brief 62), Manager,
  Web service. The current log's link has `aria-current="page"`. Looks: the nav's pills (`--radius-pill`,
  at least 32 px high, padding `--space-2` `--space-3`), `--space-2` apart, wrapping; current entry the
  nav's current style (`--accent-soft`, `--accent`, weight 600; forced colours `Highlight`). An instance
  name is one line with an ellipsis past 16rem, its `title` holding it whole (as the nav, brief 37).
  When the instance list failed, only the three framework links show (a direct instance route still
  works: the bff checks the id).
- **LG.5 Toolbar.** Between the picker and the box, `--space-4` below the picker: one row (`div.logs-tools`,
  flex, wrapping, `align-items: center`, gap `--space-3`) of the filter field (part B), the Follow switch
  (part C) and Download log (part B). Part A renders the row with nothing in it only if that is simpler;
  each part adds its control. Under the row, `p.logs-status` (`role="status"`, always in the DOM,
  `min-height: 1lh`, `--fs-sm`, `--muted`), then `p.logs-alert` (`role="alert"`, always in the DOM, empty
  until an action fails; its text `--danger` with the `circle-alert` icon).
- **LG.6 Loading.** At arrival and at each picker change, the tail is read (`GET /api/logs/<log>`, the
  15 s limit). While pending: `logs-loading` in the visually hidden `role="status"` of section 6, and after
  300 ms a `.skeleton-box` in the box's place and size. The toolbar's controls are there but Follow and
  Download are `aria-disabled` until the tail answered.
- **LG.7 The box.** On a 200: `div.logs-box`, `role="region"`, `tabindex="0"`, `aria-label` =
  `logs-lines` filled with the log's name (so the region's name says what it holds;
  [2.1.1](https://www.w3.org/TR/WCAG22/#keyboard): with no control inside it, the box must be a Tab stop
  to scroll it by keyboard, as the Chart's Figures box, brief 70 MT.21). Look: the table box's lift
  (`--bg`, `--radius-card`, `--shadow`, transparent 1 px border), padding `--space-3`, `overflow-y:
  auto`, `overflow-x: hidden`, height `max(16rem, 100dvh - 20rem)` (preference; the review measures that
  at 1280 by 800 the page, with one picker row, does not scroll). After the answer the box is scrolled to
  its end (the newest line in view); focus stays on the `h1`.
- **LG.8 A line.** Oldest first. Each line is a `div.log-line`: a grid of two columns, `8ch` and `1fr`,
  gap `--space-3`, font the mono stack at `--fs-sm`, line height 1.45. First a `time` element (`dateTime`
  the line's UTC text, its text the local time as `HH:MM:SS`, 24 h, two digits each:
  `toLocaleTimeString(undefined, {hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle:
  'h23'})`, MDN `Intl.DateTimeFormat`), `--muted`; empty (no `time` element, the cell kept) when the
  line's `time` is `null`. Then a `span` with the text, `white-space: pre-wrap`, `overflow-wrap: anywhere`,
  `min-width: 0`, `--text`. A wrapped line continues under its own text, not under the time.
- **LG.9 Date rows.** Before the first line with a time, and before each line whose local date differs
  from the previous timed line's, a `div.log-day` spanning both columns: the local date in long form
  (`toLocaleDateString(undefined, {dateStyle: 'full'})`), `--fs-xs`, weight 600, `--muted`, `--space-2`
  above it (none above the first). A `null` time never starts a date row.
- **LG.10 Notes inside the box.** First in the box, before any line: `p.logs-note` `logs-truncated` when
  `truncated` is true; `logs-dropped` once lines were dropped by the page's cap (LG.29). `--fs-sm`,
  `--muted`, in the body font. An empty `lines` shows only the Message `logs-empty` in the box (body
  font, `--muted`).
- **LG.11 Errors of the tail.** In place of the toolbar, its status lines and the box (the picker stays):
  404 `log-unknown` the Message `api-log-unknown` alone; 503 `log-unavailable` the Message
  `api-log-unavailable` and a `read-again` button; 502, any other or unknown key, a malformed body, a
  network failure or the time limit: `logs-failed` and `read-again`. Read again reads the tail again
  (back to LG.6). 401 shows the sign-in in place (section 3 of the guide); 403 `session-not-administrator`
  takes the existing "removed from the group" path. A Message after Read again is `role="alert"`; at
  arrival a plain paragraph (`fe/DESIGN.md` 6).
- **LG.12 Instance page link.** On `#/instances/<id>`, after the run actions row (Start, Stop, Restart),
  a link `instance-show-log` with the `scroll-text` icon (`inline-flex`, gap `--space-2`) to
  `#/logs/instance/<id>`, `--space-3` above it. Shown in every state of the instance. Its name is
  "Show log" (the page's `h1` already says which instance).

## 4. Part B: the filter and Download (LG.13 to LG.20)

- **LG.13 Field.** First in the toolbar, growing (`flex: 1 1 16rem`, `min-width: 0`): label
  `logs-filter-label` above the field, the Model profiles filter's look (the `search` icon inside the
  left edge, `pointer-events: none`), `type="search"`, hint `logs-filter-hint` under it in its
  `aria-describedby`. Present only once a tail answered with at least one line (no filter over nothing,
  principle 4).
- **LG.14 Matching.** A line is shown when its text, lowercased, contains the field's value, lowercased
  (`toLowerCase`, both sides; the time is not matched). As typed, every change, no Enter, no delay
  (`useDeferredValue` over a memoized list, `fe/DESIGN.md` 5.3). Date rows show only above a shown line;
  the notes of LG.10 stay. Nothing moves focus. Lines that arrive while a filter is set are matched
  as they come (part C).
- **LG.15 Count and no match.** On each change of the field's value (never on arriving lines: LG.30),
  `p.logs-status` says `logs-filter-count` (the shown lines and the held lines) or, with none shown,
  `logs-no-match`, which also replaces the lines in the box (as `logs-empty`). Field emptied: the
  status empties. (Brief 02 2b.4, [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages).)
- **LG.16 Clear.** While the field holds text, a `.secondary` button `logs-filter-clear` after it on its
  line; pressing it, or Escape in the field, empties it, empties the status and leaves focus in the
  field (brief 02 2b.5). The filter is kept when another log is picked (the same words are usually
  wanted across logs) and dropped when the page is left.
- **LG.17 Download button.** Last in the toolbar, a `.secondary` button with the Lucide `download` icon
  (added to `Icon.tsx`) and `logs-download`. `aria-disabled` while the tail is pending (LG.6) and while a
  download runs.
- **LG.18 Download.** Pressing it fetches `GET /api/logs/<log>/download` (the 15 s limit). Meanwhile
  its text is `logs-download-pending` and it is `aria-disabled` (a second press does nothing). On a 200,
  the body becomes a `Blob` saved through a temporary `a[download]` with an object URL (revoked after
  the click); the file name is the `filename="..."` of `Content-Disposition`, else `<the route's rest,
  / as ->.log`. Then `p.logs-status` says `logs-download-done` with that name. Focus stays on the button.
- **LG.19 Download refused.** 503 `log-unavailable`: `p.logs-alert` says `api-log-unavailable`; 404
  `api-log-unknown`; 502, other, malformed or network: `logs-download-failed`. 401 the sign-in, 403 the
  "removed" path. The button comes back at once; the lines are untouched.
- **LG.20 Filter note.** While the filter field holds text, `p.logs-download-note` with
  `logs-download-filter-note` sits under the toolbar row, before `p.logs-status`, `--fs-sm`, `--muted`,
  and is in the Download button's `aria-describedby`; gone when the field empties.

## 5. Part C: Follow (LG.21 to LG.33)

- **LG.21 Switch.** In the toolbar after the filter: the Switch component (`fe/DESIGN.md` 5.2), its
  visible label `logs-follow` before it and its word (`logs-follow-on` / `logs-follow-off`, `aria-hidden`)
  after it, the three one flex item (never wrapping apart). **Off at each arrival and at each picker
  change.** `aria-disabled` while the tail is pending or failed (it needs the tail's cursor).
- **LG.22 Turning it on** opens `GET /api/logs/<log>/stream` with `fetch` (an `EventSource` cannot set
  `Last-Event-ID` on its first request: HTML standard, server-sent events,
  https://html.spec.whatwg.org/multipage/server-sent-events.html), header `Last-Event-ID` = the last
  cursor held (the tail's `cursor`, then each `lines` event's `id`); no header when that cursor is
  `null`. The 15 s limit applies until the answer's headers arrive, none after. The body is read as a
  stream and parsed as the standard says (events split on a blank line; `event:`, `id:`, `data:`
  fields; a line starting with `:` ignored). On the 200, `p.logs-status` says `logs-follow-started`.
- **LG.23 A `lines` event** appends its lines (shape of LG.8, date rows by LG.9) and makes its `id` the
  cursor held. Matched by the filter as they come.
- **LG.24 Keeping the place.** Before appending, the page notes whether the box is at its end (its
  `scrollHeight - scrollTop - clientHeight` at most 24 px). If it was, it scrolls to the new end after
  appending (instantly, no smooth scroll); if not, the view stays where it is and the new lines are
  counted. Scrolling the box back to the end by any means (mouse, keyboard, the jump button) sets the
  count to 0.
- **LG.25 Jump to newest.** While Follow is on and the count is above 0, a `.secondary` button after
  the box (`--space-2` below it, at its own width, `arrow-down` icon): `logs-jump` and, in a `span`
  after it, `logs-jump-count` with the count. Pressing it scrolls the box to its end, sets the count to
  0 (the button leaves), and moves focus to the box (it would otherwise fall to the `body`). Not
  announced: it appears after the box in reading order and is a control, not a message.
- **LG.26 Gap.** A `gap` event appends a `div.log-gap` spanning both columns before the lines that
  follow: the `triangle-alert` icon and `logs-gap`, `--fs-sm`, body font, a dashed 1 px `--control` rule
  above and below. Not announced (content: choice 8).
- **LG.27 Bad cursor.** A 400 `log-bad-cursor` (the journal no longer holds the cursor, after a rotation
  or a vacuum) reads the tail again (LG.6, the lines replaced, the box at its end) and opens the stream
  once more with the new cursor, silently. A second 400 in a row: Follow off, `p.logs-alert`
  `logs-follow-failed`.
- **LG.28 Other refusals.** 429 `log-streams-full`: Follow back to Off, `p.logs-alert`
  `api-log-streams-full`, focus stays on the switch. 503: `api-log-unavailable`, Off. 404:
  `api-log-unknown`, Off. 502, other, malformed, network or the time limit: `logs-follow-failed`, Off.
  401 the sign-in; 403 the "removed" path. The lines held stay.
- **LG.29 Cap.** The page holds at most 2 000 lines per log (preference: a long follow must not slow the
  tab). Past it, the oldest are dropped and the note `logs-dropped` is shown (LG.10). The filter's
  total (`{1}` of LG.15) is the held count.
- **LG.30 Nothing chatters.** No line, gap, count or date row is announced: the box is not a live
  region, `p.logs-status` is written only by the user's acts (Follow on, Follow off by the user:
  `logs-follow-stopped`, a filter change, a download) and by LG.31's loss, once each.
- **LG.31 Lost.** The stream ends or errors without a refusal (the network, the bff restarting, the
  session's idle end): wait 2 s and open it once more with the cursor held. A 401 then shows the sign-in
  (the idle end lands here, as it should). Any other failure, or a second end within 30 s:
  Follow off, `p.logs-alert` `logs-follow-lost`.
- **LG.32 Hidden tab, leaving.** While the tab is hidden the stream is closed (no message, the switch
  stays On); on return it reopens with the cursor held (`fe/DESIGN.md` 6, the pause rule). Leaving the
  page, picking another log, or turning Follow off closes it (the `fetch` aborted), which frees the
  session's stream slot.
- **LG.33 Turning it off** closes the stream and keeps every line and the cursor; turning it on again
  resumes after that cursor (LG.22), so the lines written meanwhile arrive (or a `gap` row says some
  were skipped).

---

## 6. Every state, in one place

| State | Shows | Announced |
|---|---|---|
| Loading | hidden `logs-loading`; skeleton after 300 ms; Follow and Download inactive | `logs-loading`, politely |
| Lines | the box, at its end | no |
| Empty log | `logs-empty` in the box; Follow usable | no |
| Truncated | `logs-truncated` first in the box | no |
| Unknown log | `api-log-unknown` alone | no on arrival |
| Reader down | `api-log-unavailable` + Read again | after Read again, `role="alert"` |
| Failed | `logs-failed` + Read again | as above |
| Signed out / removed | the guide's section 3 paths | as there |
| Filter, matches / none | the lines shown; `logs-no-match` in the box | `logs-filter-count` / `logs-no-match` on typing |
| Downloading / done / refused | `Preparing…` / status / alert | status, politely / alert |
| Following, at the end | new lines, scrolled to | `logs-follow-started` once |
| Following, scrolled up | Jump to newest with its count | no |
| Gap | `logs-gap` row | no |
| Follow refused or lost | Off, alert | alert |

## 7. Keyboard, focus and screen reader

- Tab order: skip link, banner, nav (Logs current), `h1` is not a stop, the picker's links, the filter
  field, Clear (when present), the Follow switch, Download log, the box, Jump to newest (when present),
  then nothing. ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order))
- The box, focused, scrolls with the arrows, Page Up and Down, Home and End, Space (the browser's own,
  no script); its focus ring is the guide's (3 px `--accent`, offset 2 px, here inset by
  `outline-offset: -3px` so the card's edge does not clip it). ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard),
  [2.4.7](https://www.w3.org/TR/WCAG22/#focus-visible))
- No key shortcut (the guide's preference, [2.1.4](https://www.w3.org/TR/WCAG22/#character-key-shortcuts)).
- Space toggles the switch; Escape in the filter clears it.
- Focus never moves by itself, except: arrival on the `h1`; Clear to the field; Jump to newest to the
  box. A refusal leaves focus where it was.
- A screen reader hears, on arrival, "<name> log, heading level 1"; on the box, "Lines of the <name>
  log, region"; the lines as text, time first. Statuses as section 6.
- 2.2.2 Pause, Stop, Hide: the lines update by themselves only after the user turns Follow on, and the
  switch stops them ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide)); scrolling up also stops
  the movement of the view (LG.24).
- Targets: pills 32 px, buttons 40 px, the switch 44 by 24 ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
- Contrast: every colour is an existing token pair (`--text`, `--muted` on `--bg`; `--danger`; the
  current pill's 6.04:1 / 6.93:1). The gap row's dashed rule is `--control` (3.48 / 3.78, decoration
  anyway, the words carry it). No new token. Light and dark come from the tokens; forced colours: the
  box's transparent border shows, the current pill is `Highlight`, the time is `CanvasText`
  like the text. ([1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum),
  [1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast), [1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color))
- Reflow: at 320 px and at 200 % text the picker and toolbar wrap, the lines wrap inside the box, no
  sideways scroll of the page or the box ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
  [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)); text spacing (1.4.12) only grows the box's
  content, which scrolls.

## 8. Layout at 1280 and 320 px

- **1280 by 800**: nav column; `main` up to 880 px. `h1` "qwen-27b log", intro on one line, the picker
  on one row (up to about 6 entries), the toolbar on one row: the filter field growing to the left (its
  label above it, so the row's controls align to the field's bottom: `align-items: flex-end`), Follow and
  its word, Download log at the right end. The status line, then the box to near the window's bottom
  (about 480 px: 25 lines at `--fs-sm` x 1.45). The time column 8ch (about 62 px), then the text.
- **320**: the picker's pills wrap on two or three rows; the toolbar stacks: the filter full width, then
  Follow and Download log on one row (Download wraps under Follow at 200 % text). The box keeps
  `16rem` at least (256 px), the page scrolls to it. The time column still 8ch; a line's text has
  about 190 px and wraps.
- The jump button sits under the box, left aligned. Nothing is sticky.

## 9. Out of scope

- A line count control and "Show older lines" (the route has a fixed 500: question 4).
- A level column or colouring errors (question 3).
- Regular expressions in the filter, highlighting the match.
- The gateway's log linked from Settings > Gateway, and the manager's from anywhere but the picker
  (advice, section 11).
- Windows' `restarted` event (LV6 is not built; when it is, a `restarted` row like the gap row).
- Hub mode's per-node logs (step 14).

## 10. Questions for the user (the coordinator takes the recommended option overnight)

1. **Where is "Logs" in the nav?** (a) **Recommended:** one entry "Logs" in the last list, before About:
   reachable from every page, one click. (b) Under each host in the Nodes group, beside its instances:
   right for hub mode, but it mixes a tool with the node's instances. (c) In the Settings group: logs are
   not settings.
2. **Follow at arrival?** (a) **Recommended: Off**, the user turns it on: nothing moves unasked, and
   each followed log costs one of the session's 2 streams. (b) On, as Usage's Live updates (brief 70):
   one click less when watching a model load.
3. **Mark warnings and errors?** (a) **Recommended: not now**; later, the bff passes the journal's
   `PRIORITY` as a `level` field, and the page marks `warning` and `error` lines with an icon and a word
   (never colour alone). (b) The page guesses from llama.cpp's ` W ` / ` E ` letter: fragile, engine
   lines only.
4. **More than 500 lines on the screen?** (a) **Recommended: not now**; Download has 10 000. (b) A
   `?lines=` on the bff's tail (1 to 10 000) and a "Show more" button.

## 11. Advice for a next slice (ranked by what it saves the user)

1. **Fix the quiet-log Follow first** (section 0, last point): without it Follow fails on the manager's
   and the web service's logs nearly every time.
2. **`run-ended-failed` links to the log**: "Its log on the server says why" becomes "Show the log
   to see why." with the link, on the tile and the instance page (a Failed instance is the main reason to
   open a log: one click instead of two).
3. **Settings > Gateway links to the gateway's log** (requests, refusals), after its state line.
4. **Level marks** (question 3 a) once the bff passes `PRIORITY`.
