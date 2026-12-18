# Brief 111b: the gateway synopsis, live (user, 2026-12-18; plan step 39, sub-slice GS111b)

Criteria **GS111.12** to **GS111.21**, with GS111.13a and GS111.13b from the GS111a review; test names cite them so. No em-dashes. Read first section 2 (the
data) and section 3 (the layout) of `fe/briefs/111-gateway-synopsis.md`; GS111a is built before this.

User, 2026-12-18: the synopsis must be **near real time**.

## 0. What exists and what this reuses

- The page already polls the unit every 5 s, counted from the previous answer, never with a read in
  flight, paused while the tab is hidden and while the page's own action runs, and reads at once when
  the tab returns (brief 59 GL.1, GL.2; `fe/src/SettingsGateway.tsx` `POLL_MS`).
- The node's Usage (brief 70 MT.12) has the **Live updates** Switch and "Updated at" line for content
  polled beside other content ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide); `fe/DESIGN.md`
  6, Live state).
- The **Stale state line** (`fe/src/StaleState.tsx`, `useStaleState`, `STALE_AFTER_MS` 15 s; brief 63).
- No push channel in the bff: every live page polls. The gateway itself lags the node by its pull (5 s)
  and probe (10 s, two failed probes to call an instance down: `crates/gateway/src/run.rs`, `probe.rs`),
  so a 5 s poll keeps the page within about one probe of the gateway; a faster poll would show nothing
  sooner.

## 1. Decisions

1. Poll `GET /api/gateway/routes` every 5 s, the cadence of every poll here, on its own timer beside the
   unit's (two independent reads: the unit's answers drive the Switch, this one the list).
2. The Live updates Switch and "Updated at" line of the node's Usage, On at each arrival.
3. Updates in place, keyed: nothing redraws that did not change; focus never moves but when its control
   goes away.
4. Only a change of a model's availability is said, once, politely; instance states are shown only.

## 2. Criteria

**GS111.12 The live line.** Right after the section's intro, while the unit shown is `active`: a
`div.gateway-routes-live` (flex, wrap, `align-items: center`, `gap: var(--space-1) var(--space-4)`)
holding the paragraph `node-usage-updated` with `{0}` a `time` element (text the local time with
seconds, `dateTime` the UTC ISO moment of the last good answer, the browser's clock at its arrival),
shown once a first answer landed; and the Switch of `fe/DESIGN.md` 5.2 (`input type="checkbox"
role="switch"`, id `gateway-routes-live`), visible label `node-usage-live`, word `node-usage-live-on` /
`node-usage-live-off` beside it, the three one flex item; **checked at every arrival**. Not shown with
the off or starting Message (GS111.2).

**GS111.13 The poll.** While the unit shown is `active`, the Switch On and `document.visibilityState`
`visible`: one read 5 s after the previous answer or failure, never with a read of this route in
flight. While the page's own action runs (the Switch write's follow-up, the section's save, a key's
write) no read is sent; one at once when it ends. The unit going from any other state to `active` (in
any read of the unit): one read at once. Fixture: answers at 0 s, 5 s, 10 s; an answer that takes
2 s moves the next read to 2 s + 5 s.

**GS111.13a Back to active starts fresh** (GS111a review, reviewer note 1). When the unit shown leaves
`active`, the section forgets its last answer: the list, the baseline of GS111.19 and the Updated time.
When it returns to `active`, the section shows the loading of GS111.3 (the visually hidden status at
once, the Skeleton after 300 ms) until the new read lands, never the list of the earlier run: that list
may name instances that changed while the gateway was off. Fixture: active with list, inactive (off
Message), active again with the read held: no `ul.gateway-routes` and the loading status shown; the
read lands: the new list.

**GS111.13b One id per page** (reviewer note 2). `id="gateway-routes-message"` is given to at most one
element. Each Message the section shows in place of the whole list (off, starting, first-read error,
`paths` empty) keeps the id; a path whose `models` is empty shows the empty Message inside its path's
block with the class `gateway-routes-empty` and **no id** (several empty paths would otherwise repeat
it: a duplicate id breaks any `aria-*` reference to it and every test that selects by it). This changes
the 111a code (`fe/src/GatewayRoutes.tsx` `Empty`). The empty-path Message keeps its link to `#/profiles/instance`. The
UX state `settings-gateway-routes-empty` waits for `.gateway-routes-empty` instead.

**GS111.14 Switch Off and On.** Off: no read is sent from then on (a read in flight lands and is shown);
the Updated line keeps its time; the Stale state line does not appear while Off (the page is not
following). On: one read at once, then the cadence of GS111.13. Its name is its visible label; its role
says on and off ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)).

**GS111.15 The hidden tab.** While hidden, no read (a tick that falls then sends nothing). On return to
`visible`: one read at once when the Switch is On, the unit active and no read is in flight; the
cadence counts from its answer. Fixture: hidden at 3 s, visible at 23 s: no read between, a read at
23 s, the next 5 s after its answer.

