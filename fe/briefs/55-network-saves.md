# Brief 55: Network saves the gateway's address and the instances' port range (step 13f, slice NS4c)

The Settings > Network page (`fe/src/SettingsNetwork.tsx`, read only since NS3, brief 36) gains two
saves: the gateway's address (`gateway.listen`, `gateway.ini` `[Gateway] Listen`) and the instances'
port range (`node.engine-ports`, `manager.ini` `[Node] EnginePorts`). The web UI's own address
(`web.listen`) stays read only: moving it is NS5.

Grounded in: `ARCHITECTURE.md` "Settings for PAI's own components" (`SetNodeSetting`, the checks of an
address, `expected`, an empty value removes the line); the manager as built by NS4a
(`crates/manager/src/manager/service.rs` `set_gateway_listen`, `set_engine_ports`: refusals
`node-listen-invalid`, `node-port-in-engine-range` `[port, range]`, an address in use naming its
holder (an instance by its display name, or `private-ai-bff`), `node-listen-unavailable` `[value]`,
`engine-ports-invalid` `[value]`, `engine-ports-hold-component` `[range, service, port]` with the
service `private-ai-bff` or `private-ai-gateway`, `gateway-not-installed`, `Changed`; an active gateway
try-restarted after the write, a stopped one left stopped); brief 36 decision 3 and its NS4 sketch;
`fe/DESIGN.md` 2.1 (the map's Network row: "each saved on its own"), 5.2 (Field, Default box, Clash
line, Notice, Section save, added by this brief), 6 (states), 7 (wording); `fe/src/InstanceAddress.tsx`
(the pattern of a setting saved on its own) and `fe/src/InstancePage.tsx` (the sign-in dialog of a
section's save, 43b). `pai node set gateway-listen|engine-ports <value>` (NS4b) writes the same two
lines through the same verb, so the web and the CLI refuse alike; `pai` has no default box: an empty
string there is the default here.

## 1. Decisions

1. **Each section saves on its own, with its own button, no Save bar** (brief 36 decision 3, the map
   row in `fe/DESIGN.md` 2.1; recommended over the Save bar the coordinator named). The two settings
   are written to two files and applied differently (a restart of the gateway; nothing, read at the
   next create). One Save for both would need two writes behind one button: one can land while the
   other is refused, and the words "Saved" would hide which one restarted the gateway. NS5's web UI
   move is a confirmed action of its own, so a Save bar would end up holding two of the page's three
   settings. The Save bar's behaviour is kept where it matters: Save is `aria-disabled` while there is
   nothing to save, the unsaved-changes guard, a refusal under its field and focused, the clash line on
   409.
2. **The default is a Default box** (`fe/DESIGN.md` 5.2, the GUI's `DefaultLineEdit`), not an empty
   input: "default" ticked shows the default, disabled, so the user sees the value the node will use;
   unticked, the input holds the file's line. An empty input with a placeholder would hide that
   emptiness is a choice, and placeholder text is easy to take for a value. Ticked, the save sends
   `""`: the manager removes the line and the default applies (`ARCHITECTURE.md`).
3. **The page shows the default the node uses, so the read carries it.** The fe never guesses a default
   (principle 3), and today the read gives the default only when the file has no line. Each row of
   `GET /api/settings` gains `"default"`: a string, from `pai-core` (`gateway_cfg::DEFAULT_LISTEN`
   `127.0.0.1:23600`, `node_config::DEFAULT_ENGINE_PORTS` `23620-23699`, `bff_cfg::DEFAULT_LISTEN`,
   `paths::default_models_dir`), the bff adding it (it links `pai-core`; no manager change). Additive:
   a row without it still renders (the box's input then shows nothing when ticked).
4. **After a save the page reads again** (one `GET /api/settings`): the read gives the value in use (the
   default resolved) and the gateway's state, so the status names the address the gateway listens on
   and whether it is restarting. The `PUT`'s own 200 body is not read; the slice building the route may
   answer what it likes.
5. **What the page says after a gateway restart** (preference): "is restarting", not "restarted": the
   manager asks systemd for a try-restart and answers; whether the new process bound is known later.
   The Gateway page (NS3b, polled from NS7) shows the state; a failed bind shows there.
6. **A 409 keeps the user's value** (the Clash line, brief 41): the section reads again, takes the
   fresh line as its base and shows "Changed elsewhere to `<value>`." with "Use this value" under its
   field. The other section is not touched.

## 2. The bff (Rust, `pai-bff`), asked of the slice building the route

- `GET /api/settings`: each of the four rows gains `"default": "<text>"` (decision 3).
- `PUT /api/settings/{setting}` `{"value", "expected"}` (both strings), the two settings of this slice:
  - 2xx: done (any body).
  - 422 `{"key", "args", "field"}` (`fe/briefs/api-contract.md` names the array `args`, not `values`):
    `node-listen-invalid` `[value]`, `node-port-in-engine-range` `[port, range]`,
    `node-listen-unavailable` `[value]`, `engine-ports-invalid` `[value]`,
    `engine-ports-hold-component` `[range, service, port]`, `gateway-not-installed` `[]`, and the
    manager's address in use as `bff-port-in-use` `[]` when the holder is `private-ai-bff`, else
    `address-in-use` `[instance name]` (as `crates/bff/src/instances.rs` maps them, but 422 here).
  - 409 `node-setting-changed` `[]` (the manager's `Changed`).
  - 401 `session-required`; 403 `session-not-administrator` (the manager refused the user: the session
    ends); 503 `client-unavailable`; 504 `client-timeout`; 502 `client-service-failed` (the file was
    written, the gateway's restart failed).

## 3. What the user sees

Per section, top to bottom (Gateway and Instances; Web UI unchanged, a Value list):

    Gateway                                        (h2)
    The address of the OpenAI-compatible ...       (p.intro, unchanged)
    Address    [ ] default   [ 127.0.0.1:23600   ] (fieldset.field: legend, Default box, input .mono)
               Changed elsewhere to 0.0.0.0:23650. (only after a 409, then its button)
               [Use this value]
               (!) <refusal>                       (only after a refusal: FieldError, role=alert)
               Reachable only from the server ...  (the loopback note of the value in use)
               /!\ <the file's refusal>            (Notice, only when the read's reason is set)
               [Save address]                      (button.secondary)
               Saved: the gateway is restarting... (p role=status, always in the DOM)
               <alert>                             (p role=alert, only for a failure with no field)
               [Sign in]                           (only after a 401)

- Everything after the legend is a grid item of the fieldset, so from 45em it sits in the control
  column (`fe/DESIGN.md` 4, Field grid): at 1280 px the control row (the box, then the input), the notes,
  Save and the status start at x = 552 (the box's left edge, within 1 px; the input itself starts at 644); at 320 px everything starts at x = 16. Save keeps its own
  width (`justify-self: start`) and sits 12 px under the item above it (the field's 4 px row gap plus
  `margin-top: var(--space-2)`). The status line takes no height while empty.
- The Instances section is the same with the legend "Port range" and the button "Save range".
- Gateway not installed: the section stays NS3.10's sentence, with no field.

## 4. Strings (`fe/src/strings/en_US.json`)

Reused: `settings-address` "Address", `settings-port-range` "Port range", `field-default` "default",
`save-saving` "Saving…", `save-saved` "Saved.", `save-rebasing`, `field-changed-elsewhere`,
`field-changed-elsewhere-unset`, `field-use-elsewhere`, `field-use-elsewhere-for`, `instance-address-local`,
`session-ended-retry`, `session-sign-in`, `session-revoked`, `api-client-unavailable`, `write-timeout`,
`request-failed`, `api-other`, `api-node-listen-invalid`, `api-engine-ports-invalid` (the file's range
refused while judging a gateway address), `settings-gateway-not-installed`.

New (no em-dash; each refusal ends with what to do, [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)):

| Key | English |
| --- | --- |
| `settings-gateway-save` | Save address |
| `settings-range-save` | Save range |
| `settings-error-empty` | Enter a value, or tick default to use the default. |
| `settings-gateway-saved-restarting` | Saved: the gateway is restarting to listen on {0}. |
| `settings-gateway-saved-stopped` | Saved: the gateway is not running; it listens on {0} when it starts. |
| `settings-gateway-restart-failed` | Saved, but restarting the gateway failed. Its journal on the server says why (journalctl -u private-ai-gateway). |
| `settings-range-saved` | Saved: new instances take ports from {0}. |
| `settings-rebased` | Changed elsewhere: read again, your value kept. Save to write it over the new one. |
| `settings-rebased-clean` | This setting changed elsewhere to the value you had set: nothing left to save. |
| `settings-rebase-failed` | Not saved: this setting changed elsewhere after the page was read, and reading it again failed. Save again to retry. |
| `api-node-port-in-engine-range` | Port {0} is inside the instances' port range {1}. Pick a port outside it, or change the range under Instances. |
| `api-node-listen-unavailable` | Nothing can listen on {0} on the server: another program holds the port, or the IP address is not one of the server's. Pick another port, or 0.0.0.0 for every interface. |
| `settings-range-invalid` | {0} is not a port range. Write two ports from 1024 to 65535 joined by a dash, the first not above the second, such as 23620-23699. |
| `api-engine-ports-hold-component` | The range {0} holds port {2}, where {1} listens. Pick a range without it. |
| `settings-holder-bff` | the web UI |
| `settings-holder-gateway` | the gateway |
| `settings-port-held-bff` | The web UI listens on this port (Listen in the [Bff] section of bff.ini), and the gateway may not share it on any address. Pick another port. |
| `settings-port-held-instance` | The instance {0} listens on this port, and the gateway may not share it on any address. Pick another port. |
| `api-gateway-not-installed` | The gateway is not installed on this node any more, so it has no address to save. |

Differences from the CLI's `cli.toml` on purpose: the CLI's texts name no next step on the web
(`node-port-in-engine-range` says "pick a port outside it", the page adds the range's section);
`engine-ports-invalid` in the Instances section is `settings-range-invalid`, since
`api-engine-ports-invalid` speaks of the file's line, which the user is replacing; the address in use
gets the page's own two texts, since `api-address-in-use` and `api-bff-port-in-use` speak of an
instance.

## 5. Acceptance criteria (prefix `55 NS4c.`; no test in `fe/src` uses it today)

Ids: the Gateway field `settings-gateway`, the Instances field `settings-range`, as `DefaultBoxField`
derives them (`-label`, `-box`, `-control`, `-error`, `-elsewhere`), the buttons `settings-gateway-save`
and `settings-range-save`.

**NS4c.1 The read's default.** `GET /api/settings` answers each row with `default` (the four rows; the
bff test asserts `127.0.0.1:23600` and `23620-23699`). The page accepts a row with `default` a string,
`null` or absent; any other type fails the read as NS3.11 does.

**NS4c.2 The fields as loaded.** Signed in, the Gateway section (installed) and the Instances section
each render, after their `p.intro`, one `fieldset` named by its legend (`settings-address`,
`settings-port-range`; `getByRole('group', { name })`) holding a checkbox named `field-default` and a
text input (`.mono`) named by the legend, in that order; no `dl` in either section. A row with `value`
`null`: the box ticked, the input disabled showing `default`. A row with a `value`: the box unticked,
the input enabled showing `value` as sent. The Web UI section is NS3.6's Value list, unchanged; a gateway
not installed is NS3.10's sentence with no fieldset. The loopback note (NS3.8, on `effective`) and the
read's Notice (NS3.9) render inside the fieldset after the input, then the Save button
(`settings-gateway-save` "Save address", `settings-range-save` "Save range"), then an empty
`p[role=status]`. Box and input follow `fe/DESIGN.md`'s Default box: ticked, the input shows the default;
unticked again, the text it held before ticking (the default, for a field loaded on default).
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships), [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name), [3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions))

**NS4c.3 Clean and dirty.** A section is dirty when its box differs from its base or, unticked, its
trimmed text differs from its base text (the base: the read's `value`, later the value saved or read
again). While clean or saving, its Save has `aria-disabled="true"` (never `disabled`, so the focus stays
on it: [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)) and a click sends nothing. While either section
is dirty the page reports it through `onDirty(true)` (the App's leave guard, as NS3.3 names) and closing
the tab asks (`useWarnOnLeave`); clean again, `onDirty(false)`.

**NS4c.4 The page's one check.** Unticked with an empty trimmed text, Save sends nothing, shows
`settings-error-empty` under the field (FieldError, `role="alert"`), sets `aria-invalid="true"` and the
error id in `aria-describedby` on the input, and moves the focus to the input after the error is rendered.
Typing in the input or ticking the box clears it. Nothing else is checked in the page (principle 2).
([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification))

**NS4c.5 The request.** Save on a dirty section sends exactly one `PUT /api/settings/gateway.listen` (or
`/api/settings/node.engine-ports`) with `Content-Type: application/json` and the body
`{"value": <"" when ticked, else the trimmed text>, "expected": <the base: the read's value, "" for null>}`
(120 s limit, `fe/DESIGN.md` 7). While it runs the status says `save-saving`, Save is `aria-disabled`,
the box and input stay editable and what is typed meanwhile is kept. A second click sends nothing.

**NS4c.6 Saved.** On 2xx the sent value becomes the base (the section turns clean unless the user typed
meanwhile), then the page sends one `GET /api/settings` and takes from it only this section's row (its
input, if still clean, the notes) and the gateway's state; the other section keeps what it shows and
what is typed in it. The status then says, `{0}` being the fresh row's `effective`:
Gateway, state `active`, `activating` or `reloading`: `settings-gateway-saved-restarting`; any other
state: `settings-gateway-saved-stopped`; Instances: `settings-range-saved`. If that read fails or has no
`effective`: `save-saved`. The focus stays on Save. ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**NS4c.7 A refusal under its field.** A 422 puts its text under the section's field (whatever `field`
says: each section has one), as FieldError `role="alert"`, with `aria-invalid="true"` and the error id in
`aria-describedby` on the box when ticked (and enabled: `fe/DESIGN.md` 5.2 Field, Error, 2026-12-11), else on the input, and the focus moved there after the text is
rendered; the status is emptied. Texts by key: `node-listen-invalid` `api-node-listen-invalid`;
`node-port-in-engine-range` `api-node-port-in-engine-range`; `node-listen-unavailable`
`api-node-listen-unavailable`; `bff-port-in-use` `settings-port-held-bff`; `address-in-use`
`settings-port-held-instance` (the name as sent); `gateway-not-installed` `api-gateway-not-installed`;
`engine-ports-invalid`: in the Instances section `settings-range-invalid`, in the Gateway section
`api-engine-ports-invalid`; `engine-ports-hold-component` `api-engine-ports-hold-component` with `{1}`
`settings-holder-bff` for `private-ai-bff`, `settings-holder-gateway` for `private-ai-gateway`, any
other service as sent; any other key `api-other` with the key. An edit of the box or input clears it.
([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification), [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion))

**NS4c.8 Other failures, in the section's alert.** The text in the section's `p[role="alert"]` after
the status, the field unmarked, the typed value kept: 401 `session-ended-retry` with a Sign in button
(`session-sign-in`) after it, which opens the sign-in dialog in place (`SignIn` `inDialog` in `Dialog`,
as `InstancePage` does, 43b); signed in as the same user the alert goes, the typed value is kept and
the focus returns to the section's Save; another user: the page reads again (the App's `onRenewed`
answers false). Cancel returns the focus to Sign in. 403 `session-not-administrator`:
`onSignedOut('revoked')`. 503 `api-client-unavailable`. 504 `write-timeout`, then one
`GET /api/settings` as in NS4c.6 (the write may have landed). 502 `client-service-failed` on the
Gateway: `settings-gateway-restart-failed`, the sent value becomes the base, then one read as in
NS4c.6. Anything else (a 4xx/5xx with no known key, a malformed body, a network failure, the time
limit): `request-failed`. A section that turns clean by an edit loses an alert that has no button,
silently and without moving the focus (`fe/DESIGN.md` 5.2, Save bar).
([3.3.7](https://www.w3.org/TR/WCAG22/#redundant-entry), [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**NS4c.9 Changed elsewhere (409).** On 409 `node-setting-changed` the status says `save-rebasing` and
the page sends one `GET /api/settings`. The fresh row's `value` becomes the base (`""` for null); the
box and input keep what the user set. Then:
- the user's value equals the fresh one: the section is clean, the status says `settings-rebased-clean`;
- it differs: under the input (`fe/DESIGN.md` Clash line) the `p.field-elsewhere` with id
  `settings-gateway-elsewhere` (or `settings-range-elsewhere`) says `field-changed-elsewhere` with the
  fresh value in `.mono`, or `field-changed-elsewhere-unset` for null, then the button
  `field-use-elsewhere` named `field-use-elsewhere-for` with the legend; the line's id is in the
  `aria-describedby` of the enabled box and input; the section's alert says `settings-rebased` (normal
  text colour, not an error: no `aria-invalid`); the focus moves to the field's first enabled control
  (the box);
- the read fails: the alert says `settings-rebase-failed`, the base unchanged.

The notes follow the fresh row. Use this value sets the box and input to the fresh value (null: ticked;
else unticked with the value), removes the line and the alert, and focuses the box. A later edit that
makes the section clean also removes the line.

**NS4c.10 Keyboard and screen reader.** Tab order in a section: box, input (when enabled), Use this
value (when shown), Save, Sign in (when shown); nothing else in the section takes focus. No key
shortcut; Enter in the input does not save ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input): the button
does). A screen reader hears, on the box: "Address, group, default, checkbox, checked/not checked"; on
the input, its name and value, then the error or clash line when present; on Save, "Save address" (and
"dimmed/unavailable" while clean); the status line's outcome is announced politely, the errors and the
alert at once ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)).

