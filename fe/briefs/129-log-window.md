# Brief 129: the log in a window of its own (step 45)

Criteria are **LW129.n**; test names cite them so. Read with brief 71 (`LG.n`): section 6 says which of its
criteria stay, change or go. The user's words (2026-12-23, translated): no Logs menu; the link on the
instance opens a new window that looks like today's log frame, no header, no menu, and fits the browser
window; Follow is on by default and scrolls while the window is open, in the background too. His decisions of
the same day: the gateway's log opens from Settings > Gateway, the manager's and the web service's from
Settings > System; the window keeps one thin bar: name, filter, Follow, Download.

**Two client slices**: W1 (section 3: links, window, layout, what goes away; LW129.1 to .16) and W2 (section 4:
Follow, coming back, sign-in; LW129.17 to .32). W2 needs W1. They are deployed together: W1 alone starts Follow
Off as today. The server's slice (section 5) is deployed before W2 or with it.

## 1. What exists

- `#/logs/<log>` is a page of the app (`LogScreen.tsx`, `logStream.ts`, `route.ts`), inside the banner and the nav.
- Follow is Off at arrival, closes its stream while the tab is hidden (LG.32), and stops for good at the
  second loss within 30 s or the first failed reopen (LG.31).
- The stream is *peeked*, then `alive` at each batch and each 15 s heartbeat: it never moves the session's
  30 min idle deadline (`crates/bff/src/session.rs` `IDLE`), so today a window nobody touches ends with the session.
  The end of the session closes the stream; the reopen answers 401. Sessions live in the bff's memory: a
  restart of the bff ends them too.
- Bounds: 2 streams a session, 8 a bff (`logs.rs` `SESSION_STREAMS`, `BFF_STREAMS`); all windows of one browser
  share one session, by its cookie.
- A click on the Show log link today makes a page with unsaved edits ask to leave. The window ends that.

## 2. Choices and why

