# Brief 36: Settings, the framework's own components (step 13f; slice NS3 in full, NS3b to NS7 sketched)

User, 2026-12-04: a Settings entry in the left navigation, one submenu per category, where an
administrator sets PAI's own components, not the engines: **Network** (the web UI's address, the
gateway's address, the engines' port range), **System** (the models folder) and **Gateway** (on or off).
Moving the web UI asks for confirmation naming the new address, restarts the web service and ends on a
link to the new address.

Grounded in: `ARCHITECTURE.md` "Settings for PAI's own components" (`NodeSettings`, `SetNodeSetting(As)`,
`SetGatewayEnabled(As)`, the checks of an address, the order of a move, slices NS1 to NS8); `fe/DESIGN.md`
2.3 (nav), 5.2 (Value list, Notice, Message, Field, Switch, Confirm in place), 6 (states); the instance
page's Address section (`fe/src/InstanceAddress.tsx`, brief 26 IP6f, brief 35) as the pattern of a
setting saved on its own; About and the node's page (`fe/src/About.tsx`, `NodePage.tsx`) as the pattern
of a page that reads before it writes. `pai` has no `node show|set` yet (it comes with NS4): the web and
the CLI get the same four settings, in the same order, under names that map one to one
(`web-listen` = `web.listen`, and so on). The removed `pai-config` had none of these.

## 1. Decisions

1. **Settings is a group, like Profiles** (preference, recommended): a `p.nav-label` "Settings" and a `ul`
   labelled by it, one link per category, between the Profiles group and About's list. Not a link with a
   landing page of tabs: every category stays one click from any page (principle 7), the nav already
   draws groups this way, and a tab list inside the page would be a second menu (principle 4). The group
   label carries no icon, as "Nodes" and "Profiles".
2. **An entry appears with its page** (principle 4): NS3 shows Settings with Network alone; System and
   Gateway join when their pages exist. **Recommended:** build them read only right after NS3, as NS3b
   (section 5): the one `GET /api/settings` already carries the models folder and the gateway's state,
   so two small read-only pages give the user the whole menu early, and NS6 and NS7 add only the writes.
3. **One page per category, one section per component** (`h2`), each section a Value list now and its
   own small form later (NS4, NS5), saved on its own with its own button and no Save bar, as the
   instance page's Address section is. The three Network settings are written by different services
   and applied differently (a restart of the web UI, of the gateway, nothing), so one Save for all three
   would hide which one restarts what.
4. **An address is one value `ip:port`** (preference): the file holds one `Listen`, the CLI takes one
   argument and the manager's refusals (`node-listen-invalid`) judge the pair. Differs on purpose from the
   instance's Address section (host and port apart): there the host may be a name and the port alone has
   its own range rules.
5. **The range is one value `first-last`** (preference), as `manager.ini` and `api-engine-ports-invalid`
   write it.
6. **Names on the page** follow the files' and the CLI's: "Web UI", "Gateway", "Instances" (the range
   is the instances' ports: "engines" names the software, not what takes the port). Each section's intro
   names the file and key, as `api-bff-port-in-use` already does.
7. **Routes** `#/settings/network`, `#/settings/system`, `#/settings/gateway`. `#/settings` alone is the
   not-found page (the label is not a link).
8. **The read is one GET** per arrival and per Read again; no polling (the values change only by a save,
   and the gateway's state is NS7's to poll).

## 2. The bff route (NS3) and the shape asked of NS2

`GET /api/settings`, proposed. Behind a session; the bff asks the manager's `NodeSettings` as its own
account (no `As` form, `ARCHITECTURE.md`). With no session: 401 `session-required` and the manager is
not asked. The design says `peek` (the idle deadline left where it was); a page the user opened is a
user at the keyboard, as `GET /api/node/devices` moves the deadline: **recommended `current`**; the fe
sees no difference.

200, every value a string or `null`, the four settings always present, in this order:

    {
      "settings": {
        "web.listen":        {"value": "0.0.0.0:23601",   "effective": "0.0.0.0:23601",   "reason": null},
        "gateway.listen":    {"value": "127.0.0.1:23600", "effective": "127.0.0.1:23600", "reason": null},
        "node.engine-ports": {"value": null,              "effective": "23620-23699",     "reason": null},
        "node.models-dir":   {"value": null,              "effective": "/var/lib/private-ai/models", "reason": null}
      },
      "gateway": {"installed": true, "enabled": false, "state": "inactive"},
      "gatewaySource": "manager"
    }

- The keys of `settings` are `SetNodeSetting`'s closed list, so NS4's `PUT /api/settings/{setting}` uses
  the same ids.
- `value`: the line as the file writes it, `null` when the file has no such line (or no file).
  `effective`: what the reader uses, as text (`SocketAddr`'s form, IPv6 in brackets; the range as
  `first-last`; the path as is), `null` when nothing applies (a refused range: no create can pick a port;
  a file the manager cannot read). `reason`: `null`, or `{"key", "args"}` when the file's value is
  refused or the file cannot be read: `engine-ports-invalid` `[value]`, `node-models-dir-refused`
  `[value]`, and, proposed to NS2, `node-listen-invalid` `[value]` (a `Listen` that is not `ip:port`) and
  `node-file-unreadable` `[file name]`.
- `gateway.state`: `InstanceState`'s words (`active`, `inactive`, `activating`, `deactivating`, `failed`,
  anything else as is). `installed: false` (no `gateway.ini`, or the unit `not-found`; Windows until GW8):
  `gateway.listen` is then `{null, null, null}`.
