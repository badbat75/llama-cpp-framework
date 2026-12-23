# Brief 134: the gateway's live traffic in a window of its own (step 49, slices LT5 with LT7, and LT6b)

Criteria are **LT134.n**; test names cite them so. Two page slices, in order:
- **LT5 + LT7, one slice** (sections 1 to 6; **LT134.1 to .20**): the window and the link (LT5), and the window keeping the session (LT7: LT134.17.a to .f, with its share of .6, .15, .16). They are built, tested and deployed together: the window is never out without LT7.
- **LT6b** (section 7; **LT134.21 to .27**): the engine's own token counts in a row, after it and after LT6a (the gateway's frame and the bff).

The design of both: `ARCHITECTURE.md`, "The live traffic of each path (LT)", (2c) the counts and (3b) the session.
Read with brief 132 (the tree, the stream, the waves), 129 (the log's window) and 130 (the metric's window): what this brief does not name stays as they say.
The first slice starts once LT4c is committed.

**The user's words (2026-12-23)**: the live traffic "va aperto in una finestra separata, tieni solo un link come hai fatto per i log" (it opens in a separate window;
keep only a link, as done for the logs). And for LT6: "tieni solo le metriche esposte direttamente dal motore, se non le espone e ricavarle è troppo lavoro, lascia
perdere" (only the figures the engine itself exposes; if it does not, and working them out is too much, leave them).

## 1. Decisions

| Point | Decision, and why |
| --- | --- |
| **The link** | "Show live traffic" in the row of the Switch, right before "Show log": the two windows of the gateway side by side, one click from the page. There whatever the gateway's state, as the log's: a link that comes and goes is harder to find, and the window says what is wrong |
| **What stays in Settings > Gateway** | Nothing of the tree, no short list of paths, no "who answers". The page keeps the Switch, the state, the Client base URL, Address and limits, the keys. Off, starting and an older gateway are told by the window |
| **The page's requests** | Settings > Gateway no longer reads `/api/gateway/routes` and opens no stream: both run only in the window |
| **Address** | `#/traffic`, one window, named `private-ai-traffic`: a second click brings the same one forward, with its tree and switches as they were |
| **Size** | 960 by 860, not the log's 640 high: this node's tree is about 1,300 px. It is a request; a smaller screen gives less |
| **The bar stays, the tree scrolls** | As the log's: with 60 rows the switches would otherwise leave the screen. The tree is at most 80rem wide, centred, and the bar is full width: on a wide screen a row's number must stay near its name (preference) |
| **Notes** | The legend stays above the tree. The two sentences (what the speeds are, how On request works) go under it: read once, they should not push the tree down (preference) |
| **Links to an instance** | In a new tab: inside the window they would put the whole app in it, in the tree's place |
| **Hidden** | The poll and the stream close, and start again at once when the window is seen: the first frame is the whole truth. With Live updates On one thing goes on, the read that keeps the session |
| **The session** | Open with Live updates On, which is how it opens, the window **keeps the session**, hidden too, whatever the gateway does (user, 2026-12-23: "si aggiorna la sessione"), by a read every 5 minutes. Live updates Off, or the window closed, does not. There is no absolute limit: a forgotten window keeps the administration signed in without end (user's choice). When the session does end (a sign-out, a restart of the web service), the tree stays as last read, without a number, with a Sign in button |

## 2. LT5: the link and the page it leaves

- **LT134.1 The link.** `WindowLink` with `href="#/traffic"`, target `private-ai-traffic`, icon `waypoints` (the gateway's in the menu), words `gateway-show-traffic`, class `instance-show-log`.
  Name: "Show live traffic (opens in a new window)". `WindowLink` gains an optional height, 640 without it; here the features are `popup,width=960,height=860`. Clicks, a blocked popup and focus: LW129.2, .3.
- **LT134.2 Where.** In `div.gateway-switch`: Switch and word, state, this link, the log's link. The same in every state of the unit. Not installed, or loading: absent. The page's read failed: under the failure, a `p`
  with this link, then the log's `p`.
- **LT134.3 Unsaved edits.** With Address and limits changed, a click opens the window, no Discard dialog asks, the edits stay.
- **LT134.4 What leaves.** `section#gateway-routes` is gone in every state: no `h2`, message or switches of it. The page sends no `GET /api/gateway/routes`, no `GET /api/gateway/traffic`, and no `GET /api/instances` of its own, in any state, over 10 s.
  After the Value list comes Address and limits. The page's own poll (`GET /api/gateway/enabled`), its Switch and its stale line do not change.
- **LT134.5 Tab**: the Switch, Show live traffic, Show log, Copy, then Address and limits.

## 3. LT5: the window

- **LT134.6 No shell.** `#/traffic` with a session is a window as `#/logs/...` is (LW129.8, `ownWindow` in `App.tsx`): one `main`, no skip link, banner, Menu button, nav, session bar or footer; the shell's own reads are not made.
  It sends only: `/api/session`; `/api/gateway/routes`; `/api/gateway/traffic`; `/api/gateway/enabled` in LT134.11's case; `/api/instances` when a row needs its names (as today); `/api/logs/gateway` at the times of LT134.17. Opened in a tab it is the same.
- **LT134.7 The bar.** `div.logs-bar.traffic-bar`, first in `main`: the `h1` (`gateway-routes-title`, document title "Gateway live traffic | Private AI Framework", focused on arrival as the log's), then
  `div.gateway-routes-live` as it is: Updated at, Live updates, Animation, at the right end (`margin: 0 0 0 auto`). From 45em one row, at most 3.5rem high; below, the `h1` on its own row and the rest wrapping. Labels wrap as LT132.27 says.
  The two switches are there from the first paint, in every state but not installed. Neither is stored.
- **LT134.8 The strip.** `div.logs-strip` under the bar, holding one `span#gateway-traffic-note` with `role="status"`, always there, no height when empty; with text, the `triangle-alert` icon before it. **One sentence at a time**, the first that applies: the session has ended (LT134.15);
  the stale line's words with its time (GS111.18, same moments); the stream's note (LT132.16, same moments). It takes the place of `StaleLine` and of the old note here. Then `div#gateway-routes-status` (`role="status"`), now visually hidden: the row it speaks of changes in sight.
- **LT134.9 The box.** `div#gateway-routes.traffic-box`, the rest of `main`: `role="region"`, named by the `h1`, `tabindex="0"`, `flex: 1 1 auto`, `min-height: 10rem`, `overflow-y: auto`, padding `--space-3`, focus ring inset. In a window too short the page scrolls down.
  Its content is one column `div.traffic-content`, `max-width: 80rem`, `margin-inline: auto`: legend, board, `p.muted` `gateway-traffic-note-speed`, `p.muted#gateway-routes-on-request-hint` (its conditions as today, GW10.26, LT132.22), or a state's words.
  No sideways scroll of page or box at 1280, 960, 480 and 320 px, at 100 and 200 % text ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)). The box scrolls by keyboard ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard)).