1. **A real link, made a window by a script.** `window.open` with the `popup` feature, called in the click
   (popup blockers want a user's act: MDN `Window.open`). Without the script, blocked, or with a middle or
   modified click, the browser follows the link itself, so the log always opens, at worst in a tab.
2. **One window per log**, by the window's name. The same address with a fragment is a fragment navigation,
   not a reload (HTML standard, "navigate"), so a second click keeps the window's lines, filter and place.
   Names are looked up among the windows opened from the same tab's family (HTML standard, browsing context group):
   the link in an unrelated tab opens a second window. Accepted.
3. **Same address, no shell.** `#/logs/...` shows the log without banner and nav wherever it is opened: an old
   bookmark works and there is one log view, not two. The bare `#/logs` has no picker to show: it goes to the
   Overview, where the instances are.
4. **Follow never gives up while it is On.** One rule for every failure that can pass by itself: keep the lines, say it
   in one line, try again, continue from the cursor. A window left open all day cannot ask for a click at
   each restart of the service. It also covers the refused window: when another one closes, it starts by itself.
5. **The stream stays open while hidden** (LG.32 reversed: that is the request). Browsers stop
   `requestAnimationFrame` in hidden tabs and slow timers, down to one check a minute (MDN Page Visibility API;
   https://developer.chrome.com/blog/timer-throttling-in-chrome-88). So a batch is appended and scrolled when
   the network brings it, in the same commit, with no frame callback, timer or smooth scroll between.
   Chrome can also freeze a hidden CPU-heavy page in Energy Saver
   (https://developer.chrome.com/blog/freezing-on-energy-saver); nothing in the page prevents it, and the cursor
   brings the lines when it wakes.
6. **The lines stay at the session's end.** Only the stream needs the session: the window shows a Sign in button over the
   lines it holds, not the sign-in page in their place. A removed administrator (403) loses the lines, as today.
7. **Edge to edge.** The bar and the lines, no card, shadow or margin: the window is the frame (preference). The
   lines look as they do now (font, time column, date rows, colours).
8. **Scrolling up turns Follow off** (user, 2026-12-23, after the first review: "se scrolli si disabilita il tail"; a click on
   Follow goes to the end at once). The switch then says what the view does. Two kinds of Off, one look: **off by scrolling**
   (the stream runs on underneath, so nothing is lost and the end turns it On again) and **off by the switch** (the stream is
   closed; only the switch turns it On). To close the stream from an off by scrolling: On, then Off, or close the window.

## 3. W1: the links, the window, the layout

- **LW129.1 The link.** One component for every link to a log: `a` with `href="#/logs/<log>"`,
  `target="private-ai-log-<log, / as ->"` and **no** `rel` (`noopener` would open a new window each time);
  the `scroll-text` icon, the words, then the `external-link` icon (Lucide, added to `Icon.tsx`) and a visually
  hidden `logs-opens-window` (technique G201, https://www.w3.org/WAI/WCAG22/Techniques/general/G201). The name is
  "Show log (opens in a new window)".
- **LW129.2 The click.** A plain primary click (Enter included; no Ctrl, Shift, Alt or Meta) calls
  `window.open(href, target, 'popup,width=960,height=640')`. A handle back: `preventDefault()`, then
  `handle.focus()`. `null` (blocked): no `preventDefault`, so the link opens by its `target`. Any other click is
  the browser's. A phone gives a tab or a window as it does for any popup: nothing special is written for it.
- **LW129.3 Again.** A second click on the same link uses the same target name, so it reuses that window and asks
  for its focus. Two different logs have different names.
- **LW129.4 Unsaved edits.** On a page with unsaved edits the link opens the window, no Discard dialog asks, and the
  edits and the page's address stay.
- **LW129.5 Instance page.** The link stays in its place with `instance-show-log`.
- **LW129.6 Settings > Gateway.** The link `instance-show-log` in the row of the Switch and the state, last, wrapping
  under them when narrow. It is absent when the gateway is not installed and while the page loads; when the page's
  read failed it stands under the failure, on a line of its own.
- **LW129.7 Settings > System.** After the models folder section, a section with `h2` `settings-logs-title`, `p.intro`
  `logs-intro`, and a `ul` without bullets with two links: `settings-logs-manager`, `settings-logs-web`. It
  does not wait for the page's read and stays when that read fails: a manager in trouble is when its log is
  wanted. On Windows, where these logs do not exist yet, the window says so (`api-log-unknown`), as today.
- **LW129.8 The window.** On `#/logs/<log>` with a session, the document holds one `main` with the log and nothing
  else: no skip link, banner, Menu button, nav, session bar or footer. It reads `/api/session`, `/api/instances`
  (an instance's log only, for its name) and the log's routes, and sends no other request.
- **LW129.9 Names.** `h1` is `logs-title` (LG.3's names); `document.title` is the `h1` then ` | Private AI Framework`,
  so a taskbar shows the log first. The `h1` takes the focus on arrival.
- **LW129.10 The bare address.** `#/logs` is rewritten in place to `#/` (no history entry) and the Overview shows.
  `#/logs/<not a log>` shows, with no log request, the `h1` `logs-window-unknown`, the Message `api-log-unknown` and
  the link `not-found-home`. A 404 `log-unknown` of the tail shows the same Message and link under the log's `h1`.
- **LW129.11 Bar.** `div.logs-bar`, the first thing in `main`, in this DOM and Tab order: the `h1` (`--fs-md` or the body
  size, weight 600); the filter (label `logs-filter-label` and field on one line, `flex: 1 1 12rem`,
  at most 24rem); the count; the Follow switch with its label and word; the Download button, icon and
  `logs-download`. One wrapping flex row, centred, gap `--space-2` `--space-3`, padding `--space-2` `--space-3`,
  a 1 px `--control` rule under it. From 45em with a short name it is one row, at most 3.5rem high; Follow and Download
  are at its right end.
- **LW129.12 Long name.** From 45em the `h1` is one line, at most 40 % of the bar, cut with an ellipsis, its
  `title` whole. Below 45em it takes a row of its own and wraps whole (`overflow-wrap: anywhere`), never cut.
- **LW129.13 Filter.** As LG.14 (case ignored, as typed) and Escape clears. No hint line. While the field holds text: a
  32 px icon button `x` at the end of the field, name `logs-filter-clear`, which empties it and leaves the focus there; after
  the field `span.logs-count` (`aria-hidden`), `logs-count` filled with lines shown and lines held, kept true
  as lines arrive. The hidden status of LW129.15 says `logs-filter-count` or `logs-no-match` on typing only. The
  text lives as long as the window's page.
- **LW129.14 Download.** As LG.18 and LG.19, with the short name `logs-download`. While the filter holds text, the
  button has the guide's tip (`.hint-tip`, on hover and focus, opening below) and an `aria-describedby`, both
  `logs-download-filter-note`; no note line.
- **LW129.15 Messages.** Under the bar, always in the DOM: a visually hidden `p` `role="status"` for the results of
  the user's acts (filter, Follow, download done) and for coming back; `div.logs-strip` holding a `role="status"`
  text for the connection's state and its Sign in button; `p.logs-alert` `role="alert"` for a refused download, emptied by
  the next press of Download. An empty one takes no height; a full one is a row (`--fs-sm`, padding as the bar) and the
  box gives up that height, staying at its end if it was there.
- **LW129.16 The box.** Fills the rest: `main` is a column `height: 100dvh`; `.logs-box` `flex: 1 1 auto`,
  `min-height: 10rem`, no margin, radius, border or shadow, padding `--space-3`, the focus ring inset. In a window too
  short for bar plus 10rem the page scrolls down; at no size does the page or the box scroll sideways. Checked at 1280 x 800,
  480 x 300 and 320 x 640, with text at 100 % and 200 % ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
  [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)): with 1280 x 800 at 100 % the box is at least 700 px high.
  Jump to newest (LG.25) stays under the box, takes its height from it, `--space-2` around. The loading skeleton and a refused tail
  (LG.11, with Read again) take the box's place; the bar then has the `h1` alone when refused, and the
  `h1` with Follow and Download inactive while loading.

## 4. W2: Follow

- **LW129.17 On at arrival.** The switch is On from the first paint. Once the tail answers, the stream opens with its
  cursor, no act needed; an empty log too. Nothing is announced at arrival. The switch is the way to stop it
  ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide)): Off and On again are LG.22 and LG.33, with their
  statuses. A window opened again starts On (the choice is not stored).
- **LW129.18 Scrolling up turns it off; the end, or the switch, turns it on** (user, 2026-12-23).
  - **a. Off.** While Follow is On the page itself holds the box at its end. A `scroll` event that finds the box more than 1 px
    from its end (1 px: fractional positions), with `scrollHeight` and `clientHeight` as last noted, is the reader's, by any means
    (wheel, touch, scroll bar, keys, find in page): the switch shows Off at once, however small the step, and the view stays.
    Before lines are appended the same test is made on the box, for a scroll whose event has not come yet.
  - **b. Not the reader's.** When either size differs from the one last noted (window resized, font loaded, text size, filter typed or
    cleared, lines added or dropped, a strip shown), the event changes nothing: the new sizes are noted, and the box goes back to
    its end if Follow is On. A state that did not change makes no render and no scroll: the page never moves the box in answer to
    the reader's own scroll, but for c.
  - **c. On again by the end.** Off by scrolling, a scroll of the reader's **towards** the end that stops within 24 px of it
    turns Follow On and puts the box at its end. That is all the 24 px are for: about one line, so the end of a running log can be
    caught by hand. A scroll away from the end never turns it On, inside the 24 px too.
  - **d. On by the switch.** Turning the switch On takes the box to its end at once, in the same commit, not when the stream
    answers, however it had gone Off. Off by scrolling: the stream that is already open goes on, no new request, the count goes to 0.
    Off by the switch, then scrolled up: to the end, then the stream opens with the cursor held (LG.33) and the missed lines arrive
    at the end. In both the filter stays and the focus stays on the switch.
  - **e. Jump to newest** (LG.25) shows while Follow is off by scrolling and the count is above 0. It turns Follow On as d does, but
    the focus goes to the box, as the button leaves.
  - **f. Off by the switch** is LG.33: scrolling, to the end too, changes nothing.
  - **g. Heard** ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)): the hidden status is written when the switch changes,
    never per scroll: `logs-follow-paused` at a, `logs-follow-started` at c, d and e (in d from Off by the switch, when the stream
    opens, as LG.22). The switch's word and checked state change with it.
