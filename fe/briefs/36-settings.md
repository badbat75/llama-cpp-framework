# Brief 36: Settings, the framework's own components (step 13f; slices NS3 and NS3b in full, NS4 to NS7 sketched)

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
- The rows State, Start at boot, Source and Address as NS3b shows them (section 5); the Switch takes
  the place of the Start at boot row, and Address gains its link to Network once NS4 exists.
- Failed after on: `settings-gateway-failed` "The gateway did not start. Its journal on the server says
  why (journalctl -u private-ai-gateway)." Not installed: NS3.10's sentence, no Switch.
- The map's later Gateway page (keys, routing) is this page's future: its keys file stays out (secrets).

## 5. Slice NS3b: System and Gateway, read only

Two read-only pages from the same `GET /api/settings` NS3 reads (section 2; no bff change: the shape is
`pai_core::client::node_settings_json`, `crates/core/src/client.rs`), so the Settings menu has all three
categories before any write lands. NS6 and NS7 then turn rows into controls. Also NS3's review's spacing
note: a Notice right after a Value list gets `--space-3` above it (NS3b.10).

`pai` has no `node show` or `gateway` command yet (NS4, NS7): the names here (`node.models-dir`, the
gateway's state, `Start at boot`, `Source`) are the ones those commands take.

### What the user sees

```
Settings                     (nav group label)
  [network]    Network       (#/settings/network)
  [hard-drive] System        (#/settings/system)
  [waypoints]  Gateway       (#/settings/gateway)

System                                   (h1)

Models folder                            (h2)
The folder the instances read model files from and downloads go to (ModelsDir in the [Node] section of manager.ini).
  Folder     /var/lib/private-ai/models (default)
```

```
Gateway                                  (h1)
The OpenAI-compatible gateway in front of the instances: the service private-ai-gateway, set in gateway.ini.
  State          o Stopped
  Start at boot  Off
  Source         This node's manager
  Address        127.0.0.1:23600
Reachable only from the server machine itself.
```

Design choices (preferences, with the reason):

- **System keeps an `h2`**, Gateway has none. System is a category that will hold more node-wide keys
  (PLAN 13f: "the models folder first"), so its one setting is already a section, as on Network. The
  Gateway page is one component: an `h2` "Gateway" under the `h1` "Gateway" would say it twice; NS7's
  later sections (keys, routing) bring the `h2`s with them.
- **Gateway's rows: State, Start at boot, Source, Address, in that order.** `gateway.enabled` is shown,
  though the sketch did not list it: it is the "on or off" the user asked this page for (an enabled unit
  starts with the system, `ARCHITECTURE.md` `SetGatewayEnabled`), and "Stopped" alone does not say
  whether it will come back at boot. It takes the Overview's words for the same fact (`boot-label`,
  `instances-boot-on|off`). Address comes last so its loopback note and its Notice sit right under the
  row they speak of, never under Source.
- **Source is worded**, not echoed: `manager` reads "This node's manager"; any other word is shown as
  sent, in `.mono`, so a future director source still shows something true.
- **No "Installed" row**: installed is the normal case and the rows show it; not installed replaces the
  rows with NS3.10's sentence.
- **No link to Network on the Address row** until NS4 makes Network writable (a link to a page that
  cannot change the value is a dead end). **No polling** of the state until NS7: the page shows the state
  as read at arrival.
- **A refused models folder shows no `(default)`**: NS3.7's rule is unchanged (`(default)` only when
  `value` is `null`). The manager then uses the default folder, and the Notice's text says so.

### Strings (`fe/src/strings/en_US.json` and `fe/test/bff.ts` where the tests mirror it)