- **LT134.10 The tree** is brief 132's, with four changes. The board loses its shadow, radius, border and top margin: the window is the frame. The paths' headings are `h2`, not `h3`, at the same size ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
  When an answer takes away the focused link, the focus goes to the `h1` (GS111.17, LT132.11). An instance's link and the empty Message's link have `target="_blank" rel="noopener noreferrer"`, the `external-link` icon after the
  words and a visually hidden `gateway-traffic-opens-tab` (technique [G201](https://www.w3.org/WAI/WCAG22/Techniques/general/G201)); a row stays 64 px high at 960 and 1280 px. An answer or a frame never moves the box's scroll place.
- **LT134.11 On, off, starting.** The poll of `/api/gateway/routes` every 5 s is the only one, with no unit's state given from outside. When it answers 503 `gateway-unreachable`, at arrival or later, the window reads `GET /api/gateway/enabled` once, before it shows anything:
  - `installed` false: LT134.13.
  - `activating`: `gateway-routes-starting`. Any other state but `active`: `gateway-routes-off`. A tree on screen gives way to it at once, the stream closes, Updated at goes, and what is remembered to say changes is forgotten (GS111.13a).
  - `active`, or this read failed too: a failed read as today: `api-gateway-unreachable` with no tree yet, else the tree stays and the stale line comes at its time.
  The poll goes on every 5 s in all but the first, so a gateway started from the Settings page fills the window by itself. The next good answer says nothing.
- **LT134.12 Loading**: the bar, then in the box the skeleton and `gateway-routes-loading`, as today. **Empty**: GS111.9's Message. **First read failed** otherwise: `gateway-routes-read-failed`. **Older gateway**: brief 132's. A message is `p#gateway-routes-message`, in the box, with no board, legend or note.
- **LT134.13 Not installed** (LT134.11, or 422 `gateway-not-installed` from the poll or the stream): the bar with the `h1` alone, `gateway-traffic-not-installed` and the link `not-found-home`; no further request.
- **LT134.14 When the numbers are live**: a tree with a model is on screen, Live updates On, the window visible, the session not ended. Hidden, the stream and the poll are closed, and nothing is drawn; seen again, the routes are read and one new stream opens at once, with no false pulse (LT132.13, GS111.15). Closing the window or leaving the address ends both; Live updates Off ends both at once, and every read of LT134.11.
- **LT134.15 The session ends.** A 401 to any read, the renewal of LT134.17 included, once a tree has been shown, and still is: the tree, the scroll place and Updated at stay; numbers, chips and speeds go **at once** and the lines are still (not after 3 s); poll, stream and the renewal's timer stop; the strip says `gateway-traffic-session-ended`, with a `.secondary` button `session-sign-in` beside it that opens the sign-in dialog. The focus does not move.
  Without a tree, or at arrival: the whole sign-in page, and after it this window.
- **LT134.16 Going on.** After the dialog's sign-in the strip empties, the routes are read at once, the stream opens, the renewal's 5 minutes start again, the focus goes to the `h1`. Cancel: all as before, focus on the button. While the strip asks, the window getting the focus or becoming visible reads the routes once (Live updates On): good, all goes on as after a sign-in but the focus does not move; 401, nothing changes.
  A sign-out in another window is a 401 here too. A 403 `session-not-administrator` to any read, the renewal included: the sign-in page with its removed text, the tree gone.
- **LT134.17 The session is kept (LT7).** The renewal is `GET /api/logs/gateway`, its lines dropped unread: nothing of it is shown or said.
  - **a. When.** With Live updates On: at arrival, each time the switch is turned On, and every 5 minutes. One at a time.
  - **b. Hidden too.** The timer runs with the window hidden, when it is the only request sent (test: hidden for 31 minutes, 6 renewals, no routes, no stream).
  - **c. Whatever the gateway does.** The same while it serves nothing, is off, starting or not answering, and while the numbers are lost: what counts is the window and its switch.
  - **d. Not.** Live updates Off, the window closed or the address left, not installed (LT134.13), the session ended (LT134.15): the timer stops and no renewal goes. The idle limit then counts from the last use.
  - **e. Failed** (503, no network, any other answer): nothing is shown, the next turn asks again.
  - **f. Refused.** 401: LT134.15, or the sign-in page with no tree. 403: LT134.16.
- **LT134.18 Motion** as LT132.24 to .29: Animation Off at arrival under reduced motion, still waves, no frame asked for when idle, hidden, Off or after LT134.15 ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide)).
- **LT134.19 Tab**: Live updates, Animation, Sign in (when shown), the box, the links in reading order ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). The strip and the hidden status speak politely, once per change ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)); the box is no live region (LT132.23).

