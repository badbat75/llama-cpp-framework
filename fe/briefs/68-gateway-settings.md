# Brief 68: Settings > Gateway, the keyless warning (NK4) and one Save for its settings (GQ5)

Two slices on the same page, `#/settings/gateway` (`fe/src/SettingsGateway.tsx`):

- **NK4** (criteria `68 NK.n`): while the node has no API key the page says what that means: a
  persistent warning when the gateway is on and listens on the network, a calm note when it listens on
  the server machine only, and a last-key delete that says what follows.
- **GQ5** (criteria `68 GQ.n`): the gateway's address (brief 66a's Bind choice and Port, today on
  Settings > Network) moves to this page with four number fields (in flight, queue length, queue wait,
  body size), all written by one Save as one `PUT /api/settings/gateway`. Settings > Network loses its
  gateway section.

Either slice can land first; each criterion says what it assumes of the other. Prefixes checked:
`grep -rn "68 NK\|68 GQ" fe/src` finds nothing (2026-12-11).

Grounded in (read 2026-12-11, HEAD 6999c8c6 plus the uncommitted NK2 and 66b work in the tree):
- `ARCHITECTURE.md` "No key, no header", point "Telling the user" (lines ~7455 to 7471): `open` is
  `"no"` (a key exists, the record does not parse, or the gateway is not installed), `"loopback"` (no
  key, every address loopback) or `"network"` (no key, any other address, or one the manager cannot
  resolve); the warning while `"network"` and the unit enabled, beside the switch and the address,
  naming the two ways out, gone by itself; `"loopback"` said without alarm; the last key's delete
  confirmation says the gateway then answers without a key, and to the network when it listens
  there. User decisions (2026-12-11): keyless on the network allowed with the warning; deleting the
  last key allowed with that confirmation; a key sent while the node has none is ignored, the request
  served (so a client still sending the deleted last key keeps working).
- `ARCHITECTURE.md` "Waiting for a place (GQ1)", GQ2 part (lines ~7560 to 7616): the table of the
  five fields (`bind`+`port`, `inFlight` 1 to 1024 default 32, `queueLength` 0 to 4096 default 256,
  `queueWait` 1 to 3600 s default 30, `bodySize` 1 to 1024 MiB default 32), the value (absent keeps
  the line, `null` removes it, `bind` and `port` together), one atomic write, one restart of an active
  gateway, the first refusal answered with its `field`, the section revision; "The web place";
  coordinator's decision: the page shows the memory cost (in flight x body size).
- The bff today: `GET /api/settings` (`crates/bff/README.md` line 160) answers `gateway`
  `{installed, enabled, state}`; NK2 adds `open` to it (`pai_core::client::GatewayUnit.open`, in the
  tree as a stub). `GET /api/gateway/enabled` (the 5 s poll, `crates/bff/src/node.rs` 780 to 816) and
  the `PUT`'s 200 (line 874) answer `{installed, enabled, state}` from the same `node_settings()`
  read, **without `open`**. GQ3 (not built) adds the `gateway` row and `PUT /api/settings/gateway`.
- The page code: `SettingsGateway.tsx` (Switch, poll every 5 s, stale line, Value list Source /
  Address with "Change on Network" / Client base URL, exposure line, Notice, `GatewayKeys`),
  `SettingsNetwork.tsx` (Web UI section, `GatewayBindSection` when installed, port range; reads
  `/api/node/interfaces` at arrival), `GatewayBindSection.tsx` (the 66a section: Bind choice, Port,
  Save address, public confirm, 422 table `refusal422`, 409 clash, 204 read-back),
  `BindChoice.tsx`, `SaveSection.tsx`, `GatewayKeys.tsx` and `RowDelete.tsx` (`RowConfirm`).
- `fe/DESIGN.md` 5.2: Switch, Field, Default box, Unit, Hint, Error, Notice, Section save, Clash
  line, Confirm in place, Bind choice, Stale state line; 6 (states; Live state: the poll may not read
  `GET /api/settings`, which renews the session); principles 6 to 14.
- `pai-config` / `pai`: NK3 prints the same warning after `gateway on`, `key delete` and
  `node set gateway.listen`; GQ4 adds `pai node set gateway --bind --port --in-flight --queue-length
  --queue-wait --body-size` and prints the figures in `node show`. Neither is built: section 0 asks
  that the words match.

## 0. Before this brief can be built (for the coordinator)

1. **NK2 must relay `open` on the poll and the Switch's answer too**, not only on `GET /api/settings`:
   `"open": gateway.open` in `gateway_enabled_read` and in the `PUT /api/gateway/enabled` 200
   (`node.rs` ~811 and ~875; both already hold the `GatewayUnit`). Reason: the page may not poll
   `GET /api/settings` (it renews the idle deadline: `fe/DESIGN.md` 6, Live state), so without the
   field the warning could only change at the page's arrival, and "it clears on its own" would fail
   for a key made with `pai key create`. One bff test per route. If this is refused, 68 NK.4 falls
   back to the arrival read and the page's own writes only; say so in the slice.
2. **NK4 and NK5 ship in one deploy**, or the page says "open" while the gateway (before NK5)
   refuses every request with no key. The last key's new question (68 NK.7) states NK5's behaviour.
3. **One wording with `pai`** (principle 1): NK3's warning and GQ4's `node show` labels use the words
   of section 6 (or the reverse; one source).
