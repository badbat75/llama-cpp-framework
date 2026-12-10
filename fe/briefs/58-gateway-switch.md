# Brief 58: Settings > Gateway gains its on/off switch (step 13f, slice NS7)

The Gateway page (`fe/src/SettingsGateway.tsx`, `#/settings/gateway`) shows the gateway read only
(NS3b, brief 36 section 5: State, Start at boot, Source, Address). This slice turns it on and off from
the page: one Switch at the top, the state beside it, the outcome said in place, Source and Address
kept read only.

Grounded in: `ARCHITECTURE.md` 13f, `SetGatewayEnabled(As)` (on is reset-failed, enable, reload,
start; off is stop, disable, reload; `not-found` is `gateway-not-installed`; the answer is the new
state, a failed start the unit's `failed`) and the NS7 item (the page: on/off, state, `Source` read
only; `pai gateway on|off` through the same verb); `crates/README.md` "The gateway" (plain HTTP on
`[Gateway] Listen`, default `127.0.0.1:23600`; every request but `/health` needs a key made with
`pai key create <name>`, else 401); brief 36's NS7 sketch (section 4), which this brief replaces;
`fe/DESIGN.md` 5.2 (Switch, Action feedback, Buttons > Inactive, Notice), 6 (Action running, Live
state), 7, 8. Where the CLI and the web differ: `pai gateway on|off` prints the new state once; the
page also follows the state until it settles (GS.5).

## 1. Decisions