**GS111.16 Update in place.** Each good answer replaces what the section shows (list, empty Message,
error Message). Model items are keyed by name and instance lines by id: an item or line whose data did
not change keeps its DOM node (a test holds a reference to the node and finds it connected after the
next answer); a new model takes its sorted place; a removed one goes. No animation, no highlight, no
scroll of the page by script. Content insertion above the viewport relies on the browser's scroll
anchoring ([CSS Scroll Anchoring](https://drafts.csswg.org/css-scroll-anchoring/), `overflow-anchor`
left at its default).

**GS111.17 Focus.** No answer moves the focus, with one exception: when the focused element is an
instance link whose line the answer removes (or whose model item it removes), the focus goes to the
section's `h2`, which carries `tabindex="-1"` for it ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
[3.2.1](https://www.w3.org/TR/WCAG22/#on-focus) in spirit: no change of context the user did not ask
for). The Switch and the Copy button never lose focus to a poll.

**GS111.18 A failed read after a good one.** The section keeps the last list as it was (no Message);
a failed read that ends 15 s or more after the last good answer shows the Stale state line
(`stale-state`, `{0}` the last good answer's time) in a `div.stale-state` placed right after the live
line, set once per stale period; the next good answer empties it silently (`fe/DESIGN.md` 5.2 Stale
state line). 401 and 403 as GS111.10. 503 `gateway-unreachable` while the unit is still `active` is a
failed read like any other; when the unit's own poll sees it leave `active`, the section shows the off
or starting Message of GS111.2 and stops this poll.

**GS111.19 What is said.** A `div#gateway-routes-status` with `role="status"`, always in the section
while the gateway is installed, empty at arrival, right after the stale line
([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). Each good answer is compared with the last good
answer shown; the first answer after arrival, after the unit returns to `active` and after the Switch
turns On is the baseline and says nothing. A model whose `available` went false to true, or a new
model that is available, is "now available"; true to false, or an available model that is gone, is "no
longer available"; a model new and not available, or gone while not available, says nothing. One
change: `gateway-routes-now-available` or `gateway-routes-now-unavailable` with `{0}` the model name.
Two or more in one answer: `gateway-routes-changed` with `{0}` their count. No change: the region keeps
its text, untouched (never re-set on every tick). A sentence equal to the one in the region is said
again by emptying the region and setting the text in the next frame. Instance state, health and the
reasons change visibly only, never announced (`fe/DESIGN.md` 5.2 State badge).

**GS111.20 Tab order with the live line.** Copy (client base URL), the Live updates Switch, the
instance links in order, then Address and limits. The Stale line and the status region take no focus.

**GS111.21 Timing the user sees** (for the review, not a unit test): on this node, stopping Swift's
Strata instance turns its line to Stopped and the model to Not available within about 10 s of the
stop (the manager's answer at the next 5 s pull, then this page's 5 s poll); an instance that hangs
while running turns Not available after two failed probes (about 20 s) plus up to 5 s; a renamed
configuration shows "Does not offer this name yet" until its restart lists it.

## 3. Strings (new; the rest are in brief 111 section 4)

| Key | English |
| --- | --- |
| `gateway-routes-now-available` | `{0} is now available through the gateway.` |
| `gateway-routes-now-unavailable` | `{0} is no longer available through the gateway.` |
| `gateway-routes-changed` | `{0} models changed availability: the list shows which.` |

## 4. Screen reader

- At arrival nothing is announced by the section; the loading status of GS111.3 is the only one.
- The Switch reads "Live updates, switch, on". Turning it off says nothing more (the role's state is
  the feedback).
- A poll that changes nothing says nothing; the stale line once per stale period; an availability
  change once (GS111.19).

## 5. UX check states (`fe/ux/check.js`, `fe/ux/stub.py`)

- `gwroutes=flip`: the first read answers `two`, every later one `down`. State
  `settings-gateway-routes-flip` (`settings=gwactive&gwroutes=flip`): waits for
  `#gateway-routes-status` to hold `gateway-routes-now-unavailable` filled with
  `Swift-Qwen4-35B-A3B-Q8_K_XL` and the model's word `gateway-routes-unavailable`; the Switch
  `#gateway-routes-live` checked.
- `stale=on` also covers `/api/gateway/routes` (add it to `STALE_ROUTES`). State
  `settings-gateway-routes-stale` (`settings=gwactive&stale=on`): the list kept and the section's
  `.stale-state` holding the `stale-state` text.
- `settings-gateway-routes` (from GS111a) now also expects `#gateway-routes-live` checked and the
  `time` in the Updated line.
- Each at 1280 and 320 px, light and dark, the three browsers; the live line wraps at 320 px with no
  sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

## 6. Out of scope

- A push channel (server-sent events or websockets): none exists in the bff; the gateway's own lag
  makes a poll enough.
- A faster cadence, a cadence the user picks, history of changes, a log of what was said.