- **LW129.19 Hidden.** `visibilitychange` to hidden closes nothing. With `document.visibilityState` `hidden`,
  `requestAnimationFrame` never calling back and no timer advanced, a `lines` event is appended and, with
  Follow On, the box is at its new end. No smooth scroll, frame callback or timer on that path.
- **LW129.20 Lines kept.** 2 000 while Follow is On (LG.29). While it is off by scrolling nothing is dropped until
  10 000 lines are held, then the oldest go; On again, the excess over 2 000 goes. A skipped-lines row is not counted. The
  `logs-dropped` note as LG.10.
- **LW129.21 Lost, first time.** The stream ends, or no byte comes for 45 s (three heartbeats; a sleeping laptop leaves a
  dead connection that never ends): the switch stays as it is, On or off by scrolling, here and in LW129.22 to .25 and .28; the lines stay, the stream is asked again after 2 s with
  the last cursor. When that one opens, nothing is shown or announced.
- **LW129.22 Trying again.** While a try fails (network, time limit, 5xx, an unknown answer), the next comes after 4, 8, 16
  and then every 30 s, without end; the wait is back to 2 s once a stream stayed open 30 s. An `online`
  event, or the window becoming visible, tries at once. A slowed background timer only makes a try later.
- **LW129.23 What it says.** From the first failed try the strip shows `logs-reconnecting`, its time (local `HH:MM`) the moment
  the stream ended, not changed by later tries, so it is announced once. For a 503 `log-unavailable` it shows
  `api-log-unavailable` instead.