| Key | English |
|---|---|
| `nav-settings-system` | `System` |
| `nav-settings-gateway` | `Gateway` |
| `settings-system-title` | `System` |
| `settings-models-dir-title` | `Models folder` |
| `settings-models-dir-intro` | `The folder the instances read model files from and downloads go to (ModelsDir in the [Node] section of manager.ini).` |
| `settings-folder` | `Folder` |
| `settings-gateway-page-intro` | `The OpenAI-compatible gateway in front of the instances: the service private-ai-gateway, set in gateway.ini.` |
| `settings-state` | `State` |
| `settings-source` | `Source` |
| `settings-gateway-source-manager` | `This node's manager` |
| `api-node-models-dir-refused` | `ModelsDir in the [Node] section of manager.ini reads "{0}", which is not an absolute path or holds a ;, so the instances use the default models folder. Write an absolute path with no ;.` |

Reused unchanged: `settings-gateway-title` (the Gateway page's `h1`), `settings-gateway-not-installed`,
`settings-address`, `settings-default`, `settings-loading`, `settings-failed`, `boot-label`,
`instances-boot-on`, `instances-boot-off`, `instance-state-*` (through `stateLabel`,
`fe/src/StateBadge.tsx`), `instance-address-local`, `about-version-unknown`, `api-node-file-unreadable`,
`api-node-listen-invalid`, `api-other`, `api-client-unavailable`, `read-again`, `page-title`. NS6 will
lengthen `settings-models-dir-intro` with the rights sentence of its sketch, once there is a save to
warn about.

### Acceptance criteria (prefix `36 NS3b.`; no test in `fe/src` uses it today)

**NS3b.1 Nav.** Signed in, the `ul[aria-labelledby="nav-settings"]` holds three `li` in this order:
Network (as NS3.1), then a link `href="#/settings/system"` whose children are `svg.icon` `hard-drive`
then the text `nav-settings-system`, then a link `href="#/settings/gateway"` with `svg.icon`
`waypoints` then `nav-settings-gateway`; each icon `aria-hidden`, its shape copied from lucide-static
1.74.0 as `Icon.tsx` does; accessible names "Network", "System", "Gateway". NS3.1's "one `li`" and its
"no link to `#/settings/system` or `#/settings/gateway`" are replaced by this criterion. Signed out:
no nav.

**NS3b.2 Routes, current page, title, focus.** `#/settings/system` renders the System page,
`#/settings/gateway` the Gateway page; `#/settings/system/`, `#/settings/gateway/` and
`#/settings/gateways` render the not-found page and send no request to `/api/settings`. On each page its
link has `aria-current="page"` and no other nav link has one. The `h1` reads `settings-system-title` or
`settings-gateway-title`, `document.title` is `page-title` filled with it
([2.4.2](https://www.w3.org/TR/WCAG22/#page-titled)), the focus is on the `h1` on arrival
([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). Below 960 px a click on either link closes the menu.

**NS3b.3 Read, loading, failure: NS3's, per page.** Each page behaves as NS3.4 (one `GET /api/settings`
per arrival, nothing else, no re-read), NS3.5 (`settings-loading` status at once, Skeleton `Lines n={3}`
after 300 ms, no `dl` yet) and NS3.11 (401 the sign-in page; 503 `client-unavailable` its Message; any
other failure `settings-failed`; Read again with its focus rules). What counts as a malformed body is
per page, each judging only what it shows: System fails when `settings["node.models-dir"]` is missing or
is not an object whose `value` and `effective` are each a string or `null` and whose `reason` is `null` or `{key, args}`; Gateway fails when
`settings["gateway.listen"]` is missing or malformed in the same way, when `gateway` is not an object with
a boolean `installed`, a boolean `enabled` and a string `state`, or when `gatewaySource` is not a string.
A page does not fail on a part it does not show: the Network page still loads with `node.models-dir`
absent, and System with `gateway` absent.

**NS3b.4 System loaded.** Under the `h1`: one `h2` `settings-models-dir-title`, a `p.intro`
`settings-models-dir-intro`, and a `dl.assets` with one row, `dt` `settings-folder`, its `dd` by NS3.7's
rule (`effective` in `.mono`; `settings-default` in a `span.muted` after it when `value` is `null`; the
muted `about-version-unknown` when `effective` is `null`). No loopback note on this page, whatever the
path. Nothing on the page takes focus ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).

**NS3b.5 System, a refused folder.** When `node.models-dir`'s `reason` is not `null`, a Notice
(`triangle-alert`, no role, plain text) is the `dl`'s next sibling with `api-<key>` filled by position,
an unknown key `api-other` filled with the key (NS3.9; not an alert: nobody acted,
[4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). Fixtures: `{"value": "models", "effective":
"/var/lib/private-ai/models", "reason": {"key": "node-models-dir-refused", "args": ["models"]}}` shows
the path with no `(default)` and the Notice "ModelsDir in the [Node] section of manager.ini reads
"models", ..."; `{"value": null, "effective": null, "reason": {"key": "node-file-unreadable", "args":
["manager.ini"]}}` shows Unknown and `api-node-file-unreadable`.

**NS3b.6 Gateway loaded.** With `gateway.installed` `true`, under the `h1`: a `p.intro`
`settings-gateway-page-intro`, then one `dl.assets` with four rows in this order: `settings-state`,
`boot-label`, `settings-source`, `settings-address`. No `h2` on the page. Nothing on it takes focus.

**NS3b.7 Gateway's values.** State: the State badge's shape (`StateShape`, `aria-hidden`) then
`stateLabel(gateway.state)` as text, so `inactive` reads "Stopped" and `weird` "Unknown (weird)" (the
words, not only the shape: [1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)). Start at boot:
`instances-boot-on` when `enabled` is `true`, `instances-boot-off` when `false`. Source:
`settings-gateway-source-manager` when `gatewaySource` is `manager`, else the word as sent in `.mono`.
Address: `gateway.listen` by NS3.7's rule.

**NS3b.8 Gateway's address notes.** After the `dl`, as on Network (NS3.8, NS3.9): the `p.intro`
`instance-address-local` when the address's `effective` is a loopback one, then the Notice when its
`reason` is not `null`. Fixture: `{"value": "127.0.0.1:80", "effective": "127.0.0.1:80", "reason":
{"key": "node-listen-invalid", "args": ["127.0.0.1:80"]}}` shows the note, then the Notice.

**NS3b.9 Gateway not installed.** With `gateway.installed` `false`: the `h1`, the `p.intro`
`settings-gateway-page-intro`, then the paragraph `settings-gateway-not-installed`; no `dl`, no note, no
Notice, whatever `enabled`, `state` and `gatewaySource` say.

**NS3b.10 A Notice under a Value list.** `fe/src/index.css` gains, right after the `.assets + .intro`
rule, `.assets + .notice { margin-top: var(--space-3); }` with a comment citing this criterion: the
Notice no longer touches the list's last row (today `dl.assets` has no bottom margin and `p` no top one,
so the gap is 0). A Notice after the loopback note keeps its 12 px from the note's own bottom margin
(`p`'s `margin: 0 0 var(--space-3)`). The tester pins the rule's text in the sheet, as
`ChangedMarks17e.test.tsx` reads files with `readFileSync`; the UX check measures it (below).

### Keyboard, focus and screen reader

Tab order ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)): ..., Model profiles, Network, **System**,
**Gateway**, About; on either page nothing until Read again in a failed state. A screen reader hears in
the nav "Settings, list, 3 items" ([2.4.4](https://www.w3.org/TR/WCAG22/#link-purpose-in-context));
on arrival "System, heading level 1" or "Gateway, heading level 1"; while loading, "Loading the
settings…" ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)); the State row as "State, Stopped"
(the shape is hidden). Consistent nav and identification on every page
([3.2.3](https://www.w3.org/TR/WCAG22/#consistent-navigation),
[3.2.4](https://www.w3.org/TR/WCAG22/#consistent-identification): the gateway's state uses the
instances' words and shapes).

### Layout (measured in the review)

No new token or class: `.nav a`, `h2`, `.intro`, `dl.assets`, `.assets + .intro`, `.notice`, `.muted`,
`.mono`, `.shape`; one new rule, NS3b.10. "System" and "Gateway" are narrower than bold "Model
profiles", so their pills stay one line beside the icon at 224 px and at 200 % (the nav-width pitfall).
A long path wraps anywhere at 320 px (`.assets dd`): no sideways scroll at 320 px or at 200 %
([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).
The State badge's shape sits centred on its text's line, as on a tile.

### Tests, UX check and files that change

- Code: `route.ts` (`settings-system`, `settings-gateway`), `App.tsx` (two links and two pages),
  `Icon.tsx` (`hard-drive`, `waypoints`), `en_US.json`, `index.css` (NS3b.10), and the pages. Preference:
  move the read, the row, the notes and the failure out of `SettingsNetwork.tsx` into one module the
  three pages share (the brief's NS3 file list already allowed one `Settings.tsx`), so each page is its
  layout and its body check; one read function per page would triple NS3.11.
- Tests that list the Settings group's links or count its items change: `SettingsNetwork36.test.tsx`
  (NS3.1), `HearthIcons.test.tsx` (two icons), `HearthNav.test.tsx`, and every test that walks the nav
  in order up to `nav-about` (`App`, `ModelProfiles`, `ModelProfilesFilter`, `ModelProfileContent`,
  `ProfilesNav`, `NodeNav`, `NodesMenu1`, `NodesMenu2`, `NodePage`, `ServerProfiles1`,
  `InstanceProfiles1`, `InstancePage`); grep `nav-settings` for the ones NS3 touched.
- `fe/ux/stub.py`: `settings=` gains `modelsdir` (`node.models-dir` refused as NS3b.5's first fixture)
  and `gwactive` (`gateway` `{installed: true, enabled: true, state: "active"}`, `gateway.listen`
  `0.0.0.0:23600`, so no note); `ok`, `nogateway`, `refused`, `down` and `failed` serve the new pages
  unchanged.
- `fe/ux/check.js` states, each at 1280 and 320 px, light and dark:
  - `settings-network-nav` changed: the group holds 3 links, Network current;
  - `settings-system` (`settings=ok`): `h1` System, 1 `h2`, 1 `dl.assets`, 1 `main dd .muted` reading
    `(default)`, no `.notice`;
  - `settings-system-refused` (`settings=modelsdir`): 1 `.notice` with its icon, no `(default)`;
  - `settings-system-failed` (`settings=failed`): `settings-failed` and Read again;
  - `loading-settings-system` (`settings=ok&load=slow`, held): the `h1`, 3 skeleton lines, the status;
  - `settings-gateway` (`settings=ok`): no `h2`, 1 `dl.assets` of 4 `dt`, "Stopped" with its shape,
    "Off", "This node's manager", the loopback note once;
  - `settings-gateway-active` (`settings=gwactive`): "Running", "On", no note;
  - `settings-gateway-no-gateway` (`settings=nogateway`): no `dl`, the not-installed sentence;
  - a probe `notice-spacing` on `settings-network-refused` and `settings-system-refused`: every `main
    .notice` whose previous sibling is a `dl.assets` starts 12 px (within 1) below the `dl`'s box (element
    boxes, never `Range` rects).
- Out of NS3b: every write, polling the gateway's state, the link from Address to Network, the gateway's
  keys and routing, more System keys, the web service's own bound address.

## 6. Out of scope

`[Bff] Hosts`, `[Hf] ClientId`, the gateway's keys, the per-user preferences the old "Settings" row of
the map held (still without a home: DESIGN.md 2.1), hub mode's node settings, automatic rollback of a
move (user's decision 1(a), 2026-12-04), password re-entry for a move (decision 2(a)).