- Errors, each `{"key", "args": []}`: 401 `session-required`; 503 `client-unavailable` (the manager not
  there or not answering within the bff's bound); 502 `client-other` for any other client failure. No
  403: the bff asks as itself.

## 3. Slice NS3: the shell and Network, read only

### What the user sees

```
Settings            (nav group label)
  [network] Network (link, #/settings/network)

Network                                  (h1)

Web UI                                   (h2)
The address this web UI listens on (Listen in the [Bff] section of bff.ini).
  Address    0.0.0.0:23601

Gateway                                  (h2)
The address of the OpenAI-compatible gateway in front of the instances (Listen in the [Gateway] section of gateway.ini).
  Address    127.0.0.1:23600
Reachable only from the server machine itself.

Instances                                (h2)
New instances take a free port from this range (EnginePorts in the [Node] section of manager.ini). An instance already outside it keeps its port.
  Port range 23620-23699 (default)
```

### Strings (`fe/src/strings/en_US.json` and `fe/test/bff.ts` where the tests mirror it)

| Key | English |
|---|---|
| `nav-settings` | `Settings` |
| `nav-settings-network` | `Network` |
| `settings-network-title` | `Network` |
| `settings-loading` | `Loading the settings…` |
| `settings-failed` | `The settings could not be read.` |
| `settings-web-title` | `Web UI` |
| `settings-web-intro` | `The address this web UI listens on (Listen in the [Bff] section of bff.ini).` |
| `settings-gateway-title` | `Gateway` |
| `settings-gateway-intro` | `The address of the OpenAI-compatible gateway in front of the instances (Listen in the [Gateway] section of gateway.ini).` |
| `settings-gateway-not-installed` | `The gateway is not installed on this node, so it has no address.` |
| `settings-instances-title` | `Instances` |
| `settings-instances-intro` | `New instances take a free port from this range (EnginePorts in the [Node] section of manager.ini). An instance already outside it keeps its port.` |
| `settings-address` | `Address` |
| `settings-port-range` | `Port range` |
| `settings-default` | `(default)` |
| `api-node-listen-invalid` | `{0} is not an address this service can listen on. Write an IP address and a port from 1024 to 65535, such as 0.0.0.0:23601.` |
| `api-node-file-unreadable` | `The manager could not read {0}, so the value in use is not known.` |
| `api-engine-ports-invalid` | changed: `EnginePorts in the [Node] section of manager.ini reads "{0}", which is not a port range, so the node cannot pick a port for a new instance. Write two ports from 1024 to 65535 joined by a dash, such as 23620-23699.` (the create's refusal and this page share the key; "then create again" fitted only the create) |

Reused unchanged: `page-title`, `read-again`, `api-client-unavailable`, `api-other`,
`about-version-unknown` ("Unknown"), `instance-address-local`. The addresses, the range and the file and
key names are data or names, never translated.

### Acceptance criteria (prefix `36 NS3.`; no test in `fe/src` uses it today)

**NS3.1 Nav.** Signed in, after the Profiles group's `ul` and before About's `ul`: `p#nav-settings.nav-label`
reading `nav-settings` (no icon), then `ul[aria-labelledby="nav-settings"]` with one `li`: a link
`href="#/settings/network"`, children `svg.icon` `network` (`aria-hidden`, shape copied from
lucide-static 1.74.0 as `Icon.tsx` does) then the text `nav-settings-network`; accessible name "Network".
No link to `#/settings/system` or `#/settings/gateway` in this slice. Signed out: no nav, as today.

**NS3.2 Current page.** At `#/settings/network` that link has `aria-current="page"`, every other nav link
none; on every other route it has none.

**NS3.3 Route, title, focus.** `#/settings/network` renders the page; `#/settings`, `#/settings/`,
`#/settings/other` render the not-found page and send no request to `/api/settings`. On arrival the `h1`
reads `settings-network-title`, `document.title` is `page-title` filled with it
([2.4.2](https://www.w3.org/TR/WCAG22/#page-titled)) and the focus is on the `h1`
([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). Below 960 px a click on the link closes the menu;
the unsaved-changes guard covers it as any link.

**NS3.4 One read.** Each arrival sends exactly one `GET /api/settings` (15 s limit, section 7 of DESIGN.md)
and the page sends nothing else; no re-read while it stays open.

**NS3.5 Loading.** While the read is open: the `h1`, and `settings-loading` as the visually hidden
`role="status"` at once, then after 300 ms the Skeleton `Lines n={3}` (`aria-hidden`); no `h2` yet
([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)).

**NS3.6 Loaded.** Under the `h1`, in this order, three sections, each an `h2`, then a `p.intro` (muted),
then a `dl.assets` Value list: `settings-web-title` / `settings-web-intro` / one row `settings-address`;
`settings-gateway-title` / `settings-gateway-intro` / one row `settings-address`; `settings-instances-title`
/ `settings-instances-intro` / one row `settings-port-range`. Nothing on the page takes focus but the
links of the shell (Value list, [1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
`node.models-dir`, `gateway.enabled`, `gateway.state` and `gatewaySource` are not shown here.

**NS3.7 A value.** Each row's `dd` shows the setting's `effective` as sent, in `.mono`. When `value` is
`null` and `effective` is not, `settings-default` follows it in a `span.muted` (body font), separated by a
space, inside the same `dd` (the words, not only the colour: [1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
When `effective` is `null` the `dd` is the muted `about-version-unknown`, never blank (Value).

**NS3.8 Loopback note.** When a section's `effective` is a loopback address (host `127.0.0.0/8` or
`[::1]`), `instance-address-local` follows that section's `dl` as a `p.intro` (`.assets + .intro`
spacing). `0.0.0.0`, `[::]` and any other address show no note.

**NS3.9 A refused value.** When a setting's `reason` is not `null`, a Notice (`triangle-alert` icon, no
role, plain text only) follows that section's `dl` (after the loopback note, if any) with the text of
`api-<key>` filled with `args` by position; a key the fe does not know shows `api-other` filled with the
key. It is no alert: nobody acted ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). Fixtures:
`node.engine-ports` `{"value": "23700-23620", "effective": null, "reason": {"key":
"engine-ports-invalid", "args": ["23700-23620"]}}` shows "Unknown" and the changed text; `web.listen`
with `node-file-unreadable` `["bff.ini"]`.

**NS3.10 Gateway not installed.** With `gateway.installed` `false`, the Gateway section is its `h2`, its
intro and the paragraph `settings-gateway-not-installed` in place of the `dl`; no note, no Notice.

**NS3.11 A failed read.** 401: the sign-in page in place, as every page. 503 `client-unavailable`: under
the `h1` the Message `api-client-unavailable` and a secondary button `read-again`. Any other status or
key, a body that is not JSON, a `settings` object lacking one of the three Network settings or whose
values are not strings or `null`, a network failure or the 15 s limit: the Message `settings-failed` and
`read-again`. Neither Message is an alert (a load, DESIGN.md 6). Read again sends one new GET (a second
click while it is open sends nothing), shows the loading state, and on success puts the focus on the
`h1`, since the button it was on is gone ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)); on a new
failure the focus stays on the button.

**NS3.12 The bff (Rust, `pai-bff`).** `GET /api/settings` with no session answers 401
`session-required` and the fake manager records no call; with a session it answers section 2's 200 from
the fake's `NodeSettings`, the four settings in order with their `reason`s passed through, and
`installed: false` with `gateway.listen` all `null`; a manager that is not there answers 503
`client-unavailable`. The route is in `crates/bff/README.md` and `fe/briefs/api-contract.md`
(the docs agent).

### Keyboard, focus and screen reader

Tab order ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)): ..., Sign out, Overview, the node, its
instances, Instance profiles, Server profiles, Model profiles, **Network**, About; on the page, nothing
until Read again in a failed state. A screen reader hears, on arrival: "Network, heading level 1", then,
while loading, "Loading the settings…"; in the nav, "Settings, list, 1 item, Network, link" (the label
gives the purpose: [2.4.4](https://www.w3.org/TR/WCAG22/#link-purpose-in-context)). Consistent nav on
every page ([3.2.3](https://www.w3.org/TR/WCAG22/#consistent-navigation)).

### Layout (measured in the review)

No new token, class or rule beyond the icon: `.nav a`, `p.nav-label`, `h2`, `.intro`, `dl.assets`,
`.assets + .intro`, `.notice`, `.muted`, `.mono`. "Network" is narrower than bold "Model profiles", so
its pill stays one line at 224 px and at 200 % beside its icon (the nav-width pitfall). A value wraps
anywhere at 320 px (an IPv6 address, a long path later): no sideways scroll at 320 px or at 200 %
([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).
The `(default)` word stays on the value's line at 1280 px.

### Tests and files that change

Nav order lists gain the Settings group before About: `App`, `HearthNav`, `HearthIcons` (the
`network` icon), `ModelProfiles`, `ModelProfilesFilter`, `ModelProfileContent`, `ProfilesNav`, `NodeNav`,
`NodesMenu1`, `NodesMenu2`, `NodePage`, `ServerProfiles1`, `InstanceProfiles1`, `InstancePage` (every
test that names `nav-about`). Code: `route.ts`, `App.tsx`, a new `SettingsNetwork.tsx` (or one
`Settings.tsx` the later pages share), `Icon.tsx`, `en_US.json`. The UX check (`fe/ux/check.js`,
`fe/ux/stub.py`): the stub answers `GET /api/settings`; states `settings-network` loaded (one `(default)`,
one loopback note), loading, failed, gateway not installed, and a refused range. Out of NS3: every write,
`#/settings/system`, `#/settings/gateway`, the web service's own bound address beside the file's.

## 4. The later slices (sketched; each gets its criteria before its slice)

### NS4: save the gateway's address and the range

- Each of the two sections' Value list becomes a Field (text input, `.mono`, labelled `settings-address`
  or `settings-port-range`, the intro as its description) holding the file's `value` (empty when `null`,
  the `effective` default as the placeholder and in the description: "Empty: 23620-23699, the default"),
  and its own secondary button after it: `settings-gateway-save` "Save address", `settings-range-save`
  "Save range". The form pattern of `InstanceAddress.tsx`: a status line `role="status"` under the
  button, a changed mark, the unsaved-changes guard while a typed value is not saved.
- `PUT /api/settings/{setting}` `{value, expected}` (`expected` the `value` the page read, `""` for
  `null`), answering 200 the setting's new row `{value, effective, reason}` plus, for the gateway,
  `restarted: true|false`. Saved texts: `settings-gateway-saved` "Saved: the gateway restarted on {0}.",
  `settings-gateway-saved-stopped` "Saved: the gateway listens on {0} when it starts.",
  `settings-range-saved` "Saved: new instances take ports from {0}."
- Refusals, 422 `{key, args, field}`: the text beside the field, `aria-invalid`, `aria-describedby`, the
  focus on the field ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)): `node-listen-invalid`,
  `node-port-in-engine-range` `[port, range]`, `address-in-use` / `bff-port-in-use` (holder named),
  `node-listen-unavailable` `[address]`, `engine-ports-invalid`, `engine-ports-hold-component`
  `[range, service, port]`, `gateway-not-installed`. Each text ends with what to do (3.3.3). 409
  `node-setting-changed` (the design's `Changed`): `api-node-setting-changed` "Someone changed this
  setting since the page was read. Read it again, then save." with Read again beside it, the typed value
  kept. 403 `session-not-administrator`: the session ends, as everywhere. 503: `api-client-unavailable`.
- `api-engine-ports-invalid` then appends "Set it in Settings > Network." for the create's refusal
  (the fix is on the web: 3.3.3).

### NS5: move the web UI

- The Web UI section gets the same Field and a button `settings-web-move` "Move web UI…" (not "Save":
  the verb says the page goes away). It opens a **Confirm in place** under the field (the project's
  pattern, DESIGN.md 5.2), naming the new address: `settings-web-move-question` "Move the web UI to
  {0}? The web service restarts, this page stops answering, and you sign in again at the new address."
  An empty field names the default: "127.0.0.1:8590 (the default)". When the page's own host is not a
  loopback name and the new address is a loopback one, a warning line in the confirm:
  `settings-web-move-local` "This browser reaches the web UI over the network; at {0} it answers only on
  the server machine itself, and only `pai node set web-listen` there can move it back." Buttons
  `settings-web-move-confirm` "Move" (primary) and `settings-web-move-cancel` "Cancel"; Escape is Cancel, the focus back on the
  move button.
- 200 `{url}`: the section's status becomes a `role="alert"` paragraph `settings-web-moved` "The web
  UI is moving to {0}. Open it and sign in again." with the url as a link in the same tab (the old one
  dies), the focus moved onto that link; every other control on the page `aria-disabled`; the app
  stops treating the failures of its polls as sign-outs (the service is going away, not the session).
  No automatic redirect: the new service may not be bound yet, and the user asked for a link.
- Refusals as NS4, beside the field; nothing restarts.
- Clicks: Overview → Network (1), type, Move (2), Move (3), the link (4): the move is rare and
  deliberate, the confirm is the user's ask.

### NS6: System, the models folder

- Nav link `nav-settings-system` "System" (`hard-drive` icon) after Network; `#/settings/system`, `h1`
  `settings-system-title` "System". One section `settings-models-dir-title` "Models folder", intro "The
  folder the instances read model files from and downloads go to (ModelsDir in the [Node] section of
  manager.ini). Nothing is moved or created; its rights are yours to set: the instances' service account
  must read it." Field (path, `.mono`), `settings-models-dir-save` "Save folder".
- Saved: `settings-models-dir-saved` "Saved." and, when the answer's `running` lists instances,
  `settings-models-dir-restart` "These instances use the old folder until they restart:" with a link per
  instance by its name (principle 11), never the id.
- Refusals `node-models-dir-refused`, `node-models-dir-missing` `[path]` beside the field; a refused file
  value is NS3.9's Notice.

### NS7: Gateway, on or off

- Nav link `nav-settings-gateway` "Gateway" (`waypoints` icon) after System; `h1` `settings-gateway-title`.
  A **Switch** "Gateway" (DESIGN.md 5.2: written at once, named by the thing) with the state beside it
  (principle 10), the instance state words reused (`instance-state-active` "Running", ...), read again
  every 5 s while the page is open (DESIGN.md 6, Live state). Turning it on is no Confirm: it opens a port
  the administrator chose on Network, which the row "Address" shows with a link to Network.
- A row "Source" read only, the value `manager` as sent, hint "Where the gateway reads the instances
  from. Only this node's manager until the director exists."
- Failed after on: `settings-gateway-failed` "The gateway did not start. Its journal on the server says
  why (journalctl -u private-ai-gateway)." Not installed: NS3.10's sentence, no Switch.
- The map's later Gateway page (keys, routing) is this page's future: its keys file stays out (secrets).

## 5. NS3b (recommended): System and Gateway read only

Same read, same states as NS3.4 to NS3.11: `#/settings/system` shows the models folder's `effective`
(Value list, `(default)`, Notice for `node-models-dir-refused`); `#/settings/gateway` shows "Gateway"
`Installed` / not (NS3.10's sentence), State (the instance state words, read once, no polling until
NS7), Address (`effective` with a link "Change on Network" once NS4 exists) and Source. Two nav links
join the group in the order Network, System, Gateway. About 8 criteria, no bff change. NS6 and NS7 then
only turn rows into controls.

## 6. Out of scope

`[Bff] Hosts`, `[Hf] ClientId`, the gateway's keys, the per-user preferences the old "Settings" row of
the map held (still without a home: DESIGN.md 2.1), hub mode's node settings, automatic rollback of a
move (user's decision 1(a), 2026-12-04), password re-entry for a move (decision 2(a)).