- **LW129.24 Back.** When the stream opens the strip empties, the hidden status says `logs-reconnected`, and the lines written
  meanwhile follow by the cursor, or a skipped row says some are missing (LG.26). An open that ends no shown message says
  nothing. The focus does not move.
- **LW129.25 Too many.** 429 `log-streams-full`: the strip shows `api-log-streams-full`, and
  it is asked again every 30 s, or at once when the window becomes visible; the tail read at arrival is there to read, search and
  download meanwhile.
- **LW129.26 Final answers.** 404 `log-unknown` (the instance was removed): Follow goes Off, `p.logs-alert` says
  `api-log-unknown`, the lines stay. 400 `log-bad-cursor` is LG.27 (the newest 500 lines replace the held ones, the box goes to
  its end and Follow is On, the reader's lines being gone); a second
  in a row counts as a failed try. A 403 `session-not-administrator` shows the sign-in page with its removed text, the lines gone.
- **LW129.27 No session at arrival.** The existing sign-in page shows, whole, in the window; after it the same
  address shows the log. A 401 to the tail does the same (no lines are held yet).
- **LW129.28 The session ends.** A 401 to the stream or to Download, once lines are held: the lines, filter, place and
  switch stay, trying again stops, and the strip shows `logs-session-ended` and a `.secondary` button `session-sign-in`, which
  opens the existing sign-in dialog. The focus does not move by itself.
- **LW129.29 Going on.** After the dialog's sign-in, as the same user or another administrator (the masked log is the same
  for both), the strip empties, the stream opens with the cursor held unless Follow is off by the switch, the
  place is kept if it is off by scrolling, and the focus goes to the box. Cancel leaves
  all as it was, focus on the button. While the strip asks for the sign-in, the window getting the focus or
  becoming visible tries the stream once unless Follow is off by the switch (the user may have signed in in another window): a 401 changes nothing.