**NS4c.11 Layout** (the designer's review measures it; jsdom does not). At 1280 and 320 px, light and
dark, in the three engines: the Save button's left edge and the status line's left edge equal the
control row's left edge, the box's (552 px and 16 px, within 1 px); Save is 12 px under the item above it (within 1 px)
and as wide as its words; a long refusal or IPv6 value wraps inside the control column with no sideways
scroll at 320 px; Use this value keeps its own width. The page's existing 3 `h2` stay.
([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum))

**NS4c.12 The UX check** (`fe/ux/check.js`, `fe/ux/stub.py`). The stub's rows carry `default`; a new
`settingsput=` key scripts `PUT /api/settings/{setting}`: `ok` (stores the value: the next read
answers it, `effective` the value or the default), `hold` (422 `engine-ports-hold-component`
`["23590-23610", "private-ai-bff", "23601"]`), `unavailable` (422 `node-listen-unavailable` with the
sent value), `conflict` (409 `node-setting-changed`, and the stored gateway line becomes
`0.0.0.0:23650`), `down` (503 `client-unavailable`). Amend the states that read a `dl` in a now
editable section: `settings-network` (`main dl.assets` count 1, `main fieldset` count 2, the
`(default)` mark gone with the range's `dd`), `settings-network-no-gateway` (`main dl.assets` count 1,
`main fieldset` count 1), `settings-network-refused` (the range's Notice inside its fieldset, no
`dd.muted`; `notice-spacing` then skips it). Add:
1. `settings-network-edit`: `settings=ok`; the two fieldsets, the range's box checked and its input
   disabled with `23620-23699`, both Saves `aria-disabled`.
2. `settings-network-gateway-saved`: `settings=gwactive&settingsput=ok`; fill `#settings-gateway-control`
   with `0.0.0.0:23610`, click `#settings-gateway-save`, wait for the status with
   `settings-gateway-saved-restarting`.
3. `settings-network-range-refused`: `settingsput=hold`; untick `#settings-range-box`, fill
   `23590-23610`, click `#settings-range-save`, wait for `#settings-range-error`; probe the focus on
   `#settings-range-control`.
4. `settings-network-gateway-unavailable`: `settingsput=unavailable`; fill a long IPv6 address
   (`[fd12:3456:789a:1::abcd]:23610`), save, wait for `#settings-gateway-error` (the wrap at 320 px).
5. `settings-network-clash`: `settingsput=conflict`; fill `0.0.0.0:23610`, save, wait for
   `#settings-gateway-elsewhere` and the alert with `settings-rebased`; probe `clash-geometry`.
6. `settings-network-save-alert`: `settingsput=down`; fill, save, wait for the section's alert with
   `api-client-unavailable`.

Tests that change: `SettingsNetwork36.test.tsx` (NS3.6 and NS3.7 read the gateway's and the range's
`dd`), `SettingsRefocus.test.tsx` if it counts the page's buttons; `App.tsx` passes `onDirty` and
`onRenewed` to the page. Code: `SettingsNetwork.tsx`, `Settings.tsx` (`settingIn` reads `default`),
`Field.tsx` (`DefaultBoxField` gains a slot for children after the control row, inside the fieldset,
and the error id on the box when ticked), `index.css` (Save's `justify-self` and margin, the empty
status line), `en_US.json`; `crates/bff/src/node.rs` (`default`).

Clicks from the Overview: Network (1 at 1280; Menu then Network at 320: 2), type, Save (2; 3 at 320).

## 6. Out of scope

`web.listen` (NS5), the models folder (NS6), the gateway switch (NS7), a link from the Gateway page's
Address row to Network (brief 36's NS7 sketch; proposed next), the appended "Set it in Settings >
Network." on the create's `api-engine-ports-invalid` (brief 36 NS4 sketch: proposed next, now that the
fix is on the web), polling the gateway's state after a save, sizing the inputs to their content.

## 7. Open for the coordinator

1. Decision 1 differs from the coordinator's "the Save bar": confirm per-section saves (recommended,
   and already the map's rule) before the tester starts.
2. The bff's 422 body names its array `args` (the contract), not `values`.
3. NS4b's open call matters more with a Default box, which makes "use the default" one click: the
   manager writes an empty `gateway.listen` without judging the default `127.0.0.1:23600` against the
   engines' range, the web UI's port and the instances, so a ticked box can save a gateway that then
   cannot bind. Recommended: judge the default on an empty value, as `node.engine-ports` already does.
