# Brief 59: Settings > Gateway follows the gateway's state on its own (step 13f, NS7 follow-up 1)

Brief 58 section 7, item 1 (user, 2026-12-10: wanted, first). Today the Gateway page
(`fe/src/SettingsGateway.tsx`) changes its Switch and state only after its own click (GS.5's 1 s
read-back). A change made elsewhere (`pai gateway on|off`, `systemctl start|stop|enable|disable
private-ai-gateway`, a crash, a restart) shows only after a reload. This slice polls a read that
leaves the session's idle deadline, so the page follows the gateway while it is shown, and an idle
tab still signs out.

No new control. One new read, one new strings key for the announcement, one for the note of a failed
unit, and the English of one existing key amended.

Grounded in: brief 58 (GS.1 to GS.12, decision 5, section 7); `fe/src/SettingsGateway.tsx` as of
9982f41f; `fe/DESIGN.md` 5.2 (State badge: a polled badge is not a live region; Switch; Action
feedback), 3 (a page read's 401 signs out), 6 (Live state); the polls already here:
`fe/src/DownloadPanel.tsx` (paused while the tab is hidden, read at once on its return),
`fe/src/HfAccount.tsx` (5 s, the same pause, the focus moved only when the focused control goes);
`crates/bff/src/session.rs` `Sessions::peeked` (no deadline move; an expired session is removed and
the read answers 401). The gateway's unit restarts itself after a crash
(`xtask/src/linux/system_files.rs` `gateway_unit`: `Restart=on-failure`, `RestartSec=5`,
`StartLimitBurst=12` in `StartLimitIntervalSec=120`), so a crash is usually seen as Running,
Starting, Running, and Failed only once systemd gives up: GL.5 is built around that.

Where the CLI and the web differ: `pai gateway on|off` prints the state once and exits; the page
follows it. `pai` has no watch mode; none is proposed.

## 1. Decisions

1. **The read** (coordinator, 2026-12-10): `GET /api/gateway/enabled`, 200
   `{"installed": bool, "enabled": bool, "state": "<state>"}` (the PUT's 200 shape), through
   `Sessions::peeked`. Errors as the bff's other peek reads: 401 `session-required`, 403
   `session-not-administrator` (the session ended), 503 `client-unavailable`, 504 `client-timeout`.
   The read-back after a click (GS.5, `GET /api/settings` every 1 s) stays as it is.
2. **Every 5 s, counted from the previous answer**, never two reads in flight (the instance page's
   idle poll, `IDLE_MS`, does the same). Paused while an action of the page runs.
3. **Paused while the tab is hidden, read at once when it returns.** Nobody sees a hidden tab, and
   each read is a call to the manager as the user (D-Bus, `systemctl` state). The read on return
   shows a change made meanwhile within one round trip, as `DownloadPanel` and `HfAccount` do. This
   becomes the rule for every new poll (DESIGN.md 6, Live state, amended).
4. **Shown always, said only when it settles somewhere new.** The Switch, its word and the state
   text follow every answer, silently (DESIGN.md 5.2: the badge is not a live region). The page's
   existing status line (`p#settings-gateway-status`, `role="status"`) says one sentence only when
   the poll sees a *settled* pair (`enabled`, `state` in `active`, `inactive`, `failed`) that differs
   from the last settled pair the page showed. Why: a crash that systemd restarts goes Running,
   Starting, Running within seconds and is not news; a stop by hand, a start by hand, or a unit that
   systemd gave up on (Failed) is the news a user watching the page needs, and the existence of an
   error is what [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages) names (its definition:
   "information ... on the existence of errors"). A screen reader user would otherwise never learn
   that the switch under their focus moved. Never on every tick: identical answers say nothing.
5. **The notes follow the poll.** GS.6's failed note and GS.7's "started / stopped by hand" notes
   are computed from the shown unit whenever no action runs, not only at arrival (today an action
   hides them for good: the `acted` flag). They stay plain paragraphs, never live: the status
   sentence of decision 4 is what is heard.
6. **A failed poll read is silent and has no count** (DESIGN.md 6, Live state, unchanged): the last
   state stays and the next read goes 5 s later. A line "could not be read since ..." would help
   every polled page alike (the instance page too), so it is a proposal for its own slice
   (section 6), not a gateway special.
7. **A 401 or 403 signs out.** The page holds no unsaved edit, so the reason the instance page's
   poll does not sign out (DESIGN.md 3: unsaved Server edits) does not apply; and since the read
   does not renew, the poll is exactly what shows an idle tab's end: the sign-in page with
   "Your session has ended", in place of a state that could no longer be trusted.

## 2. What the user sees

The page of brief 58 section 2, unchanged at rest. While it is open:

- someone runs `pai gateway on` on the server: within about 5 s the Switch moves to On, the state
  reads Starting, then Running; the status line reads "State changed: the switch is On, the
  gateway is Running."
- the gateway crashes and systemd restarts it: the state may flicker Starting and back to Running;
  nothing is said;
- it crashes 12 times in two minutes: the state reads Failed, the status line "State changed: the
  switch is On, the gateway is Failed.", and the note under it explains (GL.6).

## 3. Strings (`fe/src/strings/en_US.json`)

New (no em-dash):

| Key | English |
| --- | --- |
| `settings-gateway-changed` | State changed: the switch is {0}, the gateway is {1}. |
| `settings-gateway-failed-note` | The gateway has failed and is not running. Its journal on the server says why (journalctl -u private-ai-gateway). Fix the cause, then switch it off and on again. |

`{0}` is `instances-boot-on` or `instances-boot-off` (the Switch's word), `{1}` is
`stateLabel(state)` (`instance-state-*`); both capitalised as on screen.

Amended English (same key; the page no longer needs reopening):

| Key | English now | English after |
| --- | --- | --- |
| `settings-gateway-timeout` | The gateway did not settle within a minute. Open this page again to read its state. | The gateway did not settle within a minute. This page shows its state as it changes. |

`settings-gateway-failed` ("The gateway did not start. ...") stays for the alert after the page's
own click (GS.5), where "did not start" is true; the note uses `settings-gateway-failed-note`,
which is true of a crash too.

## 4. Acceptance criteria (prefix `59 GL.`; no test in `fe/src` or `fe/ux` uses it today)

Fake timers throughout; a scripted bff that counts `GET /api/gateway/enabled` apart from `GET
/api/settings`. Suggested split if too big: 59a = GL.1 to GL.5 and GL.7, GL.8; 59b = GL.6, GL.9,
GL.10, GL.11.

**GL.1 The poll.** With the gateway installed at arrival, the page sends `GET
/api/gateway/enabled` 5 s after the arrival read answered, then 5 s after each answer (or failure),
never with a read already in flight. It never polls `GET /api/settings`. Not installed at arrival
(NS3b.9): no poll read ever. Leaving the page (unmount) clears the timer; an answer that lands after
it changes nothing and raises nothing. Fixture: arrival at t=0, answers at once: reads at 5 s, 10 s,
15 s; a read held 7 s: the next read at 5 + 7 + 5 = 17 s.

**GL.2 The hidden tab.** While `document.visibilityState` is `hidden`, no poll read is sent (a tick
that falls then sends nothing). On `visibilitychange` to `visible`, one read at once unless an action
runs or a read is in flight, and the 5 s cadence counts from its answer. Fixture: hidden at 3 s, 20 s
pass, no read; visible at 23 s, a read at 23 s, the next at 28 s.

**GL.3 Paused during an action.** From the Switch's click (GS.3, GS.4) until the action ends (GS.5's
settled state or timeout, GS.8's refusals, the 504's one read, the 422's read and not-installed
render), no poll read is sent; a poll read already in flight at the click is dropped when it answers
(its answer changes nothing). The next poll read goes 5 s after the action ends. The read-back keeps
reading `GET /api/settings` every 1 s, as GS.5. Fixture: click at 2 s, the 200 `activating`,
`active` read back at 3 s: no `GET /api/gateway/enabled` between 2 s and 8 s, one at 8 s.

**GL.4 An answer updates the page.** A 200 with `installed: true`, `enabled` boolean and `state`
string sets the Switch's `checked`, its word (`instances-boot-on` / `instances-boot-off`) and
`span#settings-gateway-state` (shape and `stateLabel`) at once, as GS.2. The focus does not move;
the Switch, focused or not, stays enabled (only an action makes it `aria-disabled`). Address and
Source are not touched (the read carries neither). A 200 of another shape is a failed read (GL.7).
Fixtures: arrival `{false, inactive}`, poll `{true, activating}`: checked, On, Starting; then
`{true, active}`: Running.

**GL.5 What is said.** The page keeps the last settled pair it showed: set from the arrival read,
from each settled answer of the read-back (GS.5), and from each settled poll answer. A poll answer
whose state is `active`, `inactive` or `failed` and whose pair differs from that one sets
`p#settings-gateway-status` to `settings-gateway-changed` filled with the Switch's word and
`stateLabel(state)`, clears `p#settings-gateway-alert` (an earlier action's alert is now stale),
and becomes the last settled pair. A poll answer with any other state (`activating`,
`deactivating`, an unknown word), or with the same settled pair, leaves the status line and the
alert as they are. `span#settings-gateway-state` and the note never take a live role.
Fixtures, from arrival `{true, active}`: poll `{true, activating}` then `{true, active}`: the
status stays empty; `{true, failed}`: "State changed: the switch is On, the gateway is Failed.";
from arrival `{false, inactive}`: `{false, active}` (started by hand): "... the switch is Off, the
gateway is Running."; after a click that ended `turned-on`, a poll `{true, active}`: the status
still reads `settings-gateway-turned-on`.
([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**GL.6 The notes follow the shown unit.** Replaces GS.6 and GS.7's arrival-only rule.
`p#settings-gateway-note` is rendered when no action runs, no alert is shown, and the shown unit
gives it a text:
- `enabled` true and `failed`: `settings-gateway-failed-note` (GS.6's text changes from
  `settings-gateway-failed`);
- `enabled` false and `active` or `activating`: `settings-gateway-started-by-hand`;
- `enabled` true and `inactive`: `settings-gateway-stopped-by-hand`;
- else not rendered.
It is a plain `p`, no role. While an action runs it is not rendered (GS.3 unchanged); when the action
ends it shows again if the unit gives it a text and no alert is shown. So the failed text is never
shown twice (GS.6's "the alert wins"): after a click that ends Failed, the alert
`settings-gateway-failed` shows and the note does not, until a later change (GL.5) clears the alert.
Fixtures: arrival `{false, inactive}`, poll `{false, active}`: the note reads started-by-hand;
then `{false, inactive}`: no note; arrival `{true, active}`, poll `{true, failed}`: the note reads
`settings-gateway-failed-note`.

**GL.7 A failed poll read.** A network failure, the GET's 15 s limit, any non-2xx other than 401 and
403 (503 `client-unavailable`, 504 `client-timeout`, 500), or a malformed 200: nothing on the page
changes, nothing is said, the next read goes 5 s later. No count, no message (decision 6).

**GL.8 The session.** A poll 401 calls `onSignedOut('ended')`, a 403 `onSignedOut('revoked')`
(the sign-in page with its alert, DESIGN.md 3), and no further poll read is sent. Fixture: the
third read answers 401: sign-in page with `signin-session-ended`, no fourth read 5 s later.

**GL.9 The gateway uninstalled.** A poll 200 with `installed: false` renders the not-installed
view (NS3b.9, as GS.8's 422: the intro and `settings-gateway-not-installed`, no Switch, no `dl`),
and the poll stops (nothing left to follow; a reinstall shows at the next visit). The paragraph has
`tabindex="-1"`; it takes the focus only when the focus was on a control the view removes (the
Switch or "Change on Network"), so the focus never falls to `body`; otherwise the focus stays where
it was. Nothing is announced beyond that focus move.
([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order))

**GL.10 Timeout text.** GS.5's timeout status reads the amended `settings-gateway-timeout` (section
3); after it, the poll resumes 5 s later (GL.3), so the state that finally settles is said by GL.5
when it differs from the last settled pair.

**GL.11 The UX check (`fe/ux/stub.py`, `fe/ux/check.js`).** Stub: `GET /api/gateway/enabled`
answers the unit `GET /api/settings` would carry now (the stored gateway after a PUT, else the
`settings` mode's), 401 without a session; a new `STATE["gwlive"]`, default `none`; `flip`: the
first poll read answers the arrival's unit, every later one `{installed: true, enabled: false,
state: "active"}`. One new state, in the three browsers at 1280 and 320 px, light and dark (axe, no
sideways scroll): `settings-gateway-live`: `settings=ok&gwlive=flip`; wait (bound 15 s) for
`#settings-gateway-status` with the start of `settings-gateway-changed` and
`#settings-gateway-note` with `settings-gateway-started-by-hand`; `#settings-gateway-state` reads
Running; the Switch is not checked. The existing gateway states are unchanged (with `gwlive=none`
the poll answers the same unit, so nothing moves in them).

### Tests that change

`fe/src/SettingsGatewaySwitch58.test.tsx`: GS.6's two tests (the note's text becomes
`settings-gateway-failed-note`; "in the alert only" still holds), GS.7's arrival tables (unchanged
keys), the timeout tests (the new English; their "no read after the timeout" count must count `GET
/api/settings` only, since the poll reads another route), and any test that runs more than 5 s of
fake time with a bff that does not answer `GET /api/gateway/enabled` (give the fake a default 200
of the arrival unit). Code: `SettingsGateway.tsx`, `en_US.json`, `fe/ux/stub.py`,
`fe/ux/check.js`; the bff route is the coder's (Rust) half of the slice.

### Keyboard and screen reader

No new Tab stop; order unchanged (GS.11). A change seen by the poll while the Switch has the focus
keeps the focus there; the switch's new state is heard through the status sentence of GL.5 (and,
in some screen readers, the focused switch's own state change). Nothing is heard for a transitional
state or a repeated answer.

## 5. Interpretation (labelled)

[2.2.2 Pause, Stop, Hide](https://www.w3.org/TR/WCAG22/#pause-stop-hide) covers information that
"updates or disappears based on a preset time interval" (Understanding 2.2.2, Intent). The poll runs
on an interval, but what the page shows changes only when the gateway's state changes, as the
instance page's Live state already does; I read that as outside 2.2.2's target (tickers, feeds).
Understanding 2.2.2 does not say so explicitly: this is an interpretation, not a quote.

## 6. Out of scope, and next

- The address and source following Network's changes (the read carries neither; a change of address
  restarts the gateway and is visible as a state change only).
- A stale-state line after failed reads ("Could not read the state since 14:02: it may be out of
  date."), for every polled page at once: proposed as its own slice, after this.
- Brief 58 section 7 items 2 (Client URL with Copy) and 3 (keys on the page), in that order.
- Windows (no gateway package until GW8).