4. **66b is in progress in the same files** (`SettingsNetwork.tsx`, `fe/src/test/bindSection.ts`,
   `BindChoiceWeb66b.test.tsx` uncommitted): GQ5 starts after 66b is committed.
5. GQ5 needs GQ3 built (the `gateway` row, `PUT /api/settings/gateway`, `field` on every 422).

## 1. Decisions (designer's, with the reason)

1. **The open region sits right under the Switch's lines**, before the Value list and the settings
   section, once on the page. It is next to the Switch (principle 10: the state beside the control
   that changes it) and directly above the address it is about; one place serves both, so no second
   copy beside the address.
2. **The warning carries the first way out as a button, "Create a key"**, which opens the keys
   card's create form and puts the focus in its name field. At 320 px the keys card is below the
   settings section (about 1500 px further down, estimated from the Network page's sections); the
   button makes the fix one click (principle 7, 12). The second way out, localhost only, is the Bind
   choice right below (after GQ5) or the existing "Change on Network" link (before GQ5): named in the
   text, no second button, since saving an address is not one click and must not be.
3. **The settings use a Section save, not a Save bar.** The page holds three things that write on
   their own (the Switch at once, the keys card per key, the settings by one Save); a sticky Save bar
   would read as saving the Switch and the keys too. The Section save (`fe/DESIGN.md` 5.2) is the
   page family's pattern (Network, the instance page's Address); this brief widens it to several
   fields under one Save (`fe/DESIGN.md` 5.2 Section save, "Several fields, one write", added with this brief). Deviation from principle 6 (actions at
   the top): accepted for the same reason Network's sections accepted it.
4. **The Save's verb says the restart**: "Save and restart gateway" while the gateway runs, "Save
   gateway settings" otherwise, plus one note before it. The consequence is in the thing clicked, not
   only in a line above it (WCAG 3.3.4 is not required here; this is a preference that costs one
   string). No confirm group for the restart: the user asked for a warning before the click, and the
   public-address confirm (66a decision 5) stays the only question.
5. **The four figures use the Default box** (`fe/DESIGN.md` 5.2): ticked, the line is absent and the
   default applies, which is exactly the API's `null`; the row gives `value` (the line) and
   `effective`. Same pattern as Network's port range.
6. **The memory line is computed live from the boxes** (the effective figure where a box is ticked), **[Superseded: a ticked field counts its default, not the figure in use; see `fe/DESIGN.md` "Default box" and brief 133.]**
   as the Bind choice's reach line follows the selection: it answers "what does this cost" while the
   user types, not after the save.
7. **The last key's delete** keeps the Confirm in place and adds one Notice between the question and
   the buttons; its question changes too, because today's text ("Every client that sends it is
   refused within 5 seconds") would be false for the last key (a key sent while there is none is
   ignored).

## 2. NK4: the keyless warning (criteria 68 NK)

### 2.1 What the user sees

At 1280 px, the page today and after this slice (new parts marked +):

```
Gateway                                              (h1)
The OpenAI-compatible gateway in front of ...        (p.intro)
[==o] On    ● Running                                (Switch row)
                                                     (stale line, empty)
On starts the gateway now and at every boot; ...     (hint)
                                                     (status, note, alert places)
+ ┌──────────────────────────────────────────────┐   (#settings-gateway-open, role=status)
+ │ ⚠ No API key, and the gateway listens on the  │   (Notice, triangle-alert)
+ │   network: anyone who reaches its address ... │
+ └──────────────────────────────────────────────┘
+ (Create a key)                                     (.secondary, --space-2 below the Notice)
Source        This node's manager                    (Value list, as today)
Address       0.0.0.0:23600  Change on Network
Client base URL  http://.../v1 [copy]
...
API keys                                             (h2, card)
```

At 320 px the same column, the Notice wrapping beside its icon (Notice rule), the button at its own
width. No sideways scroll (1.4.10).

### 2.2 Criteria

- **68 NK.1, the region.** While the gateway is installed, the page holds one
  `div#settings-gateway-open` with `role="status"`, always in the DOM (empty when there is nothing to
  say, taking no space), placed right after the alert place of the Switch (after
  `#settings-gateway-alert`'s place, before `dl.assets`). The not-installed view has no region.
  ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages): a region present before its text changes
  is announced; a region added with its text is not.)
- **68 NK.2, network and on: the warning.** While the last known `open` is `"network"` and the
  Switch shows on (`enabled` true), the region holds one Notice (`p.notice`, `triangle-alert` icon,
  one `span` of text) with `settings-gateway-open-network`, then one `button.secondary`
  `#settings-gateway-open-create` "Create a key" (`settings-gateway-open-create`), `--space-2` below
  the Notice. Not `--danger`: it is the user's allowed choice, a warning
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color): the icon and the words carry it, not the
  colour).