**LT134.20 Strings**

| Key | English |
| --- | --- |
| `gateway-show-traffic` (new) | `Show live traffic` |
| `gateway-routes-title` (changed) | `Gateway live traffic` |
| `gateway-traffic-opens-tab` (new) | `(opens in a new tab)` |
| `gateway-traffic-not-installed` (new) | `The gateway is not installed on this node.` |
| `gateway-traffic-session-ended` (new) | `Your session has ended. Sign in to see the live numbers again.` |
| `settings-session-intro` (changed; Settings > System, brief 133) | `How long a browser stays signed in without being used. A page left open that only updates itself does not count as use; a log window that follows does, and so does the live traffic window with Live updates on. A change counts at once, for everyone signed in: a shorter time signs out only the browsers already unused for longer.` |

Removed: `gateway-routes-intro` (the tree says it). Every other `gateway-routes-*` and `gateway-traffic-*` stays.

## 4. LT5: pins that move

| Pin | Becomes |
| --- | --- |
| 132 "What stays": the section `#gateway-routes`, its `h2` and place; 111 GS111.1 (place, heading order), GS111.2 (state from the page) | LT134.4, .7, .11 |
| LT132.2 (place, the board's lift), .10 (same), LT132.3 and .5 (`h3`) | LT134.9, .10 |
| LT132.11, GS111.17 (focus to the `h2`); LT132.11's Tab, GS111.20 | the `h1`; LT134.19 |
| LT132.13 ("the unit is `active`", `hold` does not touch it), GS111.13 (`hold`, "the unit going to active sends one read") | LT134.11, .14; the two `hold` tests go, with the prop |
| 133's text of `settings-session-intro` (`SettingsSessionTimeout133a.test.tsx`, `test/bff.ts`) | LT134.20 |
| LT132.15 | the session's end takes the numbers at once (LT134.15) |
| LT132.16, GS111.18, GS124.6 (elements and order of stale line and note) | LT134.8: same words and moments, in the strip |
| LT132.22, GW10.26 (place of the speed note and of the hint) | LT134.9 |
| GS111.10, GS111.18, LT132.14 (401 ends on the sign-in page) | LT134.15 when a tree is held |
| 58 GS.2 (the Switch row), GS.11 (Tab), 124 GS124.7b (the page's sections and Tab), 36b and 58's lists of headings, 124 GS124.7a, 131 UL131.7 | the row gains a link, the page loses the section; UL131.7's switch is read in the window |
| 129 LW129.6 | holds: the log's link is still last |

Test files that open `#/settings/gateway` for the tree now open `#/traffic`: `GatewaySynopsis111`, `GatewaySynopsisLive111b`, `GatewaySwitching10c`, `GatewayTree132`, `GatewayTraffic132b`, `GatewayWaves132c`, the tree's part of `GatewayFinish124`, `OverviewPoll131`.
`Reflow` and `HearthTokens` have lists of classes and of min sizes: `traffic-bar`, `traffic-box`, `traffic-content`, the 10rem. Units with no page (`gatewayLines`, `gatewayMotion`, the stream's parsing) do not move.

## 5. LT5: `fe/ux/check.js`

All at `#/traffic`, 1280 and 320 px, light and dark, three browsers, axe, no sideways scroll; each also expects no `.banner` and no `.nav`. The `gateway-tree` probe keeps reading `#gateway-routes`, and gains: the box's bottom at the window's within 1 px, at 1280 px the bar at most 56 px high.
Selectors `#gateway-routes #gateway-routes-live`, `#gateway-routes label.check`, `#gateway-routes .gateway-routes-live`, `-title`, `-status` and the stale line are outside the box now; `h3` becomes `h2`.

| State | Shows |
| --- | --- |
| `traffic`, `-down`, `-multi`, `-on-request`, `-blocked`, `-wait`, `-stop`, `-start`, `-wait-long`, `-empty`, `-flip`, `-stale`, `-unreachable`, `-long`, `-many`, `-unknown` | the `settings-gateway-routes*` states, renamed; `-stale`: the words in `.logs-strip`; `-many`: also the bar in sight after the box is scrolled to its end |
| `traffic-mix`, `-reduced`, `-held`, `-last`, `-lost`, `-full` | the `settings-gateway-traffic-*` states, renamed (`-held` was `-wait`) |
| `traffic-off`, `traffic-starting` (new) | `gwroutes=unreachable` with the unit inactive, activating: the words, both switches, no board |
| `traffic-not-installed` (new) | the `h1` alone, the words, the link |
| `traffic-session-ended` (new) | a tree, then the stub answers 401: the strip, Sign in, the tree, no `.gateway-serving` |
| `settings-gateway-traffic-link` (new, at `#/settings/gateway`) | `.gateway-switch a[href="#/traffic"]` with its hidden words, before the log's; no `#gateway-routes` |

The other `settings-gateway*` states lose their `#gateway-routes` expects. The designer's review opens the real window in the three browsers: a click, a second click with the window behind, a blocked popup, a link of a row, 960 x 860, 480 x 300, maximised, with a real chat and a real embedding.

## 6. LT5: what `fe/DESIGN.md` must say (by the designer, at the review)

- 2.1: a row "Traffic window (no nav entry: opened by Show live traffic of Settings > Gateway)", `#/traffic`, beside the log's and the metric's; the Settings > Gateway row loses "Live traffic" and gains the link.
- 5.2, Traffic tree: it lives in its window; headings `h2`; no card; the notes under it; row links in a new tab. 5.1 and the live line's Switches: "Settings > Gateway" becomes "the traffic window".
- 6, Live state: three windows now, and what each does hidden (the log goes on; the metric and the traffic stop, the traffic but for its renewal) and for the session (a followed log and the traffic with Live updates On keep it; the metric does not).

---

## 7. LT6: the engine's own counts

**What each engine gives** (read in the sources, 2026-12-23): Strata's `/metrics` has, per slot, `prompt_tokens` (the whole prompt), `prompt_read` (how far it is, the reused part included; null once it writes) and `generated`.
llama.cpp's `/slots` has `n_prompt_tokens_cache` and `n_prompt_tokens_processed` (kept from earlier, and read now; the gateway adds them, so "read" means the same on both engines) and `next_token[0].n_decoded`; its `n_prompt_tokens` is what the slot holds so far, **not** the total, so it is not used as one.
The gateway already reads both every 2 s while watched (`crates/gateway/src/speed.rs`): no new request to an engine.

- **LT134.21 The data** is LT6a's (`ARCHITECTURE.md` (2c)): an entry of the frame's `engines` has `promptRead` (the part kept from an earlier request included), `promptTotal` (Strata only) and `written`, each a whole number or `null`. **The page shows what is not `null` and judges nothing else**:
  missing, `null`, a fraction, a negative or another shape is not known, and nothing is shown. An entry can hold a count and no speed.
- **LT134.22 Several requests: not shown, never summed.** The gateway judges "exactly one", for each phase apart and from the engine's own slots, requests sent straight to the engine included; otherwise it sends `null`. The page never derives it from its own `reading` or `answering` numbers (test: `answering` 2 with a `written` shows it; `answering` 1 with `null` shows none).
  The speeds stay, all together, as today. A sum of prompts or answers of different lengths falls when one ends, and says nothing about any of them.
- **LT134.23 What the row says.** On the speed's line, under the same rule of which row shows what (LT132.20: reading for `reading` or `working`, answering for `answering` or `working`). The first that applies:

| The row shows | With a count | Text |
| --- | --- | --- |
| reading only | `promptRead` and `promptTotal` | `gateway-traffic-count-reading-of`, then the speed when there is one |
| reading only | `promptRead` alone | `gateway-traffic-count-reading`, then the speed when there is one |
| answering only | `written` | `gateway-traffic-count-answering`, then the speed when there is one |
| reading and answering | `promptRead` and `promptTotal` | `gateway-traffic-count-reading-of-short` with no reading speed, then the answering speed: one line has room for that, and of a long prompt the way it has come says more than its speed |
| reading and answering | otherwise | the two speeds, as LT5 |
| no count | | as LT5 |

  A count shows from its first reading, before there is a speed, in place of "Last answer" (which is another request's). Reading 0 is shown with a total ("0 of 43,000"), not without; `written` 0 is not shown.
- **LT134.24 No guess.** No percentage, no bar, no time left, no expected length of an answer, no count carried on between two readings. `promptRead` above `promptTotal`: the count alone. The figures go with the frame (LT132.15) and with the request: no "last answer" count.
- **LT134.25 One line.** The number in a `strong`, `tabular-nums`, grouped in the browser's locale, each part (`count`, `speed`) an item that wraps whole. At 960 and 1280 px every row of the table stays 64 px high, up to `163,840 of 163,840` and `1,240 tokens/s`; at 320 px at most one line more. A row is as high idle as with a count, a 27-character label included: the tree never moves when a figure arrives. Nothing is announced (LT132.23).
- **LT134.26 Strings**: a count and a speed on one line are two items, so a speed after a count of the same phase loses its verb.

| Key | English |
| --- | --- |
| `gateway-traffic-count-reading-of` | `Reading {0} of {1} tokens` |
| `gateway-traffic-count-reading-of-short` | `Reading {0} of {1}` (reading and answering together, so the line fits: design review, 2026-12-23) |
| `gateway-traffic-count-reading` | `Reading {0} tokens so far` |
| `gateway-traffic-count-answering` | `Answering, {0} tokens so far` |
| `gateway-traffic-speed-alone` | `{0} tokens/s` |
| `gateway-traffic-note-speed` (changed) | `Tokens and tokens per second are the engine's for that model, all paths together. The tokens are shown while it reads or answers one request at a time; those of a prompt include the part kept from an earlier request, the speed does not. Requests sent straight to an instance's own port are not drawn.` |

- **LT134.27 UX states**, `traffic=` of the stub: `traffic-count-read` (Strata, reading 12,400 of 43,000 at 1,240, and a llama.cpp row with the count alone), `traffic-count-write` (1,204 so far at 41.8), `traffic-count-both` (163,840 of 163,840, and answering at 41.8), `traffic-mix` with two in a phase: no count. The `gateway-tree` probe's 64 px holds in each.
  At the review, on this node: one real chat on each engine, one with a reused prompt, then two at once.

`fe/DESIGN.md`, Traffic tree: the counts, "one request or none", never a sum, a percentage or a guess.

## 8. Out of scope

Requests one by one, prompt or answer text, a client's figures, `prompt_progress` in a client's stream, a filter or fold, a remembered size or switch, Windows (GW8).

Sources: WCAG 2.2, https://www.w3.org/TR/WCAG22/; `window.open`'s features and names as brief 129 cites them; the counters, llama.cpp `tools/server/server-context.cpp` and Strata `terminal/serve/server.py` in this machine's clones, and `crates/gateway/src/speed.rs`.
Measured: the tree, `build/ux-review/132c/p-1280-light-0.png` (1,319 px at 880 px wide). Estimates, to measure at the review: 64 px with the new icon, and with LT134.25's longest case.
Unverified: that Strata's `prompt_read` counts the reused part on a slot too (read in the code, not seen on a run: LT6a's one real reading); that each browser brings the reused window forward, and where it puts a new tab opened from a popup.