- **LW129.30 Closing** the window or turning Follow Off by the switch closes the stream, which frees its place; scrolling up does not.
- **LW129.31 The session lives.** When a chunk of the stream arrives, the heartbeat comment included, and 5 minutes or more passed since
  this window's last `GET /api/logs/<log>` was sent, it sends one more and drops the lines: that read moves the session's
  deadline. No timer. One at a time; a failure or a 401 is ignored (the next chunk after 5 minutes tries again, the stream ends by
  itself); a 403 `session-not-administrator` is LW129.26's. Off by scrolling the chunks still come, so the session lives. No chunk, no read: Follow off by the switch, a refused or a lost stream.
- **LW129.32 A new run's file** (Windows): the event `restarted` is shown as `gap` is.

## 5. The server (architect, 2026-12-23: `ARCHITECTURE.md`, LV, "Log windows")

- **Streams a session: 4, a bff: 12** (from 2 and 8). A browser keeps 6 connections per address over HTTP/1.1; 4 leave 2. 12 and not
  16: the observer's 16 connections also serve the tails, the downloads and the node page's metrics.
- **A followed window keeps the session** (LW129.31); the stream route itself still moves nothing.
- **A stop of the bff ends the streams at once**; after a restart the sessions are gone, so the window comes back through LW129.28.

## 6. What goes, what stays of brief 71

- **Goes**: LG.2 (nav entry), LG.4 (picker), the rewrite of LG.1, LG.5's toolbar, LG.13's hint, LG.16's keeping
  of the filter across logs, LG.20's note line, LG.31, LG.32, LG.28's turning Off (now LW129.25 to .28); the app's
  `logsFilter` state and `gatewayInstalled` for the picker; the `.logs-picker`, `.logs-pick`, `.logs-tools`,
  `.logs-download-note` and `100dvh - 25rem` rules. The `scroll-text` icon stays (the links).
- **Stays**: LG.3, LG.6 to LG.12 (the box's size and look are LW129.16's), LG.14, LG.15, LG.18, LG.19, LG.22
  to LG.27 (LG.22, LG.24 and LG.25 with LW129.18, which replaces LG.24's "at its end"), LG.29 (with LW129.20), LG.30, LG.33.
- **Tests**: `LogPicker71a` goes; the nav's order loses Logs in every test that lists it (grep `nav-logs`: `App`,
  `HearthNav`, `NodeNav`, `ProfilesNav`, `NodesMenu1`, `NodesMenu2`, `SettingsGatewayMenu62`, `HearthIcons` and the
  others found); `LogScreen71a/b/c`, `LogFollow71c`, `LogPolish71`, `LogReview71`, `LogUx71` are amended by the lists above. The
  Tab paths of the instance page and of the two Settings pages gain or rename the link. `HearthTokens` H1a.12 freezes
  sizes: this brief adds `min-height: 10rem` and the 32 px clear button, and removes the picker's 32 px pill.

## 7. Strings (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `logs-opens-window` (new) | `(opens in a new window)` |
| `settings-logs-title` (new) | `Logs` |
| `settings-logs-manager` (new) | `Show manager log` |
| `settings-logs-web` (new) | `Show web service log` |
| `logs-window-unknown` (new) | `Log` |
| `logs-count` (new) | `{0} of {1}` |
| `logs-reconnecting` (new) | `No new lines since {0}: the connection was lost. It is tried again by itself.` |
| `logs-reconnected` (new) | `The connection is back.` |
| `logs-session-ended` (new) | `Your session has ended. Sign in to go on from here; the lines are kept.` |
| `logs-follow-paused` (new) | `Follow is off because you scrolled up. Go to the end of the log to turn it on again.` |
| `api-log-streams-full` (changed) | `Too many logs are being followed at once. Close another log window: this one then starts by itself.` |
| `logs-intro` (changed) | `What each service writes on this node. Passwords, keys and prompts are never shown.` |
| `logs-empty` (changed) | `This log has no lines yet. With Follow on, new ones appear here as they are written.` |
| `logs-download` (changed) | `Download` |
| `logs-download-filter-note` (changed) | `Saves the whole log, up to 10 000 lines or 5 MiB, not only the lines shown.` |
| `logs-dropped` (changed) | `Older lines are no longer shown here. The downloaded log goes further back.` |
| `logs-gap` (changed) | `Some lines were skipped here. The downloaded log has them, unless it starts later.` |