- **68 NK.3, loopback: the calm note; network and off: the line before the click** (user,
  2026-12-11). While `open` is `"loopback"` (on or off), the region holds one `p.intro`
  `#settings-gateway-open-note` with `settings-gateway-open-loopback`, no icon, no button. While
  `open` is `"network"` and the Switch shows off, the region holds one `p.intro`
  `#settings-gateway-open-note` with `settings-gateway-open-network-off` (plain, no icon, no button:
  nothing is open yet), and that id is added last to the Switch's `aria-describedby`
  (`settings-gateway-state settings-gateway-hint settings-gateway-open-note`), so a screen reader
  hears it on the Switch before turning it on
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)); in every other state the Switch's
  description is today's. Turning the Switch on swaps the line for NK.2's warning in the same region
  (said once, NK.1). While `open` is `"no"`, absent, or any other value, the region is empty.
  `open` needs no unit state: the manager computes it from the record and the address alone
  (`"no"` only for a key, an unparsable record or no gateway installed; `ARCHITECTURE.md` "Telling
  the user"), so an off gateway with no key on `Bind = all` answers `"network"`; the bff sends it as
  `gateway.open` in `GET /api/settings` (NK2) and, per section 0.1, as `open` in `GET` and the
  `PUT` 200 of `/api/gateway/enabled`.
- **68 NK.4, it follows by itself.** `open` is read from: the arrival `GET /api/settings`
  (`gateway.open`); every poll answer of `GET /api/gateway/enabled` and the Switch's `PUT` 200 that
  carries `open` as a string (section 0.1; an answer without it keeps the last known value); and,
  after GQ5, the Save's read-back. After the keys card's delete 204 and after its Done (the new key's
  panel closed), the page runs one poll read at once (not waiting 5 s), so the warning appears after
  the last key's delete and goes after the first key's creation within that read. A change of the
  region's content is said once by the region (NK.1); nothing moves the focus, except NK.5's own press.
- **68 NK.5, Create a key.** Pressing `#settings-gateway-open-create` opens the keys card's create
  form exactly as its `+` does (61 GK.6, GK.7) if it is closed and no one-time panel shows, scrolls
  it into view and puts the focus in its name input (`#gateway-key-name`). With the form already open
  it only moves the focus there; with the one-time panel showing (a key was just made, so the warning
  is about to go) it moves the focus to the panel's Copy (`#gateway-key-copy`). The `+` keeps its own toggle; this button
  never closes the form. ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
  [3.2.2](https://www.w3.org/TR/WCAG22/#on-input): the focus moves only on the press.)
- **68 NK.6, before GQ5** the existing exposure line after the Value list stays as it is (loopback /
  `settings-gateway-network`); it says who reaches the address, the region says that no key is asked.
  After GQ5 that line goes (68 GQ.1).
- **68 NK.7, the last key's question.** When the keys card shows exactly one row, that row's delete
  confirm asks `gateway-key-delete-last-question` (`{0}` name, `{1}` id) in place of
  `gateway-key-delete-question`, and holds one Notice (`triangle-alert`) between the question and the
  buttons: `gateway-key-delete-last-network` when the gateway's saved address reaches beyond the
  machine, else `gateway-key-delete-last-loopback`. "Beyond the machine": the row's `bind` is not
  `localhost` (`all` or any interface name), or, for a row with no `bind` (an unconverted value), its
  `effective` is not a loopback address (`Settings.tsx` `loopback`). Not tied to the Switch: a gateway
  switched off answers the network as soon as it is switched on. The Notice is in the group's
  `aria-describedby` (as brief 57's move confirm), so it is heard with the question
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)). `RowConfirm` gains an optional
  `notice` (text) rendered so; a list that passes none renders as today. The verb stays Delete
  (`.primary.danger`), Cancel keeps the focus (22 D4.4).
- **68 NK.8, what does not change.** The Switch (but for NK.3's description), its poll cadence, the stale line, the keys card's
  other states and every existing id stay as they are; with two or more keys the delete confirm is
  today's.
- **68 NK.9, the UX check** (section 8) passes with the new states, axe clean, no sideways scroll, in
  the three engines at 1280 and 320 px, light and dark.

Clicks from the Overview to close an open gateway with a key: Settings > Gateway (1, the nav), Create
a key (2), type a name, Create (3): one under today's count, which needs a scroll to the card's `+`.

## 3. GQ5: one Save for the gateway's settings (criteria 68 GQ)

### 3.1 What the user sees

Settings > Gateway after GQ5, at 1280 px (field grid: label column, control column, as every
Settings section):

```
Gateway                                                     (h1)
intro, Switch row, stale line, hint, status/note/alert,
open region (NK4)
Source           This node's manager                        (Value list: two rows now)
Client base URL  http://192.168.1.10:23600/v1 [copy]

Address and limits                                          (h2)
Where the gateway listens and how much it takes on. ...     (p.intro)
Listens on       (o) All interfaces                          (Bind choice, 66a, unchanged)
                 ( ) Only these  [x] localhost ...
                 Reachable only from the server machine.     (reach line)
Port             [ 23600 ]
Requests in flight  [x] default [   32 ] requests            (Default box, input, unit)
Queue length        [x] default [  256 ] requests
                    No queue: ... (only while the box holds 0)
Queue wait          [x] default [   30 ] s
Body size limit     [x] default [   32 ] MiB
                    Memory for request bodies, at most: 1 GiB (32 requests of up to 32 MiB each).
                    The gateway is running: saving restarts it ... (only while it runs)
                    (Save and restart gateway)                (.secondary.section-save)
                    status line / alert

API keys                                                    (h2, card, unchanged)
```

Each number field has its About hint (bounds and default, section 6). At 320 px the label column
stacks above the control as every Field; the Default box, the input (basis `4rem`, at most `10ch`)
and the unit stay on one line (Unit rule); the memory line, the restart note and Save follow at full
width. No sideways scroll.

Settings > Network after GQ5: Web UI (h2) then Instances (h2), the gateway's section gone; the page's
intro and its other sections unchanged.

### 3.2 Criteria

- **68 GQ.1, the move.** Settings > Gateway shows, after the Value list and before the keys card, one
  section: `h2` `settings-gateway-settings-title`, `p.intro` `settings-gateway-settings-intro`, the
  Bind choice and the Port of brief 66a with every rule of brief 66 sections 2.1 to 2.5 (the
  interface read at the page's arrival with its pending, failed and Read again states, the
  unconverted-value Notice, the reach line, the public-address confirm), then the four fields of
  GQ.2. The Value list loses its Address row and the "Change on Network" link
  (`settings-gateway-address-change`), keeping Source and Client base URL; the exposure line after the
  list goes (the reach line says it, live). Ids take the prefix `gateway-settings` (the page already
  owns `settings-gateway-hint`, `-status`, `-alert`, which the moved section's `${id}-hint` and
  friends would collide with): `gateway-settings-mode-all`, `gateway-settings-box-0`,
  `gateway-settings-port-control`, `gateway-settings-save`, and per figure
  `gateway-settings-<field>-box` and `-control` with `<field>` `in-flight`, `queue-length`,
  `queue-wait`, `body-size`. The section is absent in the not-installed view (62 GE.7's rule).
- **68 GQ.2, the four fields**, in this order, each a Field `fieldset` with a Default box
  (`field-default`), a text input `inputmode="numeric"`, its unit after it (first id of the input's
  `aria-describedby`, `fe/DESIGN.md` Units), and its About hint:

  | Field | Label key | Unit | Bounds | Default | Row member |
  | --- | --- | --- | --- | --- | --- |
  | `inFlight` | `settings-gateway-in-flight` | `settings-gateway-unit-requests` | 1 to 1024 | 32 | `gateway.inFlight` |
  | `queueLength` | `settings-gateway-queue-length` | `settings-gateway-unit-requests` | 0 to 4096 | 256 | `gateway.queueLength` |
  | `queueWait` | `settings-gateway-queue-wait` | `s` (literal unit) | 1 to 3600 | 30 | `gateway.queueWait` |
  | `bodySize` | `settings-gateway-body-size` | `MiB` (literal unit) | 1 to 1024 | 32 | `gateway.bodySize` |

  Loaded: a member whose `value` is absent or `null` has its box ticked and the input disabled
  showing `effective`; a `value` unticks the box and fills the input. The bounds and defaults are the **[Superseded: a ticked field shows its default, not the figure in use; see `fe/DESIGN.md` "Default box" and brief 133.]**
  page's constants from the architecture's table (the row carries no bounds); the server checks
  again (principle 2).
- **68 GQ.3, the live lines.** While the queue length's input holds `0` (unticked), one `p.intro`
  `settings-gateway-queue-off` shows under that field, in its input's `aria-describedby`. After the
  body size field, one `p.intro#gateway-settings-memory` shows `settings-gateway-memory` with `{0}`
  the product of the in-flight and body size figures (each the box's effective figure when ticked, **[Superseded: a ticked field counts its default, not the figure in use; see `fe/DESIGN.md` "Default box" and brief 133.]**
  the input's number when unticked) formatted as below, `{1}` the in-flight figure, `{2}` the body
  size; while either input does not hold a whole number in its bounds it shows
  `settings-gateway-memory-incomplete`. It is in the `aria-describedby` of both inputs, not a live
  region (it follows typing: [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages) asks no
  announcement for a change the user makes). Format of `{0}`: under 1024 MiB `<n> MiB`; under
  1 048 576 MiB `<n> GiB`; else `<n> TiB`, `<n>` rounded to one decimal with a trailing `.0` dropped
  (32 x 32 = `1 GiB`, 1024 x 1024 = `1 TiB`, 10 x 50 = `500 MiB`, 48 x 32 = `1.5 GiB`); units stay
  in the code (`AGENTS.md`: units are not strings). Past the node's RAM it becomes a Notice: 68 GQ.13.
- **68 GQ.4, the restart note and the verb.** While the gateway's state (the page's unit, as the
  Switch shows it, following the poll) is `active`, `activating` or `reloading`, one `p.intro`
  `#gateway-settings-restart-note` `settings-gateway-restart-note` shows right before Save and is in
  Save's `aria-describedby`, and Save reads `settings-gateway-settings-save-restart`; otherwise no
  note and Save reads `settings-gateway-settings-save`. Save is a `.secondary.section-save` at its
  own width, `--space-3` under the item above it, `aria-disabled` while the section is clean or a
  save runs (Section save).
- **68 GQ.5, dirty and what is sent.** The section is dirty when any control's state differs from
  the state it loaded in (Bind choice and Port as 66 section 2.2; a figure's box or input). The page's
  unsaved-changes guard counts it (`useWarnOnLeave`, `useDirtyReport`: App passes `onDirty` to
  `SettingsGateway` as it does to `SettingsNetwork`). Save sends one
  `PUT /api/settings/gateway` `{"value": {...}, "expected": <the gateway row's revision>}` whose
  value holds only what changed: `bind` and `port` together when either changed; a figure whose box
  was unticked and is now ticked as `null`; a figure unticked with a number different from the loaded
  state (or loaded ticked) as that number. Nothing else; never `gateway.listen`.
- **68 GQ.6, the page's checks before the send**, first in page order taking the focus, all marked at
  once: the Bind choice and Port checks of 66a (`bind-error-choose`, `bind-error-none`,
  `field-error-required`, `field-error-port`); an unticked figure that is empty
  `field-error-required`; not a whole number within its bounds `field-error-number` with the bounds.
  Each error under its field with the marks on the control that takes the focus (`fe/DESIGN.md`
  Error); the section's alert says `save-invalid`; nothing is sent
  ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
  [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)). Then the public-address confirm of 66a
  when the choice includes one and the address changed (133.26; its verb `settings-gateway-confirm-save`), else the send.
- **68 GQ.7, saving and saved.** While the PUT runs: status `save-saving`, Save `aria-disabled`, the
  controls editable, the page's poll paused (an action of the page, 59 GL.3). A 204: the page reads
  `GET /api/settings` once; the read's row and revision become the base (the section turns clean), the
  Value list's Client base URL and the open region follow the read, and the status says
  `settings-gateway-settings-saved-restarting` when the read's unit is `active`, `activating` or
  `reloading`, else `settings-gateway-settings-saved-stopped`. A read that fails keeps the sent values
  as the base, says `save-saved`, and reads the row again for its revision (66a's rule). The poll
  resumes 5 s later; the restart shows in the Switch's state as the poll sees it.
- **68 GQ.8, refusals (422).** Each refusal lands under the field its `field` names and takes the
  focus there, nothing saved, the other fields as the user left them: `bind` and `port` with 66a's
  key table (`refusal422`, unchanged texts); `inFlight`, `queueLength`, `queueWait`, `bodySize` with
  `api-gateway-in-flight-invalid`, `api-gateway-queue-length-invalid`,
  `api-gateway-queue-wait-invalid`, `api-gateway-body-size-invalid` (`{0}` the refused value). A
  refusal with a key the page has no text for lands under its `field` with `api-other`. A 422 with no
  `field`: `gateway-setting-invalid` in the section's alert (`api-gateway-setting-invalid`);
  `gateway-not-installed` takes the page to the not-installed view, as the Switch's 422 does (58
  GS.8). ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification))
- **68 GQ.9, changed elsewhere (409 `node-setting-changed`).** The page reads `GET /api/settings`,
  takes its row as the base and keeps the user's edits. A field the user edited whose fresh value
  differs from both the old base and the user's value shows the Clash line under it
  (`field-changed-elsewhere` with the fresh value and its unit, or `field-changed-elsewhere-unset`;
  "Use this value" named `field-use-elsewhere-for` with the field's label); the address clashes as
  one field under Port, as 66a does. The section's alert (normal colour) says `save-rebased-clash`
  with the clashing labels, the first clashing field's first control taking the focus; with no clash
  left `save-rebased-clean` in the status; a failed read `settings-rebase-failed` in the alert. A
  field the user did not edit takes the fresh value silently.
- **68 GQ.10, other failures**, in the section's alert, the values kept: 401 `session-ended-retry`
  with the Sign in button (55 NS4c.8); 403 ends the session; `client-unavailable`
  `api-client-unavailable`; `client-timeout` `write-timeout` then the row read again;
  `client-service-failed` `settings-gateway-restart-failed` (the file was written: the sent values
  become the base, the row read again); a network failure or any other answer `request-failed`.
  **The poll while the section is dirty**: a 401 or 403 answer stops the poll and changes nothing on
  the page (the user's edits stay); the next Save meets the 401 with its Sign in, after which the poll
  resumes (`fe/DESIGN.md` 6, Live state, as amended).
- **68 GQ.11, Settings > Network.** No gateway section, whatever the node: Web UI then Instances;
  `GatewayBindSection` is no longer rendered there (the module moves to the Gateway page or is
  replaced; the coder's choice). The page's interface read stays for 66b's Web UI choice. The keys
  that no code reads after the move go from `en_US.json` (checked by grep, at least
  `settings-gateway-intro`, `settings-gateway-save`, `settings-gateway-bind-saved-restarting`,
  `settings-gateway-bind-saved-stopped`, `settings-gateway-address-change`), and the old key
  `settings-gateway-saved-restarting` / `-stopped` only if unused.
- **68 GQ.12, the UX check** (section 8) passes with the new and moved states, axe clean, no
  sideways scroll, in the three engines at 1280 and 320 px, light and dark; the review measures the
  Default box, input and unit on one line at 320 px, and Save `--space-3` under the restart note.
- **68 GQ.13, the memory line past the node's RAM** (user, 2026-12-11). At the page's arrival, after
  its `GET /api/settings`, the page reads `GET /api/node/devices` once (not polled: it is a page
  read that moves the idle deadline, which `fe/DESIGN.md` 6 forbids only to a poll) and keeps
  `ramMib`, the node's total RAM in whole MiB (`crates/bff/README.md` "The compute devices"). While
  the memory line has a figure (GQ.3) and that figure in MiB (in flight x body size) is **greater
  than** `ramMib`, the same `#gateway-settings-memory` element is drawn as a Notice (`p.notice`,
  `triangle-alert`, one `span`) holding `settings-gateway-memory-over-ram` (`{0}` to `{2}` as GQ.3,
  `{3}` the RAM in the same MiB / GiB / TiB format), still in both inputs' `aria-describedby` and
  still not a live region; at or under it, the plain line. No comparison, the plain line only, while
  the read is pending, failed, answers a non-200 or a body without a whole `ramMib`, or answers
  `ramMib` 0 (the host's "no figure"): the read's failure says nothing of its own and blocks nothing,
  a 401 or 403 of it is handled as the poll's (GQ.10). Nothing refuses the save: the figures are the
  administrator's (`ARCHITECTURE.md` "What the bounds allow"). The read can take long on a cold
  manager (its first GPU probe, bound 35 s; later reads answer from the manager's kept probe), which
  is why nothing waits on it. Not colour alone: icon, border and words
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).

Clicks from the Overview to change the gateway's queue length: Settings > Gateway (1, the nav),
untick default and type (2), Save (3). The address change drops from Network + Gateway (two pages)
to one.

## 4. States, both slices

| State | What shows | Key |
| --- | --- | --- |
| Loading | the Settings page's loading (unchanged, `SettingsPage`) | as today |
| Read failed | the Settings page's failure with Read again (unchanged) | as today |
| Not installed | intro and `settings-gateway-not-installed` only: no region, no section | as today |
| Interfaces pending / failed | the Bind choice's 66 section 2.3 lines, Read again | 66's keys |
| open `network`, on | warning Notice and Create a key | `settings-gateway-open-network`, `settings-gateway-open-create` |
| open `network`, off | plain line under the Switch, in its description | `settings-gateway-open-network-off` |
| open `loopback` | calm note | `settings-gateway-open-loopback` |
| open `no` / absent | region empty | |
| Last key's delete | its question and Notice | `gateway-key-delete-last-question`, `-network` / `-loopback` |
| Clean section | Save `aria-disabled` | |
| Dirty | Save active; unsaved-changes guard | |
| Gateway running | restart note; Save says restart | `settings-gateway-restart-note`, `settings-gateway-settings-save-restart` |
| Check failed | errors under fields, alert | `field-error-*`, `save-invalid` |
| Public address | 66a's confirm group | `bind-public-question`, `bind-public-gateway`, `settings-gateway-confirm-save` |
| Saving | status, Save `aria-disabled` | `save-saving` |
| Saved, restarting | status | `settings-gateway-settings-saved-restarting` |
| Saved, stopped | status | `settings-gateway-settings-saved-stopped` |
| Refused 422 | error under the named field | section 6 `api-gateway-*`, 66a's table |
| 409 | clash lines, alert | `save-rebased-clash`, `save-rebased-clean`, `settings-rebase-failed` |
| Restart failed | alert | `settings-gateway-restart-failed` |
| Memory over the node's RAM | the memory line as a Notice | `settings-gateway-memory-over-ram` |
| RAM read pending / failed / 0 | the plain memory line | `settings-gateway-memory` |
| Restart in progress | status from the save; the Switch's state `Starting` then `Running` from the poll | as today |

## 5. Keyboard and focus order

Page order (Tab): Switch, (Create a key while shown), Client base URL Copy, the section (Bind choice
radios and boxes, Read again when shown, Port input, each figure's About, box, input in table order,
Save, confirm group's Cancel and verb when open, Sign in when shown, a Clash line's Use this value
after its field), then the keys card as today. The confirm and the 409 move the focus as 66a does; a
check or refusal moves it to the first marked control after its words render (55 NS4c.7). Escape
closes a confirm group. Nothing in this brief traps focus or adds a shortcut.
([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard), [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
[2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum): no sticky bar on this page.)

What a screen reader announces: the region's warning or note once when it changes (NK.1); each
number input as "<label>, edit text, <value>, <unit>, <hint if expanded>, memory line" (the exact
words vary by reader, not measured); the status line's Saving / Saved; an alert's text; the restart
note when Save takes the focus (its description).

## 6. Strings (`fe/src/strings/en_US.json`, new keys)

NK4:

| Key | English |
| --- | --- |
| `settings-gateway-open-network` | No API key, and the gateway listens on the network: anyone who reaches its address can use every model, and nothing records who. Create a key, or make the gateway listen on localhost only. |
| `settings-gateway-open-create` | Create a key |
| `settings-gateway-open-network-off` | Switched on, it answers without a key: the node has no API key and the gateway listens on the network. |
| `settings-gateway-open-loopback` | Requests need no key: the node has no API key, and the gateway listens on the server machine only. |
| `gateway-key-delete-last-question` | Delete the API key {0} ({1})? It is the last one: within 5 seconds the gateway stops asking for a key, and clients that still send this one keep working. This cannot be undone. |
| `gateway-key-delete-last-network` | With no key left, anyone who reaches the gateway's address from the network can use every model. |
| `gateway-key-delete-last-loopback` | With no key left, any program on the server machine can use every model without a key. |

GQ5:

| Key | English |
| --- | --- |
| `settings-gateway-settings-title` | Address and limits |
| `settings-gateway-settings-intro` | Where the gateway listens and how many requests it takes on (the [Gateway] section of gateway.ini). One Save writes them together. |
| `settings-gateway-in-flight` | Requests in flight |
| `settings-gateway-in-flight-hint` | How many requests the gateway relays to the instances at once. The next ones wait in the queue.\nDefault: 32. From 1 to 1024. |
| `settings-gateway-queue-length` | Queue length |
| `settings-gateway-queue-length-hint` | How many requests may wait for a place while all are in flight. A request that finds the queue full is refused at once (429).\nDefault: 256. From 0 to 4096; 0 means no queue. |
| `settings-gateway-queue-off` | No queue: a request over the in-flight limit is refused at once. |
| `settings-gateway-queue-wait` | Queue wait |
| `settings-gateway-queue-wait-hint` | How long a request waits for a place before it is refused (429).\nDefault: 30 s. From 1 to 3600 s. |
| `settings-gateway-body-size` | Body size limit |
| `settings-gateway-body-size-hint` | The largest request body the gateway reads; a larger one is refused (413). llama-server itself refuses bodies over 100 MiB, so a limit above 100 only changes which of the two refuses.\nDefault: 32 MiB. From 1 to 1024 MiB. |
| `settings-gateway-unit-requests` | requests |
| `settings-gateway-memory` | Memory for request bodies, at most: {0} ({1} requests of up to {2} MiB each). |
| `settings-gateway-memory-over-ram` | Memory for request bodies, at most: {0} ({1} requests of up to {2} MiB each), more than this node's {3} of RAM. Fully loaded, the gateway could be stopped by the system for lack of memory. |
| `settings-gateway-memory-incomplete` | Memory for request bodies: shown once Requests in flight and Body size limit hold valid numbers. |
| `settings-gateway-restart-note` | The gateway is running: saving restarts it, and requests in progress are cut after 5 seconds. |
| `settings-gateway-settings-save` | Save gateway settings |
| `settings-gateway-settings-save-restart` | Save and restart gateway |
| `settings-gateway-settings-saved-restarting` | Saved: the gateway is restarting with the new settings. |
| `settings-gateway-settings-saved-stopped` | Saved: the gateway is not running; it uses the new settings when it starts. |
| `api-gateway-in-flight-invalid` | Enter a whole number from 1 to 1024 ({0} was refused). |
| `api-gateway-queue-length-invalid` | Enter a whole number from 0 to 4096 ({0} was refused). |
| `api-gateway-queue-wait-invalid` | Enter a whole number of seconds from 1 to 3600 ({0} was refused). |
| `api-gateway-body-size-invalid` | Enter a whole number of MiB from 1 to 1024 ({0} was refused). |
| `api-gateway-setting-invalid` | The manager could not read the settings sent. Reload the page and try again. |

Reused unchanged: `field-default`, `field-error-required`, `field-error-number`, `field-error-port`,
`bind-*`, `settings-port`, `settings-gateway-confirm-save`, `save-saving`, `save-saved`,
`save-invalid`, `save-rebased-clash`, `save-rebased-clean`, `settings-rebase-failed`,
`field-changed-elsewhere`, `field-changed-elsewhere-unset`, `field-use-elsewhere-for`,
`settings-gateway-restart-failed`, `session-ended-retry`, `api-client-unavailable`, `write-timeout`,
`request-failed`, `api-other`. "5 seconds" in the strings is a fixed design figure (the stop's
grace and the key's 5 s window, `ARCHITECTURE.md`), not a measured one.

## 7. Accessibility (WCAG 2.2 AA), beyond the criteria's citations

- Labels and instructions: every number field has a visible label, its unit and its bounds in the
  hint ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)); "Use this value for <label>"
  and the Save verbs contain their visible words ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)).
- Name, role, value: the Default box is a native checkbox; disabled inputs keep their value readable
  (`fe/DESIGN.md` Disabled) ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)).
- The warning is not colour alone: icon, border, words
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color), [1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)
  for the Notice's border as every Notice).