1. **A Switch, not a button pair.** The verb sets one lasting state, on (running now and at every
   boot) or off (stopped and kept stopped), with no third verb such as Restart: that is an on/off
   setting written at once, `fe/DESIGN.md` 5.2's Switch
   ([APG Switch](https://www.w3.org/WAI/ARIA/apg/patterns/switch/)). The instance page keeps
   Start / Stop / Restart and a separate Start at boot because there the two are separate verbs;
   here the manager joins them, so one control says it. The Switch's `checked` is `enabled` (what
   the manager wrote and what boot will do); the state beside it says what runs now.
2. **No question before On** (user, 2026-12-10). On is undone by one more click; it
   opens no file and loses nothing; the address it listens on is the administrator's own choice on
   Network and is shown on this page before the click; and the gateway answers nothing useful
   without a key, which only a `pai` member can make on the server. Asking every time would train
   the click-through that a real question needs. Instead the page says, before the click and only
   when it applies, what On exposes: a non-loopback address is "reachable from other machines over
   plain HTTP" (GS.9), the same risk brief 57 warns of for the web UI, here as a line, not a
   Confirm in place, because nothing is hard to undo. No question before Off either: like an
   instance's Stop, it interrupts clients and destroys nothing.
3. **State and Start at boot leave the facts list.** The state moves beside the Switch
   (principle 10: status beside its control) and Start at boot is what the Switch sets, so the
   `dl` keeps Source and Address. Address gains "Change on Network" (principle 7: the address a
   user wants to check before On is one click away).
4. **The Switch is named by the page heading** (`aria-labelledby="page-heading"`, name "Gateway"):
   the page is the gateway, and a second visible "Gateway" beside the Switch would repeat the `h1`
   one line above it (preference). The visible name is the heading's text, so 2.5.3 holds and a
   voice user says "click Gateway".
5. **Read back, then follow.** The answer's state replaces the page's at once; a transitional one
   (`activating`, `deactivating`) is read again every second until it settles or a minute passes,
   as the instance page's run controls do (41b, 41c). No idle poll in this slice: `GET
   /api/settings` moves the session's idle deadline (`node.rs` `settings` calls
   `Sessions::current`), so polling it every 5 s would keep an open tab signed in for ever. The
   follow-up after a click is the user's own action and may renew it. The idle poll comes with a
   read that does not renew (section 7, proposal 1).

## 2. What the user sees

```
Gateway                                                     (h1#page-heading)
The OpenAI-compatible gateway in front of the instances: ...  (p.intro, unchanged)

(o  ) Off      [] Stopped                                   (div.gateway-switch)
On starts the gateway now and at every boot; Off stops it and keeps it stopped.  (p#settings-gateway-hint)
                                                            (p[role=status], empty)
Source     This node's manager                              (dl.assets)
Address    127.0.0.1:23600
           Change on Network                                (second dd, a link)
Reachable only from the server machine itself.              (the loopback note, as today)
Each client needs a key, made on the server with: pai key create <name>   (p.intro, code)
```

On and running: `(  o) On   [] Running`. At 320 px the state wraps under the switch and its word
as one item; the Switch and its word never part.

## 3. Strings (`fe/src/strings/en_US.json`)

Reused: `settings-gateway-title`, `settings-gateway-page-intro`, `settings-gateway-not-installed`,
`settings-source`, `settings-gateway-source-manager`, `settings-address`, `instances-boot-on` "On",
`instances-boot-off` "Off" (the Switch's word), `instance-state-*` through `stateLabel`,
`instance-address-local`, `api-client-unavailable`, `write-timeout`, `request-failed`, `api-other`,
`session-ended-retry`, `session-sign-in`.

New (no em-dash; addresses are values passed as args, the command is a format example kept in its
own key so the page sets it in `code`):

| Key | English |
| --- | --- |
| `settings-gateway-hint` | On starts the gateway now and at every boot; Off stops it and keeps it stopped. |
| `settings-gateway-turning-on` | Turning the gateway on… |
| `settings-gateway-turning-off` | Turning the gateway off… |
| `settings-gateway-turned-on` | The gateway is on: it runs now and starts with the system. |
| `settings-gateway-turned-off` | The gateway is off: stopped, and it does not start with the system. |
| `settings-gateway-failed` | The gateway did not start. Its journal on the server says why (journalctl -u private-ai-gateway). Fix the cause, then switch it off and on again. |
| `settings-gateway-timeout` | The gateway did not settle within a minute. Open this page again to read its state. |
| `settings-gateway-service-failed` | The service manager refused to change the gateway. Its journal on the server says why (journalctl -u private-ai-gateway). |
| `settings-gateway-started-by-hand` | It was started outside this page: it runs now but does not start with the system. |
| `settings-gateway-stopped-by-hand` | It was stopped outside this page: it starts again with the system. |
| `settings-gateway-network` | Reachable from other machines, over plain HTTP: the keys clients send cross the network unencrypted. |
| `settings-gateway-keys` | Each client needs a key, made on the server with: |
| `settings-gateway-keys-command` | pai key create <name> |
| `settings-gateway-address-change` | Change on Network |

Retired from this page (still used elsewhere, so kept in the file): `settings-state` and
`boot-label` leave the Gateway page's `dl`; grep before removing either key.

## 4. The bff answers this brief assumes

The route (coordinator, 2026-12-10); the fe names the path once.

- **`PUT /api/gateway/enabled`**, body `{"enabled": true}` or `{"enabled": false}` (a JSON
  boolean, no `expected`: the switch is idempotent, so there is no clash to detect).
- **200** `{"installed": true, "enabled": <bool>, "state": "<state>"}`, the same shape as `GET
  /api/settings`' `gateway`, the manager's answer as is. A start that failed is 200 with `state`
  `failed`, not an error.
- **401** `session-required`; **403** `session-not-administrator` (ends the session); **422**
  `{key: "gateway-not-installed"}`; **502** `client-service-failed` (systemd refused the job);
  **503** `client-unavailable` (never handed over); **504** `client-timeout` (handed over, outcome
  unknown); **400** `settings-malformed` (the fe never sends it: `request-failed`).

`/api/settings/{setting}` keeps its `{value, expected}` strings for the four addresses and folders.

## 5. Acceptance criteria (prefix `58 GS.`; no test in `fe/src` uses it today)

Ids: `div.gateway-switch`, `input#settings-gateway-switch`, its word `span#settings-gateway-word`,
the state `span#settings-gateway-state`, `p#settings-gateway-hint`, the status
`p#settings-gateway-status`, the alert `p#settings-gateway-alert`, the static line
`p#settings-gateway-note`, the link `a#settings-gateway-address-change`. Suggested split if too big
for one run: 58a = GS.1 to GS.6 and GS.12; 58b = GS.7 to GS.11.

**GS.1 The page as loaded (installed).** Under the `h1`: the `p.intro` `settings-gateway-page-intro`;
`div.gateway-switch`; `p#settings-gateway-hint` `settings-gateway-hint`; `p#settings-gateway-status`
`role="status"` (in the DOM, empty, no height while empty); `p#settings-gateway-note` only when GS.6
or GS.7 gives it text; `dl.assets` with exactly two `dt`, `settings-source` then `settings-address`
(Source as NS3b.7; Address as NS3.7 in its first `dd`, then a second `dd` holding
`a#settings-gateway-address-change` `settings-gateway-address-change` to `#/settings/network`); then the
notes (GS.9) and the keys line (GS.9). No `h2`. On arrival the focus is on the `h1`, as NS3b.2 sets it; never on the Switch or the link.
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships))

**GS.2 The Switch.** `div.gateway-switch` holds two items: a `span` with the native
`<input type="checkbox" role="switch" id="settings-gateway-switch">` and its word
`span#settings-gateway-word` (`aria-hidden="true"`, `instances-boot-on` when checked, else
`instances-boot-off`), then `span#settings-gateway-state` (the `StateShape`, `aria-hidden`, and
`stateLabel(state)` as text). The input has `aria-labelledby="page-heading"` (name "Gateway"),
`aria-describedby="settings-gateway-state settings-gateway-hint"`, `checked` equal to `enabled`, the
state in `checked` only (never `aria-checked`). Fixtures: `{enabled: false, state: "inactive"}` is
unchecked, Off, Stopped; `{enabled: true, state: "active"}` checked, On, Running; `{enabled: true,
state: "activating"}` checked, On, Starting; `{enabled: false, state: "deactivating"}` unchecked,
Off, Stopping; `{enabled: true, state: "failed"}` checked, On, Failed.
([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value),
[2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name),
[1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color): the word and the state text, not the track)

**GS.3 Turning on.** A click on the unchecked Switch, or Space with it focused, sends one `PUT
/api/gateway/enabled` with body `{"enabled": true}`, and at once: the Switch shows checked
and On, takes `aria-disabled="true"` (never `disabled`), the status reads
`settings-gateway-turning-on`, any earlier alert and note text is cleared, and the focus stays on the
Switch. While it is `aria-disabled` a click, Space or Enter changes nothing (the handler prevents the
checkbox's own toggle) and sends nothing. Changing the Switch sets a state, not a context: no
navigation, no focus move. ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input),
[4.1.3](https://www.w3.org/TR/WCAG22/#status-messages), `fe/DESIGN.md` 5.2 Buttons > Inactive)

**GS.4 Turning off.** The same from a checked Switch: body `{"enabled": false}`, unchecked and Off at
once, status `settings-gateway-turning-off`.

**GS.5 The read-back.** A 200 sets `enabled` and `state` from the answer at once. Then:
- a settled state ends the action: `enabled` true and `active` reads `settings-gateway-turned-on`;
  `enabled` false and `inactive` or `failed` reads `settings-gateway-turned-off`; `enabled` true and
  `failed` or `inactive` empties the status and shows `settings-gateway-failed` in
  `p#settings-gateway-alert` (`role="alert"`, rendered only while it has text);
- `activating` or `deactivating` (or any other word) keeps the turning text and reads `GET
  /api/settings` every 1 s, each answer replacing `enabled` and `state`, until a settled state as
  above or 60 s from the 200, which reads `settings-gateway-timeout`;
- the Switch stays `aria-disabled` until the action ends, then is enabled with the focus where it
  was. A failed follow-up read (network, 5xx, malformed body) is silent and the next tick reads
  again; a 401 or 403 there signs out as every page read does.
Fake timers: an answer `activating` then reads `activating`, `active` ends on the third second with
`turned-on`; reads `activating` for ever end at 60 s with `timeout`; an answer `active` sends no
read. ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**GS.6 Failed as loaded.** With `enabled` true and `state` `failed` at arrival (or at a follow-up
read that is not this page's action), `p#settings-gateway-note` shows `settings-gateway-failed` as a
plain paragraph (no live role): the user did not just act, so nothing is announced. It is never shown
together with the same text in the alert: the alert wins after an action of this page.

**GS.7 Changed outside the page.** With no action of this page running, `p#settings-gateway-note`
shows `settings-gateway-started-by-hand` when `enabled` is false and `state` is `active` or
`activating`, and `settings-gateway-stopped-by-hand` when `enabled` is true and `state` is
`inactive`; otherwise (and for GS.6's case, which wins) it holds no text and is not rendered.

**GS.8 Refusals.** Each ends the action, puts the Switch back to the last read `enabled` (word
included), enables it with the focus on it (except the 422 below), empties the status, and shows its
text in `p#settings-gateway-alert`:
- 422 `gateway-not-installed`: no alert; the page reads `GET /api/settings` again and renders
  NS3b.9 (no Switch, no `dl`), and the paragraph `settings-gateway-not-installed` takes
  `tabindex="-1"` and the focus (the Switch is gone, so the focus must not fall to `body`);
- 502 `client-service-failed`: `settings-gateway-service-failed`;
- 503 `client-unavailable`: `api-client-unavailable`;
- 504 `client-timeout`: `write-timeout`, then one `GET /api/settings` sets the Switch and the state
  from what the manager holds;
- 401 and 403: the session ends as on every page (`onSignedOut`; DESIGN.md 3);
- a 422 with another key: `api-other` with the key; any other answer, a network failure or the
  write's time limit (120 s): `request-failed`.
([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
[3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion),
[2.4.3](https://www.w3.org/TR/WCAG22/#focus-order))

**GS.9 What On exposes.** After the `dl`: when the address's `effective` is loopback, the existing
`instance-address-local` line (NS3b.8); when it is not loopback and not `null`,
`p.intro` `settings-gateway-network` in its place; then the Notice when `reason` is not `null`
(NS3b.8, unchanged); then `p.intro` with `settings-gateway-keys` followed by a space and
`<code>` `settings-gateway-keys-command`. Both lines show whatever the Switch says, so they are read
before the first click. Fixtures: `127.0.0.1:23600` shows the local line; `0.0.0.0:23600` and
`192.168.1.5:23600` the network line; `{value: null, effective: null}` neither.

**GS.10 Not installed.** As NS3b.9, unchanged: no Switch, no hint, no status, no `dl`, no keys line.

**GS.11 Keyboard order and the screen reader.** Tab order after the nav: the Switch, then "Change
on Network". The Switch shows the focus ring of 5.1 on its track.
A screen reader on the Switch says "Gateway, switch, off, Stopped, On starts the gateway now..." (the
name, role, state, then the description); the word Off is not read twice. The state beside the
Switch is not a live region: only the status and the alert speak.
([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard),
[2.4.7](https://www.w3.org/TR/WCAG22/#focus-visible),
[2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum): the track is 44 by 24 px)

**GS.12 Layout.** `div.gateway-switch` is a wrapping flex row, `align-items: center`, gap
`var(--space-2) var(--space-4)`; the Switch and its word are one item (`inline-flex`, gap
`--space-2`), so they never wrap apart; the state is the second item. No new `min-height` or
`min-width` (the switch track's size is `input[role='switch']`'s, already in the sheet), so
`HearthTokens.test.ts` H1a.12 is unchanged. Under 1280 px the Switch's centre, its word's and the
state's line up within 1 px; at 320 px nothing scrolls sideways
([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)). The hint keeps `p.intro`'s `--space-3` before the
`dl`; the empty status line adds no height.

### The UX check (`fe/ux/stub.py`, `fe/ux/check.js`)

Stub: a new `STATE["gatewayput"]`, default `none` (no route): `ok` (200 `{installed: true, enabled:
<sent>, state: "activating"|"deactivating"}`, then the next `GET /api/settings` answers `active` and
`enabled: true`, or `inactive` and `false`), `failed` (200 `activating`, then reads `failed` with
`enabled: true`), `notinstalled` (422 `gateway-not-installed`, then reads as `nogateway`), `down`
(503 `client-unavailable`). A new `STATE["settings"]` mode `gwfailed` (`enabled: true, state:
"failed"`, the loopback address). Every `/__set` carrying `gatewayput` forgets the stored gateway.

States, each in the three browsers at 1280 and 320 px, light and dark (axe, no sideways scroll):
1. `settings-gateway` (changed): `settings=ok`; `#settings-gateway-switch:not(:checked)` count 1,
   `#settings-gateway-word` Off, `#settings-gateway-state` Stopped, `main dt` count 2, the keys line's
   `code`.
2. `settings-gateway-active` (changed): `settings=gwactive`; the Switch checked, Running, the
   `settings-gateway-network` line, no `instance-address-local`.
3. `settings-gateway-failed-loaded`: `settings=gwfailed`; `#settings-gateway-note` with
   `settings-gateway-failed`'s start, no `[role=alert]` in `main`.
4. `settings-gateway-turn-on`: `settings=ok&gatewayput=ok`; click the Switch; wait for the status
   with `settings-gateway-turned-on`; probe the focus on `#settings-gateway-switch`.
5. `settings-gateway-turn-on-failed`: `gatewayput=failed`; click; wait for `#settings-gateway-alert`
   with `settings-gateway-failed`'s start.
6. `settings-gateway-gone`: `gatewayput=notinstalled`; click; wait for the focused paragraph
   `settings-gateway-not-installed`.
7. `settings-gateway-no-gateway`: unchanged.

Tests that change: `SettingsSystemGateway36b.test.tsx` (NS3b.6's four `dt` become two, NS3b.7's
State and Start at boot rows move to GS.2), check.js `settings-gateway` and
`settings-gateway-active` (the `dt` count, the `dd` texts). Code: `SettingsGateway.tsx` (and
`Settings.tsx` if `Notes` gains the network line), `index.css` (`.gateway-switch`), `en_US.json`,
`fe/ux/stub.py`, `fe/ux/check.js`.

Clicks from the Overview: Gateway in the nav (1; 2 at 320 through the menu), the Switch (2).

## 6. Out of scope

An idle poll of the state (decision 5); the client url a user types into an OpenAI client
(`http://<host>:<port>/v1`, proposal 2); the keys themselves (list, create, delete: the map's later
Gateway page, the keys file stays out); the gateway's address (Network, NS4c); `pai gateway on|off`'s
texts (`cli.toml`); Windows (no gateway package until GW8: the page shows NS3b.9 there).

## 7. Next slices (user, 2026-12-10: wanted, in this order)

1. **The state follows on its own.** A peek read of the gateway (`GET /api/gateway` answering
   `{installed, enabled, state}` and leaving the idle deadline, as `GET /api/instances` does),
   polled every 5 s while the page is open (DESIGN.md 6, Live state), so a crash shows as Failed
   without a reload.
2. **The client url.** One row "Client URL" with `http://<host>:<port>/v1` built by brief 57's url
   rule from `effective` and the page's host, and a Copy button: it is the one thing a user types
   into an OpenAI client after turning the gateway on.
3. **Keys on the page.** List, create (the secret shown once) and delete, through the manager's
   `CreateApiKeyAs` / `ListApiKeysAs` / `DeleteApiKeyAs`; the keys line then points there instead
   of to the shell.