Removed: `nav-logs`, `logs-picker`, `logs-filter-hint` with W1; `logs-follow-lost`, `logs-follow-failed` with W2. The changed `logs-empty` and
`api-log-streams-full` come with W2 too. The others stay as they are.

## 8. Accessibility and the UX check

- Tab order: filter, clear, Follow, Download, Sign in (when shown), the box, Jump to newest
  ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). The box scrolls by keyboard ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard)).
  Every target is at least 24 px ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
- Heard: the `h1` on arrival; the strip politely, once per change
  ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)); never a line. The strip carries the `triangle-alert` icon and
  words, not a colour alone ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)). No new token.

States of `fe/ux/check.js` (all at `#/logs/instance/default` unless said):

| State | Set, steps | Expects |
|---|---|---|
| `logs-lines` (amended) | `list=many&logs=lines&logstream=held` | bar, box, the 64-character name; no `.banner`, no `.nav`; box bottom at the window's bottom |
| `logs-truncated`, `logs-empty`, `logs-404`, `logs-unavailable`, `logs-failed`, `logs-loading`, `logs-unknown-route` | as today | as today, in the window |
| `logs-filter` (new) | `logstream=held`, fill the filter | `.logs-count`, the clear button |
| `logs-follow` (amended) | `logstream=lines`, no click | switch checked, three more lines, at the end |
| `logs-follow-hidden` (new) | `logstream=late`, a script making `visibilityState` `hidden` and `requestAnimationFrame` a no-op | the late lines are there, at the end |
| `logs-follow-jump` (amended) | no click; `document.fonts.ready` and two frames, then `scrollTop = 0` | switch Off, Jump with its count |
| `logs-follow-small` (new) | `logs=many&logstream=held`; after the same wait, `scrollTop -= 10` | switch Off, the box still 10 px from its end 200 ms later |
| `logs-follow-switch` (new) | as `logs-follow-jump`, then a click on `#logs-follow` | switch On, at the end, no Jump |
| `logs-follow-gap` | without the click on the switch | as today |
| `logs-follow-lost` (amended) | `logstream=lost`, then a stub mode that refuses the next (`lost503`) | the strip, the switch still On |
| `logs-follow-full` (amended) | `logstream=429` | the strip, the switch still On |
| `logs-session-ended` (new) | `logstream=401` (new stub mode) | the strip, Sign in, the lines |
| `logs-follow-end-rewrap`, `-filter`, `-resize` | `logstream=held`; resize sets the viewport, not the box | at the end, the switch still On |
| `settings-system-logs`, `settings-gateway-log`, `instance-show-log` | their pages | the links and their hidden words |

The designer's review also opens the real window in the three browsers (a click, a second click, two logs, a blocked popup)
and scrolls the box for real in each (10 px wheel steps, one wheel notch, ArrowUp, back to the end while lines arrive, a full 2 000-line log
with Follow On, which must stay On), and looks at 480 x 300, which the matrix has not.

## 9. Out of scope, and the user's question

- Out: more history than 500 lines, colours by level, a remembered window size or Follow choice, a list of all logs, log links
  inside the failure texts. A Sign out in another window ends the stream but leaves the masked lines on screen until the
  window is closed, as a form keeps its edits today.
- **Decided (user, 2026-12-23): (c)**, "if a log is open in tail, the session should not expire". The question was: a window nobody touches stops after
  30 minutes, when the session ends for inactivity, and asks for the sign-in; keep it so?
  (a) Recommended: an open stream may go on up to 12 h after the last use while every other route still ends at
  30 min; sign-out and a lost membership stop it at once. That is what "while the window is open" asks, without
  keeping administrator rights open; it is a server change for the architect. (b) Keep 30 min: nothing to build. (c) A followed window
  renews the session: simplest, but a forgotten window keeps the whole administration signed in; not advised.
- Unverified: whether each browser really brings the reused window forward (`focus()` is a request), and how phones treat a popup.