- Reflow at 320 px and text at 200 % with no loss
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text));
  text spacing ([1.4.12](https://www.w3.org/TR/WCAG22/#text-spacing)).
- Error prevention for the deletion of data (the last key):
  the Confirm in place ([3.3.4](https://www.w3.org/TR/WCAG22/#error-prevention-legal-financial-data),
  applied by analogy: the key cannot be restored).
- Target size: every new button is 40 px high (`--control-h`)
  ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).

## 8. Tests and the UX check

### 8.1 Today's tests that change

GQ5 (the address leaves Network):
- `BindChoice66a.test.tsx`: its section helper `section(en('settings-gateway-title'))` on
  `#/settings/network`, `PUT /api/settings/gateway.listen` and `settings-gateway-save` move to
  `#/settings/gateway`, `PUT /api/settings/gateway` with `{value: {bind, port}, expected}`, the
  `gateway-settings-*` ids and `settings-gateway-settings-save(-restart)`; BC.1's order gains the
  four fields; BC.9's saved texts become GQ.7's.
- `BindChoiceGatewayUrl66a.test.tsx`: the URL rules stay, read on the Gateway page (they already
  are); the bind fields come from the `gateway.listen` row as today.
- `BindChoiceWeb66b.test.tsx` (uncommitted): its gateway-section expectations (`PUT_GW`, `gw`
  helper, `settings-gateway-confirm-save`) are dropped or moved; the Web UI's are untouched.
- `SettingsNetwork36.test.tsx`: the gateway heading, intro and address (lines ~103, 294, 367, 433,
  520) go; the page holds Web UI and Instances only, installed or not; the malformed-body case
  "lacking gateway.listen" no longer fails the Network page (it fails nothing there).
- `SettingsNetworkSave55.test.tsx`: the `gateway` cases of `IDS`, `PUT_GATEWAY` and the 55 NS4c
  table for the gateway move to the Gateway page or go; the range's stay.
- `SettingsWebMove57.test.tsx` line ~340: the gateway's port input on Network goes; its clash case
  ("The gateway listens on this port") is reached with the web UI's own port instead.
- `SaveSectionRevisionLO5.test.tsx`: drop the `gateway.listen` row if only the Network section read it.
- `SettingsSystemGateway36b.test.tsx`: the Gateway page's facts lose the Address row and its link;
  its malformed-body cases gain the `gateway` row (a missing or malformed `gateway` row fails the
  Gateway page's read once GQ5 reads it).
- `SettingsGatewaySwitch58.test.tsx`, `SettingsGatewayLive59.test.tsx`, `SettingsGatewayStale63.test.tsx`:
  the sibling order after the hint gains the open region (NK.1) and loses the address row; a test
  that focuses `settings-gateway-address-change` before a 422 (`markGone`) focuses another control.
- `SettingsGatewayMenu62.test.tsx`: GE.7 now reads "Network never has a gateway section".
- `fe/src/test/bff.ts` and `fe/src/test/bindSection.ts`: the settings fixture gains `gateway.open`
  and the `gateway` row; the bind helpers take the section's id.

NK4: `SettingsGatewayKeys61a.test.tsx` (GK.4's question) keeps two keys; one new test pins the
one-key question and Notice. `RowDelete` tests stay (no `notice` passed).

### 8.2 The stub (`fe/ux/stub.py`)

- `gwopen=no|loopback|network` (default `no`): `gateway.open` in `GET /api/settings`, and in
  `GET` and the `PUT` 200 of `/api/gateway/enabled`.
- The `gateway` row in `GET /api/settings` (default: every figure with no line, `effective` the
  defaults, `revision` `"gq1"`); `gwrow=set` gives lines `48`, `0`, `30`, `64`.
- `GET /api/node/devices` gains `ramMib` (default `65536`, 64 GiB); `ram=zero` answers `0`,
  `ram=down` answers 503 `client-unavailable` for that route alone.
- `PUT /api/settings/gateway` scriptable like the existing PUT knobs: `gqput=ok` (204),
  `gqput=inflight` (422 `{key: "gateway-in-flight-invalid", args: ["2000"], field: "inFlight"}`),
  `gqput=clash` (409, then the read answers `queueLength` 512), `gqput=down` (503
  `client-unavailable`); `/__reqs` records the body.

### 8.3 States in `fe/ux/check.js`

New (each at 1280 and 320, light and dark, three engines):
- `settings-gateway-open-network`: `gwopen=network` with `settings=gwactive`; the Notice and
  `#settings-gateway-open-create` in `#settings-gateway-open`.
- `settings-gateway-open-network-off`: `gwopen=network`, gateway off: the plain line
  `#settings-gateway-open-note`, no Notice, no button; the Switch's `aria-describedby` ends with it.
- `settings-gateway-open-loopback`: the calm note, no Notice.
- `settings-gateway-open-create`: click Create a key: the form open, focus in `#gateway-key-name`.
- `settings-gateway-key-delete-last`: one key (`gwkeys=one`, new), the delete opened: the last
  question and the network Notice inside the confirm group.
- `settings-gateway-settings`: the section with its four fields ticked default, memory line `1 GiB`.
- `settings-gateway-settings-running`: `settings=gwactive`: the restart note and Save's restart verb.
- `settings-gateway-settings-set`: `gwrow=set`: unticked boxes, the queue-off line, memory `3 GiB`.
- `settings-gateway-settings-check`: type `5000` in Requests in flight, Save: the error, the alert,
  focus on the input.
- `settings-gateway-settings-refused`: `gqput=inflight`: the error under Requests in flight.
- `settings-gateway-settings-clash`: `gqput=clash` after editing Queue length: the Clash line and
  Use this value.
- `settings-gateway-settings-saved`: `gqput=ok` with `settings=gwactive`: the restarting status.
- `settings-gateway-settings-max`: type 1024 and 1024: memory `1 TiB` as the over-RAM Notice
  (stub RAM 64 GiB), nothing wraps out of the box at 320 px.
- `settings-gateway-settings-ram-unknown`: `ram=zero`, 1024 and 1024 typed: the plain line, no Notice.

Moved or removed: `settings-network-gateway-saved`, `-unavailable`, `-bind`, `-public-confirm`,
`-read-failed`, `-all` move to `settings-gateway-*` names on `#/settings/gateway` with the new ids;
the "clash" state (55 NS4c.9) becomes `settings-gateway-settings-clash`;
`settings-network-no-gateway` stays (its expectations hold for every node now) and one
`settings-network` expectation asserts no gateway `h2`; `settings-gateway` drops its Address `dt`
(`main dt` count 2) and the `instance-address-local` line, and gains the section `h2`.

## 9. Out of scope

- Counting the waiting connections' memory (about 128 KiB each) or the instances' own use of RAM
  in the comparison: the line compares the bodies alone with the node's total RAM, as decided.
- Live changes without a restart, per-model or per-key queues (`ARCHITECTURE.md` "Waiting until asked").
- The CLI's wording itself (NK3, GQ4) beyond section 0.3.
- Any change to the Web UI and Instances sections of Network beyond removing the gateway's.

## 10. Decided by the user (2026-12-11)

1. **The line before the click: yes.** While the gateway is off but would be open to the network
   with no key, one plain line under the Switch says so (68 NK.3,
   `settings-gateway-open-network-off`); the warning proper stays for the gateway switched on.
2. **The memory line past the node's RAM: yes.** When in flight x body size exceeds the node's total
   RAM (`ramMib` of `GET /api/node/devices`), the memory line becomes a Notice (68 GQ.13); the save
   is never refused for it.

No question is open.
